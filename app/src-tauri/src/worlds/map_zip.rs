//! Local Java world ZIPs. Extract only entries admitted by the normal world
//! copier. Never use archive-provided paths with an extraction convenience API.
use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Seek, SeekFrom},
};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use zip::{CompressionMethod, ZipArchive};

const BAD: &str =
    "请选择只包含一个标准 Java 版世界的 ZIP。level.dat 应位于压缩包根目录或单层世界文件夹。";
const LARGE: &str = "地图 ZIP 的文件数量、层级、压缩比例或解压大小超过安全限制。";
const MAX_ZIP: u64 = 2 * 1024 * 1024 * 1024;
const MAX_TOTAL: u64 = 4 * 1024 * 1024 * 1024;
const MAX_FILE: u64 = 512 * 1024 * 1024;
const MAX_NBT: u64 = 8 * 1024 * 1024;
const MAX_COUNT: usize = 20_000;
const MARGIN: u64 = 64 * 1024 * 1024;

struct Selection {
    id: String,
    path: PathBuf,
    ticket: String,
    target: String,
    fingerprint: String,
    created: Instant,
}
static ZIP_PENDING: Mutex<Option<Selection>> = Mutex::new(None);

struct Entry {
    path: PathBuf,
    index: usize,
    size: u64,
}
struct Map {
    archive: ZipArchive<File>,
    directories: BTreeSet<PathBuf>,
    files: Vec<Entry>,
    total: u64,
    fingerprint: String,
    packs: bool,
    info: Info,
}
// Maps and data packs keep the narrower, non-ZIP64 policy.
pub(crate) fn directory_count(file: &mut (impl Read + Seek), size: u64) -> Check<usize> {
    index_count(file, size, MAX_COUNT, false)
}

// A ZIP parser allocates its index before callers can inspect len(). Check the
// central directory first, including for mod metadata and embedded JARs.
pub(crate) fn bounded_archive<R: Read + Seek>(mut file: R, limit: usize) -> Check<ZipArchive<R>> {
    let size = file.seek(SeekFrom::End(0)).map_err(|_| DISK)?;
    file.rewind().map_err(|_| DISK)?;
    let count = index_count(&mut file, size, limit, true)?;
    let archive = ZipArchive::new(file).map_err(|_| BAD)?;
    if archive.len() != count || archive.has_duplicate_names() || archive.offset() != 0 {
        return Err(BAD);
    }
    Ok(archive)
}

fn index_count(
    file: &mut (impl Read + Seek),
    size: u64,
    limit: usize,
    allow_zip64: bool,
) -> Check<usize> {
    if !(42..=MAX_ZIP).contains(&size) {
        return Err(LARGE);
    }
    let mut magic = [0; 4];
    file.read_exact(&mut magic).map_err(|_| BAD)?;
    if magic != *b"PK\x03\x04" {
        return Err(BAD);
    }
    // Include the possible 20-byte ZIP64 locator and the 22-byte end record.
    // Read a larger buffer only for archives with optional comments.
    let mut last = [0; 42];
    file.seek(SeekFrom::End(-42)).map_err(|_| BAD)?;
    file.read_exact(&mut last).map_err(|_| BAD)?;
    let mut bytes = Vec::new();
    let footer = if last[20..].starts_with(b"PK\x05\x06") && last[40..] == [0, 0] {
        &last[..]
    } else {
        let tail = size.min(65535 + 42);
        file.seek(SeekFrom::End(-(tail as i64))).map_err(|_| BAD)?;
        bytes.resize(tail as usize, 0);
        file.read_exact(&mut bytes).map_err(|_| BAD)?;
        let pos = bytes
            .windows(22)
            .rposition(|w| w.starts_with(b"PK\x05\x06"))
            .ok_or(BAD)?;
        &bytes[pos.checked_sub(20).ok_or(BAD)?..]
    };
    let locator = footer.starts_with(b"PK\x06\x07");
    let e = &footer[20..];
    let short = |i: usize| u16::from_le_bytes([e[i], e[i + 1]]) as usize;
    let long = |i: usize| u32::from_le_bytes([e[i], e[i + 1], e[i + 2], e[i + 3]]) as u64;
    if short(4) != 0 || short(6) != 0 || short(8) != short(10) || short(20) + 22 != e.len() {
        return Err(BAD);
    }
    let end = size - e.len() as u64;
    let (count, directory_size) = if !locator && long(12) + long(16) == end {
        (short(10) as u64, long(12))
    } else if locator && allow_zip64 && end >= 76 {
        // Only the standard single-volume ZIP64 ending, no extensible sector.
        // Validate the locator and directory span before trusting its count.
        let offset = end - 76;
        file.seek(SeekFrom::Start(offset)).map_err(|_| BAD)?;
        let mut z = [0; 76];
        file.read_exact(&mut z).map_err(|_| BAD)?;
        let wide = |i: usize| u64::from_le_bytes(std::array::from_fn(|n| z[i + n]));
        if &z[..4] != b"PK\x06\x06"
            || wide(4) != 44
            || wide(16) != 0
            || wide(24) != wide(32)
            || wide(40).checked_add(wide(48)) != Some(offset)
            || &z[56..60] != b"PK\x06\x07"
            || z[60..64] != [0; 4]
            || wide(64) != offset
            || z[72..76] != 1u32.to_le_bytes()
            || (short(10) != 65535 && short(10) as u64 != wide(32))
            || (long(12) != u32::MAX as u64 && long(12) != wide(40))
            || (long(16) != u32::MAX as u64 && long(16) != wide(48))
        {
            return Err(BAD);
        }
        (wide(32), wide(40))
    } else {
        return Err(BAD);
    };
    if !(1..=limit as u64).contains(&count)
        || directory_size > 16 * 1024 * 1024
        || count > directory_size / 46
    {
        return Err(LARGE);
    }
    file.rewind().map_err(|_| DISK)?;
    Ok(count as usize)
}
fn valid_component(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains(['~', '\\', '/', ':', '<', '>', '"', '|', '?', '*'])
        && name.len() <= 200
        && label(Path::new(name)).is_ok_and(|s| s == name)
}
fn local_zip(path: &Path, game: &Path) -> Check<File> {
    assets::independent(path.parent().ok_or(LINKS)?)?;
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
        || !regular(path, false)
    {
        return Err(BAD);
    }
    let file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| DISK)?;
    if !single_handle(&file) {
        return Err(LINKS);
    }
    disjoint(path, game.parent().ok_or(DISK)?)?;
    Ok(file)
}
fn parse(path: &Path, game: &Path) -> Check<Map> {
    let mut file = local_zip(path, game)?;
    let size = file.metadata().map_err(|_| DISK)?.len();
    let count = directory_count(&mut file, size)?;
    let mut hash = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf).map_err(|_| DISK)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    file.rewind().map_err(|_| DISK)?;
    let mut archive = ZipArchive::new(file).map_err(|_| BAD)?;
    if archive.len() != count
        || archive.offset() != 0
        || archive.has_duplicate_names()
        || archive
            .decompressed_size()
            .is_none_or(|n| n > MAX_TOTAL as u128)
        || archive.has_overlapping_files().map_err(|_| BAD)?
    {
        return Err(LARGE);
    }
    let mut rows = Vec::new();
    let mut level = None;
    let mut aliases = BTreeMap::new();
    for i in 0..count {
        let f = archive.by_index(i).map_err(|_| BAD)?;
        let raw = std::str::from_utf8(f.name_raw()).map_err(|_| LINKS)?;
        let ty = f.unix_mode().unwrap_or_default() & 0o170000;
        let dir = f.is_dir();
        if f.encrypted()
            || f.is_symlink()
            || !matches!(
                f.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            )
            || (ty != 0 && ty != if dir { 0o040000 } else { 0o100000 })
            || raw.len() > 480
            || raw != f.name().map_err(|_| LINKS)?.as_ref()
            || f.enclosed_name().is_none()
            || dir != (raw.ends_with('/'))
        {
            return Err(LINKS);
        }
        let name = raw.strip_suffix('/').unwrap_or(raw);
        let parts: Vec<_> = name.split('/').collect();
        if parts.len() > 32 || parts.iter().any(|p| !valid_component(p)) {
            return Err(LINKS);
        }
        if (dir && f.size() != 0)
            || f.size() > MAX_FILE
            || f.size()
                > f.compressed_size()
                    .saturating_mul(256)
                    .saturating_add(65536)
        {
            return Err(LARGE);
        }
        // Include implicit parent directories in case/alias checks.
        let mut key = String::new();
        for (j, part) in parts.iter().enumerate() {
            if !key.is_empty() {
                key.push('/')
            }
            key.push_str(part);
            let directory = dir || j + 1 < parts.len();
            let signature = (key.clone(), directory);
            let folded = key.to_lowercase();
            if aliases
                .get(&folded)
                .is_some_and(|prior| *prior != signature)
            {
                return Err(LINKS);
            }
            aliases.insert(folded, signature);
            if aliases.len() > MAX_COUNT {
                return Err(LARGE);
            }
        }
        if !dir && parts.last() == Some(&"level.dat") {
            if level.is_some() || parts.len() > 2 || f.size() > MAX_NBT {
                return Err(BAD);
            }
            level = Some((i, name.strip_suffix("level.dat").ok_or(BAD)?.to_owned()));
        }
        rows.push((i, name.to_owned(), dir, f.size()));
    }
    let (level, prefix) = level.ok_or(BAD)?;
    let mut directories = BTreeSet::new();
    let mut files = Vec::new();
    let mut total = 0;
    let mut packs = false;
    for (index, name, dir, size) in rows {
        if dir && prefix.strip_suffix('/') == Some(&name) {
            continue;
        }
        let rel = PathBuf::from(name.strip_prefix(&prefix).ok_or(BAD)?);
        if !dir && rel == Path::new("session.lock") {
            continue;
        }
        if !supported(&rel, dir) {
            return Err(UNKNOWN);
        }
        for ancestor in rel.ancestors().skip(1) {
            if !ancestor.as_os_str().is_empty() {
                directories.insert(ancestor.to_owned());
            }
        }
        if dir {
            directories.insert(rel);
            continue;
        }
        packs |= rel
            .components()
            .next()
            .is_some_and(|c| c.as_os_str().eq_ignore_ascii_case("datapacks"));
        total += size;
        files.push(Entry {
            path: rel,
            index,
            size,
        });
    }
    let info = {
        let entry = archive.by_index(level).map_err(|_| BAD)?;
        let len = entry.size();
        let mut bytes = Vec::new();
        entry
            .take(len + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| BAD)?;
        if bytes.len() as u64 != len {
            return Err(BAD);
        }
        let info = decode_nbt(&bytes[..], "root", MAX_NBT).map_err(|_| BAD)?;
        if info.name.is_empty() {
            return Err(BAD);
        }
        info
    };
    Ok(Map {
        archive,
        directories,
        files,
        total,
        fingerprint: hex(&hash.finalize()),
        packs,
        info,
    })
}
fn plan(game: &Path, id: String, path: PathBuf) -> Check<(Selection, Preview)> {
    let _lock = profiles::lease(game)?;
    let map = parse(&path, game)?;
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| DISK)?;
    let ticket = hex(&nonce);
    let prefix = map
        .info
        .name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .take(32)
        .collect::<String>();
    let target = format!("{}-导入-{}", prefix.trim(), &ticket[..10]);
    let preview = Preview {
        ticket: ticket.clone(),
        info: map.info,
        total: map.total,
        files: map.files.len(),
        packs: map.packs,
        available: room(game)?,
        target: target.clone(),
    };
    Ok((
        Selection {
            id,
            path,
            ticket,
            target,
            fingerprint: map.fingerprint,
            created: Instant::now(),
        },
        preview,
    ))
}
#[tauri::command]
pub async fn preview_map_zip(id: String) -> Check<Option<Preview>> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("选择标准 Java 版世界 ZIP")
        .add_filter("世界压缩包", &["zip"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let path = file.path().to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let (selection, preview) = plan(&game_dir(&id)?, id, path)?;
        *ZIP_PENDING.lock().map_err(|_| BUSY)? = Some(selection);
        Ok(Some(preview))
    })
    .await
    .map_err(|_| DISK)?
}
fn extract(game: &Path, choice: &Selection) -> Check<()> {
    let _guard = profiles::lease(game)?;
    let mut map = parse(&choice.path, game)?;
    if map.fingerprint != choice.fingerprint {
        return Err(CHANGED);
    }
    if room(game)? < map.total + MARGIN {
        return Err("磁盘可用空间不足，请额外保留至少 64 MiB。");
    }
    if let Some(job) = JOB.lock().map_err(|_| BUSY)?.as_mut() {
        job.total = map.total * 2;
    }
    let saves = assets::folder(game, "saves")?;
    real_dir(&saves)?;
    let stage = game
        .parent()
        .ok_or(DISK)?
        .join(format!(".rt-map-{}", choice.ticket));
    let mut rollback = Staging::default();
    rollback.dir(&stage)?;
    for rel in &map.directories {
        advance(0)?;
        let path = stage.join(rel);
        real_dir(path.parent().ok_or(LINKS)?)?;
        rollback.dir(&path)?;
    }
    let mut buf = vec![0u8; 128 * 1024];
    for entry in &map.files {
        let path = stage.join(&entry.path);
        real_dir(path.parent().ok_or(LINKS)?)?;
        let mut out = rollback.file(&path)?;
        let input = map.archive.by_index(entry.index).map_err(|_| BAD)?;
        let mut input = input.take(entry.size + 1);
        let mut hash = Sha256::new();
        loop {
            advance(0)?;
            let n = input.read(&mut buf).map_err(|_| BAD)?;
            if n == 0 {
                break;
            }
            if input.limit() == 0 {
                return Err(LARGE);
            }
            out.write_all(&buf[..n]).map_err(|_| DISK)?;
            hash.update(&buf[..n]);
            advance(n as u64)?;
        }
        if input.limit() != 1 {
            return Err(VERIFY);
        }
        out.sync_all().map_err(|_| DISK)?;
        drop(out);
        let expected: [u8; 32] = hash.finalize().into();
        if stream(source(&path)?, std::io::sink(), entry.size, &mut buf)? != expected {
            return Err(VERIFY);
        }
    }
    let mut actual = Snapshot::default();
    actual.add(&stage, PathBuf::new(), 0)?;
    if actual.total != map.total
        || actual.files != map.files.len()
        || fs::symlink_metadata(stage.join("session.lock")).is_ok()
    {
        return Err(VERIFY);
    }
    let expected = map
        .files
        .iter()
        .map(|e| (e.path.clone(), Some(e.size)))
        .chain(map.directories.into_iter().map(|p| (p, None)))
        .collect::<BTreeMap<_, _>>();
    if actual.items.len() != expected.len()
        || actual
            .items
            .iter()
            .any(|(p, m)| expected.get(p) != Some(&m.map(|(s, _)| s)))
    {
        return Err(VERIFY);
    }
    describe(&stage)?;
    advance(0)?;
    real_dir(&saves)?;
    publish(&stage, &saves.join(&choice.target))?;
    rollback.0.clear();
    Ok(())
}
#[tauri::command]
pub async fn import_map_zip(id: String, ticket: String) -> Check<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let choice = ZIP_PENDING
            .lock()
            .map_err(|_| BUSY)?
            .take_if(|s| s.id == id && s.ticket == ticket)
            .ok_or(EXPIRED)?;
        if choice.created.elapsed().as_secs() > 600 {
            return Err(EXPIRED);
        }
        let game = game_dir(&id)?;
        let mut job = JOB.lock().map_err(|_| BUSY)?;
        if job.is_some() {
            return Err(BUSY);
        }
        *job = Some(Progress {
            ticket,
            ..Progress::default()
        });
        drop(job);
        crate::journal::event("INFO MAP_ZIP");
        let result = extract(&game, &choice);
        *JOB.lock().map_err(|_| BUSY)? = None;
        crate::journal::event(if result.is_ok() {
            "INFO MAP_IMPORTED"
        } else {
            "ERROR MAP_ZIP"
        });
        result
    })
    .await
    .map_err(|_| DISK)?
}
#[cfg(test)]
mod tests;
