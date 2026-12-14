//! Instance-local schematics. A listing never inflates files. Material counts
//! are computed only for explicit reads and validated copies, never from totals
//! declared by untrusted metadata. Paths always come from the disk enumeration.
use super::*;
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
mod blocks;

const CAP: u64 = 32 * 1024 * 1024;
const LARGE: &str =
    "投影超过安全上限。文件及解压内容均限 32 MiB，最多 1024 个区域和 16,777,216 格。";
const INVALID_FILE: &str = "无法可靠解析这份投影的区域或方块数据。原文件保持不变。";
const REPEAT: &str = "目标实例已有内容相同的投影，未重复复制。";
const CHANGED_FILE: &str = "投影文件已变化或被占用，请刷新后重试。";
static READING: Mutex<()> = Mutex::new(());

#[derive(Serialize)]
pub struct Details {
    pub(super) version: i32,
    regions: usize,
    size: Option<[i64; 3]>,
    count: Option<u64>,
    blocks: Vec<(String, u64)>,
    hash: String,
    duplicates: Vec<String>,
}

fn pinned(path: &Path) -> Check<File> {
    real_dir(path.parent().ok_or(LINKS)?)?;
    if !regular(path, false) {
        return Err(LINKS);
    }
    let file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| CHANGED_FILE)?;
    if !single_handle(&file) {
        return Err(LINKS);
    }
    if file.metadata().map_err(|_| DISK)?.len() > CAP {
        return Err(LARGE);
    }
    Ok(file)
}

pub(super) fn read(path: &Path) -> Check<(Details, [u8; 32])> {
    let _reader = READING.lock().map_err(|_| "读取投影失败，请重启后重试。")?;
    let mut input = Vec::new();
    pinned(path)?
        .take(CAP + 1)
        .read_to_end(&mut input)
        .map_err(|_| DISK)?;
    if input.len() as u64 > CAP {
        return Err(LARGE);
    }
    let mut source = input.as_slice();
    let mut raw = Vec::new();
    flate2::bufread::GzDecoder::new(&mut source)
        .take(CAP + 1)
        .read_to_end(&mut raw)
        .map_err(|_| SCHEMATIC)?;
    if raw.len() as u64 > CAP {
        return Err(LARGE);
    }
    if !source.is_empty() {
        return Err(SCHEMATIC);
    }
    let digest: [u8; 32] = Sha256::digest(&input).into();
    let mut details =
        blocks::decode(&raw).map_err(|error| if error == LIMIT { LARGE } else { INVALID_FILE })?;
    details.hash = hex(&digest);
    Ok((details, digest))
}

#[derive(Default, Serialize)]
pub struct Catalogue {
    files: Vec<Entry>,
    skipped: usize,
}

fn catalogue(game: &Path) -> Check<Catalogue> {
    real_dir(game)?;
    let dir = Action::Schematic.destination(game)?;
    let mut data = Catalogue::default();
    if !dir.try_exists().map_err(|_| DISK)? {
        return Ok(data);
    }
    real_dir(&dir)?;
    for (i, item) in fs::read_dir(&dir).map_err(|_| DISK)?.enumerate() {
        if i >= 4096 {
            return Err("单个投影目录最多检查 4096 项，请先分组整理。");
        }
        let path = item.map_err(|_| DISK)?.path();
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("litematic"))
        {
            continue;
        }
        match row(&path, Action::Schematic) {
            Ok(entry) => data.files.push(entry),
            Err(_) => data.skipped += 1,
        }
    }
    data.files
        .sort_unstable_by_key(|item| std::cmp::Reverse(item.modified));
    Ok(data)
}

fn resolve(game: &Path, key: &str) -> Check<PathBuf> {
    let entry = catalogue(game)?
        .files
        .into_iter()
        .find(|f| f.folder == key)
        .ok_or(CHANGED_FILE)?;
    Ok(Action::Schematic.destination(game)?.join(entry.folder))
}

fn digest_file(file: &mut File) -> Check<[u8; 32]> {
    let mut hash = Sha256::new();
    let mut buf = [0; 16384];
    loop {
        let amount = file.read(&mut buf).map_err(|_| DISK)?;
        if amount == 0 {
            break;
        }
        hash.update(&buf[..amount]);
    }
    Ok(hash.finalize().into())
}

// Compare raw file hashes only for candidates with the same length. Reject
// oversized comparison jobs rather than declaring "unique" after a partial scan.
fn duplicates(game: &Path, bytes: u64, digest: [u8; 32], skip: Option<&str>) -> Check<Vec<String>> {
    let dir = Action::Schematic.destination(game)?;
    let mut matches = Vec::new();
    let mut allowance = 256 * 1024 * 1024_u64;
    for f in catalogue(game)?.files {
        if Some(f.folder.as_str()) == skip || f.bytes != bytes {
            continue;
        }
        allowance = allowance
            .checked_sub(bytes)
            .ok_or("同大小投影超过 256 MiB，无法完成重复检查。")?;
        let mut file = pinned(&dir.join(&f.folder))?;
        if file.metadata().map_err(|_| DISK)?.len() != bytes {
            return Err(CHANGED_FILE);
        }
        if digest_file(&mut file)? == digest {
            matches.push(f.folder)
        }
    }
    Ok(matches)
}

pub(super) fn reject_duplicate(game: &Path, snap: &Snapshot) -> Check<()> {
    if let Some(hash) = snap.schematic_digest {
        if !duplicates(game, snap.total, hash, None)?.is_empty() {
            return Err(REPEAT);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn list_schematics(id: String) -> Check<Catalogue> {
    tauri::async_runtime::spawn_blocking(move || catalogue(&existing_game(&id)?))
        .await
        .map_err(|_| DISK)?
}

fn describe(game: &Path, key: &str) -> Check<Details> {
    let path = resolve(game, key)?;
    let pin = pinned(&path)?;
    let (mut details, digest) = read(&path)?;
    details.duplicates = duplicates(
        game,
        pin.metadata().map_err(|_| DISK)?.len(),
        digest,
        Some(key),
    )?;
    Ok(details)
}

#[tauri::command]
pub async fn describe_schematic(id: String, key: String) -> Check<Details> {
    tauri::async_runtime::spawn_blocking(move || describe(&existing_game(&id)?, &key))
        .await
        .map_err(|_| DISK)?
}

fn checked(game: &Path, key: &str, hash: &str) -> Check<(PathBuf, File)> {
    let path = resolve(game, key)?;
    let mut pin = pinned(&path)?;
    if hex(&digest_file(&mut pin)?) != hash {
        return Err(CHANGED_FILE);
    }
    Ok((path, pin))
}

#[tauri::command]
pub async fn plan_schematic_copy(
    id: String,
    key: String,
    hash: String,
    target: String,
) -> Check<Preview> {
    tauri::async_runtime::spawn_blocking(move || {
        let from = existing_game(&id)?;
        let to = existing_game(&target)?;
        disjoint(&from, &to)?;
        let (src, _pin) = checked(&from, &key, &hash)?;
        let (plan, preview) = prepare(&to, target, Action::Schematic, src)?;
        *PENDING.lock().map_err(|_| DISK)? = Some(plan);
        Ok(preview)
    })
    .await
    .map_err(|_| DISK)?
}

fn export(game: &Path, key: &str, hash: &str) -> Check<String> {
    let (src, pin) = checked(game, key, hash)?;
    let (_, expected) = read(&src)?;
    let bytes = pin.metadata().map_err(|_| DISK)?.len();
    if room(game)? < bytes + 64 * 1024 * 1024 {
        return Err("导出后需保留至少 64 MiB 可用空间。");
    }
    let dir = assets::folder(game.parent().ok_or(DISK)?, "exports")?;
    real_dir(&dir)?;
    disjoint(game, &dir)?;
    let ticket = history::nonce()?;
    let temp = dir.join(format!(".rt-{ticket}.part"));
    let title = src
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or(SCHEMATIC)?
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        .take(36)
        .collect::<String>();
    let target = dir.join(format!("RedTick-{title}-{}.litematic", &ticket[..8]));
    let mut stage = Staging::default();
    let mut out = stage.file(&temp)?;
    let mut buf = vec![0; 128 * 1024];
    if stream(source(&src)?, &mut out, bytes, &mut buf)? != expected {
        return Err(VERIFY);
    }
    out.sync_all().map_err(|_| DISK)?;
    drop(out);
    if stream(source(&temp)?, std::io::sink(), bytes, &mut buf)? != expected {
        return Err(VERIFY);
    }
    publish(&temp, &target)?;
    stage.0.clear();
    Ok(target.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn export_schematic(
    id: String,
    key: String,
    hash: String,
    confirmed: bool,
) -> Check<String> {
    if !confirmed {
        return Err("请先确认要导出的投影。");
    }
    tauri::async_runtime::spawn_blocking(move || {
        let game = existing_game(&id)?;
        let _work = history::Work::begin(history::nonce()?)?;
        let _lease = profiles::lease(&game)?;
        export(&game, &key, &hash)
    })
    .await
    .map_err(|_| DISK)?
}

#[cfg(test)]
mod tests;
