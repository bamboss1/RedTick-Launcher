//! Modrinth v1 client packs. Only validated configuration paths enter a new instance.
//! Only the verified Modrinth API can supply file URLs. No files are run by this module.
use crate::{
    assets,
    lab::hex,
    library::regular,
    market::{self, Item, Kind, Project, Release},
    profiles, worlds,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha1::{Digest, Sha1};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

mod exchange;
mod overrides;
mod packwiz;
#[cfg(test)]
mod safety;
mod updates;
use overrides::{archive, Config};
use profiles::Loader;
use std::time::{Duration, Instant};
type Check<T> = Result<T, &'static str>;
const INVALID: &str = "请选择有效的 Modrinth .mrpack v1 文件。请检查归档结构和清单字段。";
const FILES: &str =
    "只支持 Modrinth CDN 上的模组、资源包或光影。包内不能有自定义路径、重复项目或额外文件。";
const DISK: &str = "无法读写独立目录，请检查文件占用、链接和磁盘空间。";
const NOT_EMPTY: &str = "目标实例已有文件或目录，请新建一个版本相同的空实例。";
const VERSION: &str = "游戏或加载器版本与整合包要求不符，请重新选择整合包。";
const UNVERIFIED: &str = "有文件与 Modrinth 记录不符、已下架或缺少匹配的客户端正式版，未导入。";
const CANCEL: &str = "已取消安装。";
const BUSY: &str = "已有整合包任务，请稍后再试。";
const STALE: &str = "预览已失效，请重新选择整合包。";
const MAX_INDEX: u64 = 1024 * 1024;
const MAX_ZIP: u64 = 16 * 1024 * 1024;
const TTL: Duration = Duration::from_secs(15 * 60);
const FORGE: &str = "47.4.28";
const NEO: &str = "21.1.268";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format_version: u8,
    game: String,
    name: String,
    version_id: String,
    dependencies: Requirements,
    files: Vec<PackFile>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Requirements {
    minecraft: String,
    fabric_loader: Option<String>,
    forge: Option<String>,
    neoforge: Option<String>,
    quilt_loader: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackFile {
    path: String,
    hashes: Hashes,
    env: Option<Environment>,
    downloads: Vec<String>,
    file_size: u64,
}
#[derive(Deserialize)]
struct Hashes {
    sha1: String,
    sha512: String,
}
#[derive(Deserialize)]
struct Environment {
    client: String,
    server: String,
}

struct Request {
    optional: bool,
    project: String,
    version: String,
    kind: Kind,
    hash: Hashes,
    size: u64,
}
struct Input {
    name: String,
    release: String,
    game: String,
    loader: Loader,
    configs: Vec<Config>,
    files: Vec<Request>,
    skipped: usize,
}
#[derive(Clone, Serialize)]
struct Download {
    item: Item,
    #[serde(skip)]
    url: String,
    #[serde(skip)]
    sha1: String,
}
#[derive(Clone, Serialize)]
pub struct Plan {
    packwiz: bool,
    ticket: String,
    name: String,
    release: String,
    game: String,
    fabric: Option<String>,
    loader: Loader,
    configs: Vec<Config>,
    config_size: u64,
    files: Vec<Download>,
    optional: Vec<Download>,
    update: Option<updates::Comparison>,
    #[serde(skip)]
    created: Instant,
    skipped: usize,
    size: u64,
    project: Option<String>,
    version: Option<String>,
    archive_hash: String,
}
fn nonce() -> Check<String> {
    let mut n = [0u8; 16];
    getrandom::fill(&mut n).map_err(|_| DISK)?;
    Ok(hex(&n))
}

impl Plan {
    fn select(&mut self, versions: &[String]) -> Check<()> {
        if versions.len() > self.optional.len()
            || versions
                .iter()
                .any(|id| !self.optional.iter().any(|f| f.item.version == *id))
        {
            return Err(STALE);
        }
        let optional = &self.optional;
        let before = self.files.len();
        self.files
            .retain(|file| !optional.iter().any(|f| f.item.version == file.item.version));
        let required = self.files.len();
        let skipped = self.skipped + before - required;
        self.files.extend(
            optional
                .iter()
                .filter(|f| versions.contains(&f.item.version))
                .cloned(),
        );
        // Modrinth dependencies still apply if a pack author marked a required file optional.
        let mut i = 0;
        while i < self.files.len() {
            for dep in &self.files[i].item.deps.clone() {
                if dep.required()
                    && !self
                        .files
                        .iter()
                        .any(|f| dep.matches(&f.item.project, &f.item.version))
                {
                    let candidate = optional
                        .iter()
                        .find(|f| dep.matches(&f.item.project, &f.item.version))
                        .ok_or("整合包缺少必需依赖，或依赖版本不符。")?;
                    self.files.push(candidate.clone());
                }
            }
            i += 1;
        }
        for file in &self.files {
            if file.item.deps.iter().any(|dep| {
                !dep.required()
                    && self
                        .files
                        .iter()
                        .any(|f| dep.matches(&f.item.project, &f.item.version))
            }) {
                return Err("所选资源包含已知冲突，请调整选择或更换整合包。");
            }
        }
        self.skipped = skipped - (self.files.len() - required);
        self.size = self.files.iter().map(|f| f.item.size).sum();
        if let Some(change) = self.update.as_mut() {
            change.compare(&self.files);
        }
        Ok(())
    }
}

#[tauri::command]
pub fn select_pack_files(ticket: String, versions: Vec<String>) -> Check<Plan> {
    if pack_status().active {
        return Err(BUSY);
    }
    let mut cache = PREVIEW.lock().map_err(|_| STALE)?;
    let mut plan = cache
        .as_ref()
        .filter(|p| p.ticket == ticket && p.created.elapsed() <= TTL)
        .cloned()
        .ok_or(STALE)?;
    plan.select(&versions)?;
    plan.ticket = nonce()?;
    *cache = Some(plan.clone());
    Ok(plan)
}

#[tauri::command]
pub async fn pack_exports(id: String) -> Check<exchange::Preview> {
    tauri::async_runtime::spawn_blocking(move || exchange::preview(&id))
        .await
        .map_err(|_| DISK)?
}
#[tauri::command]
pub async fn export_pack(id: String, ticket: String) -> Check<String> {
    tauri::async_runtime::spawn_blocking(move || exchange::export(&id, &ticket))
        .await
        .map_err(|_| DISK)?
}
#[tauri::command]
pub async fn pack_updates(id: String) -> Check<updates::Choices> {
    tauri::async_runtime::spawn_blocking(move || updates::choices(&id))
        .await
        .map_err(|_| DISK)?
}
#[tauri::command]
pub async fn preview_pack_update(
    id: String,
    version: String,
    hash: String,
) -> Result<Plan, String> {
    let source = id.clone();
    let from = tauri::async_runtime::spawn_blocking(move || updates::read(&id))
        .await
        .map_err(|_| DISK)??;
    if version == from.version {
        return Err("请选择其他版本。".into());
    }
    let mut plan = market::browse::resource_pack(from.project.clone(), version, hash).await?;
    plan.update = Some(updates::compare(source, from, &plan));
    let mut cache = PREVIEW.lock().map_err(|_| STALE)?;
    if cache.as_ref().is_none_or(|p| p.ticket != plan.ticket) {
        return Err(STALE.into());
    }
    *cache = Some(plan.clone());
    Ok(plan)
}

fn loader(dep: &Requirements) -> Check<Loader> {
    let loader = match (dep.fabric_loader.as_deref(), dep.forge.as_deref(), dep.neoforge.as_deref(), dep.quilt_loader.as_deref()) {
        (None, None, None, None) => Loader::Vanilla,
        (Some("0.19.3"), None, None, None) => Loader::Fabric193,
        (Some("0.20.1"), None, None, None) => Loader::Fabric201,
        (None, Some(FORGE), None, None) => Loader::Forge,
        (None, None, Some(NEO), None) => Loader::NeoForge,
        (_, _, _, Some(_)) => return Err("此包需要 Quilt，尚无可验证的 Quilt 安装方案。"),
        _ => return Err("加载器不受支持或存在冲突。请选 Fabric 0.19.3 / 0.20.1、Forge 47.4.28 或 NeoForge 21.1.268。"),
    };
    if crate::versions::compatible(&dep.minecraft, loader) {
        Ok(loader)
    } else {
        Err("整合包指定的游戏与加载器组合尚未通过验证，请在游戏下载中查看支持列表。")
    }
}
// Only the coordinates leave this parser. In particular, a mirror's query
// string is never forwarded to the API, a download request or the receipt.
fn coordinates(url: &str, kind: Kind) -> Option<(&str, &str)> {
    if url.len() > 1024 || url.contains(['\\', '#']) || !url.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    let path = url.strip_prefix("https://cdn.modrinth.com/data/")?;
    let path = path.split_once('?').map_or(path, |(path, _)| path);
    let (project, rest) = path.split_once("/versions/")?;
    let (version, filename) = rest.split_once('/')?;
    if !market::valid(project)
        || !market::valid(version)
        || filename.contains('/')
        || filename.contains("..")
        || filename.len() <= kind.ext().len()
        || !filename.to_ascii_lowercase().ends_with(kind.ext())
    {
        return None;
    }
    Some((project, version))
}
fn parse(bytes: &[u8]) -> Check<Input> {
    let m: Manifest = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let dep = m.dependencies;
    let label = |s: &str| {
        !s.trim().is_empty() && s.chars().count() <= 128 && !s.chars().any(char::is_control)
    };
    if m.game != "minecraft"
        || m.format_version != 1
        || !label(&m.name)
        || !label(&m.version_id)
        || m.files.len() > 256
    {
        return Err(INVALID);
    }
    let loader = loader(&dep)?;
    let mut files = Vec::new();
    let (mut projects, mut versions, mut paths) = (HashSet::new(), HashSet::new(), HashSet::new());
    let mut size = 0;
    let mut skipped = 0;
    for file in m.files {
        // Validate every relative path, including server entries. Only client
        // files need a supported resource kind, suffix and download source.
        if file.path.len() > 512
            || file.path.split('/').count() > 10
            || file.path.split('/').any(|part| {
                part.len() > 240
                    || part.starts_with(['.', ' '])
                    || part.contains("..")
                    || part.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
                    || worlds::label(Path::new(part)).is_err()
            })
            || !paths.insert(file.path.to_lowercase())
        {
            return Err(FILES);
        }
        if file
            .env
            .as_ref()
            .is_some_and(|e| !matches!(e.server.as_str(), "unsupported" | "optional" | "required"))
        {
            return Err(INVALID);
        }
        let optional = match file.env.as_ref().map(|e| e.client.as_str()) {
            Some("unsupported") => {
                skipped += 1;
                continue;
            }
            Some("optional") => {
                skipped += 1;
                true
            }
            None | Some("required") => false,
            _ => return Err(INVALID),
        };
        let (dir, name) = file.path.split_once('/').ok_or(FILES)?;
        let kind = match dir {
            "mods" => Kind::Mod,
            "resourcepacks" => Kind::Resourcepack,
            "shaderpacks" => Kind::Shader,
            _ => return Err(FILES),
        };
        if name.contains('/') || !name.to_ascii_lowercase().ends_with(kind.ext()) {
            return Err(FILES);
        }
        if kind != Kind::Resourcepack && loader == Loader::Vanilla {
            return Err(VERSION);
        }
        if !(1..=128 * 1024 * 1024).contains(&file.file_size)
            || file.hashes.sha1.len() != 40
            || file.hashes.sha512.len() != 128
            || !file
                .hashes
                .sha1
                .bytes()
                .chain(file.hashes.sha512.bytes())
                .all(|b| b.is_ascii_hexdigit())
        {
            return Err(FILES);
        }
        size += file.file_size;
        if size > 1024 * 1024 * 1024 {
            return Err("本版每个整合包最多下载 1 GiB。");
        }
        if file.downloads.len() > 8 {
            return Err(FILES);
        }
        // Only a Modrinth coordinate is used. Other mirrors are never contacted.
        let (project, version) = file
            .downloads
            .iter()
            .find_map(|url| coordinates(url, kind))
            .ok_or(FILES)?;
        if !projects.insert(project.to_lowercase()) || !versions.insert(version.to_lowercase()) {
            return Err(FILES);
        }
        files.push(Request {
            optional,
            project: project.to_string(),
            version: version.to_string(),
            kind,
            hash: file.hashes,
            size: file.file_size,
        });
    }
    Ok(Input {
        name: m.name,
        release: m.version_id,
        game: dep.minecraft,
        loader,
        configs: vec![],
        files,
        skipped,
    })
}

// Validate all projects before any download. A fabricated archive can only select
// listed release files already eligible for the normal resource center.
fn resolve(input: Input) -> Check<Plan> {
    let http = assets::http();
    let mut files = Vec::new();
    let mut optional = Vec::new();
    for chunk in input.files.chunks(20) {
        let ids: Vec<_> = chunk.iter().map(|f| &f.project).collect();
        let projects: Vec<Project> =
            market::api(&http, "projects", &[("ids", &json!(ids).to_string())])?;
        let ids: Vec<_> = chunk.iter().map(|f| &f.version).collect();
        let mut releases: Vec<Release> =
            market::api(&http, "versions", &[("ids", &json!(ids).to_string())])?;
        for req in chunk {
            let project = projects
                .iter()
                .find(|p| p.id == req.project)
                .ok_or(UNVERIFIED)?;
            let kind = match project.project_type.as_str() {
                "mod" => Kind::Mod,
                "resourcepack" => Kind::Resourcepack,
                "shader" => Kind::Shader,
                _ => return Err(UNVERIFIED),
            };
            if project.status != "approved"
                || project.client_side == "unsupported"
                || req.kind != kind
            {
                return Err(UNVERIFIED);
            }
            let i = releases
                .iter()
                .position(|v| v.id == req.version)
                .ok_or(UNVERIFIED)?;
            let c = market::candidate_for(
                project,
                releases.swap_remove(i),
                &input.game,
                kind,
                input.loader,
            )
            .ok_or(UNVERIFIED)?;
            if c.item.size != req.size || !c.item.hash.eq_ignore_ascii_case(&req.hash.sha512) {
                return Err(UNVERIFIED);
            }
            let target = if req.optional {
                &mut optional
            } else {
                &mut files
            };
            target.push(Download {
                item: c.item,
                url: c.url,
                sha1: req.hash.sha1.to_lowercase(),
            });
        }
    }
    let mut plan = Plan {
        packwiz: false,
        ticket: nonce()?,
        name: input.name,
        release: input.release,
        game: input.game,
        fabric: input.loader.version().map(String::from),
        loader: input.loader,
        config_size: input.configs.iter().map(|f| f.size).sum(),
        configs: input.configs,
        optional,
        update: None,
        created: Instant::now(),
        files,
        skipped: input.skipped,
        size: 0,
        project: None,
        version: None,
        archive_hash: String::new(),
    };
    plan.select(&[])?;
    Ok(plan)
}

fn real_directory(dir: &Path) -> Check<()> {
    use std::path::{Component, Prefix};
    if !dir.is_absolute()
        || !matches!(dir.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)))
        || dir.ancestors().any(|p| !regular(p, true))
    {
        return Err(DISK);
    }
    Ok(())
}
fn select() -> Check<Option<Plan>> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Modrinth / packwiz", &["mrpack", "toml"])
        .pick_file()
    else {
        return Ok(None);
    };
    real_directory(path.parent().ok_or(INVALID)?)?;
    if path.file_name().and_then(|n| n.to_str()) == Some("pack.toml") {
        return packwiz::preview(&path).map(Some);
    }
    if !path
        .extension()
        .is_some_and(|p| p.eq_ignore_ascii_case("mrpack"))
        || !worlds::single_file(&path)
    {
        return Err(INVALID);
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| INVALID)?
        .take(MAX_ZIP + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    let mut plan = resolve(archive(&bytes)?)?;
    plan.archive_hash = hex(&sha2::Sha512::digest(&bytes));
    Ok(Some(plan))
}

#[derive(Clone, Default, Serialize)]
pub struct Status {
    id: String,
    active: bool,
    cancelling: bool,
    total: usize,
    done: usize,
    message: String,
    stage: &'static str,
    bytes: u64,
}
static STATUS: Mutex<Option<Status>> = Mutex::new(None);
static PREVIEW: Mutex<Option<Plan>> = Mutex::new(None);
fn status() -> std::sync::MutexGuard<'static, Option<Status>> {
    STATUS.lock().unwrap_or_else(|e| e.into_inner())
}
pub(crate) fn publishing() -> bool {
    status()
        .as_ref()
        .is_some_and(|s| s.active && s.stage == "publish")
}
#[tauri::command]
pub fn pack_status() -> Status {
    status().clone().unwrap_or_default()
}
#[tauri::command]
pub fn cancel_pack(id: String) {
    if let Some(job) = status()
        .as_mut()
        .filter(|j| j.id == id && j.active && j.stage != "publish")
    {
        job.cancelling = true;
        assets::pause_resources();
    }
}

pub(crate) fn stage(phase: &'static str) -> Check<()> {
    let mut current = status();
    let job = current.as_mut().filter(|j| j.active).ok_or(STALE)?;
    if job.cancelling {
        return Err(CANCEL);
    }
    job.stage = phase;
    Ok(())
}

pub(crate) fn preview_online(bytes: &[u8], project: String, version: String) -> Check<Plan> {
    if !market::valid(&project) || !market::valid(&version) {
        return Err(UNVERIFIED);
    }
    if pack_status().active {
        return Err(BUSY);
    }
    let mut plan = resolve(archive(bytes)?)?;
    plan.project = Some(project);
    plan.version = Some(version);
    plan.archive_hash = hex(&sha2::Sha512::digest(bytes));
    *PREVIEW.lock().map_err(|_| STALE)? = Some(plan.clone());
    Ok(plan)
}
fn cancelled() -> Check<()> {
    if status().as_ref().is_some_and(|j| j.active && j.cancelling) {
        Err(CANCEL)
    } else {
        Ok(())
    }
}
#[tauri::command]
pub async fn preview_pack() -> Check<Option<Plan>> {
    if pack_status().active {
        return Err(BUSY);
    }
    let preview = tauri::async_runtime::spawn_blocking(select)
        .await
        .map_err(|_| INVALID)??;
    *PREVIEW.lock().map_err(|_| STALE)? = preview.clone();
    Ok(preview)
}

fn empty(game: &Path) -> Check<()> {
    real_directory(game)?;
    for item in fs::read_dir(game).map_err(|_| DISK)? {
        let f = item.map_err(|_| DISK)?;
        if f.file_name() != ".redtick.lock" || !worlds::single_file(&f.path()) {
            return Err(NOT_EMPTY);
        }
    }
    Ok(())
}
// A private, newly-created sibling of game. Never extract archive data or recurse
// across user files. Clean up only known staging names that we created.
struct Scratch {
    dir: PathBuf,
    files: Vec<PathBuf>,
    folders: Vec<&'static str>,
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if real_directory(&self.dir).is_err() {
            return;
        }
        for path in &self.files {
            if path.parent().is_some_and(|p| regular(p, true)) && worlds::single_file(path) {
                let _ = fs::remove_file(path);
            }
        }
        for name in &self.folders {
            let dir = self.dir.join(name);
            if regular(&dir, true) {
                let _ = fs::remove_dir(dir);
            }
        }
        let _ = fs::remove_dir(&self.dir);
    }
}
impl Scratch {
    fn new(game: &Path) -> Check<Self> {
        let dir = game
            .parent()
            .ok_or(DISK)?
            .join(format!("pack-{}", nonce()?));
        fs::create_dir(&dir).map_err(|_| DISK)?;
        Ok(Self {
            dir,
            files: vec![],
            folders: vec![],
        })
    }
    fn create(&mut self, path: PathBuf) -> Check<File> {
        if !regular(&self.dir, true) || !regular(path.parent().ok_or(DISK)?, true) {
            return Err(DISK);
        }
        let f = File::create_new(&path).map_err(|_| DISK)?;
        self.files.push(path);
        Ok(f)
    }
    fn fetch(&mut self, plan: &Plan) -> Check<()> {
        market::transfer::space(
            &self.dir,
            plan.size.checked_add(plan.config_size).ok_or(DISK)?,
        )?;
        let http = assets::http();
        let mut completed = 0;
        for f in &plan.files {
            cancelled()?;
            let name = f.item.kind.folder();
            if !self.folders.contains(&name) {
                fs::create_dir(self.dir.join(name)).map_err(|_| DISK)?;
                self.folders.push(name);
            }
            let mut file = self.create(f.item.paths(&self.dir).0)?;
            market::transfer::file(&http, &f.url, &f.item, Some(&f.sha1), &mut file, |offset| {
                cancelled()?;
                if let Some(job) = status().as_mut().filter(|j| j.active && j.stage == "pack") {
                    job.bytes = completed + offset;
                }
                Ok(())
            })?;
            completed += f.item.size;
            if let Some(job) = status().as_mut().filter(|j| j.active && j.stage == "pack") {
                job.done += 1
            }
        }
        let items = plan.files.iter().map(|f| &f.item).collect::<Vec<_>>();
        let data = serde_json::to_vec_pretty(&items).map_err(|_| UNVERIFIED)?;
        if data.len() > MAX_INDEX as usize {
            return Err(INVALID);
        }
        self.create(self.dir.join(market::INDEX))?
            .write_all(&data)
            .map_err(|_| DISK)?;
        market::verify_enabled(&self.dir)
    }
    fn publish(&self, game: &Path) -> Check<()> {
        empty(game)?;
        real_directory(&self.dir)?;
        // A directory move must not pick up a file or link added from outside.
        for name in &self.folders {
            let dir = self.dir.join(name);
            real_directory(&dir)?;
            for entry in fs::read_dir(dir).map_err(|_| DISK)? {
                let path = entry.map_err(|_| DISK)?.path();
                if !self.files.contains(&path) || !worlds::single_file(&path) {
                    return Err(DISK);
                }
            }
        }
        if !self.files.iter().all(|path| worlds::single_file(path)) {
            return Err(DISK);
        }
        cancelled()?;
        // Publish the registry first so an interrupted import will fail launch
        // verification, even if only a subset of the directories made it across.
        let mut moved: Vec<&str> = Vec::new();
        for name in std::iter::once(market::INDEX).chain(self.folders.iter().copied()) {
            let path = self.dir.join(name);
            let good = if name == market::INDEX {
                worlds::single_file(&path)
            } else {
                regular(&path, true)
            };
            if !good || market::move_new(&path, &game.join(name)).is_err() {
                for prev in moved.into_iter().rev() {
                    market::move_new(&game.join(prev), &self.dir.join(prev))
                        .map_err(|_| "导入被中断，请保留此实例并新建空实例重试。")?;
                }
                return Err(DISK);
            }
            moved.push(name);
        }
        Ok(())
    }
}

fn install(game: &Path, plan: &Plan) -> Check<()> {
    empty(game)?;
    let mut stage = Scratch::new(game)?;
    stage.fetch(plan)?;
    stage.publish(game)
}
fn valid_instance(v: &profiles::Instance) -> Check<()> {
    crate::preferences::validate_display(v.fullscreen, v.window)?;
    if v.id.len() != 16
        || !v.id.bytes().all(|c| c.is_ascii_hexdigit())
        || v.archived
        || v.name.trim().is_empty()
        || v.name.chars().count() > 36
        || v.name.chars().any(char::is_control)
        || !crate::versions::supported(&v.version)
    {
        return Err("实例名称、ID 或游戏版本无效，请重新选择。");
    }
    Ok(())
}

fn validate_plan(v: &profiles::Instance, plan: &Plan) -> Check<()> {
    if v.version != plan.game
        || v.loader != plan.loader
        || !crate::versions::compatible(&v.version, v.loader)
    {
        return Err(VERSION);
    }
    Ok(())
}

pub(crate) fn reserve(v: &profiles::Instance, ticket: Option<&str>) -> Check<Option<Plan>> {
    valid_instance(v)?;
    let mut current = status();
    if current.as_ref().is_some_and(|j| j.active) {
        return Err(BUSY);
    }
    let plan = if let Some(ticket) = ticket {
        let plan = PREVIEW
            .lock()
            .map_err(|_| STALE)?
            .as_ref()
            .filter(|p| p.ticket == ticket && p.created.elapsed() <= TTL)
            .cloned()
            .ok_or(STALE)?;
        validate_plan(v, &plan)?;
        if plan.files.is_empty() && plan.configs.is_empty() {
            return Err("请至少选择一个客户端资源。");
        }
        Some(plan)
    } else {
        None
    };
    *current = Some(Status {
        id: v.id.clone(),
        active: true,
        total: plan.as_ref().map_or(0, |p| p.files.len()),
        stage: "java",
        ..Default::default()
    });
    Ok(plan)
}

pub(crate) fn finish(outcome: Check<()>) {
    if let Some(job) = status().as_mut() {
        job.active = false;
        job.message = outcome.err().unwrap_or("安装完成").into();
    }
}

// Never recursively remove a path supplied by IPC. Only unlink the exact files this
// fresh staging directory acquired, and remove directories only when empty.
fn discard(dir: &Path, plan: Option<&Plan>) {
    if real_directory(dir).is_err() {
        return;
    }
    let game = dir.join("game");
    if regular(&game, true) {
        if let Some(plan) = plan {
            for f in &plan.files {
                let path = f.item.paths(&game).0;
                if path.parent().is_some_and(|p| regular(p, true)) && worlds::single_file(&path) {
                    let _ = fs::remove_file(path);
                }
            }
            for d in ["mods", "shaderpacks", "resourcepacks"] {
                let p = game.join(d);
                if regular(&p, true) {
                    let _ = fs::remove_dir(p);
                }
            }
            let path = game.join(market::INDEX);
            if worlds::single_file(&path) {
                let _ = fs::remove_file(path);
            }
        }
        let _ = fs::remove_dir(&game);
    }
    let _ = fs::remove_dir(dir);
}

pub(crate) fn prepare_new(
    root: &Path,
    v: profiles::Instance,
    plan: Option<&Plan>,
) -> Check<profiles::Catalogue> {
    valid_instance(&v)?;
    real_directory(root)?;
    if let Some(plan) = plan {
        validate_plan(&v, plan)?;
        if let Some(change) = &plan.update {
            change.protect_source(root, &plan.game)?;
        }
    }
    let instances = assets::folder(root, "instances")?;
    let dir = instances.join(format!("pending-{}", v.id));
    if fs::symlink_metadata(instances.join(&v.id)).is_ok() {
        return Err("独立目录已存在，请重新选择版本生成新目录。");
    }
    stage("pack")?;
    fs::create_dir(&dir).map_err(|_| DISK)?;
    let mut acquired = None;
    let mut wrote_configs = false;
    let mut wrote_receipt = false;
    let result = (|| {
        real_directory(&dir)?;
        let game = dir.join("game");
        fs::create_dir(&game).map_err(|_| DISK)?;
        if let Some(plan) = plan {
            install(&game, plan)?;
            acquired = Some(plan);
            overrides::write(&game, &plan.configs)?;
            wrote_configs = true;
            let receipt = json!({
                "source": if plan.project.is_some() {"Modrinth"} else {"local-mrpack"},
                "project":plan.project, "version":plan.version, "name":plan.name,
                "release":plan.release, "game":plan.game, "fabric":plan.fabric,
                "loader":plan.loader, "configs":plan.configs, "archive_sha512":plan.archive_hash, "size":plan.size, "files":plan.files
            });
            let mut file = File::create_new(dir.join("redtick-pack.json")).map_err(|_| DISK)?;
            wrote_receipt = true;
            let data = serde_json::to_vec(&receipt).map_err(|_| DISK)?;
            if data.len() > 2 * MAX_INDEX as usize {
                return Err(INVALID);
            }
            file.write_all(&data).map_err(|_| DISK)?;
            file.sync_all().map_err(|_| DISK)?;
        } else {
            empty(&game)?;
        }
        // Cancellation is no longer accepted once the atomic publish starts.
        stage("publish")?;
        profiles::publish_new(root, v, &dir)
    })();
    if result.is_err() {
        let receipt = dir.join("redtick-pack.json");
        if wrote_receipt && real_directory(&dir).is_ok() && worlds::single_file(&receipt) {
            let _ = fs::remove_file(receipt);
        }
        if let Some(plan) = acquired.filter(|_| wrote_configs) {
            overrides::discard(&dir.join("game"), &plan.configs);
        }
        discard(&dir, acquired);
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;
    fn manifest() -> serde_json::Value {
        let pins: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("mods-26.2.json")).unwrap();
        let pin = pins.iter().find(|p| p["id"] == "uXXizFIs").unwrap();
        json!({"game":"minecraft","name":"示例","formatVersion":1,"versionId":"one","dependencies":{"minecraft":"26.2","fabric-loader":"0.20.1"},
        "files":[{"path":"mods/ferritecore.jar","hashes":{"sha512":pin["sha512"],"sha1":"eac76ff0f3753422c61b2c44487d0d195d88d4bc"},"downloads":[pin["url"]],"fileSize":pin["size"]}]})
    }
    fn zip_bytes(extra: bool) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file("modrinth.index.json", options).unwrap();
        zip.write_all(manifest().to_string().as_bytes()).unwrap();
        if extra {
            zip.start_file("overrides/options.txt", options).unwrap();
            zip.write_all(b"blocked").unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
    #[test]
    fn validate_manifest_and_reject_malformed_options() {
        assert!(archive(&zip_bytes(true)).is_err());
        let parsed = archive(&zip_bytes(false)).unwrap();
        assert_eq!(parsed.files.len(), 1);
        assert_eq!(parsed.files[0].version, "d5ddUdiB");
        let mut m = manifest();
        for path in [
            "../mods/a.jar",
            "mods/../b.jar",
            "saves/a.jar",
            "mods/a.jar:run",
            "config/b.json",
            "mods/c\\d.jar",
        ] {
            m["files"][0]["path"] = json!(path);
            assert!(parse(m.to_string().as_bytes()).is_err());
        }
        let mut m = manifest();
        m["dependencies"]["forge"] = json!("123");
        assert!(parse(m.to_string().as_bytes()).is_err());
        let mut m = manifest();
        m["files"][0]["downloads"][0] = json!("https://cdn.modrinth.com.invalid/test.jar");
        assert!(parse(m.to_string().as_bytes()).is_err());
        let mut m = manifest();
        let mut other = m["files"][0].clone();
        other["path"] = json!("mods/optional.jar");
        other["downloads"] =
            json!(["https://cdn.modrinth.com/data/12345678/versions/abcd1234/optional.jar"]);
        other["env"] = json!({"client":"optional","server":"required"});
        m["files"].as_array_mut().unwrap().push(other);
        assert_eq!(parse(m.to_string().as_bytes()).unwrap().skipped, 1);
    }
    pub(super) fn fixture() -> PathBuf {
        let root = std::env::temp_dir().join(format!("pack-test-{}", nonce().unwrap()));
        fs::create_dir(&root).unwrap();
        let game = root.join("game");
        fs::create_dir(&game).unwrap();
        game
    }
    pub(super) fn profile(id: &str) -> profiles::Instance {
        profiles::Instance {
            id: id.to_owned(),
            name: "新实例".into(),
            version: "26.2".into(),
            loader: profiles::Loader::Fabric201,
            archived: false,
            inherit: true,
            color: 0,
            java: None,
            mode: crate::performance::Mode::Balanced,
            xms: None,
            limit: None,
            window: None,
            fullscreen: false,
        }
    }
    #[test]
    fn independent_publication_and_cancel_are_atomic() {
        let _guard = assets::JOB_TEST.lock().unwrap();
        let game = fixture();
        let root = game.parent().unwrap();
        let id = "00000000000000ab";
        let v = profile(id);
        assert!(reserve(&profile("../not-a-name"), None).is_err());
        assert!(reserve(&v, Some("unknown")).is_err());
        reserve(&v, None).unwrap();
        cancel_pack(id.into());
        assert!(prepare_new(root, v.clone(), None).is_err());
        finish(Err(CANCEL));
        assert!(!root.join("profiles.json").exists());
        reserve(&v, None).unwrap();
        prepare_new(root, v, None).unwrap();
        finish(Ok(()));
        assert_eq!(profiles::selected(root, id).unwrap().name, "新实例");
        let marker = root.join("instances").join(id).join("game/save-marker");
        fs::write(&marker, b"original").unwrap();
        let other = profile("00000000000000ac");
        reserve(&other, None).unwrap();
        assert!(prepare_new(root, other, None).is_err());
        finish(Err(DISK));
        assert!(!root.join("instances/pending-00000000000000ac").exists());
        assert!(profiles::selected(root, "00000000000000ac").is_err());
        assert_eq!(fs::read(&marker).unwrap(), b"original");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn empty_instance_required() {
        let game = fixture();
        let lease = profiles::lease(&game).unwrap();
        empty(&game).unwrap();
        let mut stage = Scratch::new(&game).unwrap();
        stage.create(stage.dir.join(market::INDEX)).unwrap();
        let marker = game.join("marker.txt");
        fs::write(&marker, b"original").unwrap();
        assert!(stage.publish(&game).is_err());
        drop(stage);
        assert_eq!(fs::read(marker).unwrap(), b"original");
        assert!(!game.join(market::INDEX).exists());
        drop(lease);
        fs::remove_dir_all(game.parent().unwrap()).unwrap();
    }
    #[test]
    #[ignore = "Downloads a single public RedTick test mod to an empty disposable fixture"]
    fn import_public_pack() {
        let _guard = assets::JOB_TEST.lock().unwrap();
        let plan = preview_online(&zip_bytes(false), "TestPack".into(), "TestVers".into()).unwrap();
        let game = fixture();
        let root = game.parent().unwrap();
        let id = "0000000000000abc";
        let mut v = profile(id);
        v.version = "26.4".into();
        assert!(reserve(&v, Some(&plan.ticket)).is_err());
        v.version = "26.2".into();
        let held = reserve(&v, Some(&plan.ticket)).unwrap().unwrap();
        prepare_new(root, v, Some(&held)).unwrap();
        finish(Ok(()));
        let folder = root.join("instances").join(id);
        assert!(folder.join("redtick-pack.json").is_file());
        let game = folder.join("game");
        assert!(install(&game, &plan).is_err());
        market::verify_enabled(&game).unwrap();
        assert!(plan.files[0].item.paths(&game).0.is_file());
        fs::remove_dir_all(root).unwrap();
    }
}
