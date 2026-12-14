//! Mutations only accept IDs and one-use preview tickets. All source and
//! destination paths come from the current independent profile catalogue.
use super::{directory, lease, lease_raw, read, selected, validate, Catalogue, Check, Instance};
use crate::{
    assets,
    lab::hex,
    library::regular,
    market::{self, Kind},
    worlds,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

mod inventory;
#[cfg(test)]
mod tests;
mod transaction;
use inventory::{Resource, Summary};
const DISK: &str = "无法读取或写入实例。请检查可用空间、文件权限和占用情况。";
const INVALID: &str = "资源包含不支持的路径、链接、重复名称或异常文件。请检查实例目录。";
const STALE: &str = "预览已失效或文件、设置已改变。请重新预览后确认。";
const CONFLICT: &str = "目标内已有冲突的文件、版本或启用状态。未覆盖原件。";
const ACTIVE: &str = "正在处理实例文件，请稍后重试。";
const MAX_RESOURCES: usize = 2048;
const MAX_BYTES: u64 = 16 * 1024 * 1024 * 1024;
const INDEX_LIMIT: u64 = 1024 * 1024;
const FULL: &str = "磁盘可用空间不足。请为副本和临时文件留出空间后再试。";
static MUTATING: AtomicBool = AtomicBool::new(false);
static TICKET: Mutex<Option<Approval>> = Mutex::new(None);

pub(crate) fn publishing() -> bool {
    MUTATING.load(Ordering::Acquire)
}
pub(super) fn interrupted(game: &Path) -> Check<bool> {
    exists(&game.join(transaction::RECORD))
}
fn exists(path: &Path) -> Check<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        _ => Err(DISK),
    }
}
fn small(path: &Path, limit: u64) -> Check<Vec<u8>> {
    let mut buf = Vec::new();
    worlds::source(path)?
        .take(limit + 1)
        .read_to_end(&mut buf)
        .map_err(|_| DISK)?;
    if buf.len() as u64 > limit {
        return Err(INVALID);
    }
    Ok(buf)
}
fn nonce() -> Check<String> {
    let mut id = [0u8; 16];
    getrandom::fill(&mut id).map_err(|_| DISK)?;
    Ok(hex(&id))
}
fn digest(bytes: &[u8]) -> String {
    hex(&Sha512::digest(bytes))
}
fn json<T: Serialize>(value: &T) -> Check<Vec<u8>> {
    serde_json::to_vec_pretty(value).map_err(|_| INVALID)
}
fn profile(c: &Catalogue, id: &str) -> Check<Instance> {
    c.entries
        .iter()
        .find(|v| v.id == id && !v.archived)
        .cloned()
        .ok_or("找不到可用实例，请刷新列表。")
}
fn owned_dir(root: &Path, v: &Instance) -> Check<PathBuf> {
    // Unlike first-run provisioning, inspection must never recreate a missing game.
    let dir = root.join("instances").join(&v.id).join("game");
    worlds::real_dir(&dir)?;
    directory(root, v)
}
async fn background<T: Send + 'static>(
    f: impl FnOnce(&Path) -> Check<T> + Send + 'static,
) -> Check<T> {
    tauri::async_runtime::spawn_blocking(move || f(&assets::lab_root()?))
        .await
        .map_err(|_| DISK)?
}
#[tauri::command]
pub async fn instance_summary(id: String) -> Check<Summary> {
    background(move |root| {
        let v = profile(&read(root)?, &id)?;
        let game = owned_dir(root, &v)?;
        let _guard = lease_raw(&game)?;
        inventory::summary(&game)
    })
    .await
}
#[derive(Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Clone,
    Transfer,
    Recover,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Request {
    source: String,
    mode: Mode,
    name: Option<String>,
    target: Option<String>,
    kinds: Vec<Kind>,
}
#[derive(Serialize)]
pub struct Preview {
    ticket: String,
    source: String,
    target: String,
    files: Vec<Resource>,
    bytes: u64,
    skipped: usize,
    completed: bool,
}
struct Approval {
    ticket: String,
    created: Instant,
    request: Request,
    fingerprint: String,
}
struct Job {
    game: PathBuf,
    to: Option<PathBuf>,
    clone: Option<Instance>,
    preview: Preview,
    fingerprint: String,
    old: Option<Vec<u8>>,
    updated: Option<Vec<u8>>,
    _source: File,
    _target: Option<File>,
}
fn check_space(free: u64, bytes: u64, files: usize) -> Check<()> {
    let allowance = 8 * 1024 * 1024 + (files as u64) * 4096;
    if free < bytes.saturating_add(allowance) {
        Err(FULL)
    } else {
        Ok(())
    }
}
fn prepare(root: &Path, request: &Request, ticket: &str) -> Check<Job> {
    let c = read(root)?;
    let source = profile(&c, &request.source)?;
    let game = owned_dir(root, &source)?;
    if request.mode == Mode::Recover {
        let guard = lease_raw(&game)?;
        let (files, completed, fingerprint) = transaction::review(&game)?;
        let preview = Preview {
            ticket: ticket.into(),
            source: source.name,
            target: String::new(),
            bytes: files.iter().map(|f| f.size).sum(),
            files,
            skipped: 0,
            completed,
        };
        return Ok(Job {
            game,
            to: None,
            clone: None,
            preview,
            fingerprint,
            old: None,
            updated: None,
            _source: guard,
            _target: None,
        });
    }
    let _source = lease(&game)?;
    if request.kinds.len() > 3
        || request
            .kinds
            .iter()
            .enumerate()
            .any(|(i, k)| request.kinds[..i].contains(k))
    {
        return Err(INVALID);
    }
    let mut to = None;
    let mut clone = None;
    let mut target_guard = None;
    let mut target_profile = None;
    let name = if request.mode == Mode::Clone {
        if request.target.is_some() || c.entries.len() >= 100 {
            return Err("请检查新实例名称和可用实例数量。");
        }
        let mut v = source.clone();
        v.id = ticket[..16].into();
        v.name = request.name.as_deref().ok_or(INVALID)?.trim().into();
        validate(&v)?;
        if c.entries
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&v.name) || p.id.eq_ignore_ascii_case(&v.id))
        {
            return Err("实例名称重复。请换一个名称。");
        }
        let name = v.name.clone();
        clone = Some(v);
        name
    } else {
        let v = profile(&c, request.target.as_deref().ok_or(INVALID)?)?;
        if v.id.eq_ignore_ascii_case(&source.id)
            || v.version != source.version
            || v.loader != source.loader
            || request.name.is_some()
        {
            return Err("只可复制到游戏版本和加载器完全一致的另一独立实例。");
        }
        let dir = owned_dir(root, &v)?;
        worlds::disjoint(&game, &dir)?;
        target_guard = Some(lease(&dir)?);
        to = Some(dir);
        let name = v.name.clone();
        target_profile = Some(v);
        name
    };
    let transfer = inventory::plan(&game, to.as_deref(), &request.kinds)?;
    let files = transfer.files;
    if to.is_some() && files.is_empty() {
        return Err("没有可新增的资源。所选分类为空，或相同文件已在目标中。");
    }
    let bytes = files.iter().map(|f| f.size).sum();
    check_space(worlds::room(root)?, bytes, files.len())?;
    let preview = Preview {
        ticket: ticket.into(),
        source: source.name.clone(),
        target: name,
        bytes,
        files,
        skipped: transfer.skipped,
        completed: false,
    };
    let fingerprint = digest(&json(&(
        &source,
        &target_profile,
        &preview,
        transfer.signature,
    ))?);
    Ok(Job {
        game,
        to,
        clone,
        preview,
        fingerprint,
        old: transfer.old,
        updated: transfer.updated,
        _source,
        _target: target_guard,
    })
}
fn preview(root: &Path, request: Request) -> Check<(Approval, Preview)> {
    let ticket = nonce()?;
    let job = prepare(root, &request, &ticket)?;
    Ok((
        Approval {
            ticket,
            request,
            created: Instant::now(),
            fingerprint: job.fingerprint,
        },
        job.preview,
    ))
}
#[tauri::command]
pub async fn preview_instance(request: Request) -> Check<Preview> {
    background(move |root| {
        let (approval, p) = preview(root, request)?;
        *TICKET.lock().map_err(|_| ACTIVE)? = Some(approval);
        Ok(p)
    })
    .await
}
fn execute(root: &Path, approval: Approval) -> Check<Catalogue> {
    if approval.created.elapsed() > Duration::from_secs(900) {
        return Err(STALE);
    }
    let job = prepare(root, &approval.request, &approval.ticket)?;
    if job.fingerprint != approval.fingerprint {
        return Err(STALE);
    }
    if approval.request.mode == Mode::Recover {
        transaction::recover(&job.game, &job.fingerprint)?;
        return read(root);
    }
    transaction::copy(root, &job)
}
struct Publishing;
impl Drop for Publishing {
    fn drop(&mut self) {
        MUTATING.store(false, Ordering::Release);
    }
}
#[tauri::command]
pub async fn commit_instance(ticket: String) -> Check<Catalogue> {
    background(move |root| {
        MUTATING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| ACTIVE)?;
        let _end = Publishing;
        let mut stored = TICKET.lock().map_err(|_| ACTIVE)?;
        if !stored.as_ref().is_some_and(|a| a.ticket == ticket) {
            return Err(STALE);
        }
        let approval = stored.take().ok_or(STALE)?;
        drop(stored);
        crate::journal::event("INFO INSTANCE_COPY");
        let result = execute(root, approval);
        crate::journal::event(if result.is_ok() {
            "INFO INSTANCE_DONE"
        } else {
            "ERROR INSTANCE_COPY"
        });
        result
    })
    .await
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Export {
    Config,
    Resources,
}
fn export_data(root: &Path, id: &str, kind: Export) -> Check<Vec<u8>> {
    let v = profile(&read(root)?, id)?;
    let game = owned_dir(root, &v)?;
    let _lock = lease(&game)?;
    match kind {
        Export::Config => {
            let mut settings = v;
            let mut effective = selected(root, id)?;
            // IDs are machine-local implementation details, not import targets.
            settings.id.clear();
            effective.id.clear();
            json(
                &serde_json::json!({"schema":"redtick.instance.1","settings":settings,"effective":effective}),
            )
        }
        Export::Resources => {
            let files = inventory::manifest(&game)?;
            json(
                &serde_json::json!({"schema":"redtick.resources.1","instance":v.name,"version":v.version,"loader":v.loader,"resources":files}),
            )
        }
    }
}
#[tauri::command]
pub async fn export_instance(id: String, kind: Export) -> Check<Option<String>> {
    let Some(dir) = rfd::AsyncFileDialog::new()
        .set_title("选择导出目录，只新建 JSON 文件，不覆盖已有内容")
        .pick_folder()
        .await
    else {
        return Ok(None);
    };
    let dir = dir.path().to_owned();
    background(move |root| {
        assets::independent(&dir)?;
        worlds::disjoint(root, &dir)?;
        worlds::disjoint(&crate::layout::home()?, &dir)?;
        worlds::disjoint(crate::layout::runtime_dir(root)?, &dir)?;
        let data = export_data(root, &id, kind)?;
        let label = match kind {
            Export::Config => "instance",
            Export::Resources => "resources",
        };
        let name = format!("RedTick-{label}-{}.json", &nonce()?[..12]);
        let mut output = File::create_new(dir.join(&name)).map_err(|_| DISK)?;
        output
            .write_all(&data)
            .and_then(|_| output.sync_all())
            .map_err(|_| DISK)?;
        Ok(Some(name))
    })
    .await
}
