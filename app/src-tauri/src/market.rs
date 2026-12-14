//! Public Modrinth v2 API. Install IPC accepts IDs and a file digest for confirmation.
//! Resolve metadata again on install. Neither the UI nor a local index can supply URLs or paths.
use crate::{assets, lab::hex, library::regular, profiles};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha512};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
pub mod browse;
pub mod datapack;
pub mod manage;
pub mod recovery;
pub(crate) mod transfer;
mod transport;
pub(crate) use transport::api;

type Check<T> = Result<T, &'static str>;
const API: &str = "https://api.modrinth.com/v2";
const NETWORK: &str = "无法连接 Modrinth，请检查网络后重试。";
const DATA: &str = "资源信息不完整或已变更，请重新选择。";
const FAILED: &str = "资源操作中断，请重试。";
const DISK: &str = "无法写入独立实例，请检查磁盘空间和文件占用。";
const BAD_INDEX: &str = "资源清单异常，已保护原文件。";
const CONFLICT: &str = "文件缺失、已变更或名称冲突，未覆盖文件。";
const DUPLICATE: &str = "同一项目已有启用版本，请先在已安装或优化模组中停用。";
const UNSUPPORTED: &str = "当前仅支持客户端可用的模组、资源包和光影。";
const FABRIC: &str = "模组需要匹配实例加载器，光影目前仅支持 Fabric 下的 Iris。";
const LIMIT: u64 = 128 * 1024 * 1024;
pub(crate) const INDEX: &str = "redtick-market.json";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mod,
    Resourcepack,
    Shader,
}

impl Kind {
    fn for_loader(self, loader: profiles::Loader) -> Option<&'static str> {
        use profiles::Loader::*;
        match (self, loader) {
            (Self::Resourcepack, _) => Some("minecraft"),
            (Self::Shader, Fabric193 | Fabric201) => Some("iris"),
            (Self::Mod, Fabric193 | Fabric201) => Some("fabric"),
            (Self::Mod, Forge) => Some("forge"),
            (Self::Mod, NeoForge) => Some("neoforge"),
            _ => None,
        }
    }
    pub(crate) fn supports(self, loader: profiles::Loader) -> bool {
        self.for_loader(loader).is_some()
    }
    pub(crate) fn folder(self) -> &'static str {
        match self {
            Self::Mod => "mods",
            Self::Resourcepack => "resourcepacks",
            Self::Shader => "shaderpacks",
        }
    }
    fn loader(self) -> &'static str {
        match self {
            Self::Mod => "fabric",
            Self::Resourcepack => "minecraft",
            Self::Shader => "iris",
        }
    }
    pub(crate) fn ext(self) -> &'static str {
        if self == Self::Mod {
            ".jar"
        } else {
            ".zip"
        }
    }
}
pub(crate) fn valid(id: &str) -> bool {
    id.len() == 8 && id.bytes().all(|ch| ch.is_ascii_alphanumeric())
}
fn valid_sha512(hash: &str) -> bool {
    hash.len() == 128 && hash.bytes().all(|ch| ch.is_ascii_hexdigit())
}

#[derive(Deserialize, Serialize)]
pub struct Results {
    hits: Vec<Hit>,
    total_hits: usize,
}
#[derive(Deserialize, Serialize)]
struct Hit {
    title: String,
    project_id: String,
    author: String,
    description: String,
    downloads: u64,
    client_side: String,
}
#[derive(Deserialize)]
pub(crate) struct Project {
    title: String,
    pub(crate) id: String,
    pub(crate) project_type: String,
    pub(crate) status: String,
    pub(crate) client_side: String,
}
#[derive(Deserialize, Clone)]
pub(crate) struct Release {
    pub(crate) id: String,
    project_id: String,
    version_number: String,
    game_versions: Vec<String>,
    loaders: Vec<String>,
    version_type: String,
    status: String,
    environment: Option<String>,
    #[serde(default)]
    date_published: String,
    changelog: Option<String>,
    dependencies: Vec<Dependency>,
    files: Vec<Artifact>,
}
#[derive(Deserialize, Clone)]
struct Artifact {
    hashes: Hashes,
    size: u64,
    primary: bool,
    url: String,
    filename: String,
}
#[derive(Deserialize, Clone)]
struct Hashes {
    sha512: String,
}
#[derive(Deserialize, Serialize, Clone, PartialEq, Eq)]
pub(crate) struct Dependency {
    pub(crate) project_id: Option<String>,
    pub(crate) version_id: Option<String>,
    pub(crate) dependency_type: String,
}
impl Dependency {
    pub(crate) fn required(&self) -> bool {
        self.dependency_type == "required"
    }
    pub(crate) fn matches(&self, project: &str, version: &str) -> bool {
        self.project_id.as_deref() == Some(project)
            && self.version_id.as_deref().is_none_or(|v| v == version)
    }
}

#[derive(Deserialize, Serialize, Clone)]
pub(crate) struct Item {
    pub(crate) project: String,
    pub(crate) version: String,
    pub(crate) title: String,
    pub(crate) number: String,
    pub(crate) kind: Kind,
    pub(crate) hash: String,
    pub(crate) size: u64,
    pub(crate) deps: Vec<Dependency>,
}
impl Item {
    pub(crate) fn valid(&self) -> bool {
        valid_sha512(&self.hash)
            && ((valid(&self.project) && valid(&self.version))
                || (self.project == format!("local-{}", &self.hash[..16])
                    && self.version == self.project
                    && self.deps.is_empty()))
            && (1..=LIMIT).contains(&self.size)
            && self.deps.len() <= 64
            && self.deps.iter().all(|d| {
                d.project_id.as_deref().is_some_and(valid)
                    && d.version_id.as_deref().is_none_or(valid)
                    && (d.required() || d.dependency_type == "incompatible")
            })
    }
    pub(crate) fn paths(&self, game: &Path) -> (PathBuf, PathBuf) {
        let dir = game.join(self.kind.folder());
        let name = format!(
            "redtick-mr-{}-{}{}",
            self.project,
            self.version,
            self.kind.ext()
        );
        (dir.join(&name), dir.join(format!("{name}.disabled")))
    }
}

fn search(http: &ureq::Agent, game: &str, kind: Kind, query: &str, page: u16) -> Check<Results> {
    if page > 99 || query.chars().count() > 80 || query.chars().any(char::is_control) {
        return Err("请缩短搜索词或重新搜索。");
    }
    let mut facets = vec![
        vec![format!(
            "project_type:{}",
            match kind {
                Kind::Mod => "mod",
                Kind::Resourcepack => "resourcepack",
                Kind::Shader => "shader",
            }
        )],
        vec![format!("versions:{game}")],
    ];
    if kind != Kind::Resourcepack {
        facets.push(vec![format!("categories:{}", kind.loader())]);
    }
    let mut results: Results = api(
        http,
        "search",
        &[
            ("query", query),
            ("facets", &json!(facets).to_string()),
            ("limit", "10"),
            ("offset", &(page * 10).to_string()),
            (
                "index",
                if query.is_empty() {
                    "downloads"
                } else {
                    "relevance"
                },
            ),
        ],
    )?;
    results
        .hits
        .retain(|hit| valid(&hit.project_id) && hit.client_side != "unsupported");
    Ok(results)
}

#[derive(Serialize)]
pub struct Versions {
    items: Vec<Item>,
    names: HashMap<String, String>,
    active: HashMap<String, String>,
}

pub(crate) struct Candidate {
    pub(crate) item: Item,
    pub(crate) url: String,
}

pub(crate) fn candidate_for(
    project: &Project,
    release: Release,
    game: &str,
    kind: Kind,
    loader: profiles::Loader,
) -> Option<Candidate> {
    let required = kind.for_loader(loader)?;
    if project.status != "approved"
        || project.client_side == "unsupported"
        || release.project_id != project.id
        || release.version_type != "release"
        || release.status != "listed"
        || !release.game_versions.iter().any(|v| v == game)
        || !release.loaders.iter().any(|v| v == required)
        || matches!(
            release.environment.as_deref(),
            Some("server_only" | "dedicated_server_only")
        )
    {
        return None;
    }
    let file = release.files.into_iter().find(|f| f.primary)?;
    let url = file.url;
    let rest = url.strip_prefix(&format!(
        "https://cdn.modrinth.com/data/{}/versions/{}/",
        project.id, release.id
    ))?;
    if !file.filename.to_ascii_lowercase().ends_with(kind.ext())
        || !rest.to_ascii_lowercase().ends_with(kind.ext())
        || rest.contains(['/', '\\', '?', '#'])
        || rest.contains("..")
        || !rest.is_ascii()
        || rest.chars().any(char::is_control)
    {
        return None;
    }
    let item = Item {
        project: project.id.clone(),
        title: project.title.clone(),
        version: release.id,
        number: release.version_number,
        kind,
        hash: file.hashes.sha512,
        size: file.size,
        deps: release
            .dependencies
            .into_iter()
            .filter(|d| d.required() || d.dependency_type == "incompatible")
            .collect(),
    };
    item.valid().then_some(Candidate { item, url })
}

// Fetch both type and file from the public origin. A search result alone is not evidence
// that the requested loader and Minecraft version appear together on a single file.
fn candidates_for(
    http: &ureq::Agent,
    game: &str,
    project: &str,
    loader: profiles::Loader,
) -> Check<Vec<Candidate>> {
    if !valid(project) {
        return Err(DATA);
    }
    let p: Project = api(http, &format!("project/{project}"), &[])?;
    if p.id != project || p.status != "approved" || p.client_side == "unsupported" {
        return Err(UNSUPPORTED);
    }
    let kind = match p.project_type.as_str() {
        "mod" => Kind::Mod,
        "resourcepack" => Kind::Resourcepack,
        "shader" => Kind::Shader,
        _ => return Err(UNSUPPORTED),
    };
    let versions: Vec<Release> = api(
        http,
        &format!("project/{project}/version"),
        &[
            ("game_versions", &json!([game]).to_string()),
            (
                "loaders",
                &json!([kind.for_loader(loader).ok_or(FABRIC)?]).to_string(),
            ),
            ("include_changelog", "false"),
        ],
    )?;
    Ok(compatible_releases(&p, versions, game, kind, loader))
}

// Exact selections and dependency pins may be older than the first page of
// results. The API response is already bounded by api() before deserialization.
fn compatible_releases(
    project: &Project,
    versions: Vec<Release>,
    game: &str,
    kind: Kind,
    loader: profiles::Loader,
) -> Vec<Candidate> {
    versions
        .into_iter()
        .filter_map(|v| candidate_for(project, v, game, kind, loader))
        .collect()
}
fn names(http: &ureq::Agent, items: &[Item]) -> HashMap<String, String> {
    let ids = items
        .iter()
        .flat_map(|v| v.deps.iter())
        .filter_map(|d| d.project_id.as_deref())
        .collect::<HashSet<_>>();
    if ids.is_empty() || ids.len() > 64 {
        return HashMap::new();
    }
    #[derive(Deserialize)]
    struct Name {
        id: String,
        title: String,
    }
    api::<Vec<Name>>(http, "projects", &[("ids", &json!(ids).to_string())])
        .unwrap_or_default()
        .into_iter()
        .map(|d| (d.id, d.title))
        .collect()
}

#[derive(Serialize, Clone)]
pub struct Entry {
    pub(crate) item: Item,
    pub(crate) state: &'static str,
}

fn missing(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}

fn state(game: &Path, item: &Item) -> &'static str {
    if !regular(&game.join(item.kind.folder()), true) {
        return "conflict";
    }
    let (on, off) = item.paths(game);
    let removed = manage::removed_path(&off);
    let matches = |p: &Path| {
        crate::worlds::single_file(p) && fs::metadata(p).is_ok_and(|m| m.len() == item.size)
    };
    if !missing(&removed) {
        if matches(&removed) && missing(&on) && missing(&off) {
            "removed"
        } else {
            "conflict"
        }
    } else if matches(&on) && missing(&off) {
        "enabled"
    } else if matches(&off) && missing(&on) {
        "disabled"
    } else {
        "conflict"
    }
}
pub(crate) fn verify_enabled(game: &Path) -> Check<()> {
    let mods = game.join("mods");
    if !missing(&mods) && !regular(&mods, true) {
        return Err("模组目录异常，已暂停启动。");
    }
    for entry in entries(game)? {
        let item = entry.item;
        if entry.state == "conflict"
            || (entry.state == "enabled"
                && !assets::cached(&item.paths(game).0, &item.hash, Some(item.size)))
        {
            return Err("资源中心的文件有变动，已暂停启动。请检查已安装列表。");
        }
    }
    for pin in pins()? {
        let path = mods.join(format!("redtick-{}.jar", pin.slug));
        if !missing(&path)
            && (!crate::worlds::single_file(&path)
                || !assets::cached(&path, &pin.sha512, Some(pin.size)))
        {
            return Err("优化模组文件校验失败，请检查优化模组列表。");
        }
    }
    Ok(())
}
pub(crate) fn entries(game: &Path) -> Check<Vec<Entry>> {
    if recovery::pending(game) {
        return Err(recovery::INTERRUPTED);
    }
    let path = game.join(INDEX);
    if missing(&path) {
        return Ok(vec![]);
    }
    if !crate::worlds::single_file(&path)
        || fs::metadata(&path).map_err(|_| BAD_INDEX)?.len() > 1024 * 1024
    {
        return Err(BAD_INDEX);
    }
    let index: Vec<Item> =
        serde_json::from_slice(&fs::read(path).map_err(|_| BAD_INDEX)?).map_err(|_| BAD_INDEX)?;
    let mut seen = HashSet::new();
    index
        .into_iter()
        .map(|item| {
            if !item.valid() || !seen.insert(item.version.to_lowercase()) {
                return Err(BAD_INDEX);
            }
            Ok(Entry {
                state: state(game, &item),
                item,
            })
        })
        .collect()
}

#[derive(Deserialize)]
struct Pin {
    slug: String,
    id: String,
    url: String,
    sha512: String,
    size: u64,
}
impl Pin {
    fn version(&self) -> Check<&str> {
        self.url
            .split('/')
            .nth_back(1)
            .filter(|id| valid(id))
            .ok_or(DATA)
    }
}
fn pins() -> Check<Vec<Pin>> {
    serde_json::from_str(include_str!("mods-26.2.json")).map_err(|_| DATA)
}

// Restrict conflict checks to projects managed by the two RedTick catalogs.
fn active(game: &Path, list: &[Entry]) -> Check<HashMap<String, String>> {
    let mut active = HashMap::new();
    for e in list.iter().filter(|e| e.state == "enabled") {
        active.insert(e.item.project.clone(), e.item.version.clone());
    }
    let dir = game.join("mods");
    if regular(&dir, true) {
        for pin in pins()? {
            let path = dir.join(format!("redtick-{}.jar", pin.slug));
            if !missing(&path) {
                let v = if crate::worlds::single_file(&path)
                    && assets::cached(&path, &pin.sha512, Some(pin.size))
                {
                    pin.version()?.to_owned()
                } else {
                    String::new()
                };
                active.insert(pin.id, v);
            }
        }
    }
    Ok(active)
}
fn reverse(list: &[Entry], project: &str, version: &str, enable: bool) -> Check<()> {
    for entry in list.iter().filter(|e| e.state == "enabled") {
        for dep in &entry.item.deps {
            if dep.matches(project, version) && dep.required() != enable {
                return Err(if enable {
                    "已启用的资源声明与此版本冲突。"
                } else {
                    "请先停用依赖此文件的资源中心项目。"
                });
            }
        }
    }
    Ok(())
}
pub fn check_curated(dir: &Path, slug: &str, enable: bool) -> Check<()> {
    let pin = pins()?.into_iter().find(|p| p.slug == slug).ok_or(DATA)?;
    let list = entries(dir.parent().ok_or(DISK)?)?;
    if enable
        && list.iter().any(|e| {
            matches!(e.state, "enabled" | "conflict")
                && (e.item.project == pin.id || e.item.hash == pin.sha512)
        })
    {
        return Err(DUPLICATE);
    }
    reverse(&list, &pin.id, pin.version()?, enable)
}
fn check_enable(game: &Path, list: &[Entry], item: &Item) -> Check<()> {
    let ids = active(game, list)?;
    if ids.contains_key(&item.project)
        || list
            .iter()
            .any(|e| e.state == "conflict" && e.item.project == item.project)
    {
        return Err(DUPLICATE);
    }
    for dep in &item.deps {
        let id = dep.project_id.as_deref().ok_or(DATA)?;
        if list
            .iter()
            .any(|e| e.state == "conflict" && e.item.project == id)
            || ids.get(id).is_some_and(String::is_empty)
        {
            return Err("关联资源文件异常，请检查已安装和优化模组列表。");
        }
        let found = ids.get(id).is_some_and(|v| valid(v) && dep.matches(id, v));
        if dep.required() && !found {
            return Err("请先安装并启用所需的依赖版本。");
        }
        if !dep.required() && found {
            return Err("该版本与已启用的资源冲突。");
        }
        // Keep the library view cheap. Re-hash direct dependencies at mutation time.
        if let Some(entry) = list
            .iter()
            .find(|e| e.state == "enabled" && e.item.project == id)
        {
            let (on, _) = entry.item.paths(game);
            verified_copy(
                fs::File::open(on).map_err(|_| CONFLICT)?,
                std::io::sink(),
                &entry.item,
            )
            .map_err(|_| "依赖文件校验失败，请检查已安装列表。")?;
        }
    }
    reverse(list, &item.project, &item.version, true)
}

// Windows' MoveFileW always fails if a target exists. Do not replace an untracked file,
// even when it appeared between checking for conflicts and committing the download.
pub(crate) fn move_new(src: &Path, dst: &Path) -> Check<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileW;
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (from, to) = (wide(src), wide(dst));
    if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
        return Err(CONFLICT);
    }
    Ok(())
}

pub(crate) fn verified_copy(mut input: impl Read, mut out: impl Write, item: &Item) -> Check<()> {
    let mut buf = [0u8; 32768];
    let mut count = 0;
    let mut hash = Sha512::new();
    loop {
        let n = input.read(&mut buf).map_err(|_| NETWORK)?;
        if n == 0 {
            break;
        }
        count += n as u64;
        if count > item.size {
            return Err(DATA);
        }
        hash.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|_| DISK)?;
    }
    if count != item.size || hex(&hash.finalize()) != item.hash {
        return Err("文件大小或 SHA-512 不匹配，已拒绝安装。");
    }
    Ok(())
}
fn toggle(game: &Path, version: &str, enable: bool, fabric: bool) -> Check<()> {
    let list = entries(game)?;
    let entry = list
        .iter()
        .find(|e| e.item.version == version)
        .ok_or(DATA)?;
    let m = &entry.item;
    if matches!(entry.state, "conflict" | "removed") {
        return Err(CONFLICT);
    }
    if (entry.state == "enabled") == enable {
        return Ok(());
    }
    if enable {
        if !fabric && m.kind != Kind::Resourcepack {
            return Err(FABRIC);
        }
        check_enable(game, &list, m)?;
    } else {
        reverse(&list, &m.project, &m.version, false)?;
    }
    let (on, off) = m.paths(game);
    let (src, dst) = if enable { (off, on) } else { (on, off) };
    verified_copy(
        fs::File::open(&src).map_err(|_| CONFLICT)?,
        std::io::sink(),
        m,
    )
    .map_err(|_| CONFLICT)?;
    move_new(&src, &dst)
}
fn commit(game: &Path, temp: &Path, item: &Item) -> Check<()> {
    let old = recovery::catalog(game)?;
    let list = entries(game)?;
    check_enable(game, &list, item)?;
    if list
        .iter()
        .any(|e| e.item.version.eq_ignore_ascii_case(&item.version))
    {
        return Err("此版本已下载，请到已安装列表管理。");
    }
    assets::folder(game, item.kind.folder())?;
    let (on, off) = item.paths(game);
    if !missing(&on) || !missing(&off) || !missing(&manage::removed_path(&off)) {
        return Err(CONFLICT);
    }
    let mut records: Vec<_> = list.iter().map(|e| &e.item).collect();
    records.push(item);
    let updated = serde_json::to_vec_pretty(&records).map_err(|_| BAD_INDEX)?;
    if updated.len() > 1024 * 1024 {
        return Err("当前实例的资源清单已满。");
    }
    manage::commit_single(game, item, temp, on, old.as_bytes(), &updated)
}
fn install(http: &ureq::Agent, game: &Path, candidate: &Candidate, fabric: bool) -> Check<()> {
    let item = &candidate.item;
    if !fabric && item.kind != Kind::Resourcepack {
        return Err(FABRIC);
    }
    check_enable(game, &entries(game)?, item)?;
    transfer::space(game, item.size)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| DISK)?
        .as_nanos();
    let temp = game.join(format!(".redtick-mr-{}-{stamp}.part", std::process::id()));
    let mut file = fs::File::create_new(&temp).map_err(|_| DISK)?;
    let copy = transfer::file(http, &candidate.url, item, None, &mut file, |_| Ok(()));
    drop(file);
    let result = copy.and_then(|()| commit(game, &temp, item));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
async fn background<T: Send + 'static>(
    task: impl FnOnce() -> Check<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|_| FAILED.to_string())?
        .map_err(str::to_owned)
}

#[tauri::command]
pub async fn market_search(
    id: String,
    kind: Kind,
    query: String,
    page: u16,
) -> Result<Results, String> {
    background(move || {
        let profile = profiles::selected(&assets::lab_root()?, &id)?;
        search(&assets::http(), &profile.version, kind, query.trim(), page)
    })
    .await
}

#[tauri::command]
pub async fn market_versions(id: String, project: String) -> Result<Versions, String> {
    background(move || {
        let root = assets::lab_root()?;
        let profile = profiles::selected(&root, &id)?;
        let http = assets::http();
        let items: Vec<_> = candidates_for(&http, &profile.version, &project, profile.loader)?
            .into_iter()
            .map(|c| c.item)
            .collect();
        let names = names(&http, &items);
        let game = profiles::directory(&root, &profile)?;
        Ok(Versions {
            items,
            names,
            active: active(&game, &entries(&game)?)?,
        })
    })
    .await
}

#[tauri::command]
pub async fn market_install(
    id: String,
    project: String,
    version: String,
    hash: String,
) -> Result<Vec<Entry>, String> {
    background(move || {
        let root = assets::lab_root()?;
        let profile = profiles::selected(&root, &id)?;
        let http = assets::http();
        let choice = candidates_for(&http, &profile.version, &project, profile.loader)?
            .into_iter()
            .find(|c| c.item.version == version && c.item.hash == hash)
            .ok_or(DATA)?;
        let game = profiles::directory(&root, &profile)?;
        let _lock = profiles::lease(&game)?;
        // The instance may have been archived during the metadata requests.
        profiles::selected(&root, &id)?;
        install(
            &http,
            &game,
            &choice,
            choice.item.kind.supports(profile.loader),
        )?;
        entries(&game)
    })
    .await
}

#[tauri::command]
pub async fn market_library(
    id: String,
    change: Option<(String, bool)>,
) -> Result<Vec<Entry>, String> {
    background(move || {
        let root = assets::lab_root()?;
        let profile = profiles::selected(&root, &id)?;
        let game = profiles::directory(&root, &profile)?;
        if let Some((version, enable)) = change {
            let _lock = profiles::lease(&game)?;
            profiles::selected(&root, &id)?;
            let supported = entries(&game)?
                .iter()
                .any(|e| e.item.version == version && e.item.kind.supports(profile.loader));
            toggle(&game, &version, enable, supported)?;
        }
        entries(&game)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn scratch(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("rt-mr-{label}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        path
    }
    fn fixture(id: &str) -> Item {
        Item {
            project: id.into(),
            version: id.into(),
            title: "test".into(),
            number: "1".into(),
            kind: Kind::Mod,
            size: 3,
            hash: hex(&Sha512::digest(b"abc")),
            deps: Vec::new(),
        }
    }
    #[test]
    fn resource_interruption_and_full_disk_are_distinct() {
        struct Fault;
        impl Read for Fault {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::ConnectionReset.into())
            }
        }
        impl Write for Fault {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::from_raw_os_error(112))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let item = fixture("Test0012");
        let mut stage = Vec::new();
        assert_eq!(
            verified_copy((&b"a"[..]).chain(Fault), &mut stage, &item),
            Err(NETWORK)
        );
        assert_eq!(stage, b"a");
        assert_eq!(verified_copy(&b"abc"[..], Fault, &item), Err(DISK));
        assert!(verified_copy(&b"ab"[..], Vec::new(), &item).is_err());
    }
    #[test]
    #[ignore = "Reads public Modrinth version listings"]
    fn live_forge_and_neoforge() {
        let http = assets::http();
        for (id, game, loader) in [
            ("uXXizFIs", "1.20.1", profiles::Loader::Forge),
            ("AANobbMI", "1.21.1", profiles::Loader::NeoForge),
        ] {
            assert!(
                !candidates_for(&http, game, id, loader).unwrap().is_empty(),
                "{id}"
            );
        }
    }
    #[test]
    fn metadata_guards() {
        assert!(!valid("..\\abcde"));
        let p = Project {
            id: "Pr0j3ct1".into(),
            title: "name".into(),
            project_type: "mod".into(),
            status: "approved".into(),
            client_side: "required".into(),
        };
        let mut v = json!({"project_id":p.id, "id":"ver51111", "game_versions":["26.2"], "loaders":["fabric"],
            "version_number":"2","version_type":"release","status":"listed","dependencies":[],
            "files":[{"hashes":{"sha512":"f".repeat(128)},"size":12,"url":"https://cdn.modrinth.com/data/Pr0j3ct1/versions/ver51111/name.jar","filename":"name.jar","primary":true}]});
        let parse = |v: &serde_json::Value, game: &str| {
            candidate_for(
                &p,
                serde_json::from_value(v.clone()).unwrap(),
                game,
                Kind::Mod,
                profiles::Loader::Fabric201,
            )
        };
        assert!(parse(&v, "26.2").is_some());
        assert!(parse(&v, "26.3").is_none());
        v["files"][0]["url"] =
            json!("https://cdn.modrinth.com.example.org/data/Pr0j3ct1/versions/ver51111/name.jar");
        assert!(parse(&v, "26.2").is_none());
        let item = fixture("Test1111");
        assert!(verified_copy(&b"abc"[..], std::io::sink(), &item).is_ok());
        assert!(verified_copy(&b"abd"[..], std::io::sink(), &item).is_err());
        assert!(verified_copy(&b"abcd"[..], std::io::sink(), &item).is_err());
    }
    #[test]
    fn dependency_cycle_and_conflict_protection() {
        let game = scratch("deps");
        let temp = game.join("sample.part");
        let a = fixture("Test1111");
        let mut b = fixture("Test2222");
        b.deps.push(Dependency {
            project_id: Some(a.project.clone()),
            version_id: Some(a.version.clone()),
            dependency_type: "required".into(),
        });
        fs::write(&temp, b"abc").unwrap();
        assert!(commit(&game, &temp, &b).is_err());
        commit(&game, &temp, &a).unwrap();
        fs::write(&temp, b"abc").unwrap();
        let (dep, _) = a.paths(&game);
        fs::write(&dep, b"abd").unwrap();
        assert!(commit(&game, &temp, &b).is_err());
        fs::write(&dep, b"abc").unwrap();
        commit(&game, &temp, &b).unwrap();
        assert!(toggle(&game, &a.version, false, true).is_err());
        toggle(&game, &b.version, false, true).unwrap();
        toggle(&game, &a.version, false, true).unwrap();
        assert!(toggle(&game, &b.version, true, true).is_err());
        let (on, off) = a.paths(&game);
        fs::write(&on, b"xyz").unwrap();
        assert!(toggle(&game, &a.version, true, true).is_err());
        assert_eq!(fs::read(&on).unwrap(), b"xyz");
        assert_eq!(fs::read(off).unwrap(), b"abc");
        fs::remove_dir_all(game).unwrap();
    }
    #[test]
    fn curated_exclusion() {
        let game = scratch("pinned");
        let temp = game.join("sample.part");
        let mut item = fixture("AANobbMI");
        item.deps.push(Dependency {
            project_id: Some("P7dR8mSH".into()),
            version_id: None,
            dependency_type: "incompatible".into(),
        });
        fs::write(&temp, b"abc").unwrap();
        commit(&game, &temp, &item).unwrap();
        let mods = game.join("mods");
        assert!(check_curated(&mods, "sodium", true).is_err());
        assert!(check_curated(&mods, "fabric-api", true).is_err());
        toggle(&game, &item.version, false, true).unwrap();
        assert!(check_curated(&mods, "sodium", true).is_ok());
        fs::remove_dir_all(game).unwrap();
    }
    #[test]
    #[ignore = "Uses public Modrinth API and disposable RedTick game folder"]
    fn public_download() {
        let game = scratch("api");
        let http = assets::http();
        for (kind, query) in [
            (Kind::Mod, "sodium"),
            (Kind::Resourcepack, "Fresh Animations"),
            (Kind::Shader, "Complementary"),
        ] {
            let hits = search(&http, "26.2", kind, query, 0).unwrap();
            let hits = hits.hits.first().unwrap();
            let options =
                candidates_for(&http, "26.2", &hits.project_id, profiles::Loader::Fabric201)
                    .unwrap();
            let c = options.first().unwrap();
            assert_eq!(c.item.kind, kind);
            println!("{} {} / {}", c.item.title, c.item.number, c.item.size);
            if kind == Kind::Resourcepack {
                let _lease = profiles::lease(&game).unwrap();
                install(&http, &game, c, false).unwrap();
                assert_eq!(entries(&game).unwrap()[0].state, "enabled");
                toggle(&game, &c.item.version, false, false).unwrap();
                assert_eq!(entries(&game).unwrap()[0].state, "disabled");
                toggle(&game, &c.item.version, true, false).unwrap();
            }
        }
        fs::remove_dir_all(game).unwrap();
    }
}
