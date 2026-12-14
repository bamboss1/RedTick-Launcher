//! User-driven Modrinth browsing. Return structured fields, never remote markup or executable content.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use std::sync::OnceLock;

fn client() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(assets::http)
}
fn category(kind: &str) -> Check<()> {
    match kind {
        "mod" | "shader" | "resourcepack" | "modpack" | "datapack" => Ok(()),
        _ => Err(UNSUPPORTED),
    }
}
fn token(s: &str) -> bool {
    s.len() <= 80
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+ ".contains(&b))
}
#[derive(Deserialize)]
pub struct Filters {
    kind: String,
    game: String,
    category: String,
    loader: String,
    query: String,
    sort: String,
    page: u16,
    #[serde(default)]
    side: String,
}
fn environment_filters(side: &str) -> Check<Vec<Vec<String>>> {
    let client = vec!["client_side:required".into(), "client_side:optional".into()];
    let server = vec!["server_side:required".into(), "server_side:optional".into()];
    match side {
        "" => Ok(vec![]),
        "both" => Ok(vec![client, server]),
        "client" => Ok(vec![client, vec!["server_side:unsupported".into()]]),
        "server" => Ok(vec![vec!["client_side:unsupported".into()], server]),
        _ => Err(DATA),
    }
}
fn side_matches(h: &Value, side: &str) -> bool {
    let supports = |s: &Value| s == "required" || s == "optional";
    let (c, s) = (&h["client_side"], &h["server_side"]);
    match side {
        "server" => c == "unsupported" && supports(s),
        "both" => supports(c) && supports(s),
        "client" => supports(c) && s == "unsupported",
        _ => c != "unsupported",
    }
}
fn search_with(f: Filters) -> Check<Value> {
    category(&f.kind)?;
    if ![&f.game, &f.category, &f.loader].iter().all(|s| token(s))
        || f.query.chars().count() > 80
        || f.query.chars().any(char::is_control)
        || f.page > 99
        || !matches!(
            f.sort.as_str(),
            "downloads" | "follows" | "newest" | "updated" | "relevance"
        )
    {
        return Err("搜索条件无效，请重置筛选。");
    }
    let mut facets = vec![vec![format!("project_type:{}", f.kind)]];
    facets.extend(environment_filters(&f.side)?);
    for (field, key) in [
        ("versions", f.game),
        ("categories", f.category),
        ("categories", f.loader),
    ] {
        if !key.is_empty() {
            facets.push(vec![format!("{field}:{key}")])
        }
    }
    let v: Value = api(
        client(),
        "search",
        &[
            ("query", f.query.trim()),
            ("index", &f.sort),
            ("limit", "12"),
            ("offset", &(f.page * 12).to_string()),
            ("facets", &json!(facets).to_string()),
        ],
    )?;
    let hits=v["hits"].as_array().ok_or(DATA)?.iter().filter(|h|h["project_id"].as_str().is_some_and(valid)
        && if f.kind=="datapack" { matches!(h["project_type"].as_str(),Some("mod"|"datapack")) && has_loader(&h["categories"], "datapack") }
        else {h["project_type"]==f.kind && side_matches(h,&f.side)})
        .map(|h|json!({"id":h["project_id"],"title":h["title"],"description":h["description"],"icon":h["icon_url"],
            "downloads":h["downloads"],"author":h["author"],"client":h["client_side"],"server":h["server_side"],"updated":h["date_modified"],"games":h["versions"],"categories":h["categories"]})).collect::<Vec<_>>();
    Ok(json!({"hits":hits,"total":v["total_hits"]}))
}
fn has_loader(array: &Value, name: &str) -> bool {
    array
        .as_array()
        .is_some_and(|values| values.iter().any(|v| v == name))
}
fn project_kind(p: &Value, wants_data: bool) -> Check<&str> {
    let kind = p["project_type"].as_str().ok_or(DATA)?;
    category(kind)?;
    // Modrinth v2 multi-loader projects can report "mod" even on the datapack tab.
    if wants_data && matches!(kind, "mod" | "datapack") && has_loader(&p["loaders"], "datapack") {
        Ok("datapack")
    } else {
        Ok(kind)
    }
}
fn safe_slug(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
#[tauri::command]
pub async fn resource_resolve(
    slug: String,
    kind: String,
    version: Option<String>,
) -> Result<Value, String> {
    background(move || {
        if !safe_slug(&slug) || version.as_ref().is_some_and(|s| !safe_slug(s)) {
            return Err(DATA);
        }
        let p: Value = api(client(), &format!("project/{slug}"), &[])?;
        let id = p["id"].as_str().filter(|s| valid(s)).ok_or(DATA)?;
        let actual = project_kind(&p, kind == "datapack")?;
        if p["status"] != "approved" || (kind != "project" && kind != actual) {
            return Err(UNVERIFIED);
        }
        if let Some(v) = version.as_deref() {
            if !valid(v) {
                return Err("版本链接需要 8 位版本 ID，请粘贴项目主页链接。");
            }
            let r: Release = api(client(), &format!("version/{v}"), &[])?;
            if r.id != v
                || r.project_id != id
                || !matches!(r.status.as_str(), "listed" | "archived")
            {
                return Err(UNVERIFIED);
            }
        }
        Ok(json!({"kind":actual,"id":id,"version":version}))
    })
    .await
}

#[tauri::command]
pub async fn resource_search(filters: Filters) -> Result<Value, String> {
    background(move || search_with(filters)).await
}
#[tauri::command]
pub async fn resource_filters() -> Result<Value, String> {
    background(filters).await
}
fn filters() -> Check<Value> {
    let tags: Vec<Value> = api(client(), "tag/category", &[])?;
    let loaders: Vec<Value> = api(client(), "tag/loader", &[])?;
    let games: Vec<Value> = api(client(), "tag/game_version", &[])?;
    let types: Option<Vec<String>> = api(client(), "tag/project_type", &[]).ok();
    Ok(json!({
        "types":types,
        "categories":tags.iter().map(|t|json!({"kind":t["project_type"],"name":t["name"]})).collect::<Vec<_>>(),
        "loaders":loaders.iter().map(|l|json!({"kinds":l["supported_project_types"],"name":l["name"]})).collect::<Vec<_>>(),
        "games":games.iter().filter_map(|v|v["version"].as_str().filter(|v|token(v))).collect::<Vec<_>>()
    }))
}
fn metadata(
    project: &str,
    game: &str,
    loader: &str,
    version: Option<&str>,
    history: bool,
) -> Check<Value> {
    if !valid(project) || !token(game) || !token(loader) {
        return Err(DATA);
    }
    if let Some(id) = version {
        if !valid(id) {
            return Err(DATA);
        }
        let r: Release = api(client(), &format!("version/{id}"), &[])?;
        if r.id != id
            || r.project_id != project
            || !matches!(r.status.as_str(), "listed" | "archived")
        {
            return Err(DATA);
        }
        let ids: HashSet<&str> = r
            .dependencies
            .iter()
            .filter_map(|d| d.project_id.as_deref().filter(|s| valid(s)))
            .collect();
        let mut names = HashMap::new();
        if !ids.is_empty() && ids.len() <= 64 {
            let projects: Vec<Value> =
                api(client(), "projects", &[("ids", &json!(ids).to_string())]).unwrap_or_default();
            for p in &projects {
                if let (Some(k), Some(name)) = (p["id"].as_str(), p["title"].as_str()) {
                    names.insert(k.to_owned(), name.to_owned());
                }
            }
        }
        let notes = r
            .changelog
            .unwrap_or_default()
            .chars()
            .take(6000)
            .collect::<String>();
        return Ok(json!({"deps":r.dependencies,"names":names,"changelog":notes}));
    }
    let p: Value = api(client(), &format!("project/{project}"), &[])?;
    if p["id"] != project || p["status"] != "approved" {
        return Err(UNVERIFIED);
    }
    let kind = project_kind(&p, loader == "datapack")?;
    category(kind)?;
    let g = json!([game]).to_string();
    let l = json!([loader]).to_string();
    let mut args = vec![("include_changelog", "false")];
    if !game.is_empty() {
        args.push(("game_versions", &g));
    }
    if !loader.is_empty() {
        args.push(("loaders", &l));
    }
    let all: Vec<Release> = api(client(), &format!("project/{project}/version"), &args)?;
    // History is browsable in full. Automatic recommendations stay limited to
    // verified release candidates for the selected client.
    let mut files=all.into_iter().filter(|r|r.project_id==project && valid(&r.id)&&matches!(r.status.as_str(),"listed"|"archived")
        &&(game.is_empty()||r.game_versions.iter().any(|v|v==game))&&(loader.is_empty()||r.loaders.iter().any(|v|v==loader)))
        .filter_map(|r| {
            let primary=r.files.iter().find(|f|f.primary);
            let file=primary.or_else(||r.files.first())?;
            if kind=="datapack" && !file.filename.to_ascii_lowercase().ends_with(".zip") { return None; }
            let blocked=if r.status!="listed" { "已归档，仅可查看" }
                else if kind!="datapack"&&(p["client_side"]=="unsupported"||matches!(r.environment.as_deref(),Some("server_only"|"dedicated_server_only"))) {"仅服务端可用"}
                else if r.version_type!="release" {"测试版仅可查看"}
                else if primary.is_none()||!valid_sha512(&file.hashes.sha512)||file.size==0 {"缺少可验证的主文件"}
                else {""};
            if !history && !blocked.is_empty(){return None}
            Some(json!({"id":r.id,"number":r.version_number,"date":r.date_published,
                "channel":r.version_type,"blocked":blocked,"size":file.size,"loaders":r.loaders,"games":r.game_versions,"hash":file.hashes.sha512}))
        }).collect::<Vec<_>>();
    files.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
    let members: Vec<Value> =
        api(client(), &format!("project/{project}/members"), &[]).unwrap_or_default();
    let authors = members
        .iter()
        .filter(|u| u["accepted"] != false)
        .filter_map(|u| u["user"]["username"].as_str())
        .take(4)
        .collect::<Vec<_>>()
        .join("、");
    let photos = p["gallery"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|g| g["url"].as_str())
                .take(8)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(
        json!({"id":p["id"],"kind":kind,"author":authors,"updated":p["updated"],"title":p["title"],"description":p["description"],
        "downloads":p["downloads"],"icon":p["icon_url"],"categories":p["categories"],"gallery":photos,
        "versions":files,"license":p["license"]["id"],"client":p["client_side"],"server":p["server_side"]}),
    )
}
#[tauri::command]
pub async fn resource_project(
    project: String,
    game: String,
    loader: String,
    version: Option<String>,
    history: Option<bool>,
) -> Result<Value, String> {
    background(move || {
        metadata(
            &project,
            &game,
            &loader,
            version.as_deref(),
            history.unwrap_or(false),
        )
    })
    .await
}

// Raster formats only. Accept the CDN's normal resized WebP/PNG variants and reject animation,
// oversized images, arbitrary external requests and SVG. The webview receives data URLs only.
fn image_url(project: &str, url: &str) -> bool {
    if !valid(project) {
        return false;
    }
    let Some(rest) = url.strip_prefix(&format!("https://cdn.modrinth.com/data/{project}/")) else {
        return false;
    };
    let name = rest.strip_prefix("images/").unwrap_or(rest);
    name.len() < 128
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        && !name.contains("..")
        && (name.ends_with(".webp") || name.ends_with(".png"))
}
fn raster(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 32 {
        return None;
    }
    let (mime, w, h) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && &bytes[12..16] == b"IHDR" {
        if bytes.windows(4).any(|w| w == b"acTL") {
            return None;
        }
        (
            "png",
            u32::from_be_bytes(bytes[16..20].try_into().ok()?),
            u32::from_be_bytes(bytes[20..24].try_into().ok()?),
        )
    } else if bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        let le = |i: usize| u32::from(bytes[i]) + (u32::from(bytes[i + 1]) << 8);
        let (w, h) = match &bytes[12..16] {
            b"VP8 " => (le(26) & 0x3fff, le(28) & 0x3fff),
            b"VP8X" if bytes[20] & 2 == 0 => (
                1 + le(24) + (u32::from(bytes[26]) << 16),
                1 + le(27) + (u32::from(bytes[29]) << 16),
            ),
            b"VP8L" => (
                1 + (le(21) & 0x3fff),
                1 + ((le(22) >> 6) + (u32::from(bytes[24] & 15) << 10)),
            ),
            _ => return None,
        };
        ("webp", w, h)
    } else {
        return None;
    };
    ((1..=2048).contains(&w) && (1..=2048).contains(&h)).then_some(mime)
}
#[tauri::command]
pub async fn resource_media(project: String, url: String) -> Result<String, String> {
    background(move || {
        if !image_url(&project, &url) {
            return Err(DATA);
        }
        let mut r = client().get(&url).call().map_err(|_| NETWORK)?;
        if r.status().as_u16() != 200 {
            return Err(NETWORK);
        }
        let data = r
            .body_mut()
            .with_config()
            .limit(1024 * 1024)
            .read_to_vec()
            .map_err(|_| NETWORK)?;
        let mime = raster(&data).ok_or(DATA)?;
        Ok(format!(
            "data:image/{mime};base64,{}",
            STANDARD.encode(data)
        ))
    })
    .await
}
#[tauri::command]
pub async fn resource_open(
    kind: String,
    project: Option<String>,
    id: Option<String>,
) -> Result<(), String> {
    background(move || {
        category(&kind)?;
        if let Some(project) = project {
            if !valid(&project) {
                return Err(DATA);
            }
            return crate::desktop_open(&format!("https://modrinth.com/{kind}/{project}"));
        }
        let k: Kind = serde_json::from_value(json!(kind)).map_err(|_| UNSUPPORTED)?;
        let root = assets::lab_root()?;
        let v = profiles::selected(&root, id.as_deref().ok_or(DATA)?)?;
        let game = profiles::directory(&root, &v)?;
        let path = game.join(k.folder());
        if !regular(&path, true) {
            let _lease = profiles::lease(&game)?;
            assets::folder(&game, k.folder())?;
        }
        if !regular(&path, true) {
            return Err(DISK);
        }
        crate::desktop_open(path.to_str().ok_or(DISK)?)
    })
    .await
}

const UNVERIFIED: &str = "Modrinth 项目不可用，或版本与项目不匹配。";
#[tauri::command]
pub async fn resource_pack(
    project: String,
    version: String,
    hash: String,
) -> Result<crate::packs::Plan, String> {
    background(move || {
        if !valid(&project) || !valid(&version) || !valid_sha512(&hash) {
            return Err(DATA);
        }
        let p: Project = api(client(), &format!("project/{project}"), &[])?;
        let r: Release = api(client(), &format!("version/{version}"), &[])?;
        if p.id != project
            || p.project_type != "modpack"
            || p.status != "approved"
            || r.id != version
            || r.project_id != project
            || r.status != "listed"
            || r.version_type != "release"
        {
            return Err(UNVERIFIED);
        }
        let f = r.files.iter().find(|f| f.primary).ok_or(UNVERIFIED)?;
        let name = f
            .url
            .strip_prefix(&format!(
                "https://cdn.modrinth.com/data/{project}/versions/{version}/"
            ))
            .ok_or(DATA)?;
        if name.contains(['\\', '/', '?', '#'])
            || name.contains("..")
            || !name.ends_with(".mrpack")
            || f.hashes.sha512 != hash
            || !(1..=16 * 1024 * 1024).contains(&f.size)
        {
            return Err("仅支持校验通过且不超过 16 MiB 的 .mrpack，请核对项目来源。");
        }
        let bytes = transfer::bytes(client(), &f.url, f.size, &hash)?;
        crate::packs::preview_online(&bytes, project, version)
    })
    .await
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_references_and_multiple_loaders() {
        for slug in ["x/y", "../test", "foo?id", "abc#abc", "xx%ab", ""] {
            assert!(!safe_slug(slug));
        }
        assert!(safe_slug("fabric-api"));
        let p = json!({"project_type":"mod","loaders":["fabric","datapack"]});
        assert_eq!(project_kind(&p, true), Ok("datapack"));
        assert_eq!(project_kind(&p, false), Ok("mod"));
    }
    #[test]
    #[ignore = "Reads public multi-loader Modrinth metadata"]
    fn live_datapack_search() {
        let results = search_with(Filters {
            kind: "datapack".into(),
            game: "26.2".into(),
            loader: "datapack".into(),
            category: String::new(),
            query: "VeinMiner".into(),
            sort: "updated".into(),
            page: 0,
            side: String::new(),
        })
        .unwrap();
        assert!(results["hits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "OhduvhIc"));
        let data = metadata("OhduvhIc", "26.2", "datapack", None, false).unwrap();
        assert!(data["versions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "4klb3qNE"));
    }
    #[test]
    fn media_constraints() {
        assert!(image_url(
            "AANobbMI",
            "https://cdn.modrinth.com/data/AANobbMI/images/abc_350.webp"
        ));
        for url in [
            "https://cdn.modrinth.com.evil/data/AANobbMI/icon.png",
            "https://cdn.modrinth.com/data/AANobbMI/../bad.png",
            "https://cdn.modrinth.com/data/AANobbMI/icon.svg",
        ] {
            assert!(!image_url("AANobbMI", url))
        }
        assert!(raster(b"<svg>no</svg>").is_none());
        let mut buf = [0u8; 32];
        buf[0..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        buf[12..16].copy_from_slice(b"IHDR");
        buf[16..20].copy_from_slice(&96u32.to_be_bytes());
        buf[20..24].copy_from_slice(&96u32.to_be_bytes());
        assert_eq!(raster(&buf), Some("png"));
        buf[20..24].copy_from_slice(&4096u32.to_be_bytes());
        assert_eq!(raster(&buf), None);
    }
    #[test]
    #[ignore = "Reads public Modrinth release metadata"]
    fn browser_filters() {
        let result = search_with(Filters {
            kind: "mod".into(),
            game: "26.2".into(),
            loader: "fabric".into(),
            category: "optimization".into(),
            query: "Sodium".into(),
            sort: "relevance".into(),
            page: 0,
            side: String::new(),
        })
        .unwrap();
        assert!(result["hits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["id"] == "AANobbMI"));
        let project = metadata("AANobbMI", "26.2", "fabric", None, false).unwrap();
        assert!(!project["versions"].as_array().unwrap().is_empty());
    }
    #[test]
    fn environments_are_allowlisted() {
        assert!(environment_filters("any:injected").is_err());
        assert_eq!(environment_filters("both").unwrap().len(), 2);
        assert_eq!(
            environment_filters("server").unwrap()[0],
            ["client_side:unsupported"]
        );
        let mixed = json!({"client_side":"optional","server_side":"required"});
        assert!(side_matches(&mixed, "both"));
        assert!(!side_matches(&mixed, "server"));
    }
    #[test]
    #[ignore = "Reads public Modrinth project types and the Fabric API history"]
    fn live_full_history() {
        let tags = filters().unwrap();
        assert!(has_loader(&tags["types"], "mod"));
        let p = metadata("P7dR8mSH", "", "", None, true).unwrap();
        let rows = p["versions"].as_array().unwrap();
        assert!(rows.len() > 240);
        assert!(rows
            .windows(2)
            .all(|pair| pair[0]["date"].as_str() >= pair[1]["date"].as_str()));
        println!("Fabric API history: {} records", rows.len());
    }
    #[test]
    #[ignore = "Only reads public Modrinth metadata for an older Forge release"]
    fn older_modernfix_file_survives_installation_lookup() {
        let old = "u5R7SNlj";
        let files =
            candidates_for(client(), "1.20.1", "nmDcB62a", profiles::Loader::Forge).unwrap();
        assert!(files.iter().any(|f| f.item.version == old));
        let meta = metadata("nmDcB62a", "1.20.1", "forge", None, true).unwrap();
        assert!(meta["versions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["id"] == old));
    }
}
