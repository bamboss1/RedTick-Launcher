use super::*;
use crate::{market::datapack, profiles};
use sha2::{Digest, Sha512};

const BLOCK: &str = "仅可保存明确支持此游戏版本、无额外依赖及配套资源包的公开数据包。";
const STALE: &str = "下载预览已过期或安装目标有变，请重新核对。";
pub(super) fn search(q: &str, page: usize, game: Option<&str>) -> Check<Value> {
    let start = (page * 10).to_string();
    let mut params = vec![
        ("limit", "10"),
        ("start", start.as_str()),
        ("search", q),
        ("scope", "data.display.name"),
        ("scope", "data.display.description"),
        ("scope", "data.display.hidden"),
        ("scope", "data.versions"),
    ];
    if let Some(game) = game.filter(|n| !n.is_empty()) {
        if !ident(game) {
            return Err(INVALID);
        }
        params.push(("version", game));
    }
    let result = get(Smithed, &format!("{SM}/packs"), &params)?;
    let list = result.as_array().ok_or(BAD)?;
    let mut rows = Vec::new();
    for p in list {
        let id = string(p, "id");
        let data = &p["data"];
        if !ident(&id) || data["display"]["hidden"] == true {
            continue;
        }
        let versions=data["versions"].as_array().ok_or(BAD)?.iter().rev().map(|v|{
            let deps=v["dependencies"].as_array().map(Vec::as_slice).unwrap_or_default().iter().map(|d|
                format!("{} {}",string(d,"id"),string(d,"version"))).collect::<Vec<_>>();
            json!({"name":string(v,"name"),"games":v["supports"],"deps":deps,"resources":v["downloads"]["resourcepack"].as_str().is_some_and(|s|!s.is_empty()),"data":v["downloads"]["datapack"].is_string()})
        }).collect::<Vec<_>>();
        rows.push(json!({"id":id,"title":string(p,"displayName"),"note":string(&data["display"],"description"),"versions":versions}));
    }
    Ok(json!({"rows":rows,"more":list.len()==10}))
}

fn compatible(v: &Value, mc: &str, version: &str) -> bool {
    v["name"] == version
        && v["supports"]
            .as_array()
            .is_some_and(|games| games.iter().any(|g| g == mc))
        && v["dependencies"].as_array().is_some_and(Vec::is_empty)
        && v["downloads"]["datapack"]
            .as_str()
            .is_some_and(|u| u.starts_with("https://"))
        && (v["downloads"]["resourcepack"].is_null() || v["downloads"]["resourcepack"] == "")
}
fn download(project: &str, version: &str, mc: &str) -> Check<(String, Vec<u8>)> {
    if !ident(project)
        || !ident(version)
        || !ident(mc)
        || !version.bytes().next().is_some_and(|v| v.is_ascii_digit())
    {
        return Err(INVALID);
    }
    let pack = get(Smithed, &format!("{SM}/packs/{project}"), &[])?;
    if pack["display"]["hidden"] != false {
        return Err(BLOCK);
    }
    let versions = get(Smithed, &format!("{SM}/packs/{project}/versions"), &[])?;
    if !versions
        .as_array()
        .is_some_and(|vs| vs.iter().filter(|v| compatible(v, mc, version)).count() == 1)
    {
        return Err(BLOCK);
    }
    let mut response = NET
        .get(format!("{SM}/download"))
        .query("pack", format!("{project}@{version}"))
        .query("version", mc)
        .query("mode", "datapack")
        .header("User-Agent", UA)
        .config()
        .timeout_global(Some(Duration::from_secs(65)))
        .build()
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(429) => {
                delay(Smithed, 60);
                LIMIT
            }
            _ => NETWORK,
        })?;
    if response.status().as_u16() != 200 {
        return Err(NETWORK);
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(32 * 1024 * 1024)
        .read_to_vec()
        .map_err(|_| "数据包过大或传输中断。")?;
    datapack::inspect(std::io::Cursor::new(&bytes))?;
    Ok((string(&pack["display"], "name"), bytes))
}
struct Pending {
    ticket: String,
    created: Instant,
    id: String,
    game: String,
    title: String,
    version: String,
    bytes: Vec<u8>,
}
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);
#[tauri::command]
pub async fn preview_smithed(id: String, project: String, version: String) -> Check<Value> {
    tauri::async_runtime::spawn_blocking(move||{
        let root=assets::lab_root()?;
        let profile=profiles::selected(&root,&id)?;
        let (title,bytes)=download(&project,&version,&profile.version)?;
        let hash=crate::lab::hex(&Sha512::digest(&bytes));
        let mut random=[0u8;16];
        getrandom::fill(&mut random).map_err(|_|STALE)?;
        let ticket=crate::lab::hex(&random);
        let receipt=json!({"ticket":ticket,"title":title,"game":profile.version,"target":profile.name,"version":version,"size":bytes.len(),"hash":hash});
        *PENDING.lock().map_err(|_|STALE)?=Some(Pending{ticket,created:Instant::now(),id,game:profile.version,title,version,bytes});
        Ok(receipt)
    }).await.map_err(|_|NETWORK)?
}
#[tauri::command]
pub async fn download_smithed(ticket: String, confirm: bool) -> Check<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut lock = PENDING.lock().map_err(|_| STALE)?;
        if lock.as_ref().is_none_or(|p| p.ticket != ticket) {
            return Err(STALE);
        }
        let plan = lock.take().ok_or(STALE)?;
        drop(lock);
        if !confirm {
            return Ok(());
        }
        if plan.created.elapsed() > Duration::from_secs(300) {
            return Err(STALE);
        }
        datapack::save_smithed(&plan.id, &plan.game, plan.title, plan.version, &plan.bytes)
    })
    .await
    .map_err(|_| STALE)?
}

#[test]
#[ignore = "Download a public Smithed sample to the isolated test library; never run functions"]
fn live_smithed() {
    let rows = search("SkyBlock", 0, Some("26.2")).unwrap();
    assert!(rows["rows"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["id"] == "1KnCdaf1S1Mf7HzftmEu"));
    let (title, bytes) = download("1KnCdaf1S1Mf7HzftmEu", "2.1.8", "26.2").unwrap();
    println!("Smithed {title} {} bytes", bytes.len());
    datapack::verify_smithed_fixture(&bytes);
}
