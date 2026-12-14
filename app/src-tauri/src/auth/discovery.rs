//! Explicit, read-only ALI discovery. No credential, OAuth grant or game
//! argument is ever shared with a user-specified server.
use super::*;
use std::net::IpAddr;
use ureq::unversioned::{
    resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
    transport::{DefaultConnector, NextTimeout},
};
use url::Url;

const ADDRESS: &str = "请输入公开的 HTTPS 域名及可选路径，不含端口、账号、参数或片段。";
const SERVICE: &str = "没有找到可识别的 Yggdrasil 服务信息，请核对 API 根地址。";
const CROSS: &str = "服务指向另一域名。请核对提供方的官方说明，直接输入可信 API 地址。";
const HEADER: &str = "x-authlib-injector-api-location";
static LAST: Mutex<Option<Instant>> = Mutex::new(None);
#[derive(Serialize)]
pub struct Service {
    api: String,
    name: String,
}

fn remote(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, _, _] = v.octets();
            !v.is_private()
                && !v.is_loopback()
                && !v.is_link_local()
                && !v.is_documentation()
                && a != 0
                && a < 224
                && !matches!(
                    (a, b),
                    (100, 64..=127) | (192, 0) | (192, 88) | (198, 18..=19)
                )
        }
        IpAddr::V6(v) => {
            let [a, b, ..] = v.segments();
            (0x2000..0x4000).contains(&a)
                && a != 0x2002
                && a != 0x3fff
                && !(a == 0x2001 && (b < 0x200 || b == 0xdb8))
        }
    }
}
// Enforce checks on the resolver actually used by the socket connector.
// A separate DNS preflight could be invalidated between lookup and connect.
#[derive(Debug)]
struct PublicDns;
impl Resolver for PublicDns {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let addrs = DefaultResolver::default().resolve(uri, config, timeout)?;
        if addrs
            .iter()
            .any(|addr| !remote(addr.ip()) || addr.port() != 443)
        {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(addrs)
    }
}
fn address(input: &str) -> Check<Url> {
    let value = input.trim();
    if value.len() > 512
        || !value.is_ascii()
        || value.contains(['@', '?', '#', '\\', '%'])
        || value
            .bytes()
            .any(|c| c.is_ascii_control() || c.is_ascii_whitespace())
    {
        return Err(ADDRESS);
    }
    let value = value.strip_prefix("https://").unwrap_or(value);
    if value.starts_with('/') || value.contains(':') {
        return Err(ADDRESS);
    }
    let parsed = Url::parse(&format!("https://{value}")).map_err(|_| ADDRESS)?;
    let domain = parsed.domain().ok_or(ADDRESS)?;
    if !domain.contains('.')
        || domain.ends_with('.')
        || domain.ends_with(".local")
        || domain.ends_with(".localhost")
        || !domain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(ADDRESS);
    }
    Ok(parsed)
}
fn indicated(base: &Url, location: &str) -> Check<Url> {
    if location.bytes().any(|b| b.is_ascii_control())
        || location.contains(['@', '?', '#', '\\', '%'])
    {
        return Err(ADDRESS);
    }
    let target = base.join(location).map_err(|_| ADDRESS)?;
    if target.origin() != base.origin() {
        return Err(CROSS);
    }
    address(target.as_str())
}
fn metadata(api: &Url, payload: &[u8]) -> Check<Service> {
    let data: Value = serde_json::from_slice(payload).map_err(|_| SERVICE)?;
    let name = data["meta"]["serverName"]
        .as_str()
        .filter(|text| {
            !text.trim().is_empty()
                && text.chars().count() <= 64
                && !text.chars().any(|c| {
                    c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                })
        })
        .ok_or(SERVICE)?;
    Ok(Service {
        name: name.to_owned(),
        api: api.to_string(),
    })
}
pub(super) fn lookup(input: &str) -> Check<Service> {
    let mut api = address(input)?;
    {
        let mut last = LAST.lock().map_err(|_| SERVICE)?;
        if last.is_some_and(|at| at.elapsed() < Duration::from_secs(4)) {
            return Err("请稍后再检查认证服务。");
        }
        *last = Some(Instant::now());
    }
    // Install the same TLS provider as the regular launcher client.
    let _ = crate::assets::http();
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(8)))
        .user_agent(concat!("RedTick/", env!("CARGO_PKG_VERSION")))
        .build();
    let http = ureq::Agent::with_parts(config, DefaultConnector::default(), PublicDns);
    for step in 0..=1 {
        let mut resp = http
            .get(api.as_str())
            .config()
            .http_status_as_error(false)
            .build()
            .header("Accept", "application/json")
            .call()
            .map_err(|_| NET)?;
        if resp.headers().get_all(HEADER).iter().count() > 1 {
            return Err(SERVICE);
        }
        if let Some(value) = resp.headers().get(HEADER) {
            let target = indicated(&api, value.to_str().map_err(|_| SERVICE)?)?;
            if target != api {
                if step != 0 {
                    return Err(SERVICE);
                }
                api = target;
                continue;
            }
        }
        if resp.status().as_u16() != 200 {
            return Err(SERVICE);
        }
        return metadata(&api, &read_body(resp.body_mut(), 128 * 1024)?);
    }
    Err(SERVICE)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discovery_never_contacts_arbitrary_origins_or_local_ips() {
        for s in [
            "user@host.example",
            "localhost",
            "127.1",
            "[::1]",
            "http://a.example",
            "a.example:444",
            "a.example?nonce=bad",
        ] {
            assert!(address(s).is_err())
        }
        for s in [
            "127.0.0.1",
            "::1",
            "::ffff:127.0.0.1",
            "10.0.0.8",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "fc00::1",
            "fe80::1",
        ] {
            assert!(!remote(s.parse().unwrap()))
        }
        let origin = address("auth.example").unwrap();
        assert_eq!(indicated(&origin, "//other.example/"), Err(CROSS));
        let api = indicated(&origin, "/api/yggdrasil/").unwrap();
        let service = metadata(&api, br#"{"meta":{"serverName":"Fixture"}}"#).unwrap();
        assert_eq!(service.api, "https://auth.example/api/yggdrasil/");
        assert!(metadata(&api, b"{}").is_err());
    }
}
