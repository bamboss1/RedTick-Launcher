//! Only native selections or existing entries of the chosen RedTick instance can
//! be sources. A copy is published only after verification, never over an entry.
use crate::market::datapack;
use crate::{assets, lab::hex, library::regular, profiles};
pub mod history;
pub(crate) use history::{before_mod_update, before_upgrade};
pub mod map_zip;
pub mod schematics;
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetFileInformationByHandle, MoveFileW, BY_HANDLE_FILE_INFORMATION,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
};

type Check<T> = Result<T, &'static str>;
const INVALID: &str = "请选择含有效 level.dat 的单个 Java 版世界文件夹。";
const DISK: &str = "文件不可用，请检查磁盘空间和权限，并先退出游戏。";
const LINKS: &str = "检测到链接、非本地路径或不安全的文件名，已停止。";
const CHANGED: &str = "存档有变化或被占用，请退出游戏并重新选择。";
const UNKNOWN: &str = "含非常规世界文件或敏感文件名。为避免遗漏数据，已停止整份复制。";
const VERIFY: &str = "副本或备份校验失败，未加入存档列表。";
const EXPIRED: &str = "预览已失效，请重新选择。";
const BUSY: &str = "已有存档任务进行中，请稍后重试。";
const CANCEL: &str = "已取消，原文件保持不变。";
const LIMIT: &str = "目录层级、文件数或存档体积超过安全上限。";
const SCHEMATIC: &str = "请选择有效的 .litematic 投影文件。";

// Check the opened handle too, including hard links which are not reparse points.
// No write access, no exclusive sharing, and no lock files in the source tree.
pub(crate) fn source(path: &Path) -> Check<File> {
    if !regular(path, false) {
        return Err(LINKS);
    }
    let f = File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| DISK)?;
    if !single_handle(&f) {
        return Err(LINKS);
    }
    Ok(f)
}

fn regular_identity(links: u32, attributes: u32) -> bool {
    links == 1 && attributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) == 0
}

// Callers must open with FILE_FLAG_OPEN_REPARSE_POINT. Inspect the actual
// handle to cover a replacement between checking the path and opening it.
pub(crate) fn single_handle(f: &File) -> bool {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: f remains alive for the call and info is writable.
    let ok = unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) };
    ok != 0 && regular_identity(info.nNumberOfLinks, info.dwFileAttributes)
}

pub(crate) fn single_file(path: &Path) -> bool {
    source(path).is_ok()
}

pub(crate) fn real_dir(path: &Path) -> Check<()> {
    use std::path::{Component, Prefix};
    if !path.is_absolute()
        || !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)))
    {
        return Err(LINKS);
    }
    for dir in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if !regular(dir, true) {
            return Err(LINKS);
        }
    }
    Ok(())
}
pub(crate) fn disjoint(a: &Path, b: &Path) -> Check<()> {
    let clean = |p: &Path| -> Check<PathBuf> {
        Ok(PathBuf::from(
            fs::canonicalize(p)
                .map_err(|_| DISK)?
                .to_str()
                .ok_or(LINKS)?
                .to_lowercase(),
        ))
    };
    let (a, b) = (clean(a)?, clean(b)?);
    if a.starts_with(&b) || b.starts_with(&a) {
        return Err("来源和目标目录不能重叠。");
    }
    Ok(())
}
fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}
pub(crate) fn room(p: &Path) -> Check<u64> {
    let mut bytes = 0;
    // SAFETY: the path is NUL-terminated and the two unused output pointers are optional.
    if unsafe {
        GetDiskFreeSpaceExW(
            wide(p).as_ptr(),
            &mut bytes,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(DISK);
    }
    Ok(bytes)
}
pub(crate) fn publish(from: &Path, to: &Path) -> Check<()> {
    // Some Windows programs briefly hold a handle without FILE_SHARE_DELETE.
    // Only retry access/sharing errors. MoveFileW never replaces a destination.
    let message = "无法保存副本。请检查文件占用、路径长度和重名文件，原文件未覆盖。";
    let (source_name, target_name) = (wide(from), wide(to));
    for wait in [0, 40, 100, 200, 400, 800] {
        if wait != 0 {
            std::thread::sleep(std::time::Duration::from_millis(wait));
            advance(0)?;
        }
        real_dir(from.parent().ok_or(DISK)?)?;
        real_dir(to.parent().ok_or(DISK)?)?;
        if !(regular(from, true) || single_file(from)) || fs::symlink_metadata(to).is_ok() {
            return Err(message);
        }
        // SAFETY: both UTF-16 buffers are terminated and outlive the call.
        if unsafe { MoveFileW(source_name.as_ptr(), target_name.as_ptr()) } != 0 {
            return Ok(());
        }
        let code = std::io::Error::last_os_error().raw_os_error();
        if !matches!(code, Some(5 | 32 | 33)) {
            return Err(message);
        }
    }
    Err(message)
}
pub(crate) fn label(path: &Path) -> Check<String> {
    let n = path.file_name().and_then(|s| s.to_str()).ok_or(LINKS)?;
    let stem = n.split('.').next().unwrap_or("").trim_end().to_uppercase();
    if n.is_empty()
        || n.ends_with([' ', '.'])
        || n.contains([':', '/', '\\'])
        || n.chars().any(char::is_control)
        || matches!(
            stem.as_str(),
            "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
        )
        || (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.chars().count() == 4
    {
        return Err(LINKS);
    }
    Ok(n.to_owned())
}

#[derive(Default, Debug, Serialize)]
struct Info {
    name: String,
    version: String,
    played: u64,
    #[serde(skip)]
    data_version: Option<u32>,
}

// Bounded NBT reader. Extract display metadata without materialising
// player records, region data or other compounds.
struct Nbt<'a>(&'a [u8]);
impl<'a> Nbt<'a> {
    fn take(&mut self, n: usize) -> Check<&'a [u8]> {
        let (item, rest) = self.0.split_at_checked(n).ok_or(INVALID)?;
        self.0 = rest;
        Ok(item)
    }
    fn fixed<const N: usize>(&mut self) -> Check<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| INVALID)
    }
    fn string(&mut self) -> Check<&'a [u8]> {
        let n = u16::from_be_bytes(self.fixed()?) as usize;
        self.take(n)
    }
    fn count(&mut self) -> Check<usize> {
        let n = u32::from_be_bytes(self.fixed()?) as usize;
        (n <= self.0.len()).then_some(n).ok_or(INVALID)
    }
    fn parse(&mut self, tag: u8, depth: u8, scope: &str, info: &mut Info) -> Check<()> {
        if depth > 64 {
            return Err(INVALID);
        }
        match tag {
            1..=6 => {
                self.take([0, 1, 2, 4, 8, 4, 8][tag as usize])?;
            }
            7 | 11 | 12 => {
                let n = self.count()?;
                self.take(
                    n * match tag {
                        7 => 1,
                        11 => 4,
                        _ => 8,
                    },
                )?;
            }
            8 => {
                self.string()?;
            }
            9 => {
                let kind = self.take(1)?[0];
                for _ in 0..self.count()? {
                    self.parse(kind, depth + 1, "", info)?
                }
            }
            10 => loop {
                let kind = self.take(1)?[0];
                if kind == 0 {
                    break;
                }
                let key = self.string()?;
                let text = |s: &[u8]| {
                    String::from_utf8_lossy(s)
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(128)
                        .collect::<String>()
                };
                match (scope, key, kind) {
                    ("root", b"Data", 10) => self.parse(10, depth + 1, "data", info)?,
                    ("data", b"Version", 10) => self.parse(10, depth + 1, "version", info)?,
                    ("data", b"LevelName", 8) => info.name = text(self.string()?),
                    ("data", b"DataVersion", 3) => {
                        info.data_version = Some(u32::from_be_bytes(self.fixed()?))
                    }
                    ("data", b"LastPlayed", 4) => {
                        info.played = u64::from_be_bytes(self.fixed()?).min(8_640_000_000_000_000)
                    }
                    ("version", b"Name", 8) => info.version = text(self.string()?),
                    _ => self.parse(kind, depth + 1, "", info)?,
                }
            },
            _ => return Err(INVALID),
        }
        Ok(())
    }
}
fn describe(dir: &Path) -> Check<Info> {
    let dat = dir.join("level.dat");
    if !regular(&dat, false) {
        return Err(INVALID);
    }
    let info = metadata_nbt(source(&dat)?, "root", 8 * 1024 * 1024)?;
    if info.name.is_empty() {
        return Err(INVALID);
    }
    Ok(info)
}

/// Both status favicons and world icons are untrusted. Require the Minecraft
/// dimensions, discard metadata, and pass only freshly encoded pixels to HTML.
pub(crate) fn icon_png(bytes: &[u8]) -> Option<String> {
    use base64::prelude::{Engine as _, BASE64_STANDARD};
    if bytes.len() > 65536 || bytes.get(16..24)? != [0, 0, 0, 64, 0, 0, 0, 64] {
        return None;
    }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_limits(png::Limits { bytes: 512 * 1024 });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    if (info.width, info.height) != (64, 64) || info.animation_control.is_some() {
        return None;
    }
    let mut pixels = [0u8; 64 * 64 * 4];
    let frame = reader.next_frame(&mut pixels).ok()?;
    reader.finish().ok()?;
    let mut encoded = Vec::new();
    let mut encoder = png::Encoder::new(&mut encoded, 64, 64);
    encoder.set_color(frame.color_type);
    encoder.set_depth(frame.bit_depth);
    encoder
        .write_header()
        .ok()?
        .write_image_data(&pixels[..frame.buffer_size()])
        .ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        BASE64_STANDARD.encode(encoded)
    ))
}

fn icon(dir: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    source(&dir.join("icon.png"))
        .ok()?
        .take(65537)
        .read_to_end(&mut bytes)
        .ok()?;
    icon_png(&bytes)
}

#[derive(Serialize)]
pub(crate) struct Target {
    pub folder: String,
    name: String,
    version: String,
    icon: Option<String>,
    reason: Option<&'static str>,
    played: u64,
}

const LOST: &str = "所选世界已移走、损坏或不可读取。请刷新列表或关闭直达后普通启动。";
fn direct_ready(
    dir: &Path,
    key: &str,
    info: &Info,
    version: &str,
    data_version: Option<u32>,
) -> Check<()> {
    if key.starts_with(['-', '@'])
        || key.trim() != key
        || key
            .chars()
            .any(|c| matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    {
        return Err("世界目录名不适合安全直达，请普通启动。");
    }
    if match (info.data_version, data_version) {
        (Some(found), Some(expected)) => found != expected,
        _ => info.version != version,
    } {
        return Err("存档版本与实例不匹配或版本未知。请先备份并在主菜单确认。");
    }
    let lock = dir.join("session.lock");
    match fs::symlink_metadata(&lock) {
        Ok(_) => {
            source(&lock)?.read(&mut [0]).map_err(|_| CHANGED)?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        _ => return Err(CHANGED),
    }
    Ok(())
}

// No paths from IPC or client JSON. Resolve only an exact UTF-8 folder name
// against direct children actually present under this instance's saves.
fn find_world(game: &Path, key: &str) -> Check<(PathBuf, Info)> {
    let saves = game.join("saves");
    real_dir(&saves).map_err(|_| LOST)?;
    for entry in fs::read_dir(&saves).map_err(|_| LOST)? {
        let path = entry.map_err(|_| LOST)?.path();
        if path.file_name().and_then(|s| s.to_str()) == Some(key) {
            let item = row(&path, Action::Import).map_err(|_| LOST)?;
            return Ok((path, item.info));
        }
    }
    Err(LOST)
}
pub(crate) fn direct_world(
    game: &Path,
    key: &str,
    version: &str,
    data_version: Option<u32>,
) -> Check<()> {
    let (dir, info) = find_world(game, key)?;
    direct_ready(&dir, key, &info, version, data_version)
}
pub(crate) fn world_exists(game: &Path, key: &str) -> bool {
    find_world(game, key).is_ok()
}

/// Read existing instances only, without provisioning even a first-run profile.
fn existing_game(id: &str) -> Check<PathBuf> {
    let root = assets::existing_lab_root()?;
    let profile = profiles::selected(&root, id)?;
    profiles::validate(&profile)?;
    let game = root.join("instances").join(profile.id).join("game");
    real_dir(&game)?;
    Ok(game)
}

#[tauri::command]
pub async fn world_size(id: String, key: String) -> Check<u64> {
    tauri::async_runtime::spawn_blocking(move || {
        let (dir, _) = find_world(&existing_game(&id)?, &key)?;
        history::measure(&dir)
    })
    .await
    .map_err(|_| DISK)?
}

pub(crate) fn targets(game: &Path, version: &str, data_version: Option<u32>) -> Check<Vec<Target>> {
    let saves = game.join("saves");
    if matches!(fs::symlink_metadata(&saves),Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
        return Ok(vec![]);
    }
    real_dir(&saves)?;
    let mut out = Vec::new();
    let mut budget = 4 * 1024 * 1024;
    for (n, entry) in fs::read_dir(&saves).map_err(|_| DISK)?.enumerate() {
        if n >= 1000 {
            return Err(LIMIT);
        }
        let path = entry.map_err(|_| DISK)?.path();
        let Ok(Entry { folder, info, .. }) = row(&path, Action::Import) else {
            continue;
        };
        let reason = direct_ready(&path, &folder, &info, version, data_version).err();
        let image = (budget > 0).then(|| icon(&path)).flatten();
        budget = usize::saturating_sub(budget, image.as_ref().map_or(0, String::len));
        out.push(Target {
            folder,
            name: info.name,
            version: info.version,
            icon: image,
            reason,
            played: info.played,
        });
    }
    out.sort_by(|a, b| {
        b.played
            .cmp(&a.played)
            .then_with(|| a.folder.cmp(&b.folder))
    });
    Ok(out)
}

fn metadata_nbt(f: File, scope: &str, cap: u64) -> Check<Info> {
    if f.metadata().map_err(|_| DISK)?.len() > cap {
        return Err(LIMIT);
    }
    decode_nbt(f, scope, cap)
}
fn decode_nbt(f: impl Read, scope: &str, cap: u64) -> Check<Info> {
    let mut bytes = Vec::new();
    GzDecoder::new(f)
        .take(cap + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    let mut nbt = Nbt(&bytes);
    if bytes.len() as u64 > cap {
        return Err(LIMIT);
    }
    if nbt.take(1)? != [10] {
        return Err(INVALID);
    }
    nbt.string()?;
    let mut info = Info::default();
    nbt.parse(10, 0, scope, &mut info)?;
    if !nbt.0.is_empty() {
        return Err(INVALID);
    }
    Ok(info)
}

#[derive(Copy, Clone, PartialEq, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Import,
    Backup,
    Restore,
    Schematic,
    #[serde(skip)]
    Datapack,
}
impl Action {
    fn destination(self, game: &Path) -> Check<PathBuf> {
        match self {
            Self::Backup => Ok(game.parent().ok_or(DISK)?.join("world-backups")),
            Self::Schematic => Ok(game.join("schematics")),
            _ => Ok(game.join("saves")),
        }
    }
}

#[derive(Serialize)]
struct Entry {
    folder: String,
    info: Info,
    modified: u64,
    bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    backup: Option<history::Details>,
}
#[derive(Serialize, Default)]
pub struct Library {
    worlds: Vec<Entry>,
    backups: Vec<Entry>,
    skipped: usize,
    policy: history::Policy,
    #[serde(rename = "policyError")]
    policy_error: Option<&'static str>,
    interrupted: usize,
}
fn row(p: &Path, kind: Action) -> Check<Entry> {
    let folder = label(p)?;
    let info = match kind {
        Action::Schematic
            if p.extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("litematic"))
                && single_file(p) =>
        {
            Info::default()
        }
        Action::Schematic => return Err(SCHEMATIC),
        Action::Backup
            if regular(p, true)
                && single_file(&p.join("sha256"))
                && regular(&p.join("world"), true) =>
        {
            describe(&p.join("world"))?
        }
        Action::Backup => return Err(INVALID),
        _ if regular(p, true) => describe(p)?,
        _ => return Err(INVALID),
    };
    let meta = fs::metadata(p).map_err(|_| DISK)?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64);
    Ok(Entry {
        folder,
        info,
        modified,
        bytes: meta.len(),
        backup: None,
    })
}
fn list(game: &Path) -> Check<Library> {
    let policy = history::policy(game);
    let mut result = Library {
        interrupted: history::unfinished(game)?,
        policy_error: policy.as_ref().err().copied(),
        policy: policy.unwrap_or_default(),
        ..Library::default()
    };
    result.backups = history::catalogue(game, &mut result.skipped)?;
    // Schematics have their own catalogue, errors and item budget.
    let dir = Action::Import.destination(game)?;
    if !dir.try_exists().map_err(|_| DISK)? {
        return Ok(result);
    }
    real_dir(&dir)?;
    for item in fs::read_dir(dir).map_err(|_| DISK)?.take(1001) {
        let path = item.map_err(|_| DISK)?.path();
        if result.worlds.len() + result.skipped >= 1000 {
            return Err(LIMIT);
        }
        let entry = row(&path, Action::Import).and_then(|mut world| {
            world.bytes = history::measure(&path)?;
            Ok(world)
        });
        match entry {
            Ok(world) => result.worlds.push(world),
            Err(_) => result.skipped += 1,
        }
    }
    result.worlds.sort_unstable_by_key(|r| {
        std::cmp::Reverse(if r.info.played > 0 {
            r.info.played
        } else {
            r.modified
        })
    });
    Ok(result)
}

fn game_dir(id: &str) -> Check<PathBuf> {
    let root = assets::lab_root()?;
    real_dir(&root)?;
    let dir = profiles::directory(&root, &profiles::selected(&root, id)?)?;
    real_dir(&dir)?;
    Ok(dir)
}
#[tauri::command]
pub async fn list_worlds(id: String) -> Check<Library> {
    tauri::async_runtime::spawn_blocking(move || list(&game_dir(&id)?))
        .await
        .map_err(|_| DISK)?
}

// The layout covers vanilla before and after the 26.1 players/dimensions move.
// Fail closed on unfamiliar mod data instead of silently creating a partial copy.
fn supported(path: &Path, directory: bool) -> bool {
    let Some(value) = path.to_str() else {
        return false;
    };
    let name = value.replace('\\', "/").to_lowercase();
    let mut parts = name.split('/');
    let Some(first) = parts.next() else {
        return false;
    };
    if name.split('/').any(|s| {
        s.starts_with('.')
            || [
                "account",
                "authlib",
                "oauth",
                "profile.json",
                "token",
                "password",
                "credential",
                "secret",
                "launcher_",
                "login",
                "servers.dat",
                "cookie",
                "sessionid",
            ]
            .iter()
            .any(|x| s.contains(x))
    }) {
        return false;
    }
    if parts.next().is_none() && !directory {
        return matches!(
            first,
            "level.dat" | "level.dat_old" | "icon.png" | "resources.zip" | "uid.dat"
        );
    }
    if !matches!(
        first,
        "region"
            | "entities"
            | "poi"
            | "data"
            | "dimensions"
            | "dim-1"
            | "dim1"
            | "players"
            | "playerdata"
            | "stats"
            | "advancements"
            | "datapacks"
            | "generated"
            | "structures"
    ) {
        return false;
    }
    if directory {
        return true;
    }
    let ext = name.rsplit('.').next().unwrap_or("");
    match first {
        "datapacks" => matches!(
            ext,
            "zip" | "png" | "mcmeta" | "mcfunction" | "nbt" | "json" | "txt" | "md"
        ),
        "stats" | "advancements" => ext == "json",
        "region" | "entities" | "poi" => matches!(ext, "mca" | "mcc" | "mcr"),
        _ => matches!(
            ext,
            "dat" | "dat_old" | "nbt" | "json" | "mca" | "mcc" | "mcr"
        ),
    }
}

#[derive(Default, Debug, PartialEq)]
struct Snapshot {
    // None denotes a directory. Each file has length and last modification time.
    items: Vec<(PathBuf, Option<(u64, SystemTime)>)>,
    total: u64,
    files: usize,
    packs: bool,
    schematic_digest: Option<[u8; 32]>,
}
impl Snapshot {
    fn add(&mut self, root: &Path, rel: PathBuf, depth: usize) -> Check<()> {
        let dir = root.join(&rel);
        if depth > 32 || self.items.len() > 100_000 {
            return Err(LIMIT);
        }
        if !regular(&dir, true) {
            return Err(LINKS);
        }
        for item in fs::read_dir(&dir).map_err(|_| DISK)? {
            if self.items.len() >= 100_000 {
                return Err(LIMIT);
            }
            let p = item.map_err(|_| DISK)?.path();
            let name = label(&p)?;
            if depth == 0 && name.eq_ignore_ascii_case("session.lock") {
                // Read-only probe: Windows rejects a read across an active exclusive lock.
                source(&p)?.read(&mut [0]).map_err(|_| CHANGED)?;
                continue;
            }
            let next = rel.join(name);
            let is_dir = regular(&p, true);
            if !supported(&next, is_dir) {
                return Err(UNKNOWN);
            }
            if is_dir {
                self.items.push((next.clone(), None));
                self.add(root, next, depth + 1)?;
            } else {
                if next
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .starts_with("datapacks\\")
                {
                    self.packs = true;
                }
                self.file(next, &p)?;
            }
        }
        Ok(())
    }
    fn file(&mut self, rel: PathBuf, p: &Path) -> Check<()> {
        let meta = source(p)?.metadata().map_err(|_| DISK)?;
        let n = meta.len();
        self.total = self
            .total
            .checked_add(n)
            .filter(|n| *n <= 1024 * 1024 * 1024 * 1024)
            .ok_or(LIMIT)?;
        self.files += 1;
        self.items
            .push((rel, Some((n, meta.modified().map_err(|_| DISK)?))));
        Ok(())
    }
    fn stamp(&self) -> String {
        let mut hash = Sha256::new();
        if let Some(value) = self.schematic_digest {
            hash.update(value);
        }
        for (name, size) in &self.items {
            hash.update(format!("{name:?}\n{size:?}\n"))
        }
        hex(&hash.finalize())
    }
}

fn inspect(game: &Path, src: &Path, action: Action) -> Check<(Snapshot, Info)> {
    real_dir(game)?;
    let instance = game.parent().ok_or(DISK)?;
    if action == Action::Schematic {
        real_dir(src.parent().ok_or(LINKS)?)?;
        if !regular(src, false) {
            return Err(LINKS);
        }
    } else {
        real_dir(src)?;
    }
    if matches!(action, Action::Import | Action::Schematic) {
        disjoint(src, instance)?;
    }
    let mut snap = Snapshot::default();
    let info = if action == Action::Schematic {
        if !src
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("litematic"))
        {
            return Err(SCHEMATIC);
        }
        let (detail, digest) = schematics::read(src)?;
        snap.schematic_digest = Some(digest);
        snap.file(PathBuf::new(), src)?;
        Info {
            name: label(src)?,
            version: format!("格式 v{}", detail.version),
            ..Info::default()
        }
    } else {
        let info = describe(src)?;
        snap.add(src, PathBuf::new(), 0)?;
        snap.items.sort_unstable();
        info
    };
    Ok((snap, info))
}

// Match a listing entry exactly. Never join a string supplied by the WebView.
fn local_source(game: &Path, action: Action, key: &str) -> Check<PathBuf> {
    match action {
        Action::Backup => Ok(find_world(game, key)?.0),
        Action::Restore => history::locate(game, key),
        _ => Err(INVALID),
    }
}

struct Plan {
    backup: history::Request,
    addon: Option<datapack::Record>,
    id: String,
    ticket: String,
    action: Action,
    at: Instant,
    src: PathBuf,
    snapshot: String,
    target: String,
}
static PENDING: Mutex<Option<Plan>> = Mutex::new(None);
#[derive(Serialize)]
pub struct Preview {
    ticket: String,
    info: Info,
    total: u64,
    files: usize,
    packs: bool,
    available: u64,
    target: String,
}
fn prepare(game: &Path, id: String, action: Action, src: PathBuf) -> Check<(Plan, Preview)> {
    let (snap, info) = inspect(game, &src, action)?;
    schematics::reject_duplicate(game, &snap)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| DISK)?
        .as_nanos();
    let prefix = if action == Action::Schematic {
        src.file_stem().and_then(|s| s.to_str()).ok_or(SCHEMATIC)?
    } else {
        &info.name
    };
    let prefix = prefix
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .take(36)
        .collect::<String>();
    let (tag, suffix) = match action {
        Action::Import => ("导入", ""),
        Action::Restore => ("恢复", ""),
        Action::Backup => ("备份", ""),
        Action::Schematic => ("投影", ".litematic"),
        Action::Datapack => ("数据包副本", ""),
    };
    let ticket = history::nonce()?;
    let unique = if action == Action::Backup {
        format!("-{}", &ticket[..8])
    } else {
        String::new()
    };
    let target = format!(
        "{}-{tag}-{}{unique}{suffix}",
        prefix.trim(),
        stamp / 1_000_000
    );
    let preview = Preview {
        ticket: ticket.clone(),
        info,
        total: snap.total,
        files: snap.files,
        packs: snap.packs,
        available: room(game)?,
        target: target.clone(),
    };
    Ok((
        Plan {
            backup: history::Request::default(),
            addon: None,
            id,
            ticket,
            action,
            at: Instant::now(),
            src,
            snapshot: snap.stamp(),
            target,
        },
        preview,
    ))
}

#[tauri::command]
pub async fn plan_datapack_copy(id: String, key: String, world: String) -> Check<Preview> {
    tauri::async_runtime::spawn_blocking(move || {
        let game = game_dir(&id)?;
        let profile = profiles::selected(&assets::lab_root()?, &id)?;
        let src = local_source(&game, Action::Backup, &world)?;
        let (r, _) = datapack::checked(&game, &key)?;
        let (mut plan, mut preview) = prepare(&game, id, Action::Datapack, src)?;
        if profile.version != r.game || preview.info.version != r.game {
            return Err("世界、实例和数据包的游戏版本必须一致。");
        }
        preview.total += r.size;
        preview.files += 1;
        preview.packs = true;
        plan.addon = Some(r);
        *PENDING.lock().map_err(|_| DISK)? = Some(plan);
        Ok(preview)
    })
    .await
    .map_err(|_| DISK)?
}

#[tauri::command]
pub async fn plan_world_copy(
    id: String,
    action: Action,
    key: Option<String>,
) -> Check<Option<Preview>> {
    let choice = match action {
        Action::Import => {
            rfd::AsyncFileDialog::new()
                .set_title("选择包含 level.dat 的单个世界目录")
                .pick_folder()
                .await
        }
        Action::Schematic => {
            rfd::AsyncFileDialog::new()
                .set_title("选择 Litematica 投影文件")
                .add_filter("Litematica", &["litematic"])
                .pick_file()
                .await
        }
        _ => None,
    };
    tauri::async_runtime::spawn_blocking(move || {
        let game = game_dir(&id)?;
        let src = match (choice, action) {
            (Some(p), _) => p.path().to_owned(),
            (None, Action::Import | Action::Schematic) => return Ok(None),
            _ => local_source(&game, action, key.as_deref().ok_or(CHANGED)?)?,
        };
        let (plan, preview) = prepare(&game, id, action, src)?;
        *PENDING.lock().map_err(|_| DISK)? = Some(plan);
        Ok(Some(preview))
    })
    .await
    .map_err(|_| DISK)?
}

#[derive(Serialize, Default, Clone)]
pub struct Progress {
    done: u64,
    total: u64,
    ticket: String,
    cancel: bool,
}
static JOB: Mutex<Option<Progress>> = Mutex::new(None);
#[tauri::command]
pub fn world_progress() -> Option<Progress> {
    JOB.lock().ok()?.clone()
}
#[tauri::command]
pub fn cancel_world_copy(ticket: String) {
    if let Ok(mut guard) = JOB.lock() {
        if let Some(task) = guard.as_mut().filter(|t| t.ticket == ticket) {
            task.cancel = true
        }
    }
}
fn advance(n: u64) -> Check<()> {
    let mut progress = JOB.lock().map_err(|_| DISK)?;
    if let Some(p) = progress.as_mut() {
        if p.cancel {
            return Err(CANCEL);
        }
        p.done += n;
    }
    Ok(())
}

// Exact list of newly created staging entries, for rollback only.
#[derive(Default)]
struct Staging(Vec<PathBuf>);
impl Staging {
    fn dir(&mut self, p: &Path) -> Check<()> {
        fs::create_dir(p).map_err(|_| DISK)?;
        self.0.push(p.to_owned());
        Ok(())
    }
    fn file(&mut self, p: &Path) -> Check<File> {
        let output = File::create_new(p).map_err(|_| DISK)?;
        self.0.push(p.to_owned());
        Ok(output)
    }
}
impl Drop for Staging {
    fn drop(&mut self) {
        for p in self.0.iter().rev() {
            if p.parent().is_some_and(|par| real_dir(par).is_ok()) {
                if regular(p, true) {
                    let _ = fs::remove_dir(p);
                } else if single_file(p) {
                    let _ = fs::remove_file(p);
                }
            }
        }
    }
}
fn stream(
    mut input: impl Read,
    mut output: impl Write,
    size: u64,
    buf: &mut [u8],
) -> Check<[u8; 32]> {
    let mut hash = Sha256::new();
    let mut left = size;
    while left > 0 {
        let n = left.min(buf.len() as u64) as usize;
        input.read_exact(&mut buf[..n]).map_err(|_| CHANGED)?;
        output.write_all(&buf[..n]).map_err(|_| DISK)?;
        hash.update(&buf[..n]);
        left -= n as u64;
        advance(n as u64)?;
    }
    if input.read(&mut [0]).map_err(|_| DISK)? != 0 {
        return Err(CHANGED);
    }
    Ok(hash.finalize().into())
}

fn execute(game: &Path, plan: &Plan) -> Check<()> {
    let _lock = profiles::lease(game)?;
    let mut budget = (plan.action == Action::Backup)
        .then(|| history::Capacity::open(game))
        .transpose()?;
    execute_locked(game, plan, budget.as_mut())
}

fn execute_locked(game: &Path, plan: &Plan, budget: Option<&mut history::Capacity>) -> Check<()> {
    let action = plan.action;
    let (snap, info) = inspect(game, &plan.src, action)?;
    if snap.stamp() != plan.snapshot {
        return Err(CHANGED);
    }
    let protected = matches!(action, Action::Backup | Action::Restore)
        .then(|| history::Guard::acquire(&plan.src, &snap))
        .transpose()?;
    let total = snap.total + plan.addon.as_ref().map_or(0, |r| r.size);
    if room(game)? < total + 64 * 1024 * 1024 {
        return Err("磁盘剩余空间不足，请至少额外保留 64 MiB。");
    }
    if let Some(job) = JOB.lock().map_err(|_| DISK)?.as_mut() {
        job.done = 0;
        job.total = total * 2;
    }
    let dir = if action == Action::Backup {
        let budget = budget.ok_or(INVALID)?;
        budget.reserve(&label(&plan.src)?, &info.name, total)?;
        budget.destination(game)?
    } else {
        let dir = action.destination(game)?;
        assets::folder(dir.parent().ok_or(DISK)?, &label(&dir)?)?
    };
    real_dir(&dir)?;
    if action == Action::Datapack {
        if plan.src.parent() != Some(dir.as_path()) || plan.addon.is_none() {
            return Err(INVALID);
        }
    } else {
        disjoint(&plan.src, &dir)?;
    }
    let mut rollback = Staging::default();
    let stage = game
        .parent()
        .ok_or(DISK)?
        .join(format!(".rt-copy-{}", plan.ticket));
    let target = dir.join(&plan.target);
    let world = if action == Action::Backup {
        rollback.dir(&stage)?;
        stage.join("world")
    } else {
        stage.clone()
    };
    if action != Action::Schematic {
        rollback.dir(&world)?;
    }
    let mut aggregate = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    for (rel, meta) in &snap.items {
        advance(0)?;
        let (src, dest) = if action == Action::Schematic {
            (plan.src.clone(), stage.clone())
        } else {
            (plan.src.join(rel), world.join(rel))
        };
        real_dir(src.parent().ok_or(LINKS)?)?;
        real_dir(dest.parent().ok_or(LINKS)?)?;
        let path = rel.to_str().ok_or(LINKS)?;
        aggregate.update((path.len() as u64).to_be_bytes());
        aggregate.update(path.as_bytes());
        if let Some((len, _)) = meta {
            let mut out = rollback.file(&dest)?;
            let digest = stream(source(&src)?, &mut out, *len, &mut buf)?;
            if snap
                .schematic_digest
                .is_some_and(|expected| digest != expected)
            {
                return Err(CHANGED);
            }
            if matches!(action, Action::Backup | Action::Schematic) {
                out.sync_all().map_err(|_| DISK)?;
            }
            drop(out);
            if stream(source(&dest)?, std::io::sink(), *len, &mut buf)? != digest {
                return Err(VERIFY);
            }
            aggregate.update([1]);
            aggregate.update(digest);
        } else {
            rollback.dir(&dest)?;
            aggregate.update([0]);
        }
    }
    let sum = hex(&aggregate.finalize());
    if action == Action::Backup {
        history::record(plan, &stage, &mut rollback, &info, &sum, total)?;
    }
    if action == Action::Restore {
        history::matches_backup(&plan.src, &sum, total)?;
    }
    if let Some(guard) = protected.as_ref() {
        guard.recheck(&plan.src)?;
    }
    if inspect(game, &plan.src, action)?.0 != snap {
        return Err(CHANGED);
    }
    if let Some(pack) = &plan.addon {
        let (current, input) = datapack::checked(game, &pack.key)?;
        if current.hash != pack.hash || current.game != pack.game || current.size != pack.size {
            return Err(CHANGED);
        }
        let packs = world.join("datapacks");
        if !packs.exists() {
            rollback.dir(&packs)?;
        }
        real_dir(&packs)?;
        let dest = packs.join(format!("redtick-{}.zip", pack.key));
        let output = rollback.file(&dest)?;
        let digest = stream(input, output, pack.size, &mut buf)?;
        if stream(source(&dest)?, std::io::sink(), pack.size, &mut buf)? != digest
            || !assets::cached(&dest, &pack.hash, Some(pack.size))
        {
            return Err(VERIFY);
        }
    }
    advance(0)?;
    real_dir(&dir)?;
    schematics::reject_duplicate(game, &snap)?;
    publish(&stage, &target)?;
    rollback.0.clear();
    Ok(())
}

#[tauri::command]
pub async fn copy_world(
    id: String,
    ticket: String,
    note: Option<String>,
    reason: Option<String>,
) -> Check<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut plan = PENDING
            .lock()
            .map_err(|_| DISK)?
            .take_if(|p| p.ticket == ticket && p.id == id)
            .ok_or(EXPIRED)?;
        if plan.at.elapsed().as_secs() > 600 {
            return Err(EXPIRED);
        }
        if plan.action == Action::Backup {
            plan.backup = history::Request::manual(note, reason)?;
        }
        let game = game_dir(&id)?;
        let _work = history::Work::begin(ticket)?;
        execute(&game, &plan)
    })
    .await
    .map_err(|_| DISK)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handle_identity_excludes_reparse_points_and_directories() {
        assert!(regular_identity(1, 0));
        assert!(!regular_identity(0, 0));
        assert!(!regular_identity(2, 0));
        assert!(!regular_identity(1, FILE_ATTRIBUTE_DIRECTORY));
        assert!(!regular_identity(1, FILE_ATTRIBUTE_REPARSE_POINT));
        assert!(!regular_identity(
            1,
            FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT
        ));
    }

    pub(super) fn fixture() -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "rt-world-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let src = root.join("origin");
        let game = root.join("independent/game");
        fs::create_dir(&root).unwrap();
        fs::create_dir_all(src.join("dimensions/minecraft/overworld/region")).unwrap();
        fs::create_dir_all(&game).unwrap();
        let mut gzip = flate2::write::GzEncoder::new(
            File::create_new(src.join("level.dat")).unwrap(),
            flate2::Compression::fast(),
        );
        gzip.write_all(b"\x0a\0\0\x0a\0\x04Data\x08\0\x09LevelName\0\x04Demo\x0a\0\x07Version\x08\0\x04Name\0\x0426.2\0\x04\0\x0aLastPlayed\0\0\0\0\0\0\0\x01\0\0").unwrap();
        gzip.finish().unwrap();
        fs::write(
            src.join("dimensions/minecraft/overworld/region/r.0.0.mca"),
            b"test",
        )
        .unwrap();
        fs::write(src.join("session.lock"), b"ignored").unwrap();
        (root, src, game)
    }
    fn plan(game: &Path, src: PathBuf, action: Action) -> Plan {
        prepare(game, "test".into(), action, src).unwrap().0
    }

    #[test]
    fn datapack_stays_in_a_new_copy_and_tampering_stops_publication() {
        let (root, src, game) = fixture();
        let import = plan(&game, src, Action::Import);
        execute(&game, &import).unwrap();
        let original = game.join("saves").join(import.target);
        let mut copy = plan(&game, original.clone(), Action::Datapack);
        let r = datapack::tests::fixture(&game);
        copy.addon = Some(r.clone());
        execute(&game, &copy).unwrap();
        let zip = game
            .join("saves")
            .join(&copy.target)
            .join("datapacks")
            .join(format!("redtick-{}.zip", r.key));
        assert!(assets::cached(&zip, &r.hash, Some(r.size)));
        assert!(!original.join("datapacks").exists());
        let mut retry = plan(&game, original.clone(), Action::Datapack);
        retry.addon = Some(r.clone());
        fs::write(
            game.join("redtick-datapacks").join(r.key).join("pack.zip"),
            vec![0; r.size as usize],
        )
        .unwrap();
        assert!(execute(&game, &retry).is_err());
        assert!(!game.join("saves").join(retry.target).exists());
        assert!(!original.join("datapacks").exists());
        assert!(assets::cached(&zip, &r.hash, Some(r.size)));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn transient_handle_is_retried_but_destination_is_never_replaced() {
        let (root, _, game) = fixture();
        let temp = game.join("temporary");
        let dest = game.join("target");
        fs::write(&temp, b"first").unwrap();
        let held = File::options()
            .read(true)
            .share_mode(1)
            .open(&temp)
            .unwrap();
        let unlock = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(90));
            drop(held);
        });
        let result = publish(&temp, &dest);
        unlock.join().unwrap();
        result.unwrap();
        fs::write(&temp, b"second").unwrap();
        assert!(publish(&temp, &dest).is_err());
        assert_eq!(fs::read(dest).unwrap(), b"first");
        assert_eq!(fs::read(temp).unwrap(), b"second");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn import_backup_restore_and_detect_damage() {
        let (root, src, game) = fixture();
        let import = plan(&game, src.clone(), Action::Import);
        let lock = profiles::lease(&game).unwrap();
        assert!(execute(&game, &import).is_err());
        drop(lock);
        execute(&game, &import).unwrap();
        let first = list(&game).unwrap().worlds.remove(0);
        assert_eq!(first.info.name, "Demo");
        assert_eq!(first.info.version, "26.2");
        assert_eq!(first.info.played, 1);
        assert_eq!(fs::read(src.join("session.lock")).unwrap(), b"ignored");
        let world = local_source(&game, Action::Backup, &first.folder).unwrap();
        assert!(!world.join("session.lock").exists());
        assert!(local_source(&game, Action::Backup, "../../origin").is_err());
        // Even the same destination and same plan cannot replace this directory.
        assert!(execute(&game, &import).is_err());
        let backup = plan(&game, world.clone(), Action::Backup);
        execute(&game, &backup).unwrap();
        let saved = local_source(&game, Action::Restore, &backup.target).unwrap();
        let region = "dimensions/minecraft/overworld/region/r.0.0.mca";
        fs::write(world.join(region), b"new").unwrap();
        execute(&game, &plan(&game, saved.clone(), Action::Restore)).unwrap();
        assert_eq!(list(&game).unwrap().worlds.len(), 2);
        assert_eq!(fs::read(world.join(region)).unwrap(), b"new");
        assert_eq!(fs::read(src.join(region)).unwrap(), b"test");
        fs::write(saved.join(region), b"bad").unwrap();
        assert_eq!(
            execute(&game, &plan(&game, saved, Action::Restore)),
            Err(VERIFY)
        );
        assert_eq!(list(&game).unwrap().worlds.len(), 2);
        assert!(!fs::read_dir(game.parent().unwrap()).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".rt-copy-")));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn refuses_unknown_files_links_overlap_and_changes() {
        let (root, src, game) = fixture();
        let import = plan(&game, src.clone(), Action::Import);
        assert!(inspect(&game, &root, Action::Import).is_err());
        assert!(inspect(&game, &game, Action::Import).is_err());
        fs::write(src.join("icon.png"), b"changed").unwrap();
        assert_eq!(execute(&game, &import), Err(CHANGED));
        fs::create_dir(src.join("data")).unwrap();
        fs::hard_link(src.join("level.dat"), src.join("data/test.dat")).unwrap();
        assert!(matches!(inspect(&game, &src, Action::Import), Err(LINKS)));
        fs::remove_file(src.join("data/test.dat")).unwrap();
        fs::write(src.join("data/launcher_accounts.json"), b"placeholder").unwrap();
        assert!(matches!(inspect(&game, &src, Action::Import), Err(UNKNOWN)));
        assert!(!supported(Path::new("region/example.exe"), false));
        assert!(!supported(Path::new("ip.txt"), false));
        assert!(supported(Path::new("players/stats/player.json"), false));
        assert!(supported(Path::new("DIM-1/region/r.0.0.mca"), false));
        assert!(supported(
            Path::new("datapacks/foo/data/example/function/test.mcfunction"),
            false
        ));
        assert!(list(&game).unwrap().worlds.is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn world_listing_does_not_depend_on_the_schematics_directory() {
        let (root, src, game) = fixture();
        let import = plan(&game, src, Action::Import);
        execute(&game, &import).unwrap();
        let world = game.join("saves").join(import.target);
        execute(&game, &plan(&game, world, Action::Backup)).unwrap();
        fs::write(game.join("schematics"), b"not a directory").unwrap();
        let catalog = list(&game).unwrap();
        assert_eq!(catalog.worlds.len(), 1);
        assert_eq!(catalog.backups.len(), 1);
        assert_eq!(catalog.skipped, 0);
        assert!(serde_json::to_value(catalog)
            .unwrap()
            .get("schematics")
            .is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn schematic_is_a_new_file_and_invalid_nbt_is_refused() {
        let (root, src, game) = fixture();
        let sample = root.join("图纸.litematic");
        fs::copy(src.join("level.dat"), &sample).unwrap();
        assert!(inspect(&game, &sample, Action::Schematic).is_err());
        let mut gzip = flate2::write::GzEncoder::new(
            File::create(&sample).unwrap(),
            flate2::Compression::fast(),
        );
        gzip.write_all(
            b"\x0a\0\0\x03\0\x07Version\0\0\0\x07\x0a\0\x08Metadata\0\x0a\0\x07Regions\0\0",
        )
        .unwrap();
        drop(gzip.finish().unwrap());
        let import = plan(&game, sample.clone(), Action::Schematic);
        execute(&game, &import).unwrap();
        let copy = game.join("schematics").join(import.target);
        assert_eq!(fs::read(copy).unwrap(), fs::read(&sample).unwrap());
        fs::write(&sample, b"bad").unwrap();
        assert!(inspect(&game, &sample, Action::Schematic).is_err());
        fs::write(src.join("level.dat"), b"bad").unwrap();
        assert!(describe(&src).is_err());
        assert!(Nbt(&[10, 0, 0, 0x7f, 0xff, 0xff, 0xff])
            .parse(9, 0, "", &mut Info::default())
            .is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
