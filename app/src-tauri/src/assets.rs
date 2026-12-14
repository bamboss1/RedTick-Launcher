//! Shared content-addressed resource and client transfers. No URLs or paths from IPC.
#[path = "download_state.rs"]
mod download_state;
mod mirror;
use crate::library::regular;
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::{
    borrow::Borrow,
    collections::BTreeMap,
    fs,
    io::{Read, Seek, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Mutex,
    },
    thread,
    time::Duration,
};

type Check<T> = Result<T, &'static str>;
const DISK: &str = "独立目录不可用，请检查文件权限、磁盘空间或目录链接。";
const NETWORK: &str = "下载中断或来源暂不可用。请检查网络后重试，已校验的文件可复用。";
const CORRUPT: &str = "下载文件不完整或哈希校验失败。已保留原文件，请检查网络后重试。";
const FULL: &str = "独立目录所在磁盘空间不足。请释放空间后重试，已校验的文件可复用。";
const INDEX: &str =
    "https://piston-meta.mojang.com/v1/packages/01550f5f67c1c7235a2b6659661e3442854c49fa/32.json";
const INDEX_HASH: &str = "735a9ab1efc0d43cfc83b15fb132e084ed39e85460cddd1c9c29b42062825f25";
const STOP: &str = "已暂停";
static PAUSE: AtomicBool = AtomicBool::new(false);
static IN_FLIGHT: AtomicU64 = AtomicU64::new(0);
#[cfg(test)]
pub(crate) static JOB_TEST: Mutex<()> = Mutex::new(());
static PROGRESS: Mutex<Progress> = Mutex::new(Progress {
    version: "",
    phase: "idle",
    total: 0,
    done: 0,
    bytes: 0,
    downloaded: 0,
    receiving: 0,
    remaining: None,
    processing: false,
    message: "",
});

#[derive(Clone, Copy, Serialize, Debug)]
pub struct Progress {
    version: &'static str,
    phase: &'static str,
    total: usize,
    done: usize,
    bytes: u64,
    downloaded: u64,
    receiving: u64,
    // Includes still-unchecked cache entries. Never present it as network bytes.
    remaining: Option<u64>,
    processing: bool,
    message: &'static str,
}
fn progress() -> std::sync::MutexGuard<'static, Progress> {
    PROGRESS.lock().unwrap_or_else(|err| err.into_inner())
}

pub(crate) fn paused() -> bool {
    PAUSE.load(Ordering::Relaxed)
}
fn disk_error(e: std::io::Error) -> &'static str {
    if matches!(e.raw_os_error(), Some(39 | 112)) || e.kind() == std::io::ErrorKind::StorageFull {
        FULL
    } else {
        DISK
    }
}
#[derive(Deserialize)]
struct Index {
    objects: BTreeMap<String, Object>,
}
#[derive(Deserialize)]
struct Object {
    hash: String,
    size: u64,
}
#[derive(Deserialize)]
struct Pin {
    version: String,
    path: String,
    hash: String,
}
pub(crate) struct Item {
    pub file: PathBuf,
    pub url: String,
    pub hash: String,
    pub size: Option<u64>,
}

pub(crate) fn existing_lab_root() -> Check<PathBuf> {
    crate::layout::root()
}
pub fn lab_root() -> Check<PathBuf> {
    crate::layout::root()
}
// Only probe for known names. Never read the contents of another launcher's
// configuration, and fail closed when a path cannot be inspected safely.
pub(crate) fn foreign_game(dir: &Path) -> Check<bool> {
    let exists = |name: &str| -> Check<bool> {
        match fs::symlink_metadata(dir.join(name)) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(DISK),
        }
    };
    Ok(exists("PCL2.exe")?
        || exists("Plain Craft Launcher 2.exe")?
        || exists("PCL.exe")?
        || exists("launcher_profiles.json")?
        || (exists("PCL")? && (!regular(&dir.join("PCL"), true) || exists("PCL/Setup.ini")?))
        || (exists("versions")? && exists("libraries")?))
}
pub(crate) fn independent(parent: &Path) -> Check<()> {
    crate::worlds::real_dir(parent)?;
    if parent
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(DISK);
    }
    // Resolve DOS short names before inspecting ancestor names. Reparse
    // points were already rejected along the original path by real_dir().
    let resolved = fs::canonicalize(parent).map_err(|_| DISK)?;
    for ancestor in resolved.ancestors() {
        let name = ancestor
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if !regular(ancestor, true)
            || matches!(
                name.as_str(),
                ".minecraft" | "pcl2" | "pcl" | "plain craft launcher 2"
            )
            // A launcher installed in a drive root does not own that entire drive.
            || ((ancestor.parent().is_some() || ancestor==resolved) && foreign_game(ancestor)?)
        {
            return Err("请将 RedTick Launcher 放在独立目录，远离原有游戏和启动器文件。");
        }
    }
    Ok(())
}
pub(crate) fn isolated_tools(parent: &Path) -> Check<PathBuf> {
    independent(parent)?;
    let tools = parent.join(".tools");
    if !regular(&tools, true) {
        return Err(DISK);
    }
    Ok(tools)
}
pub fn folder(root: &Path, name: &str) -> Check<PathBuf> {
    let dir = root.join(name);
    if let Err(e) = fs::create_dir(&dir) {
        if e.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(disk_error(e));
        }
    }
    if !regular(&dir, true) {
        return Err(DISK);
    }
    Ok(dir)
}
fn stage(path: &Path) -> Check<(PathBuf, fs::File)> {
    match fs::symlink_metadata(path) {
        Ok(_) if crate::worlds::single_file(path) => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        _ => return Err(DISK),
    }
    let mut key = [0; 12];
    getrandom::fill(&mut key).map_err(|_| DISK)?;
    let tmp = path.with_file_name(format!(".rt-{}.part", crate::lab::hex(&key)));
    let output = fs::File::options()
        .create_new(true)
        .read(true)
        .write(true)
        .share_mode(0)
        .open(&tmp)
        .map_err(disk_error)?;
    Ok((tmp, output))
}

pub fn atomic_write(path: &Path, data: &[u8]) -> Check<()> {
    crate::worlds::real_dir(path.parent().ok_or(DISK)?)?;
    write_staged(path, data, true)
}

fn write_staged(path: &Path, data: &[u8], durable: bool) -> Check<()> {
    let (tmp, mut output) = stage(path)?;
    let result = output.write_all(data).and_then(|_| {
        // Configs, manifests and journals are small and must be durable before
        // replacement. Regenerable game objects are rehashed before each use.
        if durable {
            output.sync_all()?;
            output.rewind()?;
            let mut buf = [0; 32768];
            for expected in data.chunks(buf.len()) {
                let actual = &mut buf[..expected.len()];
                output.read_exact(actual)?;
                if actual != expected {
                    return Err(std::io::ErrorKind::InvalidData.into());
                }
            }
        }
        if output.metadata()?.len() != data.len() as u64 || !crate::worlds::single_handle(&output) {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        Ok(())
    });
    drop(output);
    if let Err(e) = result.and_then(|_| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(disk_error(e));
    }
    Ok(())
}

/// A missing primary with a backup is not a first run. Do not recreate a
/// default catalogue over data the user may still be able to recover.
pub(crate) fn has_config(path: &Path, invalid: &'static str) -> Check<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            match fs::symlink_metadata(path.with_extension("json.bak")) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
                _ => Err(invalid),
            }
        }
        _ => Err(invalid),
    }
}

/// Called under the matching configuration lock after validating both states.
/// Only replace the primary after the previous, known-good state is durable.
pub(crate) fn save_config(path: &Path, prev: &[u8], next: &[u8]) -> Check<()> {
    if prev == next && crate::worlds::single_file(path) {
        return Ok(());
    }
    atomic_write(&path.with_extension("json.bak"), prev)?;
    atomic_write(path, next)
}

pub(crate) fn hash_ok(data: &[u8], hash: &str) -> bool {
    match hash.len() {
        40 => crate::lab::hex(&Sha1::digest(data)) == hash,
        64 => crate::lab::hex(&Sha256::digest(data)) == hash,
        128 => crate::lab::hex(&sha2::Sha512::digest(data)) == hash,
        _ => false,
    }
}
pub fn cached(file: &Path, hash: &str, size: Option<u64>) -> bool {
    let Ok(f) = crate::worlds::source(file) else {
        return false;
    };
    let limit = size.unwrap_or(16 * 1024 * 1024);
    // Keep peak memory small while checking several large client JARs in parallel.
    if size.is_some_and(|n| n >= 1024 * 1024) {
        return match hash.len() {
            40 => stream_hash::<Sha1>(f, limit, hash),
            64 => stream_hash::<Sha256>(f, limit, hash),
            128 => stream_hash::<sha2::Sha512>(f, limit, hash),
            _ => false,
        };
    }
    let mut data = Vec::new();
    f.take(limit + 1).read_to_end(&mut data).is_ok()
        && data.len() as u64 <= limit
        && size.is_none_or(|s| s == data.len() as u64)
        && hash_ok(&data, hash)
}

fn stream_hash<D: Digest>(file: fs::File, limit: u64, hash: &str) -> bool {
    verify_stream::<D>(file, limit, hash, &mut [0; 32768])
}
fn verify_stream<D: Digest>(file: fs::File, limit: u64, hash: &str, buffer: &mut [u8]) -> bool {
    let Some(max) = limit.checked_add(1) else {
        return false;
    };
    let mut input = file.take(max);
    let mut digest = D::new();
    loop {
        match input.read(buffer) {
            Ok(0) => return input.limit() == 1 && crate::lab::hex(&digest.finalize()) == hash,
            Ok(n) => digest.update(&buffer[..n]),
            Err(_) => return false,
        }
    }
}

/// Stream large Mojang files to a fresh sibling. Only a complete verified file can replace
/// a cached file. Body errors are retryable, local storage errors and pause stop the job.
fn stream_file(item: &Item, size: u64, mut input: impl Read) -> Check<Option<u64>> {
    let (tmp, mut out) = stage(&item.file)?;
    let mut received = 0;
    let result = (|| -> Check<Option<u64>> {
        let mut hash = Sha1::new();
        let mut buf = [0; 32768];
        loop {
            if PAUSE.load(Ordering::Relaxed) {
                return Err(STOP);
            }
            let Ok(n) = input.read(&mut buf) else {
                return Ok(None);
            };
            if n == 0 {
                break;
            }
            if received + n as u64 > size {
                return Ok(None);
            }
            out.write_all(&buf[..n]).map_err(disk_error)?;
            hash.update(&buf[..n]);
            received += n as u64;
            IN_FLIGHT.fetch_add(n as u64, Ordering::Relaxed);
        }
        if received != size || crate::lab::hex(&hash.finalize()) != item.hash {
            return Ok(None);
        }
        if PAUSE.load(Ordering::Relaxed) {
            return Err(STOP);
        }
        out.sync_all().map_err(disk_error)?;
        Ok(Some(received))
    })();
    drop(out);
    IN_FLIGHT.fetch_sub(received, Ordering::Relaxed);
    if matches!(result, Ok(Some(_))) {
        if let Err(e) = fs::rename(&tmp, &item.file) {
            let _ = fs::remove_file(&tmp);
            return Err(disk_error(e));
        }
        return result;
    }
    let _ = fs::remove_file(&tmp);
    result
}

// Allow large files to keep progressing on a slow link. A stalled read still
// times out promptly. API queries and authentication retain their own budgets.
pub(crate) fn file_timeout(size: u64) -> Duration {
    Duration::from_secs(120 + size.div_ceil(8192).min(7080))
}
pub(crate) fn download(
    http: &ureq::Agent,
    url: &str,
    size: u64,
) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    http.get(url)
        .config()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .timeout_global(Some(file_timeout(size)))
        .build()
        .call()
}

pub(crate) fn fetch(item: &Item, http: &ureq::Agent) -> Check<u64> {
    if cached(&item.file, &item.hash, item.size) {
        return Ok(0);
    }
    if paused() {
        return Err(STOP);
    }
    if item
        .url
        .starts_with("https://maven.neoforged.net/releases/")
        || item.url.starts_with("https://maven.minecraftforge.net/")
    {
        return crate::forge::fetch_neo(item);
    }
    let mut failure = NETWORK;
    for attempt in 0..=crate::preferences::retries() {
        if PAUSE.load(Ordering::Relaxed) {
            return Err(STOP);
        }
        if attempt > 0 {
            for _ in 0..5 * attempt {
                thread::sleep(Duration::from_millis(100));
                if PAUSE.load(Ordering::Relaxed) {
                    return Err(STOP);
                }
            }
        }
        let limit = item.size.unwrap_or(16 * 1024 * 1024);
        failure = NETWORK;
        let Ok(mut response) = download(http, &item.url, limit) else {
            continue;
        };
        if response.status().as_u16() != 200 {
            continue;
        }
        let mut input = response.body_mut().as_reader().take(limit + 1);
        if item.hash.len() == 40 && item.size.is_some() && limit >= 1024 * 1024 {
            if let Some(bytes) = stream_file(item, limit, input)? {
                return Ok(bytes);
            }
            failure = CORRUPT;
            continue;
        }
        let mut bytes = Vec::with_capacity(item.size.unwrap_or(0) as usize);
        let mut buf = [0; 32768];
        let read_ok = loop {
            if PAUSE.load(Ordering::Relaxed) {
                return Err(STOP);
            }
            match input.read(&mut buf) {
                Ok(0) => break true,
                Ok(n) => bytes.extend_from_slice(&buf[..n]),
                Err(_) => break false,
            }
        };
        if !read_ok {
            continue;
        }
        if bytes.len() as u64 > limit
            || item.size.is_some_and(|s| s != bytes.len() as u64)
            || !hash_ok(&bytes, &item.hash)
        {
            failure = CORRUPT;
            continue;
        }
        write_staged(&item.file, &bytes, false)?;
        return Ok(bytes.len() as u64);
    }
    if failure == NETWORK && mirror::enabled() {
        if let Some(count) = mirror::fallback(item)? {
            return Ok(count);
        }
    }
    Err(failure)
}

fn pins() -> Vec<Pin> {
    serde_json::from_str(include_str!("fabric-pins.json")).expect("embedded Fabric lock")
}

pub fn fabric_files(root: &Path, version: &str) -> Check<Vec<PathBuf>> {
    let dir = root.join("fabric");
    if !regular(&dir, true) {
        return Err("请先在下载管理中准备 Fabric 文件。");
    }
    let mut out = Vec::new();
    for pin in pins().iter().filter(|p| p.version == version) {
        let path = dir.join(format!("{}.jar", pin.hash));
        if !cached(&path, &pin.hash, None) {
            return Err("Fabric 文件缺失或损坏，请在下载管理中校验并修复。");
        }
        out.push(path);
    }
    if out.len() != 7 {
        return Err("不支持此 Fabric 版本。");
    }
    Ok(out)
}

pub fn http() -> ureq::Agent {
    // Use the ring provider on the project's MSVC toolchain.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(120)))
        .user_agent(concat!("RedTick/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}
fn transfer(root: &Path) -> Check<()> {
    let http = http();
    let assets = folder(root, "assets")?;
    let index = Item {
        file: folder(&assets, "indexes")?.join("32.json"),
        url: INDEX.into(),
        hash: INDEX_HASH.into(),
        size: Some(586566),
    };
    transfer_with(root, index, vec![], &http, 0, None)
}

// None is reserved for an explicit full repair or the legacy sync command.
// A vanilla install never needs a Fabric directory or a third-party request.
fn loader_jobs(root: &Path, loader: Option<crate::profiles::Loader>) -> Check<Vec<Item>> {
    if loader.is_some_and(|choice| choice.version().is_none()) {
        return Ok(Vec::new());
    }
    let version = loader.and_then(|value| value.version());
    let fabric = folder(root, "fabric")?;
    let mut seen = std::collections::HashSet::new();
    let mut jobs = Vec::new();
    for pin in pins() {
        if version.is_some_and(|wanted| wanted != pin.version) || !seen.insert(pin.hash.clone()) {
            continue;
        }
        jobs.push(Item {
            file: fabric.join(format!("{}.jar", pin.hash)),
            url: format!("https://maven.fabricmc.net/{}", pin.path),
            hash: pin.hash,
            size: None,
        });
    }
    if version.is_some() && jobs.len() != 7 {
        return Err("此 Fabric 版本的文件清单不完整，已停止安装。");
    }
    Ok(jobs)
}

pub(crate) fn transfer_with(
    root: &Path,
    index: Item,
    mut jobs: Vec<Item>,
    http: &ureq::Agent,
    manifest_bytes: u64,
    loader: Option<crate::profiles::Loader>,
) -> Check<()> {
    let assets = folder(root, "assets")?;
    folder(&assets, "indexes")?;
    let transferred = fetch(&index, http)? + manifest_bytes;
    let parsed = read_index(&index)?;
    let objects = folder(&assets, "objects")?;
    jobs.extend(loader_jobs(root, loader)?);
    let mut subdirs = BTreeMap::new();
    // Logical names can share one file. Only one worker may write each hash.
    for obj in unique_objects(parsed)? {
        let prefix = &obj.hash[..2];
        if !subdirs.contains_key(prefix) {
            subdirs.insert(prefix.to_string(), folder(&objects, prefix)?);
        }
        jobs.push(Item {
            file: subdirs[prefix].join(&obj.hash),
            url: format!(
                "https://resources.download.minecraft.net/{prefix}/{}",
                obj.hash
            ),
            hash: obj.hash,
            size: Some(obj.size),
        });
    }
    transfer_batch(&jobs, http, transferred)
}

pub(crate) fn processing() {
    let mut state = progress();
    state.processing = true;
    state.done = 0;
    state.total = 0;
    state.remaining = None;
}

/// A separate dependency batch uses the same concurrency, retry and hash rules.
/// CPU transformations after the batch have no measurable byte denominator.
pub(crate) fn loader_files(jobs: &[&Item], http: &ureq::Agent) -> Check<()> {
    processing();
    transfer_batch(jobs, http, 0)?;
    processing();
    Ok(())
}

fn transfer_batch<T: Borrow<Item> + Sync>(
    jobs: &[T],
    http: &ureq::Agent,
    transferred: u64,
) -> Check<()> {
    let outstanding = AtomicU64::new(jobs.iter().filter_map(|item| item.borrow().size).sum());
    let unknown = AtomicUsize::new(
        jobs.iter()
            .map(Borrow::borrow)
            .filter(|item| item.size.is_none())
            .count(),
    );
    let remaining =
        || (unknown.load(Ordering::Relaxed) == 0).then(|| outstanding.load(Ordering::Relaxed));
    {
        let mut state = progress();
        state.total = jobs.len();
        state.done = 0;
        state.downloaded += transferred;
        state.remaining = remaining();
    }
    let next = AtomicUsize::new(0);
    let failure = Mutex::new(None);
    let worker = || {
        while !PAUSE.load(Ordering::Relaxed)
            && failure.lock().unwrap_or_else(|e| e.into_inner()).is_none()
        {
            let Some(item) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else {
                break;
            };
            let item = item.borrow();
            match fetch(item, http) {
                Ok(n) => {
                    let bytes = item
                        .size
                        .unwrap_or_else(|| fs::metadata(&item.file).map(|m| m.len()).unwrap_or(0));
                    let mut state = progress();
                    if let Some(size) = item.size {
                        outstanding.fetch_sub(size, Ordering::Relaxed);
                    } else {
                        unknown.fetch_sub(1, Ordering::Relaxed);
                    }
                    state.remaining = remaining();
                    state.done += 1;
                    state.downloaded += n;
                    state.bytes += bytes;
                }
                Err(reason) => {
                    failure
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .get_or_insert(reason);
                    break;
                }
            }
        }
    };
    thread::scope(|scope| {
        // Reuse the blocking caller and degrade to fewer workers if the OS
        // cannot create another thread on a memory-constrained machine.
        for _ in 1..crate::preferences::parallelism().min(jobs.len()) {
            if thread::Builder::new().spawn_scoped(scope, worker).is_err() {
                break;
            }
        }
        worker();
    });
    if let Some(reason) = failure.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(reason);
    }
    if paused() || progress().done != jobs.len() {
        return Err(STOP);
    }
    Ok(())
}

fn read_index(index: &Item) -> Check<Index> {
    let expected = index.size.ok_or(DISK)?;
    if !regular(&index.file, false) || expected > 4 * 1024 * 1024 {
        return Err("缺少游戏资源索引，请到版本安装页校验修复。");
    }
    let mut data = Vec::new();
    fs::File::open(&index.file)
        .map_err(|_| DISK)?
        .take(expected + 1)
        .read_to_end(&mut data)
        .map_err(|_| DISK)?;
    if data.len() as u64 != expected || !hash_ok(&data, &index.hash) {
        return Err("官方索引校验失败。");
    }
    let parsed: Index = serde_json::from_slice(&data).map_err(|_| "无法读取资源索引。")?;
    if parsed.objects.is_empty()
        || parsed.objects.values().any(|obj| {
            obj.hash.len() != 40
                || !obj.hash.bytes().all(|b| b.is_ascii_hexdigit())
                || obj.size > 64 * 1024 * 1024
        })
    {
        return Err("资源索引格式异常。");
    }
    Ok(parsed)
}

// Serialize verification batches only. Progress readers never wait for file I/O.
static VERIFY_RUN: Mutex<()> = Mutex::new(());
static VERIFIED: Mutex<(usize, usize)> = Mutex::new((0, 0));
const NOT_READY: &str = "游戏资源未就绪，请重新校验此版本。";

fn verification_counts() -> std::sync::MutexGuard<'static, (usize, usize)> {
    VERIFIED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Successfully verified objects and total unique objects. Idle is (0, 0).
pub(crate) fn verification_progress() -> (usize, usize) {
    *verification_counts()
}

struct ResetVerification;
impl Drop for ResetVerification {
    fn drop(&mut self) {
        *verification_counts() = (0, 0);
    }
}

fn unique_objects(index: Index) -> Check<Vec<Object>> {
    // Consume the index so neither logical names nor duplicate paths stay in memory.
    let mut jobs: Vec<_> = index.objects.into_values().collect();
    for job in &mut jobs {
        job.hash.make_ascii_lowercase();
    }
    jobs.sort_unstable_by(|a, b| a.hash.cmp(&b.hash));
    if jobs
        .windows(2)
        .any(|p| p[0].hash == p[1].hash && p[0].size != p[1].size)
    {
        return Err("资源索引中同一文件的大小不一致，请重新校验此版本。");
    }
    jobs.dedup_by(|a, b| a.hash == b.hash);
    Ok(jobs)
}

/// Launch only with a matching index and the corresponding independent object cache.
pub(crate) fn verify_resources(root: &Path, index: &Item) -> Check<()> {
    let _run = VERIFY_RUN.lock().unwrap_or_else(|e| e.into_inner());
    verify_batch(root, index)
}

fn verify_batch(root: &Path, index: &Item) -> Check<()> {
    let _reset = ResetVerification;
    let assets = root.join("assets");
    let objects = assets.join("objects");
    if !regular(&assets, true)
        || !regular(&assets.join("indexes"), true)
        || !regular(&objects, true)
    {
        return Err("缺少游戏资源，请先安装或校验版本。");
    }
    let jobs = unique_objects(read_index(index)?)?;
    *verification_counts() = (0, jobs.len());
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let verify = || {
        // Sorted jobs make each worker visit a prefix only once. Each stream
        // checks exact length and SHA-1 with a fixed 32 KiB buffer.
        let mut previous = "";
        let mut dir = PathBuf::new();
        let mut buffer = [0; 32768];
        while !failed.load(Ordering::Acquire) {
            let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else {
                break;
            };
            let prefix = &job.hash[..2];
            if prefix != previous {
                dir = objects.join(prefix);
                if !regular(&dir, true) {
                    failed.store(true, Ordering::Release);
                    break;
                }
                previous = prefix;
            }
            let file = dir.join(&job.hash);
            if !crate::worlds::source(&file)
                .is_ok_and(|f| verify_stream::<Sha1>(f, job.size, &job.hash, &mut buffer))
            {
                failed.store(true, Ordering::Release);
                break;
            }
            verification_counts().0 += 1;
        }
    };
    thread::scope(|scope| {
        // Include the calling blocking thread and degrade gracefully if a new worker cannot start.
        for _ in 1..jobs.len().min(6) {
            if thread::Builder::new().spawn_scoped(scope, verify).is_err() {
                break;
            }
        }
        verify();
    });
    if failed.load(Ordering::Acquire) || verification_progress().0 != jobs.len() {
        return Err(NOT_READY);
    }
    Ok(())
}

#[tauri::command]
pub fn asset_mirror(enabled: Option<bool>) -> Check<mirror::State> {
    if let Some(value) = enabled {
        // Serialize changes with begin_for. A running transfer keeps its source policy.
        let state = progress();
        if state.phase == "running" {
            return Err("请等游戏文件下载完成或暂停后再更改来源。");
        }
        mirror::set(value);
    }
    Ok(mirror::snapshot())
}

#[tauri::command]
pub fn resource_status() -> Progress {
    let mut snapshot = *progress();
    snapshot.receiving = IN_FLIGHT.load(Ordering::Relaxed);
    snapshot
}

#[tauri::command]
pub fn pause_resources() {
    if progress().phase == "running" {
        PAUSE.store(true, Ordering::Relaxed);
    }
}

fn begin() -> Check<()> {
    begin_for("")
}

const DAMAGED_CHECKPOINT: &str =
    "上次任务记录无法读取，未自动恢复。请检查游戏目录下的 resource-job.json 和文件权限。";

// Only the shared, hash-checked game cache is recoverable. Never persist
// account information, instance identifiers or untrusted download URLs here.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    schema: u8,
    version: String,
    active: bool,
}

fn interrupted(root: &Path) -> Check<Option<String>> {
    let path = root.join("resource-job.json");
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.len() <= 256 => (),
        _ => return Err(DAMAGED_CHECKPOINT),
    }
    let file = crate::worlds::source(&path).map_err(|_| DAMAGED_CHECKPOINT)?;
    let job: Checkpoint =
        serde_json::from_reader(file.take(257)).map_err(|_| DAMAGED_CHECKPOINT)?;
    if job.schema != 1 || !(job.version.is_empty() || crate::versions::supported(&job.version)) {
        return Err(DAMAGED_CHECKPOINT);
    }
    Ok(job.active.then_some(job.version))
}

fn checkpoint(root: &Path, version: &str, active: bool) -> Check<()> {
    // Reject foreign, linked or future-format records without replacing them.
    interrupted(root)?;
    let job = Checkpoint {
        schema: 1,
        version: version.into(),
        active,
    };
    atomic_write(
        &root.join("resource-job.json"),
        &serde_json::to_vec(&job).map_err(|_| DAMAGED_CHECKPOINT)?,
    )
}

fn track_transfer(version: &str, active: bool) {
    if let Ok(root) = crate::layout::root() {
        if checkpoint(&root, version, active).is_err() {
            // Failure of this optional hint must not block a verified repair.
            crate::journal::event("WARN RESOURCE_CHECKPOINT");
        }
    }
}

#[tauri::command]
pub async fn interrupted_resources() -> Check<Option<String>> {
    tauri::async_runtime::spawn_blocking(|| interrupted(&existing_lab_root()?))
        .await
        .map_err(|_| DAMAGED_CHECKPOINT)?
}

#[tauri::command]
pub async fn download_tasks() -> Check<Vec<download_state::Record>> {
    tauri::async_runtime::spawn_blocking(download_state::list)
        .await
        .map_err(|_| "暂时无法读取下载任务。")?
}

#[tauri::command]
pub async fn forget_download(key: String) -> Check<()> {
    tauri::async_runtime::spawn_blocking(move || download_state::forget(&key))
        .await
        .map_err(|_| "暂时无法移除任务记录。")?
}

#[tauri::command]
pub async fn interrupt_download(
    id: Option<String>,
    version: String,
    loader: Option<crate::profiles::Loader>,
    cancel: bool,
) -> Check<()> {
    tauri::async_runtime::spawn_blocking(move || {
        {
            let state = progress();
            if state.phase != "running" || state.version != version {
                return Err("当前下载任务已结束或目标已改变。");
            }
            download_state::interrupt(id.as_deref(), &version, loader, cancel)?;
        }
        // Never take the pack lock while holding the progress or ledger lock.
        if let Some(id) = id {
            crate::packs::cancel_pack(id);
        }
        Ok(())
    })
    .await
    .map_err(|_| "暂时无法停止任务，请稍后重试。")?
}

pub(crate) fn begin_repair(
    version: &'static str,
    loader: Option<crate::profiles::Loader>,
) -> Check<()> {
    begin_job(
        version,
        Some(download_state::Record::repair(version, loader)),
    )
}

pub(crate) fn begin_install(
    version: &'static str,
    profile: &crate::profiles::Instance,
    pack: bool,
) -> Check<()> {
    crate::profiles::validate(profile)?;
    if profile.version != version || profile.archived {
        return Err("安装目标已改变，请重新选择实例。");
    }
    begin_job(
        version,
        Some(download_state::Record::installation(profile, pack)),
    )
}

pub(crate) fn begin_for(version: &'static str) -> Check<()> {
    begin_job(version, None)
}

fn begin_job(version: &'static str, record: Option<download_state::Record>) -> Check<()> {
    let mut state = progress();
    if state.phase == "running" {
        return Err("已有校验任务正在运行。");
    }
    if let Some(record) = record {
        download_state::begin(record)?;
    } else {
        track_transfer(version, true);
    }
    PAUSE.store(false, Ordering::Relaxed);
    *state = Progress {
        version,
        phase: "running",
        total: 0,
        done: 0,
        bytes: 0,
        downloaded: 0,
        receiving: 0,
        remaining: None,
        processing: false,
        message: "",
    };
    drop(state);
    crate::journal::event("INFO RESOURCE_START");
    Ok(())
}

pub(crate) fn finish(result: Check<()>) -> Progress {
    let mut state = progress();
    if let Some((phase, message, full_repair)) = download_state::finish(result) {
        state.phase = phase;
        state.message = message;
        if full_repair
            && result.is_ok()
            && existing_lab_root()
                .and_then(|p| interrupted(&p))
                .is_ok_and(|v| v.as_deref() == Some(state.version))
        {
            track_transfer(state.version, false);
        }
    } else {
        state.phase = match result {
            Ok(()) => "complete",
            Err(STOP) => "paused",
            Err(_) => "failed",
        };
        state.message = result.err().unwrap_or("");
        track_transfer(state.version, false);
    }
    let snapshot = *state;
    drop(state);
    crate::journal::event(match snapshot.phase {
        "complete" => "INFO RESOURCE_COMPLETE",
        "paused" => "INFO RESOURCE_PAUSED",
        "cancelled" => "INFO RESOURCE_CANCELLED",
        _ => "ERROR RESOURCE_FAILED",
    });
    snapshot
}
#[tauri::command]
pub async fn sync_resources() -> Result<Progress, String> {
    begin()?;
    let result = tauri::async_runtime::spawn_blocking(|| transfer(&lab_root()?))
        .await
        .unwrap_or(Err("检查中断，请重试。"));
    Ok(finish(result))
}

#[cfg(test)]
pub(crate) fn seed_for_test(source: &Path, dest: &Path) -> Check<()> {
    // Copy just the 26.2 content-addressed cache. Never visit instance or profile data.
    let plan = crate::versions::plan(source, "26.2")?;
    verify_resources(source, &plan.index)?;
    for jar in plan.jars {
        if !regular(&jar.file, false) {
            return Err(DISK);
        }
        fs::copy(&jar.file, dest.join(jar.file.file_name().ok_or(DISK)?)).map_err(|_| DISK)?;
    }
    let fabric = folder(dest, "fabric")?;
    for version in ["0.19.3", "0.20.1"] {
        for jar in fabric_files(source, version)? {
            let file = fabric.join(jar.file_name().ok_or(DISK)?);
            if !file.exists() {
                fs::copy(&jar, file).map_err(|_| DISK)?;
            }
        }
    }
    let assets = folder(dest, "assets")?;
    let objects = folder(&assets, "objects")?;
    let indexes = folder(&assets, "indexes")?;
    fs::copy(&plan.index.file, indexes.join("32.json")).map_err(|_| DISK)?;
    for obj in read_index(&plan.index)?.objects.into_values() {
        let prefix = &obj.hash[..2];
        let target = folder(&objects, prefix)?.join(&obj.hash);
        if !target.exists() {
            fs::copy(
                source.join("assets/objects").join(prefix).join(&obj.hash),
                target,
            )
            .map_err(|_| DISK)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loader_tasks_match_only_the_required_files() {
        use crate::profiles::Loader;
        use std::collections::HashSet;
        let root = std::env::temp_dir().join(format!("rt-loaders-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for loader in [Loader::Vanilla, Loader::Forge, Loader::NeoForge] {
            assert!(loader_jobs(&root, Some(loader)).unwrap().is_empty());
        }
        assert!(!root.join("fabric").exists());
        let files = |loader| {
            let jobs = loader_jobs(&root, loader).unwrap();
            let count = jobs.len();
            let hashes = jobs.into_iter().map(|j| j.hash).collect::<HashSet<_>>();
            assert_eq!(hashes.len(), count);
            hashes
        };
        let mut union = HashSet::new();
        for loader in [Loader::Fabric193, Loader::Fabric201] {
            let hashes = files(Some(loader));
            assert_eq!(hashes.len(), 7);
            for pin in pins()
                .iter()
                .filter(|p| Some(p.version.as_str()) == loader.version())
            {
                assert!(hashes.contains(&pin.hash));
            }
            union.extend(hashes);
        }
        assert_eq!(files(None), union);
        fs::remove_dir(root.join("fabric")).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn interrupted_transfer_offers_only_a_validated_version() {
        let root = std::env::temp_dir().join(format!("rt-checkpoint-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        assert_eq!(interrupted(&root), Ok(None));
        checkpoint(&root, "26.4", true).unwrap();
        assert_eq!(interrupted(&root), Ok(Some("26.4".into())));
        checkpoint(&root, "26.4", false).unwrap();
        assert_eq!(interrupted(&root), Ok(None));
        let file = root.join("resource-job.json");
        for damaged in [
            r#"{"schema":1,"version":"../unsafe","active":true}"#,
            r#"{"schema":2,"version":"26.4","active":true}"#,
            r#"{"schema":1,"version":"26.4","active":true,"instance":"other"}"#,
            "{",
        ] {
            fs::write(&file, damaged).unwrap();
            assert_eq!(interrupted(&root), Err(DAMAGED_CHECKPOINT));
            assert_eq!(checkpoint(&root, "26.4", true), Err(DAMAGED_CHECKPOINT));
            assert_eq!(fs::read_to_string(&file).unwrap(), damaged);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn dropped_connection_and_duplicate_task_never_publish_partial_files() {
        struct Lost;
        impl Read for Lost {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::ConnectionReset.into())
            }
        }
        let _guard = JOB_TEST.lock().unwrap();
        let root = std::env::temp_dir().join(format!("rt-drop-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let bytes = vec![0xab; 1_048_576];
        let item = Item {
            file: root.join("client.jar"),
            size: Some(bytes.len() as u64),
            url: String::new(),
            hash: crate::lab::hex(&Sha1::digest(&bytes)),
        };
        begin_for("26.4").unwrap();
        assert!(begin_for("26.2").is_err());
        assert_eq!(resource_status().version, "26.4");
        assert_eq!(
            stream_file(&item, bytes.len() as u64, bytes[..131_072].chain(Lost)),
            Ok(None)
        );
        assert_eq!(resource_status().receiving, 0);
        assert!(fs::read_dir(&root).unwrap().next().is_none());
        assert_eq!(finish(Err(NETWORK)).phase, "failed");
        begin_for("26.4").unwrap();
        assert_eq!(
            stream_file(&item, bytes.len() as u64, &bytes[..]),
            Ok(item.size)
        );
        assert_eq!(finish(Ok(())).phase, "complete");
        assert_eq!(fetch(&item, &http()), Ok(0));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn slow_transfers_get_a_bounded_size_budget() {
        assert_eq!(file_timeout(0).as_secs(), 120);
        assert!(file_timeout(2_574_552).as_secs() > 2_574_552 / 14_195);
        assert!(file_timeout(40_573_975) > file_timeout(2_574_552));
        assert_eq!(file_timeout(u64::MAX).as_secs(), 7200);
    }
    #[test]
    fn cached_batches_track_remaining_bytes_without_counting_cache_hits_as_network() {
        let _guard = JOB_TEST.lock().unwrap();
        let root = std::env::temp_dir().join(format!("rt-batches-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let payload = b"verified";
        let item = Item {
            file: root.join("file"),
            url: String::new(),
            size: Some(payload.len() as u64),
            hash: crate::lab::hex(&Sha1::digest(payload)),
        };
        fs::write(&item.file, payload).unwrap();
        let agent = http();
        begin_for("26.2").unwrap();
        transfer_batch(&[&item], &agent, 5).unwrap();
        let p = resource_status();
        assert_eq!(
            (p.done, p.total, p.remaining, p.downloaded, p.bytes),
            (1, 1, Some(0), 5, payload.len() as u64)
        );
        loader_files(&[&item], &agent).unwrap();
        let p = resource_status();
        assert!(p.processing);
        assert_eq!((p.total, p.downloaded, p.remaining), (0, 5, None));
        pause_resources();
        assert_eq!(transfer_batch(&[&item], &agent, 0), Err(STOP));
        assert_eq!(resource_status().remaining, item.size);
        finish(Err(STOP));
        fs::remove_file(&item.file).unwrap();
        fs::remove_dir(&root).unwrap();
    }
    #[test]
    fn verification_deduplicates_and_rejects_conflicting_sizes() {
        let index = |size| Index {
            objects: [
                (
                    "a".into(),
                    Object {
                        hash: "ab".repeat(20),
                        size: 3,
                    },
                ),
                (
                    "b".into(),
                    Object {
                        hash: "AB".repeat(20),
                        size,
                    },
                ),
                (
                    "c".into(),
                    Object {
                        hash: "cd".repeat(20),
                        size: 4,
                    },
                ),
            ]
            .into_iter()
            .collect(),
        };
        assert_eq!(unique_objects(index(3)).unwrap().len(), 2);
        assert!(unique_objects(index(4)).is_err());
    }

    #[test]
    fn verification_checks_every_file_and_resets_progress() {
        // Hold the same lock as production while observing the idle state.
        let _run = VERIFY_RUN.lock().unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("rt-verify-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let assets = folder(&root, "assets").unwrap();
        let objects = folder(&assets, "objects").unwrap();
        let mut entries = serde_json::Map::new();
        let mut files = vec![];
        for n in 0..24u8 {
            let data = vec![n; 32769];
            let hash = crate::lab::hex(&Sha1::digest(&data));
            let file = folder(&objects, &hash[..2]).unwrap().join(&hash);
            fs::write(&file, &data).unwrap();
            files.push(file);
            entries.insert(
                n.to_string(),
                serde_json::json!({"hash":hash,"size":data.len()}),
            );
        }
        let data = serde_json::to_vec(&serde_json::json!({"objects":entries})).unwrap();
        let index = Item {
            file: folder(&assets, "indexes").unwrap().join("test.json"),
            url: String::new(),
            hash: crate::lab::hex(&Sha1::digest(&data)),
            size: Some(data.len() as u64),
        };
        fs::write(&index.file, data).unwrap();
        assert_eq!(verify_batch(&root, &index), Ok(()));
        assert_eq!(verification_progress(), (0, 0));
        fs::write(&files[7], vec![0u8; 32769]).unwrap();
        assert_eq!(verify_batch(&root, &index), Err(NOT_READY));
        assert_eq!(verification_progress(), (0, 0));
        fs::remove_file(&files[7]).unwrap();
        assert_eq!(verify_batch(&root, &index), Err(NOT_READY));
        assert_eq!(verification_progress(), (0, 0));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "Refetches a single damaged asset index inside an isolated fixture"]
    fn pause_and_repair() {
        let _lock = JOB_TEST.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("redtick-repair-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let item = Item {
            file: dir.join("32.json"),
            url: INDEX.into(),
            hash: INDEX_HASH.into(),
            size: Some(586566),
        };
        fs::write(&item.file, b"incomplete").unwrap();
        let agent = http();
        begin().unwrap();
        assert!(begin().is_err());
        pause_resources();
        let paused = fetch(&item, &agent);
        assert_eq!(paused, Err(STOP));
        assert_eq!(finish(paused.map(|_| ())).phase, "paused");
        assert_eq!(fs::read(&item.file).unwrap(), b"incomplete");
        begin().unwrap();
        assert_eq!(fetch(&item, &agent), Ok(586566));
        assert_eq!(fetch(&item, &agent), Ok(0));
        assert_eq!(finish(Ok(())).phase, "complete");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn streamed_repair_never_replaces_original_on_failure() {
        let _lock = JOB_TEST.lock().unwrap();
        let root = std::env::temp_dir().join(format!("redtick-stream-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let body = vec![0x61; 1024 * 1024 + 1];
        let size = body.len() as u64;
        let item = Item {
            file: root.join("client.jar"),
            url: String::new(),
            size: Some(size),
            hash: crate::lab::hex(&Sha1::digest(&body)),
        };
        fs::write(&item.file, b"original").unwrap();
        begin().unwrap();
        assert_eq!(stream_file(&item, size, &body[..32]), Ok(None));
        assert_eq!(stream_file(&item, size - 1, &body[..]), Ok(None));
        assert_eq!(
            stream_file(&item, size, &vec![0x62; body.len()][..]),
            Ok(None)
        );
        pause_resources();
        assert_eq!(stream_file(&item, size, &body[..]), Err(STOP));
        finish(Err(STOP));
        assert_eq!(fs::read(&item.file).unwrap(), b"original");
        assert_eq!(resource_status().receiving, 0);
        begin().unwrap();
        assert_eq!(stream_file(&item, size, &body[..]), Ok(Some(size)));
        finish(Ok(()));
        assert!(cached(&item.file, &item.hash, item.size));
        fs::remove_file(item.file).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn pinned_file_tests() {
        assert!(hash_ok(b"abc", "a9993e364706816aba3e25717850c26c9cd0d89d"));
        assert!(!hash_ok(b"abc", "a9993e364706816aba3e25717850c26c9cd0d89e"));
        for pin in pins() {
            assert_eq!(pin.hash.len(), 64);
            assert!(!pin.path.contains(".."));
        }
    }
    #[test]
    fn isolated_roots_and_streamed_hashes() {
        let root = std::env::temp_dir().join(format!("rt-root-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let tools = folder(&root, ".tools").unwrap();
        assert_eq!(isolated_tools(&root).unwrap(), tools);
        for name in ["PCL2", ".minecraft", "PCL"] {
            let other = folder(&root, name).unwrap();
            folder(&other, ".tools").unwrap();
            assert!(isolated_tools(&other).is_err());
        }
        let file = root.join("asset.bin");
        let bytes = vec![1; 1_048_576];
        fs::write(&file, &bytes).unwrap();
        for h in [
            crate::lab::hex(&Sha256::digest(&bytes)),
            crate::lab::hex(&sha2::Sha512::digest(&bytes)),
        ] {
            assert!(cached(&file, &h, Some(1_048_576)));
            assert!(!cached(&file, &h, Some(1_048_577)));
        }
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    #[ignore = "Downloads only pinned official resources to the RedTick lab"]
    fn official_assets() {
        assert!(std::env::var_os("REDTICK_TEST_SEED").is_some());
        let _lock = JOB_TEST.lock().unwrap();
        let lab = crate::test_tools().join("redtick-lab");
        begin().unwrap();
        let status = finish(transfer(&lab));
        println!("{status:?}");
        assert_eq!(status.phase, "complete");
        assert_eq!(status.done, 5068);
        for v in ["0.19.3", "0.20.1"] {
            assert_eq!(fabric_files(&lab, v).unwrap().len(), 7);
        }
    }
}
