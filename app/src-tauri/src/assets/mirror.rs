//! Session-only, opt-in fallback for Mojang asset objects. This module
//! cannot fetch any other class of file, including indexes and libraries.
use super::{download, http, paused, stream_file, Check, Item, STOP};
use serde::Serialize;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    LazyLock, Mutex,
};

const UNAVAILABLE: &str = "Mojang 和 BMCLAPI 未能提供该资源，请稍后重试。";
const REDIRECT: &str = "Mojang 暂不可用，BMCLAPI 要求跳转。已拒绝访问其他节点。";
const INVALID: &str = "BMCLAPI 返回的内容与官方索引不符，已保留原文件。";
const LIMITED: &str = "BMCLAPI 暂时限制访问，请稍后重试。";
static OPT_IN: AtomicBool = AtomicBool::new(false);
// Use our own HTTPS-only client with zero redirects. Never trust the policy
// of a caller-supplied agent and never forward headers or signed URLs.
static AGENT: LazyLock<ureq::Agent> = LazyLock::new(http);
static REPORT: Mutex<State> = Mutex::new(State {
    enabled: false,
    requests: 0,
    verified: 0,
    last: None,
});

#[derive(Clone, Serialize)]
pub struct State {
    enabled: bool,
    requests: u64,
    verified: u64,
    last: Option<String>,
}

pub(super) fn enabled() -> bool {
    OPT_IN.load(Ordering::Acquire)
}
pub(super) fn set(value: bool) {
    OPT_IN.store(value, Ordering::Release)
}
pub(super) fn snapshot() -> State {
    let mut state = REPORT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    state.enabled = enabled();
    state
}

fn target(item: &Item) -> Option<(String, u64)> {
    let hash = &item.hash;
    let size = item
        .size
        .filter(|size| (1..=64 * 1024 * 1024).contains(size))?;
    if hash.len() != 40
        || !hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    let suffix = format!("{}/{hash}", &hash[..2]);
    if item.url != format!("https://resources.download.minecraft.net/{suffix}") {
        return None;
    }
    Some((
        format!("https://bmclapi2.bangbang93.com/assets/{suffix}"),
        size,
    ))
}

fn status(code: u16) -> Check<()> {
    match code {
        200 => Ok(()),
        300..=399 => Err(REDIRECT),
        429 => Err(LIMITED),
        _ => Err(UNAVAILABLE),
    }
}

fn request(url: &str, size: u64) -> Check<ureq::http::Response<ureq::Body>> {
    let response = download(&AGENT, url, size).map_err(|e| match e {
        ureq::Error::StatusCode(429) => LIMITED,
        _ => UNAVAILABLE,
    })?;
    status(response.status().as_u16())?;
    Ok(response)
}

pub(super) fn fallback(item: &Item) -> Check<Option<u64>> {
    let Some((url, size)) = target(item) else {
        return Ok(None);
    };
    if paused() {
        return Err(STOP);
    }
    {
        let mut report = REPORT.lock().unwrap_or_else(|e| e.into_inner());
        report.requests += 1;
        report.last = Some(item.hash.clone());
    }
    let mut response = request(&url, size)?;
    let bytes = stream_file(item, size, response.body_mut().as_reader())?.ok_or(INVALID)?;
    REPORT.lock().unwrap_or_else(|e| e.into_inner()).verified += 1;
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{self, JOB_TEST};
    fn sample() -> Item {
        let hash = "db5582c177aca966ba1a9b062cead233a262a939";
        Item {
            file: Default::default(),
            url: format!("https://resources.download.minecraft.net/db/{hash}"),
            hash: hash.into(),
            size: Some(136),
        }
    }

    #[test]
    fn assets_only_exact_origin_size_and_hash() {
        let mut item = sample();
        let (url, size) = target(&item).unwrap();
        assert_eq!(size, 136);
        assert_eq!(
            url,
            format!("https://bmclapi2.bangbang93.com/assets/db/{}", item.hash)
        );
        for code in [204, 206, 301, 302, 303, 307, 308, 403, 404, 429, 500] {
            assert!(status(code).is_err())
        }
        assert_eq!(status(200), Ok(()));
        let saved = item.url.clone();
        for wrong in [
            saved.replace("https:", "http:"),
            saved.replace(".net/", ".net.example/"),
            saved.replace("/db/", "/dc/"),
            saved.replace("/db/", "/../db/"),
            format!("{saved}?token=example"),
            url,
            "https://libraries.minecraft.net/x.jar".to_owned(),
        ] {
            item.url = wrong;
            assert!(target(&item).is_none())
        }
        item.url = saved;
        for size in [None, Some(0), Some(64 * 1024 * 1024 + 1)] {
            item.size = size;
            assert!(target(&item).is_none())
        }
        item.size = Some(136);
        item.hash = "a".repeat(40);
        assert!(target(&item).is_none())
    }

    #[test]
    fn opt_in_is_explicit_and_cannot_change_an_active_job() {
        let _guard = JOB_TEST.lock().unwrap();
        assert!(!assets::asset_mirror(None).unwrap().enabled);
        assert!(assets::asset_mirror(Some(true)).unwrap().enabled);
        assets::begin_for("26.4").unwrap();
        assert!(assets::asset_mirror(Some(false)).is_err());
        assets::finish(Ok(()));
        assert!(!assets::asset_mirror(Some(false)).unwrap().enabled);
    }

    #[test]
    #[ignore = "Read only one 136-byte asset from BMCLAPI or reject a redirect. No external node access."]
    fn live_bmclapi_policy() {
        use std::io::Read;
        let item = sample();
        let (url, size) = target(&item).unwrap();
        match request(&url, size) {
            Ok(mut response) => {
                let mut buf = Vec::new();
                response
                    .body_mut()
                    .as_reader()
                    .take(size + 1)
                    .read_to_end(&mut buf)
                    .unwrap();
                assert_eq!(size, buf.len() as u64);
                assert!(assets::hash_ok(&buf, &item.hash));
                println!("BMCLAPI direct asset verified");
            }
            Err(REDIRECT) => println!("BMCLAPI redirect rejected, no file downloaded"),
            Err(e) => panic!("BMCLAPI request: {e}"),
        }
    }
}
