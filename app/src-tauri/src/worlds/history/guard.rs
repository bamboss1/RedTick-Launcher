//! A timestamp-only scan can miss a writer. Pin the source's regular files
//! against write/delete access while the copy is made, then rescan names.
use super::*;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_READ, FILE_SHARE_WRITE,
};

fn pin_file(path: &Path) -> Check<File> {
    let file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| CHANGED)?;
    if !single_handle(&file) {
        return Err(LINKS);
    }
    Ok(file)
}
pub(crate) fn pin_dir(path: &Path) -> Check<File> {
    let file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| CHANGED)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: file is open and owns this handle, info is writable.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
    if ok == 0
        || info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
            != FILE_ATTRIBUTE_DIRECTORY
    {
        return Err(LINKS);
    }
    Ok(file)
}

pub(crate) struct Guard {
    _files: Vec<File>,
    had_session: bool,
}
impl Guard {
    pub(in crate::worlds) fn acquire(root: &Path, expected: &Snapshot) -> Check<Self> {
        real_dir(root)?;
        let mut files = vec![pin_dir(root)?];
        let lock = root.join("session.lock");
        let had_session = exists(&lock)?;
        if had_session {
            let mut session = pin_file(&lock)?;
            session.read(&mut [0]).map_err(|_| CHANGED)?;
            files.push(session);
        }
        // Each parent precedes its children in Snapshot's sorted path order.
        // Invalidated directories cannot be exchanged for links unnoticed.
        for (rel, meta) in &expected.items {
            advance(0)?;
            let path = root.join(rel);
            let file = if meta.is_some() {
                pin_file(&path)?
            } else {
                pin_dir(&path)?
            };
            files.push(file);
        }
        let guard = Self {
            _files: files,
            had_session,
        };
        guard.recheck(root)?;
        let mut snapshot = Snapshot::default();
        snapshot.add(root, PathBuf::new(), 0)?;
        snapshot.items.sort_unstable();
        if &snapshot != expected {
            return Err(CHANGED);
        }
        Ok(guard)
    }
    pub(in crate::worlds) fn recheck(&self, root: &Path) -> Check<()> {
        real_dir(root)?;
        if exists(&root.join("session.lock"))? != self.had_session {
            return Err(CHANGED);
        }
        Ok(())
    }
}
