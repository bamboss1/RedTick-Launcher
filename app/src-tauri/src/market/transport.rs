//! Central Modrinth API transport. CDN downloads have their own verified transfer path.
use super::{Check, API, DATA, NETWORK};
use serde::de::DeserializeOwned;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use ureq::http::{HeaderMap, Response};

const BUSY: &str = "Modrinth 请求过于频繁，限流结束后请重试。";
const USER_AGENT: &str = concat!(
    "RedTick-Launcher/",
    env!("CARGO_PKG_VERSION"),
    " (github.com/bamboss1/RedTick-Launcher)"
);
static WINDOW: Mutex<Option<Window>> = Mutex::new(None);

struct Window {
    left: u32,
    reset: Instant,
}
impl Window {
    fn new(now: Instant) -> Self {
        Self {
            left: 300,
            reset: now + Duration::from_secs(60),
        }
    }
    fn reserve(&mut self, now: Instant) -> Check<()> {
        if now >= self.reset {
            *self = Self::new(now)
        }
        self.left = self.left.checked_sub(1).ok_or(BUSY)?;
        Ok(())
    }
    fn observe(&mut self, now: Instant, status: u16, headers: &HeaderMap) {
        let number = |key: &str| headers.get(key)?.to_str().ok()?.trim().parse::<u32>().ok();
        let remaining = number("x-ratelimit-remaining");
        let retry = number("retry-after");
        let reset = number("x-ratelimit-reset");
        // Out-of-order replies must never reopen a depleted window.
        if status == 429 || remaining == Some(0) {
            let seconds = reset
                .into_iter()
                .chain(retry)
                .max()
                .unwrap_or(60)
                .clamp(1, 86400);
            let until = now + Duration::from_secs(seconds.into());
            self.reset = if self.left == 0 {
                self.reset.max(until)
            } else {
                until
            };
            self.left = 0;
        } else if self.left > 0 {
            if let Some(n) = remaining {
                self.left = self.left.min(n);
            }
            if let Some(n) = reset {
                self.reset = now + Duration::from_secs(n.clamp(1, 86400).into());
            }
        }
    }
}
fn reserve() -> Check<()> {
    let now = Instant::now();
    WINDOW
        .lock()
        .map_err(|_| NETWORK)?
        .get_or_insert_with(|| Window::new(now))
        .reserve(now)
}
fn receive<T: DeserializeOwned>(
    response: Result<Response<ureq::Body>, ureq::Error>,
    max: u64,
) -> Check<T> {
    let mut res = response.map_err(|_| NETWORK)?;
    let code = res.status().as_u16();
    if let Some(w) = WINDOW.lock().map_err(|_| NETWORK)?.as_mut() {
        w.observe(Instant::now(), code, res.headers());
    }
    match code {
        200 => {}
        404 => return Err("该项目或版本已下架。"),
        429 => return Err(BUSY),
        400 => return Err("Modrinth 不接受这组参数，请更换筛选条件。"),
        _ => return Err(NETWORK),
    }
    let bytes = res
        .body_mut()
        .with_config()
        .limit(max)
        .read_to_vec()
        .map_err(|_| NETWORK)?;
    serde_json::from_slice(&bytes).map_err(|_| DATA)
}

pub(crate) fn api<T: DeserializeOwned>(
    http: &ureq::Agent,
    route: &str,
    params: &[(&str, &str)],
) -> Check<T> {
    reserve()?;
    let large = route.starts_with("project/")
        && route.ends_with("/version")
        && params.contains(&("include_changelog", "false"));
    let result = http
        .get(format!("{API}/{route}"))
        .config()
        .http_status_as_error(false)
        .build()
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .query_pairs(params.iter().copied())
        .call();
    receive(
        result,
        if large {
            16 * 1024 * 1024
        } else {
            4 * 1024 * 1024
        },
    )
}

pub(super) fn post_hashes<T: DeserializeOwned>(
    http: &ureq::Agent,
    update: bool,
    body: &serde_json::Value,
) -> Check<T> {
    reserve()?;
    let route = if update {
        "version_files/update"
    } else {
        "version_files"
    };
    let result = http
        .post(format!("{API}/{route}"))
        .config()
        .http_status_as_error(false)
        .build()
        .header("User-Agent", USER_AGENT)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .send(body.to_string());
    receive(result, 4 * 1024 * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn honours_reset_and_out_of_order_replies() {
        let now = Instant::now();
        let mut w = Window::new(now);
        let mut headers = HeaderMap::new();
        headers.insert("x-ratelimit-remaining", "1".parse().unwrap());
        headers.insert("x-ratelimit-reset", "3".parse().unwrap());
        w.observe(now, 200, &headers);
        assert_eq!(w.reserve(now), Ok(()));
        assert_eq!(w.reserve(now), Err(BUSY));
        headers.insert("retry-after", "10".parse().unwrap());
        w.observe(now, 429, &headers);
        w.observe(now, 200, &headers);
        assert_eq!(w.reserve(now + Duration::from_secs(9)), Err(BUSY));
        assert_eq!(w.reserve(now + Duration::from_secs(10)), Ok(()));
    }
}
