//! On-demand public catalogues. The UI passes IDs, never arbitrary API or download URLs.
mod curseforge;
pub(crate) mod smithed;
pub(crate) mod solder;
#[cfg(test)]
mod tests;
use crate::assets;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
type Check<T> = Result<T, &'static str>;
const BAD: &str = "来源返回的内容不完整或格式有变化。";
const INVALID: &str = "请检查来源、关键词或项目标识。";
const LIMIT: &str = "该来源请求过多，请稍后重试。";
const NETWORK: &str = "暂时无法访问该来源，请稍后重试。";
const UA: &str = concat!(
    "RedTickLauncher/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/bamboss1/RedTick-Launcher)"
);
const ATL: &str = "https://api.atlauncher.com/v1";
const FTB: &str = "https://api.feed-the-beast.com/v1/modpacks/public/modpack";
const GH: &str = "https://api.github.com/repos";
const SELF: &str = "bamboss1/RedTick-Launcher";
const SM: &str = "https://api.smithed.dev/v2";

#[derive(Clone, Copy, PartialEq, Eq, Hash, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Ftb,
    Atlauncher,
    Technic,
    Smithed,
    Github,
    Curseforge,
}
use Provider::*;
static NET: LazyLock<ureq::Agent> = LazyLock::new(assets::http);
static WAIT: Mutex<Vec<(Provider, Instant)>> = Mutex::new(Vec::new());
fn check_limit(provider: Provider) -> Check<()> {
    let mut wait = WAIT.lock().map_err(|_| LIMIT)?;
    wait.retain(|(_, until)| *until > Instant::now());
    if wait.iter().any(|(p, _)| *p == provider) {
        return Err(LIMIT);
    }
    Ok(())
}
fn delay(provider: Provider, seconds: u64) {
    if let Ok(mut wait) = WAIT.lock() {
        wait.retain(|(p, _)| *p != provider);
        wait.push((
            provider,
            Instant::now() + Duration::from_secs(seconds.clamp(1, 86400)),
        ))
    }
}
fn get(provider: Provider, url: &str, params: &[(&str, &str)]) -> Check<Value> {
    check_limit(provider)?;
    let mut response = NET
        .get(url)
        .query_pairs(params.iter().copied())
        .header("User-Agent", UA)
        .config()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .call()
        .map_err(|_| NETWORK)?;
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|s| s.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
    };
    let status = response.status().as_u16();
    if header("x-ratelimit-remaining") == Some(0) || status == 429 {
        let reset = header("x-ratelimit-reset").map(|n| {
            if n > 1_000_000_000 {
                n.saturating_sub(
                    std::time::UNIX_EPOCH
                        .elapsed()
                        .unwrap_or_default()
                        .as_secs(),
                )
            } else {
                n
            }
        });
        delay(provider, header("retry-after").or(reset).unwrap_or(60));
        if status != 200 {
            return Err(LIMIT);
        }
    }
    match status {
        200 => {}
        404 => return Err("该来源没有找到公开项目或版本。"),
        401 | 403 => return Err("该来源限制访问，请查看官方页面。"),
        _ => return Err(NETWORK),
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(12 * 1024 * 1024)
        .read_to_vec()
        .map_err(|_| BAD)?;
    serde_json::from_slice(&bytes).map_err(|_| BAD)
}
fn short(s: &str, max: usize) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(max)
        .collect()
}
fn string(v: &Value, key: &str) -> String {
    short(v[key].as_str().unwrap_or_default(), 500)
}
fn ident(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && !s.starts_with('.')
        && !s.contains("..")
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}
fn positive(s: &str) -> Check<u32> {
    s.parse::<u32>()
        .ok()
        .filter(|n| *n > 0 && n.to_string() == s)
        .ok_or(INVALID)
}
fn repo(input: &str) -> Check<&str> {
    let name = input
        .strip_prefix("https://github.com/")
        .unwrap_or(input)
        .trim_end_matches('/');
    let (owner, repo) = name.split_once('/').ok_or(INVALID)?;
    if !ident(owner) || !ident(repo) || repo.ends_with(".git") {
        return Err("请输入公开的 GitHub 项目链接或 作者/仓库。");
    }
    Ok(name)
}
const VERIFIED: &[&str] = &[
    SELF,
    "FabricMC/fabric-api",
    "CaffeineMC/sodium",
    "IrisShaders/Iris",
    "CleanroomMC/Cleanroom",
];
fn github(query: &str, page: usize) -> Check<Value> {
    let name = repo(query)?;
    let trusted = VERIFIED.iter().any(|p| p.eq_ignore_ascii_case(name));
    let rows = get(
        Github,
        &format!("{GH}/{name}/releases"),
        &[("per_page", "20"), ("page", &(page + 1).to_string())],
    )?;
    let items = rows.as_array().ok_or(BAD)?;
    let mut versions = vec![];
    for release in items.iter().filter(|r| r["draft"] == false) {
        let files=release["assets"].as_array().ok_or(BAD)?.iter().filter(|f|f["state"]=="uploaded").map(|f|
            json!({"name":string(f,"name"),"size":f["size"].as_u64(),"hash":string(f,"digest")})).collect::<Vec<_>>();
        versions.push(json!({"name":string(release,"tag_name"),"date":string(release,"published_at"),"files":files,"preview":release["prerelease"]==true}))
    }
    Ok(
        json!({"rows":[{"id":name,"title":name,"note":if trusted{"已核对仓库身份，文件仍需自行核验。"}else{"用户指定的公开仓库，尚未确认是 Minecraft 资源。"},"versions":versions}],
       "more":items.len()==20}),
    )
}
type Catalogue = Option<(Instant, Vec<Value>)>;
static AT_CACHE: Mutex<Catalogue> = Mutex::new(None);
fn atlauncher(q: &str, page: usize) -> Check<Value> {
    let mut cache = AT_CACHE.lock().map_err(|_| BAD)?;
    if cache
        .as_ref()
        .is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(300))
    {
        let v = get(Atlauncher, &format!("{ATL}/packs/full/public"), &[])?;
        if v["error"] != false {
            return Err(BAD);
        }
        let mut rows = Vec::new();
        for pack in v["data"]
            .as_array()
            .ok_or(BAD)?
            .iter()
            .filter(|v| v["type"] == "public")
        {
            let id = string(pack, "safeName");
            if !ident(&id) {
                continue;
            }
            let versions=pack["versions"].as_array().ok_or(BAD)?.iter().map(|v|json!({
                "name":string(v,"version"),"games":[string(v,"minecraft")],"date":v["published"].as_u64()
            })).collect::<Vec<_>>();
            rows.push(json!({"title":string(pack,"name"),"note":string(pack,"description"),"id":id,"versions":versions}))
        }
        if rows.is_empty() {
            return Err(BAD);
        }
        *cache = Some((Instant::now(), rows))
    }
    let phrase = q.to_lowercase().replace(' ', "");
    let matches: Vec<_> = cache
        .as_ref()
        .ok_or(BAD)?
        .1
        .iter()
        .filter(|row| {
            ["title", "id"].iter().any(|k| {
                string(row, k)
                    .to_lowercase()
                    .replace(' ', "")
                    .contains(&phrase)
            })
        })
        .collect();
    Ok(
        json!({"rows":matches.iter().skip(page*12).take(12).collect::<Vec<_>>(),"total":matches.len(),"more":matches.len()>(page+1)*12}),
    )
}
fn ftb_item(id: u64) -> Check<Value> {
    let v = get(Ftb, &format!("{FTB}/{id}"), &[])?;
    if v["status"] != "success" || v["private"] != false || v["id"] != id {
        return Err(BAD);
    }
    let mut versions = vec![];
    for ver in v["versions"]
        .as_array()
        .ok_or(BAD)?
        .iter()
        .rev()
        .filter(|r| r["private"] == false)
    {
        let targets = ver["targets"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let names = |kind: &str| {
            targets
                .iter()
                .filter(|x| x["type"] == kind)
                .map(|x| {
                    if kind == "game" {
                        string(x, "version")
                    } else {
                        format!("{} {}", string(x, "name"), string(x, "version"))
                    }
                })
                .collect::<Vec<_>>()
        };
        versions.push(json!({"id":ver["id"].as_u64().ok_or(BAD)?.to_string(),"name":string(ver,"name"),"games":names("game"),"loaders":names("modloader"),"date":ver["released"].as_u64()}));
    }
    Ok(
        json!({"id":id.to_string(),"title":string(&v,"name"),"note":string(&v,"synopsis"),"author":string(&v["authors"][0],"name"),"versions":versions}),
    )
}
fn ftb(q: &str, page: usize) -> Check<Value> {
    let data = if q.is_empty() {
        get(Ftb, &format!("{FTB}/all"), &[])?
    } else {
        get(Ftb, &format!("{FTB}/search/100"), &[("term", q)])?
    };
    let ids = data["packs"].as_array().ok_or(BAD)?;
    let mut rows = vec![];
    let mut missed = 0;
    for id in ids.iter().skip(page * 4).take(4) {
        match ftb_item(id.as_u64().filter(|n| *n > 0).ok_or(BAD)?) {
            Ok(row) => rows.push(row),
            Err(e) if e == LIMIT => return Err(e),
            Err(_) => missed += 1,
        }
    }
    if rows.is_empty() && missed > 0 {
        return Err(NETWORK);
    }
    Ok(json!({"rows":rows,"more":ids.len()>(page+1)*4,"missed":missed}))
}
#[tauri::command]
pub async fn ftb_manifest(project: String, version: String) -> Check<Value> {
    let p = positive(&project)?;
    let v = positive(&version)?;
    tauri::async_runtime::spawn_blocking(move||{
        let m=get(Ftb,&format!("{FTB}/{p}/{v}"),&[])?;
        if m["private"]!=false||m["status"]!="success"||m["id"]!=v||m["parent"]!=p{return Err(BAD)}
        let files=m["files"].as_array().ok_or(BAD)?;
        if files.len()>20000{return Err(BAD)}
        let client=files.iter().filter(|f|f["serveronly"]!=true).map(|f|json!({"name":string(f,"name"),"size":f["size"].as_u64(),"optional":f["optional"]==true,"type":string(f,"type"),"hash":string(f,"sha1")})).collect::<Vec<_>>();
        Ok(json!({"files":client,"skipped":files.len()-client.len()}))
    }).await.map_err(|_|NETWORK)?
}

#[tauri::command]
pub async fn source_search(
    provider: Provider,
    query: String,
    page: u16,
    game: Option<String>,
) -> Check<Value> {
    if page > 199 || query.chars().count() > 150 || query.chars().any(char::is_control) {
        return Err(INVALID);
    }
    let q = query.trim().to_string();
    if q.contains("://") && provider != Github {
        return Err("请使用名称检索。项目地址仅在 GitHub 来源下解析。");
    }
    tauri::async_runtime::spawn_blocking(move || {
        let page = page as usize;
        match provider {
            Ftb => ftb(&q, page),
            Technic => solder::search(&q, page),
            Atlauncher => atlauncher(&q, page),
            Smithed => smithed::search(&q, page, game.as_deref()),
            Github => github(&q, page),
            Curseforge => curseforge::search(&q, page, game.as_deref()),
        }
    })
    .await
    .map_err(|_| NETWORK)?
}

fn site(key: &str, id: &str) -> Check<String> {
    Ok(match key{
        "github"=>format!("https://github.com/{}/releases",repo(id)?),
        "atlauncher" if ident(id)=>format!("https://atlauncher.com/pack/{id}"),
        "ftb"=>format!("https://www.feed-the-beast.com/modpacks/{}",positive(id)?),
        "smithed" if ident(id)=>format!("https://smithed.dev/packs/{id}"),
        "curseforge"=>format!("https://www.curseforge.com/projects/{}",positive(id)?),
        "technic" if ident(id)=>format!("https://www.technicpack.net/modpack/{id}"),
        _=>match key{
            "skins"=>"https://namemc.com/minecraft-skins/",
            "planet-skins"=>"https://www.planetminecraft.com/skins/",
            "little"=>"https://littleskin.cn/",
            "maps"=>"https://www.planetminecraft.com/projects/",
            "mc-maps"=>"https://www.minecraftmaps.com/",
            "schematics"=>"https://www.minecraft-schematics.com/",
            "abfielder"=>"https://www.abfielder.com/",
            "mcmod"=>"https://www.mcmod.cn/",
            "cfpa"=>"https://github.com/CFPAOrg/Minecraft-Mod-Language-Package",
            "optifine"=>"https://www.optifine.net/downloads",
            "betacraft"=>"https://betacraft.uk/",
            "omni"=>"https://omniarchive.net/downloads/",
            "prism"=>"https://github.com/PrismLauncher/meta/blob/main/meta/common/mojang-minecraft-experiments.json",
            "mojang"=>"https://www.minecraft.net/en-us/articles",
            "legacyfix"=>"https://github.com/betacraftuk/legacyfix",
            "babric"=>"https://github.com/babric/prism-instance",
            "ornithe"=>"https://ornithemc.net/",
            "cleanroom"=>"https://github.com/CleanroomMC/Cleanroom/releases",
            "packwiz"=>"https://packwiz.infra.link/",
            _=>return Err(INVALID)
        }.into()
    })
}
#[tauri::command]
pub fn source_site(key: String, id: String) -> Check<()> {
    crate::desktop_open(&site(&key, &id)?)
}
