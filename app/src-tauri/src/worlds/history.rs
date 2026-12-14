//! Backups are full, independent copies. Existing world/ + sha256 backups
//! remain usable without migration. The second store is scoped by instance ID.
use super::*;
use std::collections::HashMap;

mod guard;
pub(crate) use guard::pin_dir;
mod maintenance;
pub(super) use guard::Guard;

const BAD_POLICY: &str =
    "备份策略损坏或不可读。已暂停创建备份，请从有效的 backup-policy.json.bak 恢复。";
const INVALID_POLICY: &str =
    "每个世界可保留 1 至 100 份备份，实例备份容量可设为 64 至 1048576 MiB。";
const QUOTA: &str =
    "已达到备份数量或容量限制。请调整上限，或导出并确认清理旧备份。已有备份未自动删除。";
const OVERFLOW: &str = "无法核算现有备份，请检查备份目录、文件权限及容量。";
const POLICY: &str = "backup-policy.json";
const MANIFEST: &str = "history.json";
const ARCHIVE: &str = "archive:";

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Location {
    #[default]
    Instance,
    Archive,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Policy {
    on_exit: bool,
    keep: u32,
    #[serde(rename = "limitMiB")]
    limit_mib: u64,
    location: Location,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            on_exit: false,
            keep: 5,
            limit_mib: 10240,
            location: Location::Instance,
        }
    }
}
impl Policy {
    fn validate(&self) -> Check<()> {
        if !(1..=100).contains(&self.keep) || !(64..=1_048_576).contains(&self.limit_mib) {
            return Err(INVALID_POLICY);
        }
        Ok(())
    }
}

fn small(path: &Path, limit: u64) -> Check<Vec<u8>> {
    let mut bytes = Vec::new();
    source(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| DISK)?;
    if bytes.len() as u64 > limit {
        return Err(LIMIT);
    }
    Ok(bytes)
}

pub(super) fn policy(game: &Path) -> Check<Policy> {
    let parent = game.parent().ok_or(DISK)?;
    real_dir(parent)?;
    let path = parent.join(POLICY);
    if !assets::has_config(&path, BAD_POLICY)? {
        return Ok(Policy::default());
    }
    let value: Policy = serde_json::from_slice(&small(&path, 2048).map_err(|_| BAD_POLICY)?)
        .map_err(|_| BAD_POLICY)?;
    value.validate().map_err(|_| BAD_POLICY)?;
    Ok(value)
}

fn save_policy(game: &Path, value: &Policy) -> Check<()> {
    let _lease = profiles::lease(game)?;
    value.validate()?;
    let prev = serde_json::to_vec(&policy(game)?).map_err(|_| DISK)?;
    let next = serde_json::to_vec(value).map_err(|_| DISK)?;
    assets::save_config(&game.parent().ok_or(DISK)?.join(POLICY), &prev, &next)
}

#[tauri::command]
pub async fn set_backup_policy(id: String, policy: Policy) -> Check<()> {
    tauri::async_runtime::spawn_blocking(move || save_policy(&game_dir(&id)?, &policy))
        .await
        .map_err(|_| DISK)?
}

#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Reason {
    #[default]
    Manual,
    Exit,
    Mods,
    Upgrade,
    Legacy,
}

#[derive(Default)]
pub(super) struct Request {
    reason: Reason,
    note: String,
}
impl Request {
    pub(super) fn manual(note: Option<String>, reason: Option<String>) -> Check<Self> {
        let reason = match reason.as_deref() {
            None | Some("manual") => Reason::Manual,
            Some("upgrade") => Reason::Upgrade,
            _ => return Err(INVALID),
        };
        let note = note.unwrap_or_default();
        if !valid_note(&note) {
            return Err("备份备注限一行，最多 120 个字符。");
        }
        Ok(Self {
            reason,
            note: note.trim().to_owned(),
        })
    }
}
fn valid_note(text: &str) -> bool {
    text.len() <= 480 && text.chars().count() <= 120 && !text.chars().any(char::is_control)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u8,
    world: String,
    reason: Reason,
    created: u64,
    name: String,
    version: String,
    bytes: u64,
    sha256: String,
    note: String,
}

// The world digest intentionally retains the old format. A second digest
// detects accidental edits to the note, reason, world identity and date.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    metadata: Manifest,
    checksum: String,
}
fn checksum(metadata: &Manifest) -> Check<String> {
    let encoded = serde_json::to_vec(metadata).map_err(|_| VERIFY)?;
    Ok(hex(&Sha256::digest(encoded)))
}
#[derive(Serialize)]
pub(super) struct Details {
    world: String,
    reason: Reason,
    note: String,
    integrity: &'static str,
    location: Location,
}

fn exists(path: &Path) -> Check<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        _ => Err(DISK),
    }
}

fn manifest(base: &Path) -> Check<Option<Manifest>> {
    let path = base.join(MANIFEST);
    if !exists(&path)? {
        return Ok(None);
    }
    let Record {
        metadata: m,
        checksum: stored,
    } = serde_json::from_slice(&small(&path, 8192)?).map_err(|_| VERIFY)?;
    if stored != checksum(&m)?
        || m.schema != 1
        || !valid_note(&m.note)
        || m.reason == Reason::Legacy
        || !(1..=8_640_000_000_000_000).contains(&m.created)
        || label(Path::new(&m.world))? != m.world
        || m.name.is_empty()
        || m.name
            .chars()
            .chain(m.version.chars())
            .any(char::is_control)
    {
        return Err(VERIFY);
    }
    Ok(Some(m))
}

fn read_sum(base: &Path) -> Check<String> {
    let value = small(&base.join("sha256"), 64)?;
    if value.len() != 64 || !value.iter().all(u8::is_ascii_hexdigit) {
        return Err(VERIFY);
    }
    String::from_utf8(value).map_err(|_| VERIFY)
}

pub(super) fn matches_backup(world: &Path, digest: &str, bytes: u64) -> Check<()> {
    let base = world.parent().ok_or(DISK)?;
    real_dir(base)?;
    if read_sum(base)? != digest
        || manifest(base)?.is_some_and(|m| m.sha256 != digest || m.bytes != bytes)
    {
        return Err(VERIFY);
    }
    Ok(())
}

pub(super) fn record(
    plan: &Plan,
    stage: &Path,
    rollback: &mut Staging,
    info: &Info,
    sum: &str,
    bytes: u64,
) -> Check<()> {
    let metadata = Manifest {
        schema: 1,
        world: label(&plan.src)?,
        reason: plan.backup.reason,
        created: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| DISK)?
            .as_millis() as u64,
        name: info.name.clone(),
        version: info.version.clone(),
        bytes,
        sha256: sum.to_owned(),
        note: plan.backup.note.clone(),
    };
    let json = serde_json::to_vec(&Record {
        checksum: checksum(&metadata)?,
        metadata,
    })
    .map_err(|_| DISK)?;
    for (name, body) in [("sha256", sum.as_bytes()), (MANIFEST, json.as_slice())] {
        let path = stage.join(name);
        let mut output = rollback.file(&path)?;
        output
            .write_all(body)
            .and_then(|_| output.sync_all())
            .map_err(|_| DISK)?;
        drop(output);
        if small(&path, 8192)? != body {
            return Err(VERIFY);
        }
    }
    Ok(())
}

// No arbitrary paths through IPC. The archive selector never changes where
// saves live and never moves/relinks an existing backup.
fn store(game: &Path, location: Location, create: bool) -> Check<Option<PathBuf>> {
    let instance = game.parent().ok_or(DISK)?;
    real_dir(instance)?;
    let mut dir = instance.to_owned();
    let mut names = vec!["world-backups"];
    if location == Location::Archive {
        let id = label(instance)?;
        let instances = instance.parent().ok_or(DISK)?;
        if !instances.ends_with("instances")
            || id.len() != 16
            || !id.bytes().all(|v| v.is_ascii_hexdigit())
        {
            return if create {
                Err(INVALID_POLICY)
            } else {
                Ok(None)
            };
        }
        dir = instances.parent().ok_or(DISK)?.to_owned();
        names = vec![
            "world-archives",
            instance.file_name().and_then(|n| n.to_str()).ok_or(LINKS)?,
        ];
    }
    for name in names {
        real_dir(&dir)?;
        if create {
            dir = assets::folder(&dir, name)?;
        } else {
            dir.push(name);
            if !exists(&dir)? {
                return Ok(None);
            }
        }
    }
    real_dir(&dir)?;
    Ok(Some(dir))
}

pub(super) fn locate(game: &Path, key: &str) -> Check<PathBuf> {
    let (location, key) = match key.strip_prefix(ARCHIVE) {
        Some(k) => (Location::Archive, k),
        None => (Location::Instance, key),
    };
    let dir = store(game, location, false)?.ok_or(CHANGED)?;
    for item in fs::read_dir(dir).map_err(|_| DISK)?.take(1001) {
        let base = item.map_err(|_| DISK)?.path();
        if base.file_name().and_then(|v| v.to_str()) == Some(key) {
            label(&base)?;
            let world = base.join("world");
            real_dir(&world)?;
            return Ok(world);
        }
    }
    Err(CHANGED)
}

// Directory-entry metadata is enough for listing and quota checks. Avoid
// opening and hashing every region on every visit to the history page.
pub(super) fn measure(path: &Path) -> Check<u64> {
    fn visit(dir: &Path, depth: usize, remaining: &mut usize) -> Check<u64> {
        if depth > 32 {
            return Err(LIMIT);
        }
        if !regular(dir, true) {
            return Err(LINKS);
        }
        let mut size = 0_u64;
        for item in fs::read_dir(dir).map_err(|_| DISK)? {
            *remaining = remaining.checked_sub(1).ok_or(LIMIT)?;
            let item = item.map_err(|_| DISK)?;
            let meta = item.metadata().map_err(|_| DISK)?;
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(LINKS);
            }
            let bytes = if meta.is_dir() {
                visit(&item.path(), depth + 1, remaining)?
            } else if depth == 0 && item.file_name().eq_ignore_ascii_case("session.lock") {
                0
            } else {
                meta.len()
            };
            size = size.checked_add(bytes).ok_or(LIMIT)?;
        }
        Ok(size)
    }
    real_dir(path)?;
    let mut remaining = 100_001;
    visit(path, 0, &mut remaining)
}

fn entry(base: &Path, location: Location) -> Check<Entry> {
    real_dir(base)?;
    let mut folder = label(base)?;
    if location == Location::Archive {
        folder = format!("{ARCHIVE}{folder}");
    }
    let world = base.join("world");
    real_dir(&world)?;
    let bytes = measure(&world)?;
    let recorded = manifest(base);
    let mut damaged = recorded.is_err();
    let mut data = recorded.ok().flatten();
    let digest = read_sum(base);
    damaged |= digest.is_err();
    let info = describe(&world).unwrap_or_else(|_| {
        damaged = true;
        Info {
            name: data
                .as_ref()
                .map_or_else(|| folder.clone(), |m| m.name.clone()),
            version: data.as_ref().map(|m| m.version.clone()).unwrap_or_default(),
            ..Info::default()
        }
    });
    let (modified, reason, note, source) = if let Some(m) = data.take() {
        damaged |= m.bytes != bytes
            || Some(&m.sha256) != digest.as_ref().ok()
            || info.name != m.name
            || info.version != m.version;
        (m.created, m.reason, m.note, m.world)
    } else {
        let modified = fs::metadata(base)
            .map_err(|_| DISK)?
            .modified()
            .map_err(|_| DISK)?
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        (modified, Reason::Legacy, String::new(), String::new())
    };
    Ok(Entry {
        folder,
        info,
        modified,
        bytes,
        backup: Some(Details {
            world: source,
            reason,
            note,
            location,
            integrity: if damaged { "damaged" } else { "unchecked" },
        }),
    })
}

pub(super) fn catalogue(game: &Path, skipped: &mut usize) -> Check<Vec<Entry>> {
    let mut entries = vec![];
    for location in [Location::Instance, Location::Archive] {
        let Some(dir) = store(game, location, false)? else {
            continue;
        };
        for item in fs::read_dir(dir).map_err(|_| DISK)? {
            if entries.len() + *skipped >= 1000 {
                return Err(LIMIT);
            }
            let path = item.map_err(|_| DISK)?.path();
            match entry(&path, location) {
                Ok(item) => entries.push(item),
                Err(_) => *skipped += 1,
            }
        }
    }
    entries.sort_unstable_by_key(|e| std::cmp::Reverse(e.modified));
    Ok(entries)
}

#[derive(Clone)]
pub(super) struct Capacity {
    policy: Policy,
    by_folder: HashMap<String, u32>,
    legacy_by_name: HashMap<String, u32>,
    used: u64,
    count: usize,
}
impl Capacity {
    pub(super) fn open(game: &Path) -> Check<Self> {
        let mut skipped = 0;
        let rows = catalogue(game, &mut skipped)?;
        if skipped != 0 {
            return Err(OVERFLOW);
        }
        let mut value = Self {
            policy: policy(game)?,
            used: 0,
            count: rows.len(),
            by_folder: HashMap::new(),
            legacy_by_name: HashMap::new(),
        };
        for row in rows {
            value.used = value.used.checked_add(row.bytes).ok_or(OVERFLOW)?;
            let original = row.backup.ok_or(OVERFLOW)?.world;
            if original.is_empty() {
                *value.legacy_by_name.entry(row.info.name).or_default() += 1;
            } else {
                *value.by_folder.entry(original).or_default() += 1;
            }
        }
        Ok(value)
    }
    pub(super) fn reserve(&mut self, folder: &str, name: &str, bytes: u64) -> Check<()> {
        let count = self.by_folder.entry(folder.to_owned()).or_default();
        let used = self.used.checked_add(bytes).ok_or(QUOTA)?;
        if self.count >= 1000
            || used > self.policy.limit_mib * 1_048_576
            || *count + self.legacy_by_name.get(name).copied().unwrap_or_default()
                >= self.policy.keep
        {
            return Err(QUOTA);
        }
        self.count += 1;
        self.used = used;
        *count += 1;
        Ok(())
    }
    pub(super) fn destination(&self, game: &Path) -> Check<PathBuf> {
        store(game, self.policy.location, true)?.ok_or(DISK)
    }
}

pub(super) fn nonce() -> Check<String> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| DISK)?;
    Ok(hex(&random))
}

// The process can be interrupted after staging but before publication.
// Never adopt or delete a path by prefix. Only report plausible remnants.
pub(super) fn unfinished(game: &Path) -> Check<usize> {
    if world_progress().is_some() {
        return Ok(0);
    }
    let parent = game.parent().ok_or(DISK)?;
    real_dir(parent)?;
    let mut count = 0;
    for item in fs::read_dir(parent).map_err(|_| DISK)?.take(4096) {
        let path = item.map_err(|_| DISK)?.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name
            .strip_prefix(".rt-copy-")
            .or_else(|| name.strip_prefix(".rt-removing-"))
            .is_some_and(|s| {
                (12..=32).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_hexdigit())
            })
            && regular(&path, true)
        {
            count += 1;
        }
    }
    Ok(count)
}

// Serialise with imports/restores and keep close protection active, including
// on command cancellation or an early return from one of the batch members.
pub(super) struct Work;
impl Work {
    pub(super) fn begin(ticket: String) -> Check<Self> {
        let mut job = JOB.lock().map_err(|_| DISK)?;
        if job.is_some() {
            return Err(BUSY);
        }
        *job = Some(Progress {
            ticket,
            ..Progress::default()
        });
        Ok(Self)
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        *JOB.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

fn batch(
    game: &Path,
    reason: Reason,
    window: Option<(SystemTime, SystemTime, Option<&str>)>,
) -> Check<usize> {
    real_dir(game)?;
    let dir = game.join("saves");
    if !exists(&dir)? {
        return Ok(0);
    }
    real_dir(&dir)?;
    let mut sources = vec![];
    for (index, item) in fs::read_dir(&dir).map_err(|_| DISK)?.enumerate() {
        if index >= 1000 {
            return Err(LIMIT);
        }
        let path = item.map_err(|_| DISK)?.path();
        if regular(&path, false) {
            continue;
        }
        real_dir(&path)?;
        let folder = label(&path)?;
        let level = path.join("level.dat");
        if !exists(&level)? {
            if exists(&path.join("level.dat_old"))?
                || exists(&path.join("region"))?
                || exists(&path.join("dimensions"))?
            {
                return Err("世界的 level.dat 缺失，无法完成备份，请先检查存档。");
            }
            continue;
        }
        if let Some((start, end, confirmed)) = window {
            let time = source(&level)?
                .metadata()
                .and_then(|m| m.modified())
                .map_err(|_| DISK)?;
            if Some(folder.as_str()) != confirmed && !(start..=end).contains(&time) {
                continue;
            }
        }
        sources.push(path);
    }
    if sources.is_empty() {
        return Ok(0);
    }
    let _job = Work::begin(nonce()?)?;
    let mut budget = Capacity::open(game)?;
    // Preflight the whole set before publishing any member. The actual copy
    // still rechecks the fingerprint, quota and free space for every world.
    let mut check = budget.clone();
    let mut needed = 64 * 1024 * 1024_u64;
    let mut plans = Vec::with_capacity(sources.len());
    for src in sources {
        let (mut plan, preview) = prepare(game, String::new(), Action::Backup, src)?;
        check.reserve(&label(&plan.src)?, &preview.info.name, preview.total)?;
        needed = needed.checked_add(preview.total).ok_or(QUOTA)?;
        if needed > preview.available {
            return Err("磁盘空间不足，无法为所有世界备份并保留额外的 64 MiB。");
        }
        plan.backup.reason = reason;
        plans.push(plan);
    }
    for plan in &plans {
        execute_locked(game, plan, Some(&mut budget))?;
    }
    Ok(plans.len())
}

// All three callers already hold a profile lease. Never take a second lease,
// which would make a successful game exit look like a backup failure.
pub(crate) fn before_mod_update(game: &Path) -> Check<()> {
    batch(game, Reason::Mods, None).map(|_| ())
}
pub(crate) fn before_upgrade(game: &Path) -> Check<()> {
    batch(game, Reason::Upgrade, None).map(|_| ())
}
pub(crate) fn after_exit(
    game: &Path,
    code: i32,
    started: SystemTime,
    ended: SystemTime,
    confirmed: Option<&str>,
    on_start: impl FnOnce(),
) -> Option<String> {
    if code != 0 {
        return None;
    }
    let run = || -> Check<usize> {
        if !policy(game)?.on_exit {
            return Ok(0);
        }
        on_start();
        if ended < started {
            return Err(CHANGED);
        }
        batch(game, Reason::Exit, Some((started, ended, confirmed)))
    };
    match run() {
        Ok(0) => None,
        Ok(n) => Some(format!("已备份 {n} 个本次游玩的世界。")),
        Err(e) => Some(format!(
            "自动备份未完成。{e} 请在「存档与备份」检查本次记录。"
        )),
    }
}

async fn with_backup<T: Send + 'static>(
    id: String,
    key: String,
    op: impl FnOnce(&Path, &Path) -> Check<T> + Send + 'static,
) -> Check<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let game = game_dir(&id)?;
        let _work = Work::begin(nonce()?)?;
        let _lease = profiles::lease(&game)?;
        let world = locate(&game, &key)?;
        op(&game, &world)
    })
    .await
    .map_err(|_| DISK)?
}

#[tauri::command]
pub async fn verify_backup(id: String, key: String) -> Check<()> {
    with_backup(id, key, maintenance::verify).await
}

#[tauri::command]
pub async fn export_backup(id: String, key: String) -> Check<String> {
    with_backup(id, key, maintenance::export).await
}

#[tauri::command]
pub async fn delete_backup(id: String, key: String, confirmed: bool, modified: u64) -> Check<()> {
    with_backup(id, key, move |game, world| {
        maintenance::remove(game, world, confirmed, modified)
    })
    .await
}

#[cfg(test)]
mod tests;
