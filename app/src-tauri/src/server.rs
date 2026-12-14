//! Direct Java Edition status requests, only on explicit user action.
use base64::prelude::{Engine as _, BASE64_STANDARD};
use serde::Serialize;
use serde_json::Value;
use std::{
    io::{Read, Write},
    net::{Ipv6Addr, TcpStream, ToSocketAddrs},
    sync::Mutex,
    time::{Duration, Instant},
};
type Check<T> = Result<T, &'static str>;
const FORMAT: &str = "请填写域名或 IP，可加端口，例如 localhost:25565。";
const BAD: &str = "未收到有效的 Java 版服务器状态，可能未开放状态查询。";
const IO: &str = "无法完成服务器状态查询，请核对地址和端口。";
const TIMEOUT: &str = "状态查询超时，无法确认服务器是否在线。";
fn network_error(err: std::io::Error) -> &'static str {
    if matches!(
        err.kind(),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
    ) {
        TIMEOUT
    } else {
        IO
    }
}

#[derive(Serialize, Debug)]
pub struct Status {
    version: String,
    protocol: Option<u32>,
    online: Option<u32>,
    max: Option<u32>,
    motd: String,
    latency: u128,
    icon: Option<String>,
}

pub fn address(s: &str) -> Check<(&str, u16)> {
    if s.is_empty() || s.len() > 255 {
        return Err(FORMAT);
    }
    let (host, port) = if let Some(v) = s.strip_prefix('[') {
        let (host, suffix) = v.split_once(']').ok_or(FORMAT)?;
        host.parse::<Ipv6Addr>().map_err(|_| FORMAT)?;
        (
            host,
            if suffix.is_empty() {
                None
            } else {
                Some(suffix.strip_prefix(':').ok_or(FORMAT)?)
            },
        )
    } else {
        let (host, port) = s.split_once(':').map_or((s, None), |(h, p)| (h, Some(p)));
        if host.len() > 253
            || !host.split('.').all(|l| {
                !l.is_empty()
                    && l.len() <= 63
                    && !l.starts_with('-')
                    && !l.ends_with('-')
                    && l.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
        {
            return Err(FORMAT);
        }
        (host, port)
    };
    let port = port.unwrap_or("25565");
    if !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(FORMAT);
    }
    Ok((
        host,
        port.parse::<u16>().ok().filter(|x| *x > 0).ok_or(FORMAT)?,
    ))
}
#[tauri::command]
pub fn validate_server(value: String) -> Check<()> {
    address(&value).map(|_| ())
}

fn var(mut n: usize, out: &mut Vec<u8>) {
    while n > 127 {
        out.push((n & 127) as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}
fn length(r: &mut impl Read) -> Check<usize> {
    let mut n = 0;
    for shift in [0, 7, 14] {
        let mut b = [0];
        r.read_exact(&mut b).map_err(network_error)?;
        n |= ((b[0] & 127) as usize) << shift;
        if b[0] < 128 {
            return Ok(n);
        }
    }
    Err(BAD)
}
fn plain(v: &Value, out: &mut String) {
    if out.len() > 2048 {
        return;
    }
    if let Some(t) = v.as_str().or_else(|| v["text"].as_str()) {
        out.push_str(t);
    }
    if let Some(items) = v.as_array().or_else(|| v["extra"].as_array()) {
        for item in items {
            plain(item, out)
        }
    }
}
fn clean(text: &str) -> String {
    let mut skip = false;
    text.chars()
        .filter(|&c| {
            if skip {
                skip = false;
                return false;
            }
            if c == '§' {
                skip = true;
                return false;
            }
            !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(240)
        .collect()
}

fn favicon(value: &str) -> Option<String> {
    let payload = value.strip_prefix("data:image/png;base64,")?;
    if payload.len() > 90_000 {
        return None;
    }
    let data = BASE64_STANDARD.decode(payload).ok()?;
    crate::worlds::icon_png(&data)
}

// One manual status request per endpoint, including retries and calls from
// remounted views. No user address or connection result is written to disk.
type Endpoint = (String, u16);
#[derive(Default)]
struct Requests {
    active: Vec<Endpoint>,
    finished: Vec<(Endpoint, Instant)>,
}
impl Requests {
    fn begin(&mut self, endpoint: &Endpoint, now: Instant) -> Check<()> {
        self.finished
            .retain(|(_, at)| now.saturating_duration_since(*at) < Duration::from_secs(10));
        if self.active.contains(endpoint) || self.finished.iter().any(|(key, _)| key == endpoint) {
            return Err("刚刚检测过此服务器，请间隔 10 秒再试。");
        }
        if self.active.len() >= 4 || self.finished.len() >= 32 {
            return Err("正在检测的服务器较多，请稍后再试。");
        }
        self.active.push(endpoint.clone());
        Ok(())
    }
    fn finish(&mut self, endpoint: &Endpoint, now: Instant) {
        self.active.retain(|k| k != endpoint);
        self.finished.push((endpoint.clone(), now));
    }
}

static REQUESTS: std::sync::LazyLock<Mutex<Requests>> =
    std::sync::LazyLock::new(|| Mutex::new(Requests::default()));
struct Permit(Endpoint);
impl Permit {
    fn start(value: &str) -> Check<Self> {
        let (host, port) = address(value)?;
        let key = (
            host.parse::<Ipv6Addr>()
                .map_or_else(|_| host.to_ascii_lowercase(), |ip| ip.to_string()),
            port,
        );
        REQUESTS
            .lock()
            .map_err(|_| IO)?
            .begin(&key, Instant::now())?;
        Ok(Self(key))
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        if let Ok(mut requests) = REQUESTS.lock() {
            requests.finish(&self.0, Instant::now());
        }
    }
}
fn query(value: &str) -> Check<Status> {
    let (host, port) = address(value)?;
    let wait = Duration::from_secs(4);
    let mut error = IO;
    let mut sock = (host, port)
        .to_socket_addrs()
        .map_err(|_| IO)?
        .take(2)
        .find_map(|a| match TcpStream::connect_timeout(&a, wait) {
            Ok(socket) => Some(socket),
            Err(e) => {
                if network_error(e) == TIMEOUT {
                    error = TIMEOUT
                }
                None
            }
        })
        .ok_or(error)?;
    sock.set_read_timeout(Some(wait)).map_err(|_| IO)?;
    sock.set_write_timeout(Some(wait)).map_err(|_| IO)?;
    let mut body = vec![0, 255, 255, 255, 255, 15]; // handshake, protocol -1 (discovery)
    var(host.len(), &mut body);
    body.extend(host.as_bytes());
    body.extend(port.to_be_bytes());
    body.push(1);
    let mut packet = Vec::new();
    var(body.len(), &mut packet);
    packet.extend(body);
    packet.extend([1, 0]);
    let start = Instant::now();
    sock.write_all(&packet).map_err(network_error)?;
    let size = length(&mut sock)?;
    if !(3..=131072).contains(&size) {
        return Err(BAD);
    }
    let mut bytes = vec![0; size];
    let mut off = 0;
    while off < size {
        if start.elapsed() > wait {
            return Err(TIMEOUT);
        }
        let got = sock.read(&mut bytes[off..]).map_err(network_error)?;
        if got == 0 {
            return Err(BAD);
        }
        off += got;
    }
    let latency = start.elapsed().as_millis();
    let mut src = bytes.as_slice();
    if length(&mut src)? != 0 || length(&mut src)? != src.len() {
        return Err(BAD);
    }
    let data: Value = serde_json::from_slice(src).map_err(|_| BAD)?;
    let version = clean(data["version"]["name"].as_str().ok_or(BAD)?);
    let count = |k: &str| data["players"][k].as_u64().and_then(|n| n.try_into().ok());
    let mut text = String::new();
    plain(&data["description"], &mut text);
    Ok(Status {
        version,
        protocol: data["version"]["protocol"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0),
        online: count("online"),
        max: count("max"),
        motd: clean(&text),
        latency,
        icon: data["favicon"].as_str().and_then(favicon),
    })
}
#[tauri::command]
pub async fn server_status(value: String) -> Check<Status> {
    let permit = Permit::start(&value)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        query(&value)
    })
    .await
    .map_err(|_| IO)?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn status_cooldown_and_concurrency_are_bounded() {
        let mut requests = Requests::default();
        let now = Instant::now();
        let first = ("example.invalid".to_owned(), 25565);
        requests.begin(&first, now).unwrap();
        assert!(requests.begin(&first, now).is_err());
        for port in 25566..25569 {
            requests.begin(&(first.0.clone(), port), now).unwrap();
        }
        assert!(requests
            .begin(&("other.invalid".to_owned(), 25565), now)
            .is_err());
        requests.finish(&first, now);
        assert!(requests
            .begin(&first, now + Duration::from_secs(9))
            .is_err());
        requests
            .begin(&first, now + Duration::from_secs(10))
            .unwrap();
        assert!(requests.finished.is_empty());
        let permit = Permit::start("[::1]").unwrap();
        assert!(Permit::start("[0:0:0:0:0:0:0:1]:25565").is_err());
        drop(permit);
        assert!(Permit::start("[::1]:25565").is_err());
    }
    #[test]
    fn only_real_png_favicons_and_distinct_timeouts() {
        let mut pixels = Vec::new();
        png::Encoder::new(&mut pixels, 64, 64)
            .write_header()
            .unwrap()
            .write_image_data(&[77; 4096])
            .unwrap();
        let value = format!("data:image/png;base64,{}", BASE64_STANDARD.encode(&pixels));
        assert!(favicon(&value)
            .unwrap()
            .starts_with("data:image/png;base64,"));
        assert!(favicon("https://example.invalid/favicon.png").is_none());
        assert!(favicon("data:image/png;base64,PEhUTUw+").is_none());
        assert!(favicon("data:image/svg+xml;base64,PEhUTUw+").is_none());
        assert_eq!(network_error(std::io::ErrorKind::TimedOut.into()), TIMEOUT);
        assert_eq!(
            network_error(std::io::ErrorKind::ConnectionRefused.into()),
            IO
        );
    }
    #[test]
    fn validate() {
        for s in [
            "",
            ":1",
            "-abc",
            "localhost:65536",
            "abc:0",
            "a:1:2",
            "a/b",
            "https://a",
            "a..b",
            "a\n",
            "a:1 b",
            "foo@bar",
            "abc\0",
        ] {
            assert!(address(s).is_err());
        }
        assert_eq!(address("mc.test"), Ok(("mc.test", 25565)));
        assert_eq!(address("[::1]:222"), Ok(("::1", 222)));
        assert!(length(&mut [255; 5].as_slice()).is_err());
    }
    #[test]
    fn local_java_status() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let task = std::thread::spawn(move || {
            let (mut peer, _) = listener.accept().unwrap();
            let mut req = vec![0; length(&mut peer).unwrap() + 2];
            peer.read_exact(&mut req).unwrap();
            assert!(req.ends_with(&[1, 1, 0]));
            let data=serde_json::json!({"players":{"online":4,"max":50,"sample":[{"name":"private"}]},"version":{"name":"26.2","protocol":42},"description":{"text":"§a你好","extra":[{"text":"世界"}]}}).to_string();
            let mut b = vec![0];
            var(data.len(), &mut b);
            b.extend(data.as_bytes());
            let mut p = vec![];
            var(b.len(), &mut p);
            p.extend(b);
            peer.write_all(&p).unwrap();
        });
        let status = query(&addr).unwrap();
        task.join().unwrap();
        assert_eq!(status.motd, "你好世界");
        assert_eq!(status.online, Some(4));
        assert_eq!(status.max, Some(50));
        assert_eq!(status.protocol, Some(42));
        assert!(!serde_json::to_string(&status).unwrap().contains("private"));
    }
}
