//! Optional SHA-512 cache. A hit streams through the same digest, length,
//! progress and cancellation checks as a download. Never return a cache path.
use super::{assets, hex, Check, Expected, Staged, CORRUPT, DISK, NETWORK, SHORT};
use crate::worlds::{self, history::pin_dir};
use sha2::{Digest, Sha512};
use std::{
    fs::{self, File},
    io::Seek,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    sync::Mutex,
};
use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows_sys::Win32::Storage::FileSystem::{
    FileDispositionInfo, SetFileInformationByHandle, DELETE, FILE_DISPOSITION_INFO,
    FILE_FLAG_OPEN_REPARSE_POINT,
};

const DIR: &str = "verified-downloads-v1";
const MAX: u64 = 512 * 1024 * 1024;
const FILE_MAX: u64 = 128 * 1024 * 1024;
const CHANGED: &str = "缓存已变化或被占用，请重新检查后再清理。";
static LOCK: Mutex<()> = Mutex::new(());

fn eligible(hash: &str, size: u64) -> bool {
    (1..=FILE_MAX).contains(&size)
        && hash.len() == 128
        && hash
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
}
fn directory(root: &Path) -> Check<PathBuf> {
    let dir = root.join(DIR);
    worlds::real_dir(&dir)?;
    Ok(dir)
}
fn path(dir: &Path, expected: &Expected<'_>) -> Check<PathBuf> {
    if !eligible(expected.sha512, expected.size) {
        return Err(DISK);
    }
    Ok(dir.join(format!("{}.rtl", expected.sha512)))
}
pub(super) fn reuse(
    root: &Path,
    expected: &Expected<'_>,
    out: &mut File,
    progress: &mut impl FnMut(u64) -> Check<()>,
) -> Check<bool> {
    let Ok(dir) = directory(root) else {
        return Ok(false);
    };
    let Ok(_guard) = pin_dir(&dir) else {
        return Ok(false);
    };
    let Ok(path) = path(&dir, expected) else {
        return Ok(false);
    };
    let Ok(source) = worlds::source(&path) else {
        return Ok(false);
    };
    if source.metadata().map(|m| m.len()).ok() != Some(expected.size) {
        return Ok(false);
    }
    progress(0)?;
    match expected.copy(source, out, progress) {
        Ok(()) => Ok(true),
        Err(CORRUPT | SHORT | NETWORK) => {
            out.reset()?;
            Ok(false)
        }
        Err(e) => Err(e),
    }
}
fn exists(p: &Path) -> Check<bool> {
    match fs::symlink_metadata(p) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(DISK),
    }
}
fn delete_handle(handle: &File) -> Check<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: the exclusive, non-reparse handle whose contents were just checked
    // stays open for the call. No path re-open between validation and removal.
    if unsafe {
        SetFileInformationByHandle(
            handle.as_raw_handle(),
            FileDispositionInfo,
            (&info as *const FILE_DISPOSITION_INFO).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    } == 0
    {
        return Err(CHANGED);
    }

    Ok(())
}
// On the hot download path use directory metadata only, and conservatively
// count all entries including incompletely published files against the budget.
fn fits(dir: &Path, mut size: u64) -> Check<bool> {
    for (i, item) in fs::read_dir(dir).map_err(|_| DISK)?.enumerate() {
        let meta = item.and_then(|e| e.metadata()).map_err(|_| DISK)?;
        size = size.saturating_add(meta.len());
        if i >= 2047 || size > MAX {
            return Ok(false);
        }
    }
    Ok(true)
}
fn files(dir: &Path) -> Check<Vec<(String, u64)>> {
    let mut rows = vec![];
    for (index, item) in fs::read_dir(dir).map_err(|_| DISK)?.enumerate() {
        if index >= 8192 {
            return Err("缓存目录条目过多，已停止操作。");
        }
        let entry = item.map_err(|_| DISK)?;
        let name = entry.file_name();
        let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".rtl")) else {
            continue;
        };
        let size = entry.metadata().map_err(|_| DISK)?.len();
        if eligible(id, size) && worlds::single_file(&entry.path()) {
            rows.push((id.to_string(), size))
        }
    }
    rows.sort_unstable();
    Ok(rows)
}
pub(super) fn remember(root: &Path, expected: &Expected<'_>, source: &mut File) -> Check<()> {
    if !eligible(expected.sha512, expected.size) {
        return Ok(());
    }
    let Ok(_guard) = LOCK.try_lock() else {
        return Ok(());
    };
    worlds::real_dir(root)?;
    if worlds::room(root)? < MAX * 4 + expected.size {
        return Ok(());
    }
    let _root = pin_dir(root)?;
    let dir = assets::folder(root, DIR)?;
    let _folder = pin_dir(&dir)?;
    worlds::real_dir(&dir)?;
    let target = path(&dir, expected)?;
    if exists(&target)? {
        return Ok(());
    }
    if !fits(&dir, expected.size)? {
        return Ok(());
    }
    let tmp = dir.join(format!(
        ".{:016x}.part",
        getrandom::u64().map_err(|_| DISK)?
    ));
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .access_mode(GENERIC_WRITE | DELETE)
        .share_mode(0)
        .open(&tmp)
        .map_err(|_| DISK)?;
    let result: Check<()> = (|| {
        source.rewind().map_err(|_| DISK)?;
        expected.copy(source, &mut file, &mut |_| Ok(()))?;
        file.sync_all().map_err(|_| DISK)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = delete_handle(&file);
    }
    result?;
    drop(file);
    crate::market::move_new(&tmp, &target)
}
#[derive(serde::Serialize, Default)]
pub(crate) struct Summary {
    bytes: u64,
    removable: u64,
    count: usize,
    ticket: String,
}
fn verified(dir: &Path, id: &str, size: u64, remove: bool) -> Check<File> {
    let expected = Expected {
        sha512: id,
        size,
        sha1: None,
    };
    let p = path(dir, &expected)?;
    worlds::real_dir(dir)?;
    let mut f = File::options()
        .access_mode(if remove {
            GENERIC_READ | DELETE
        } else {
            GENERIC_READ
        })
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(p)
        .map_err(|_| CHANGED)?;
    if !worlds::single_handle(&f) {
        return Err(CHANGED);
    }
    expected.copy(&mut f, &mut std::io::sink(), &mut |_| Ok(()))?;
    Ok(f)
}
fn inspect(root: &Path, confirm: Option<&str>) -> Check<Summary> {
    let _guard = LOCK.lock().map_err(|_| CHANGED)?;
    worlds::real_dir(root)?;
    if !exists(&root.join(DIR))? {
        return Ok(Summary::default());
    }
    let _root = pin_dir(root)?;
    let dir = directory(root)?;
    let _folder = pin_dir(&dir)?;
    let mut summary = Summary::default();
    let mut ids = vec![];
    let mut digest = Sha512::new();
    for (id, size) in files(&dir)? {
        summary.bytes += size;
        if summary.bytes > MAX * 2 {
            return Err("缓存超过检查上限，未执行清理。");
        }
        if verified(&dir, &id, size, false).is_ok() {
            summary.removable += size;
            digest.update(id.as_bytes());
            ids.push((id, size));
        }
    }
    summary.ticket = hex(&digest.finalize());
    summary.count = ids.len();
    if let Some(ticket) = confirm {
        if ticket != summary.ticket {
            return Err(CHANGED);
        }
        for (id, size) in ids {
            let handle = verified(&dir, &id, size, true)?;
            delete_handle(&handle)?;
            summary.bytes -= size;
        }
        summary.removable = 0;
        summary.count = 0;
        summary.ticket.clear();
    }
    Ok(summary)
}
#[tauri::command]
pub(crate) async fn download_cache(confirm: Option<String>) -> Check<Summary> {
    tauri::async_runtime::spawn_blocking(move || inspect(&assets::lab_root()?, confirm.as_deref()))
        .await
        .map_err(|_| DISK)?
}
#[cfg(test)]
mod tests {
    use super::*;
    use sha1::Sha1;
    #[test]
    fn isolated_reuse_dual_checks_and_scoped_removal() {
        let root = crate::market::tests::scratch("immutable-cache");
        let bytes = b"test-artifact";
        let sha512 = hex(&Sha512::digest(bytes));
        let sha1 = hex(&Sha1::digest(bytes));
        let expected = Expected {
            size: bytes.len() as u64,
            sha512: &sha512,
            sha1: Some(&sha1),
        };
        let first = root.join("first");
        let second = root.join("second");
        let mut src = File::create_new(&first).unwrap();
        super::super::cached_file(
            Some(&root),
            &expected,
            &mut src,
            |_| Ok(()),
            || Ok(&bytes[..]),
        )
        .unwrap();
        drop(src);
        fs::write(&first, b"modified").unwrap();
        let mut out = File::create_new(&second).unwrap();
        let wrong = Expected {
            sha1: Some("invalid"),
            ..expected
        };
        assert!(!reuse(&root, &wrong, &mut out, &mut |_| Ok(())).unwrap());
        assert_eq!(out.metadata().unwrap().len(), 0);
        assert_eq!(
            reuse(&root, &expected, &mut out, &mut |_| Err("cancelled")),
            Err("cancelled")
        );
        super::super::cached_file(
            Some(&root),
            &expected,
            &mut out,
            |_| Ok(()),
            || -> Check<&[u8]> { panic!("cache hit must not use HTTP") },
        )
        .unwrap();
        drop(out);
        let dir = directory(&root).unwrap();
        let extra = dir.join("private.txt");
        fs::write(&extra, b"untouched").unwrap();
        let summary = inspect(&root, None).unwrap();
        assert_eq!((summary.count, summary.removable), (1, bytes.len() as u64));
        assert!(inspect(&root, Some("stale")).is_err());
        let cached = path(&dir, &expected).unwrap();
        fs::write(&cached, vec![0; bytes.len()]).unwrap();
        let mut retry = File::create_new(root.join("retry")).unwrap();
        assert!(!reuse(&root, &expected, &mut retry, &mut |_| Ok(())).unwrap());
        assert_eq!(retry.metadata().unwrap().len(), 0);
        drop(retry);
        assert!(inspect(&root, Some(&summary.ticket)).is_err());
        assert!(cached.exists());
        fs::write(&cached, bytes).unwrap();
        assert_eq!(inspect(&root, Some(&summary.ticket)).unwrap().bytes, 0);
        assert!(!cached.exists());
        assert_eq!(fs::read(&extra).unwrap(), b"untouched");
        assert_eq!(fs::read(&second).unwrap(), bytes);
        assert_eq!(fs::read(&first).unwrap(), b"modified");
        for p in [extra, first, second, root.join("retry")] {
            fs::remove_file(p).unwrap()
        }
        fs::remove_dir(dir).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn refuses_paths_and_oversize() {
        assert!(!eligible(&"../a".repeat(32), 42));
        assert!(!eligible(&"a".repeat(128), FILE_MAX + 1));
    }
}
