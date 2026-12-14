//! LittleSkin is a separate trust domain. These grants cannot be passed to
//! active_for(), the Microsoft launch bridge or general ALI discovery.
use super::*;
use device::Issuer::LittleSkin;
const LS: &str = "LittleSkin 设备授权正在等待白名单或新版应用配置，当前不可用。";
const PROFILE: &str = "LittleSkin 角色不可用，请重新选择或重新登录。";
const EMPTY: &str = "此 LittleSkin 应用未取得有效角色，请检查角色及档案读取权限。";
const PROFILES: &str =
    "https://littleskin.cn/api/yggdrasil/sessionserver/session/minecraft/profile";
const EXCHANGE: &str = "https://littleskin.cn/api/yggdrasil/authserver/oauth";
#[derive(Clone, Serialize, PartialEq)]
struct Role {
    id: String,
    name: String,
}
#[derive(Serialize)]
pub(super) struct Status {
    mode: &'static str,
    roles: Vec<Role>,
    selected: Option<String>,
    renewable: bool,
}
struct Grant {
    access: String,
    refresh: Option<String>,
    roles: Vec<Role>,
    expires: Instant,
    // This token belongs exclusively to the selected external identity.
    selected: Option<(String, String)>,
}
static ACTIVE: Mutex<Option<Grant>> = Mutex::new(None);
fn mode() -> &'static str {
    match option_env!("REDTICK_LITTLESKIN_DEVICE_MODE") {
        Some("test") => "test",
        Some("approved") => "approved",
        _ => "pending",
    }
}
fn client() -> Check<String> {
    if mode() == "pending" {
        return Err(LS);
    }
    std::env::var("LITTLESKIN_CLIENT_ID")
        .ok()
        .filter(|v| {
            !v.is_empty()
                && v.len() <= 128
                && v.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        })
        .ok_or(LS)
}
fn active() -> Check<std::sync::MutexGuard<'static, Option<Grant>>> {
    let mut a = ACTIVE.lock().map_err(|_| BAD)?;
    if a.as_ref().is_some_and(|g| g.expires <= Instant::now()) {
        *a = None
    }
    Ok(a)
}
pub(super) fn status() -> Check<Status> {
    let locked = active()?;
    let current = locked.as_ref();
    Ok(Status {
        mode: if mode() != "pending" && client().is_err() {
            "missing"
        } else {
            mode()
        },
        roles: current.map(|g| g.roles.clone()).unwrap_or_default(),
        selected: current.and_then(|g| g.selected.as_ref().map(|(id, _)| id.clone())),
        renewable: current.is_some_and(|g| g.refresh.is_some()),
    })
}
fn parse_role(raw: &Value) -> Check<Role> {
    let id = field(&raw["id"])?;
    let name = field(&raw["name"])?;
    if id.len() != 32
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
        || name.chars().count() > 32
        || name.trim().is_empty()
        || name
            .chars()
            .any(|c| matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    {
        return Err(PROFILE);
    }
    Ok(Role {
        id: id.to_ascii_lowercase(),
        name: name.to_owned(),
    })
}
fn parse_roles(body: &Value) -> Check<Vec<Role>> {
    let array = body
        .as_array()
        .filter(|v| !v.is_empty() && v.len() <= 256)
        .ok_or(EMPTY)?;
    let mut ids = std::collections::HashSet::new();
    array
        .iter()
        .map(|v| {
            let role = parse_role(v)?;
            if !ids.insert(role.id.clone()) {
                return Err(PROFILE);
            }
            Ok(role)
        })
        .collect()
}
fn grant(payload: Value, previous: Option<String>) -> Check<Grant> {
    running()?;
    let access = field(&payload["access_token"])?;
    let seconds = payload["expires_in"]
        .as_u64()
        .filter(|n| *n > 120)
        .ok_or(EXPIRED)?
        .min(259200);
    let expires = Instant::now() + Duration::from_secs(seconds - 90);
    let profiles = response(
        crate::assets::http()
            .get(PROFILES)
            .config()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .header("Authorization", format!("Bearer {access}"))
            .header("Accept", "application/json")
            .call(),
        EMPTY,
    )?;
    Ok(Grant {
        access: access.into(),
        refresh: payload
            .get("refresh_token")
            .map(|v| field(v).map(str::to_owned))
            .transpose()?
            .or(previous),
        roles: parse_roles(&profiles)?,
        expires,
        selected: None,
    })
}
fn checked_token(payload: &Value, role: &Role) -> Check<String> {
    if parse_role(&payload["selectedProfile"])? != *role {
        return Err(PROFILE);
    }
    Ok(field(&payload["accessToken"])?.into())
}
pub(super) fn login() -> Check<()> {
    let new = grant(device::obtain(LittleSkin, &client()?)?, None)?;
    running()?;
    *active()? = Some(new);
    Ok(())
}
pub(super) fn change(action: &str, role: Option<&str>) -> Check<()> {
    if action == "logout" {
        *active()? = None;
        return Ok(());
    }
    let id = client()?;
    match action {
        "renew" => {
            let previous = active()?
                .as_ref()
                .and_then(|g| g.refresh.clone())
                .ok_or(EXPIRED)?;
            let updated = grant(device::renew(LittleSkin, &id, &previous)?, Some(previous))?;
            running()?;
            *active()? = Some(updated);
        }
        "select" => {
            let (chosen, access) = {
                let locked = active()?;
                let granted = locked.as_ref().ok_or(EXPIRED)?;
                let selected = granted
                    .roles
                    .iter()
                    .find(|r| Some(r.id.as_str()) == role)
                    .ok_or(PROFILE)?;
                (selected.clone(), granted.access.clone())
            };
            running()?;
            let data = response(
                crate::assets::http()
                    .post(EXCHANGE)
                    .config()
                    .http_status_as_error(false)
                    .timeout_global(Some(Duration::from_secs(20)))
                    .build()
                    .header("Content-Type", "application/json")
                    .header("Accept", "application/json")
                    .header("Authorization", format!("Bearer {access}"))
                    .send(json!({"uuid":chosen.id}).to_string()),
                PROFILE,
            )?;
            let token = checked_token(&data, &chosen)?;
            running()?;
            active()?.as_mut().ok_or(EXPIRED)?.selected = Some((chosen.id, token));
        }
        _ => return Err(PROFILE),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_issued_roles_are_bound_to_external_tokens() {
        let a = json!({"id":"0123456789abcdef0123456789abcdef","name":"样例"});
        assert!(parse_roles(&json!([a, a])).is_err());
        assert!(parse_roles(&json!([])).is_err());
        let role = parse_role(&a).unwrap();
        let mut data = json!({"selectedProfile":a,"accessToken":"fixture"});
        assert!(checked_token(&data, &role).is_ok());
        data["selectedProfile"]["id"] = json!("fedcba9876543210fedcba9876543210");
        assert!(checked_token(&data, &role).is_err());
    }
}
