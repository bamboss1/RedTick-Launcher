//! OAuth public-client device flow. The browser only receives a pinned verification
//! URL, never a device code, token, or URL from an arbitrary OAuth response.
use super::*;
const LS_SCOPE: &str =
    "Yggdrasil.PlayerProfiles.Read Yggdrasil.MinecraftToken.Create offline_access";
const LS_TOKEN: &str = "https://open.littleskin.cn/oauth/token";
const ENDED: &str = "授权码已过期，请重新登录。";
const LS_BLOCKED: &str = "请核对 LittleSkin 新应用的设备流白名单和权限。测试模式仅限创建者。";

pub(super) fn microsoft_enabled() -> bool {
    approved().is_ok() && option_env!("REDTICK_MICROSOFT_DEVICE_FLOW") == Some("1")
}
#[derive(Clone, Copy)]
pub(super) enum Issuer {
    Microsoft,
    LittleSkin,
}
impl Issuer {
    fn token(self) -> &'static str {
        match self {
            Self::Microsoft => TOKEN,
            Self::LittleSkin => LS_TOKEN,
        }
    }
    fn accepts(self, link: &str) -> bool {
        match self {
            Self::Microsoft => matches!(
                link,
                "https://microsoft.com/devicelogin"
                    | "https://www.microsoft.com/devicelogin"
                    | "https://www.microsoft.com/link"
            ),
            Self::LittleSkin => link == "https://open.littleskin.cn/oauth/link",
        }
    }
}
#[derive(Clone, Serialize)]
pub struct Prompt {
    code: String,
}
static PROMPT: Mutex<Option<Prompt>> = Mutex::new(None);
pub(super) fn clear() {
    if let Ok(mut current) = PROMPT.lock() {
        *current = None
    }
}
pub(super) fn hint() -> Option<Prompt> {
    PROMPT.lock().ok()?.clone()
}
fn request(
    http: &ureq::Agent,
    url: &str,
    form: &[(&str, &str)],
    timeout: Duration,
) -> Check<(u16, Value)> {
    running()?;
    let mut resp = http
        .post(url)
        .config()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .header("Accept", "application/json")
        .send_form(form.iter().copied())
        .map_err(|_| NET)?;
    let status = resp.status().as_u16();
    let body = read_body(resp.body_mut(), 128 * 1024)?;
    running()?;
    match status {
        200 | 400 | 401 | 403 => Ok((status, serde_json::from_slice(&body).map_err(|_| BAD)?)),
        429 => Err(SLOW),
        _ => Err(NET),
    }
}
fn error(issuer: Issuer, key: &str) -> &'static str {
    match key {
        "authorization_declined" | "access_denied" => CANCEL,
        "expired_token" | "bad_verification_code" => ENDED,
        "invalid_grant" => EXPIRED,
        "invalid_scope" | "invalid_client" | "unauthorized_client" => match issuer {
            Issuer::LittleSkin => LS_BLOCKED,
            Issuer::Microsoft => "微软公共客户端或设备流未配置，请改用浏览器登录。",
        },
        _ => "设备登录未获授权。请检查应用权限和测试资格。",
    }
}
fn poll(issuer: Issuer, status: u16, v: &Value, interval: &mut u64) -> Check<bool> {
    match (status, v["error"].as_str().unwrap_or_default()) {
        (200, "") => {
            field(&v["access_token"])?;
            Ok(true)
        }
        (400, "authorization_pending") => Ok(false),
        (400, "slow_down") => {
            *interval += 5;
            Ok(false)
        }
        (_, k) => Err(error(issuer, k)),
    }
}
fn delay(seconds: u64, end: Instant) -> Check<()> {
    let at = Instant::now() + Duration::from_secs(seconds);
    loop {
        running()?;
        let now = Instant::now();
        if now >= end {
            return Err(ENDED);
        }
        if now >= at {
            return Ok(());
        }
        std::thread::sleep((at - now).min(Duration::from_millis(120)))
    }
}
pub(super) fn obtain(issuer: Issuer, client: &str) -> Check<Value> {
    let (url, scope) = match issuer {
        Issuer::LittleSkin => ("https://open.littleskin.cn/oauth/device_code", LS_SCOPE),
        Issuer::Microsoft => (
            "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode",
            SCOPE,
        ),
    };
    let http = crate::assets::http();
    let start = Instant::now();
    let (status, v) = request(
        &http,
        url,
        &[("client_id", client), ("scope", scope)],
        Duration::from_secs(20),
    )?;
    if status != 200 {
        return Err(error(issuer, v["error"].as_str().unwrap_or_default()));
    }
    let secret = field(&v["device_code"])?;
    let code = field(&v["user_code"])?;
    let link = field(&v["verification_uri"])?;
    if !issuer.accepts(link)
        || code.len() > 32
        || !code.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return Err(BAD);
    }
    let expires = v["expires_in"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or(BAD)?
        .min(1800);
    let end = start + Duration::from_secs(expires);
    let mut interval = match v.get("interval") {
        Some(n) => n.as_u64().filter(|n| (1..=1800).contains(n)).ok_or(BAD)?,
        None => 5,
    };
    *PROMPT.lock().map_err(|_| BAD)? = Some(Prompt {
        code: code.to_owned(),
    });
    running()?;
    crate::desktop_open(link)?;
    loop {
        delay(interval, end)?;
        let (status, data) = request(
            &http,
            issuer.token(),
            &[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", client),
                ("device_code", secret),
            ],
            end.saturating_duration_since(Instant::now())
                .min(Duration::from_secs(20)),
        )?;
        if Instant::now() >= end {
            return Err(ENDED);
        }
        if poll(issuer, status, &data, &mut interval)? {
            clear();
            return Ok(data);
        }
    }
}
pub(super) fn renew(issuer: Issuer, client: &str, refresh: &str) -> Check<Value> {
    let (status, v) = request(
        &crate::assets::http(),
        issuer.token(),
        &[
            ("grant_type", "refresh_token"),
            ("client_id", client),
            ("refresh_token", refresh),
        ],
        Duration::from_secs(20),
    )?;
    if status != 200 {
        return Err(error(issuer, v["error"].as_str().unwrap_or_default()));
    }
    field(&v["access_token"])?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separates_providers_and_read_scope() {
        assert!(LS_SCOPE.contains("PlayerProfiles.Read"));
        assert!(!LS_SCOPE.contains("PlayerProfiles.Select"));
        let trusted = "https://open.littleskin.cn/oauth/link";
        assert!(Issuer::LittleSkin.accepts(trusted));
        assert!(!Issuer::Microsoft.accepts(trusted));
        assert!(!Issuer::Microsoft.accepts("https://microsoft.com/devicelogin?continue=e"));
        assert!(
            !Issuer::LittleSkin.accepts("https://open.littleskin.cn.example.invalid/oauth/link")
        );
    }
    #[test]
    fn device_error_seconds_and_cancellation() {
        let mut seconds = 7;
        let mut run =
            |key: &str| poll(Issuer::LittleSkin, 400, &json!({"error":key}), &mut seconds);
        assert_eq!(run("authorization_pending"), Ok(false));
        assert_eq!(run("slow_down"), Ok(false));
        assert_eq!(run("expired_token"), Err(ENDED));
        assert_eq!(run("access_denied"), Err(CANCEL));
        assert_eq!(run("invalid_client"), Err(LS_BLOCKED));
        assert_eq!(seconds, 12);
        assert!(poll(Issuer::Microsoft, 200, &Value::Null, &mut seconds).is_err());
        assert_eq!(
            poll(
                Issuer::Microsoft,
                200,
                &json!({"access_token":"fixture"}),
                &mut seconds
            ),
            Ok(true)
        );
    }
}
