//! Public desktop clients. OAuth and game tokens stay in this process, never in IPC or on disk.
//! Only a build made with RedTick's own approved client ID can start authorization.
mod device;
mod discovery;
mod external;
use base64::prelude::{Engine as _, BASE64_URL_SAFE_NO_PAD as B64};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};
type Check<T> = Result<T, &'static str>;
const DENIED: &str = "Minecraft 服务准入尚未确认或当前构建未配置获准应用，无法登录。";
const BAD: &str = "无法完成微软验证，请重新登录。";
const NET: &str = "登录服务未响应，请检查网络后重试。";
const MISSING: &str = "请先登录拥有 Minecraft Java 版的微软账号。";
const CANCEL: &str = "本次登录已取消。";
const SCOPE: &str = "XboxLive.signin offline_access";
const TOKEN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const APP_DENIED: &str = "Minecraft 服务拒绝了应用注册。可能尚未获得准入，请核对申请状态。";
const EXPIRED: &str = "会话无效或已过期，请重新登录。";
const SLOW: &str = "登录请求过于频繁，请稍后重试。";
static BUSY: Mutex<bool> = Mutex::new(false);
struct Operation;
impl Operation {
    fn begin() -> Check<Self> {
        let mut busy = BUSY.lock().map_err(|_| BAD)?;
        if *busy {
            return Err("已有账号操作，请稍后重试。");
        }
        CANCELLED.store(false, Ordering::Release);
        *busy = true;
        Ok(Self)
    }
}
impl Drop for Operation {
    fn drop(&mut self) {
        device::clear();
        if let Ok(mut busy) = BUSY.lock() {
            *busy = false
        }
    }
}
fn running() -> Check<()> {
    if CANCELLED.load(Ordering::Acquire) {
        Err(CANCEL)
    } else {
        Ok(())
    }
}
static CANCELLED: AtomicBool = AtomicBool::new(false);
// Keep renewal grants off Session: only Session can be passed to the game bridge.
struct Account {
    session: Session,
    renewal: Option<String>,
    appearance: Appearance,
}
#[derive(Serialize, Clone, Default)]
struct Appearance {
    model: Option<&'static str>,
    capes: usize,
    cape_active: bool,
}
impl Appearance {
    fn read(profile: &Value) -> Self {
        let model = profile["skins"]
            .as_array()
            .and_then(|rows| rows.iter().find(|v| v["state"] == "ACTIVE"))
            .and_then(|v| match v["variant"].as_str() {
                Some("SLIM") => Some("纤细"),
                Some("CLASSIC") => Some("经典"),
                _ => None,
            });
        let capes = profile["capes"].as_array();
        Self {
            model,
            capes: capes.map_or(0, Vec::len),
            cape_active: capes.is_some_and(|rows| rows.iter().any(|v| v["state"] == "ACTIVE")),
        }
    }
}
static ACCOUNTS: Mutex<Vec<Account>> = Mutex::new(Vec::new());
#[derive(Clone)]
pub struct Session {
    pub username: String,
    pub uuid: String,
    pub xuid: String,
    pub access: String,
    pub client: &'static str,
    until: Instant,
}
#[derive(Serialize)]
pub struct Accounts {
    configured: bool,
    players: Vec<String>,
    device: bool,
    renewable: bool,
    appearance: Option<Appearance>,
    external: external::Status,
}
fn approved() -> Check<&'static str> {
    client_id(
        option_env!("REDTICK_CLIENT_ID"),
        option_env!("REDTICK_MINECRAFT_APPROVED"),
    )
}
fn client_id(id: Option<&'static str>, consent: Option<&str>) -> Check<&'static str> {
    id.filter(|_| consent == Some("1"))
        .filter(|s| {
            s.len() == 36
                && s.bytes().enumerate().all(|(i, c)| {
                    if matches!(i, 8 | 13 | 18 | 23) {
                        c == b'-'
                    } else {
                        c.is_ascii_hexdigit()
                    }
                })
                && s.chars().any(|c| c != '0' && c != '-')
        })
        .ok_or(DENIED)
}
fn sessions() -> Check<std::sync::MutexGuard<'static, Vec<Account>>> {
    let mut a = ACCOUNTS.lock().map_err(|_| BAD)?;
    a.retain(|s| s.session.until > Instant::now());
    Ok(a)
}
#[tauri::command]
pub fn accounts() -> Check<Accounts> {
    let a = sessions()?;
    Ok(Accounts {
        configured: approved().is_ok(),
        device: device::microsoft_enabled(),
        renewable: a.first().is_some_and(|entry| entry.renewal.is_some()),
        appearance: a.first().map(|entry| entry.appearance.clone()),
        external: external::status()?,
        players: a.iter().map(|s| s.session.username.clone()).collect(),
    })
}
#[tauri::command]
pub fn choose_account(name: String, remove: bool) -> Check<Accounts> {
    let _guard = Operation::begin()?;
    {
        let mut a = sessions()?;
        let index = a
            .iter()
            .position(|s| s.session.username == name)
            .ok_or(MISSING)?;
        let entry = a.remove(index);
        if !remove {
            a.insert(0, entry);
        }
    }
    accounts()
}
// Both before and after long-running file checks, bind to the displayed player.
// Expiry or switching accounts must never substitute the next available user.
fn chosen(first: Option<&Session>, expected: &str) -> Check<Session> {
    let first = first.ok_or(MISSING)?;
    if first.username != expected || first.until <= Instant::now() {
        return Err("所选账号已切换或登录已过期，请重新选择账号。");
    }
    Ok(first.clone())
}
pub fn active_for(expected: &str) -> Check<Session> {
    approved()?;
    chosen(sessions()?.first().map(|entry| &entry.session), expected)
}
fn random() -> Check<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| BAD)?;
    Ok(B64.encode(bytes))
}
fn callback(line: &str, state: &str) -> Option<Check<String>> {
    let query = line.strip_prefix("GET /?")?.split_once(" HTTP/1.")?.0;
    let pairs: Vec<_> = url::form_urlencoded::parse(query.as_bytes()).collect();
    let values = |key: &str| {
        pairs
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.as_ref())
            .collect::<Vec<_>>()
    };
    if values("state") != [state] {
        return None;
    }
    match values("code").as_slice() {
        [code]
            if !code.is_empty()
                && !code.chars().any(char::is_control)
                && values("error").is_empty() =>
        {
            Some(Ok((*code).to_string()))
        }
        _ => Some(Err(CANCEL)),
    }
}
fn authorize(client: &str, verifier: &str) -> Check<(String, String)> {
    let state = random()?;
    let socket = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| BAD)?;
    socket.set_nonblocking(true).map_err(|_| BAD)?;
    let redirect = format!(
        "http://localhost:{}/",
        socket.local_addr().map_err(|_| BAD)?.port()
    );
    let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
    let mut url =
        url::Url::parse("https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize")
            .map_err(|_| BAD)?;
    url.query_pairs_mut().extend_pairs([
        ("client_id", client),
        ("response_type", "code"),
        ("redirect_uri", &redirect),
        ("response_mode", "query"),
        ("scope", SCOPE),
        ("prompt", "select_account"),
        ("state", &state),
        ("code_challenge_method", "S256"),
        ("code_challenge", &challenge),
    ]);
    crate::desktop_open(url.as_str())?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(180) {
        if CANCELLED.load(Ordering::Acquire) {
            return Err(CANCEL);
        }
        match socket.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                let mut line = String::new();
                if BufReader::new((&stream).take(8192))
                    .read_line(&mut line)
                    .is_err()
                {
                    continue;
                }
                if let Some(code) = callback(&line, &state) {
                    let _=stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\nReturn to RedTick Launcher to check the result. You may close this tab.");
                    return Ok((code?, redirect));
                }
                let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n");
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100))
            }
            Err(_) => return Err(BAD),
        }
    }
    Err("登录等待超时，请重新发起登录。")
}
fn response(
    value: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    failure: &'static str,
) -> Check<Value> {
    if CANCELLED.load(Ordering::Acquire) {
        return Err(CANCEL);
    }
    let mut resp = value.map_err(|_| NET)?;
    let status = resp.status().as_u16();
    let body = read_body(resp.body_mut(), 512 * 1024)?;
    running()?;
    decode(status, &body, failure)
}
fn read_body(body: &mut ureq::Body, max: usize) -> Check<Vec<u8>> {
    let mut bytes = Vec::new();
    body.as_reader()
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| NET)?;
    if bytes.len() > max {
        return Err(BAD);
    }
    Ok(bytes)
}
fn decode(status: u16, body: &[u8], failure: &'static str) -> Check<Value> {
    let value = serde_json::from_slice::<Value>(body);
    if status == 200 {
        return value.map_err(|_| BAD);
    }
    let err = value.unwrap_or_default();
    // Only fixed local messages go to IPC; responses can contain codes and tokens.
    let invalid = body
        .trim_ascii()
        .eq_ignore_ascii_case(b"invalid app registration")
        || ["error", "errorMessage", "message", "developerMessage"]
            .iter()
            .any(|k| {
                err[*k]
                    .as_str()
                    .is_some_and(|s| s.to_ascii_lowercase().contains("invalid app registration"))
            });
    match status {
        403 if invalid => Err(APP_DENIED),
        401 => Err(EXPIRED),
        429 => Err(SLOW),
        500..=599 => Err(NET),
        _ if err["error"] == "invalid_grant" => Err(EXPIRED),
        _ => Err(failure),
    }
}
fn field(v: &Value) -> Check<&str> {
    v.as_str()
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        .ok_or(BAD)
}
fn authorize_ms(client: &'static str) -> Check<Value> {
    let verifier = random()?;
    let (code, redirect) = authorize(client, &verifier)?;
    let http = crate::assets::http();
    running()?;
    response(
        http.post(TOKEN)
            .config()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .send_form([
                ("client_id", client),
                ("scope", SCOPE),
                ("redirect_uri", &redirect),
                ("code", code.as_str()),
                ("code_verifier", &verifier),
                ("grant_type", "authorization_code"),
            ]),
        BAD,
    )
}
fn exchange(client: &'static str, ms: Value) -> Check<Account> {
    let http = crate::assets::http();
    let post = |url: &str, body: Value, err| {
        running()?;
        response(
            http.post(url)
                .config()
                .http_status_as_error(false)
                .timeout_global(Some(Duration::from_secs(20)))
                .build()
                .header("Content-Type", "application/json")
                .header("Accept", "application/json")
                .send(body.to_string()),
            err,
        )
    };
    let xbox = post(
        "https://user.auth.xboxlive.com/user/authenticate",
        json!({
            "Properties":{"AuthMethod":"RPS","SiteName":"user.auth.xboxlive.com","RpsTicket":format!("d={}",field(&ms["access_token"])?)},
            "RelyingParty":"http://auth.xboxlive.com","TokenType":"JWT"
        }),
        "Xbox 登录失败，请检查账号是否已创建 Xbox 档案。",
    )?;
    let xsts = post(
        "https://xsts.auth.xboxlive.com/xsts/authorize",
        json!({
            "Properties":{"SandboxId":"RETAIL","UserTokens":[field(&xbox["Token"])?]},
            "RelyingParty":"rp://api.minecraftservices.com/","TokenType":"JWT"
        }),
        "Xbox 授权失败，请检查账号地区、家庭与隐私设置。",
    )?;
    let user = &xsts["DisplayClaims"]["xui"][0];
    let result = post(
        "https://api.minecraftservices.com/authentication/login_with_xbox",
        json!({
            "identityToken":format!("XBL3.0 x={};{}",field(&user["uhs"])?,field(&xsts["Token"])?)
        }),
        "Minecraft 服务拒绝登录，请核对 RedTick Launcher 应用接入权限。",
    )?;
    let access = field(&result["access_token"])?;
    let get = |url: &str, err| {
        running()?;
        response(
            http.get(url)
                .config()
                .http_status_as_error(false)
                .timeout_global(Some(Duration::from_secs(20)))
                .build()
                .header("Authorization", format!("Bearer {access}"))
                .call(),
            err,
        )
    };
    let rights = get(
        "https://api.minecraftservices.com/entitlements/mcstore",
        MISSING,
    )?;
    let profile = get(
        "https://api.minecraftservices.com/minecraft/profile",
        "未取得 Java 版角色，请在官方启动器确认游戏资格和角色。",
    )?;
    validate(&rights, &profile)?;
    let seconds = result["expires_in"]
        .as_u64()
        .filter(|&x| x > 120)
        .ok_or(BAD)?
        .min(86400);
    let claims = access
        .split('.')
        .nth(1)
        .and_then(|s| B64.decode(s).ok())
        .and_then(|s| serde_json::from_slice::<Value>(&s).ok())
        .unwrap_or(Value::Null);
    // XUID is used only as a game argument, never to decide entitlement.
    let xuid = user["xid"]
        .as_str()
        .or_else(|| claims["xuid"].as_str())
        .unwrap_or_default();
    if xuid.len() > 20 || !xuid.bytes().all(|c| c.is_ascii_digit()) {
        return Err(BAD);
    }
    Ok(Account {
        renewal: ms
            .get("refresh_token")
            .map(|v| field(v).map(str::to_owned))
            .transpose()?,
        appearance: Appearance::read(&profile),
        session: Session {
            username: field(&profile["name"])?.into(),
            uuid: field(&profile["id"])?.into(),
            xuid: xuid.into(),
            access: access.into(),
            client,
            until: Instant::now() + Duration::from_secs(seconds - 90),
        },
    })
}
fn validate(rights: &Value, profile: &Value) -> Check<()> {
    if !rights["items"].as_array().is_some_and(|a| {
        a.iter().any(|item| {
            matches!(
                item["name"].as_str(),
                Some("game_minecraft" | "product_minecraft")
            )
        })
    }) {
        return Err("未确认 Java 版游戏资格，已停止。");
    }
    let id = field(&profile["id"])?;
    let name = field(&profile["name"])?;
    if id.len() != 32
        || !id.bytes().all(|c| c.is_ascii_hexdigit())
        || !(3..=16).contains(&name.len())
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(BAD);
    }
    Ok(())
}
#[tauri::command]
pub fn cancel_login() {
    CANCELLED.store(true, Ordering::Release);
}
#[tauri::command]
pub fn device_hint() -> Option<device::Prompt> {
    device::hint()
}
#[tauri::command]
pub async fn login(method: Option<String>) -> Check<Accounts> {
    let op = Operation::begin()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _hold = op;
        if method.as_deref() == Some("littleskin") {
            external::login()?;
        } else {
            let client = approved()?;
            let ms = match method.as_deref() {
                None | Some("browser") => authorize_ms(client)?,
                Some("device") if device::microsoft_enabled() => {
                    device::obtain(device::Issuer::Microsoft, client)?
                }
                _ => return Err(DENIED),
            };
            let fresh = exchange(client, ms)?;
            publish(fresh)?;
        }
        accounts()
    })
    .await
    .map_err(|_| BAD)?
}
fn publish(fresh: Account) -> Check<()> {
    let mut a = sessions()?;
    running()?;
    let s = &fresh.session;
    a.retain(|old| {
        !old.session.uuid.eq_ignore_ascii_case(&s.uuid)
            && !old.session.username.eq_ignore_ascii_case(&s.username)
    });
    a.insert(0, fresh);
    a.truncate(8);
    Ok(())
}
#[tauri::command]
pub async fn renew_account(name: String) -> Check<Accounts> {
    let client = approved()?;
    let op = Operation::begin()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _hold = op;
        let (uuid, token) = {
            let a = sessions()?;
            let current = a
                .first()
                .filter(|s| s.session.username == name)
                .ok_or(MISSING)?;
            (
                current.session.uuid.clone(),
                current.renewal.clone().ok_or(EXPIRED)?,
            )
        };
        let payload = device::renew(device::Issuer::Microsoft, client, &token)?;
        let mut fresh = exchange(client, payload)?;
        if !fresh.session.uuid.eq_ignore_ascii_case(&uuid) {
            return Err("无法确认原角色，请退出后重新登录。");
        }
        fresh.renewal.get_or_insert(token);
        publish(fresh)?;
        accounts()
    })
    .await
    .map_err(|_| BAD)?
}
#[tauri::command]
pub async fn external_account(action: String, role: Option<String>) -> Check<Accounts> {
    let op = Operation::begin()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _hold = op;
        external::change(&action, role.as_deref())?;
        accounts()
    })
    .await
    .map_err(|_| BAD)?
}
#[tauri::command]
pub async fn discover_auth(address: String) -> Check<discovery::Service> {
    tauri::async_runtime::spawn_blocking(move || discovery::lookup(&address))
        .await
        .map_err(|_| BAD)?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registration_alone_cannot_enable_login() {
        let id = Some("12345678-1234-1234-1234-123456789abc");
        assert!(client_id(id, None).is_err());
        assert!(client_id(Some("invalid"), Some("1")).is_err());
        assert!(client_id(None, Some("1")).is_err());
        assert!(client_id(id, Some("1")).is_ok());
    }
    #[test]
    fn service_denials_are_local_and_do_not_echo_the_payload() {
        let body = br#"{"errorMessage":"Invalid app registration. example-private-value"}"#;
        assert_eq!(decode(403, body, BAD), Err(APP_DENIED));
        assert_eq!(
            decode(403, b"Invalid app registration\n", BAD),
            Err(APP_DENIED)
        );
        assert_eq!(decode(403, br#"{"error":"forbidden"}"#, BAD), Err(BAD));
        assert_eq!(decode(401, body, BAD), Err(EXPIRED));
        assert_eq!(decode(429, b"", BAD), Err(SLOW));
        let raw = json!({"skins":[{"state":"ACTIVE","variant":"SLIM","url":"private-uri"}],
          "capes":[{"state":"ACTIVE"},{"state":"INACTIVE"}]});
        let output = serde_json::to_value(Appearance::read(&raw)).unwrap();
        assert_eq!(output, json!({"model":"纤细","capes":2,"cape_active":true}));
    }
    #[test]
    fn expired_or_replaced_account_cannot_launch() {
        let first = Session {
            username: "Example".into(),
            uuid: String::new(),
            xuid: String::new(),
            access: String::new(),
            client: "",
            until: Instant::now(),
        };
        let mut second = first.clone();
        second.username = "Second".into();
        second.until += Duration::from_secs(60);
        assert!(chosen(Some(&first), "Example").is_err());
        assert!(chosen(Some(&second), "Example").is_err());
        assert!(chosen(Some(&second), "Second").is_ok());
        let profile = json!({"id":"0123456789abcdef0123456789abcdef","name":"Sample"});
        assert!(validate(&json!({"items":[{"name":"unrelated"}]}), &profile).is_err());
        assert!(validate(&json!({"items":[{"name":"game_minecraft"}]}), &profile).is_ok());
    }
    #[test]
    fn pkce_state_and_duplicate_rejection() {
        assert!(callback("GET /?code=ok&state=wrong HTTP/1.1", "right").is_none());
        assert!(callback("GET /?code=ok&state=s&state=s HTTP/1.1", "s").is_none());
        assert_eq!(
            callback("GET /?code=a%2Bb&state=s HTTP/1.1", "s"),
            Some(Ok("a+b".into()))
        );
        assert_eq!(
            callback("GET /?code=a&code=b&state=s HTTP/1.1", "s"),
            Some(Err(CANCEL))
        );
        assert_ne!(random().unwrap(), random().unwrap());
    }
    #[test]
    fn rejects_missing_entitlement_and_incomplete_profile() {
        assert!(validate(&json!({"items":[]}), &Value::Null).is_err());
        assert!(validate(&json!({"items":[{"name":"game_minecraft"}]}), &Value::Null).is_err());
        if approved().is_err() {
            assert!(active_for("Sample").is_err());
            assert!(!accounts().unwrap().configured);
        }
    }
}
