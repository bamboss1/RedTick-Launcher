//! Publication and offline undo share one write-ahead transaction. The same
//! instance lease must be held from validation until the final journal rename.
use super::*;
use crate::worlds;
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_SHARE_DELETE, FILE_SHARE_READ,
};

pub(super) const ARCHIVE_DIR: &str = ".redtick-updates";
pub(super) struct ChangeFile<'a> {
    pub item: &'a Item,
    pub before: &'static str,
    pub after: &'static str,
    pub source: PathBuf,
    pub target: PathBuf,
}
pub(in crate::market) fn fingerprint<'a>(items: impl Iterator<Item = &'a Item>) -> Check<String> {
    let bytes = serde_json::to_vec(&items.collect::<Vec<_>>()).map_err(|_| BAD_INDEX)?;
    Ok(hex(&Sha512::digest(bytes)))
}

pub(super) type Identity = (u32, u32, u32);
pub(super) fn identity(file: &File) -> Check<Identity> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the file and the output buffer live through this call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || !worlds::single_handle(file)
    {
        return Err(CHANGED);
    }
    Ok((
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ))
}

// Keep a read handle that permits rename but excludes writers. Validate the
// path still refers to that exact file immediately before each forward/undo move.
fn lock(change: &ChangeFile<'_>) -> Check<File> {
    worlds::real_dir(change.target.parent().ok_or(DISK)?)?;
    if !missing(&change.target) {
        return Err(CONFLICT);
    }
    lock_verified(&change.source, change.item)
}
pub(in crate::market) fn lock_verified(path: &Path, item: &Item) -> Check<File> {
    worlds::real_dir(path.parent().ok_or(DISK)?)?;
    let file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| CONFLICT)?;
    if !worlds::single_handle(&file) {
        return Err(CONFLICT);
    }
    verified_copy(&file, std::io::sink(), item).map_err(|_| CONFLICT)?;
    Ok(file)
}
fn same(file: &File, path: &Path) -> Check<()> {
    if identity(file)? != identity(&local_file(path)?)? {
        return Err(CHANGED);
    }
    Ok(())
}
pub(in crate::market) fn relocate(file: &File, source: &Path, target: &Path) -> Check<()> {
    same(file, source)?;
    worlds::real_dir(target.parent().ok_or(DISK)?)?;
    move_new(source, target)
}
fn intact(game: &Path, digest: &str) -> Check<()> {
    if hex(&Sha512::digest(recovery::read(
        &game.join(recovery::RECORD),
    )?)) != digest
    {
        return Err(recovery::INTERRUPTED);
    }
    Ok(())
}
pub(super) fn apply(
    game: &Path,
    old: &[u8],
    next: &[u8],
    moves: &[ChangeFile<'_>],
    // A first install needs interruption recovery but is not an update.
    archive: Option<(&str, bool)>,
) -> Check<()> {
    let _guard = batch::Commit::start();
    if moves.is_empty() || moves.len() > 64 || old.len() > 1048576 || next.len() > 1048576 {
        return Err(BAD_INDEX);
    }
    if recovery::pending(game) {
        return Err(recovery::INTERRUPTED);
    }
    let mut versions = HashSet::new();
    if moves
        .iter()
        .any(|m| !versions.insert(m.item.version.to_ascii_lowercase()))
    {
        return Err(DUP);
    }
    let snapshot = if let Some((id, rollback)) = archive {
        assets::folder(game, ARCHIVE_DIR)?;
        let created = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| DISK)?
            .as_micros()
            .try_into()
            .map_err(|_| DISK)?;
        Some(recovery::Snapshot {
            instance: id.to_owned(),
            created,
            rollback,
            after: moves.iter().map(|m| m.after.to_owned()).collect(),
            fingerprint: fingerprint(moves.iter().map(|m| m.item))?,
        })
    } else {
        None
    };
    let created = snapshot.as_ref().map(|s| s.created);
    let guards = moves.iter().map(lock).collect::<Check<Vec<_>>>()?;
    if archive.is_some()
        && moves
            .iter()
            .any(|m| m.item.kind == Kind::Mod && m.before == "enabled")
    {
        worlds::before_mod_update(game)?;
    }
    // The backup may have consumed space after downloads were staged.
    transfer::space(game, (next.len() + old.len() * 2) as u64)?;
    if recovery::catalog(game)?.as_bytes() != old {
        return Err(CHANGED);
    }
    let before = moves
        .iter()
        .map(|m| (m.item.version.clone(), m.before.to_owned()))
        .collect();
    let digest = recovery::prepare(game, old, next, before, snapshot)?;
    let index = game.join(INDEX);
    let mut applied = 0;
    let mut wrote = false;
    let publish = (|| {
        if old != next {
            if recovery::catalog(game)?.as_bytes() != old {
                return Err(CHANGED);
            }
            assets::atomic_write(&index, next)?;
            wrote = true;
        }
        for (movement, file) in moves.iter().zip(&guards) {
            relocate(file, &movement.source, &movement.target)?;
            applied += 1;
        }
        for (movement, file) in moves.iter().zip(&guards) {
            same(file, &movement.target)?;
        }
        if recovery::catalog(game)?.as_bytes() != next {
            return Err(CHANGED);
        }
        intact(game, &digest)?;
        if let Some(time) = created {
            // One same-volume, no-replace rename is both the commit point and
            // the history entry. No crash window between two independent logs.
            let dir = game.join(ARCHIVE_DIR);
            worlds::real_dir(&dir)?;
            let name = format!("{time:016}-{}.json", &digest[..32]);
            move_new(&game.join(recovery::RECORD), &dir.join(name))
        } else {
            recovery::finish(game)
        }
    })();
    if let Err(error) = publish {
        for (movement, file) in moves[..applied].iter().zip(&guards).rev() {
            relocate(file, &movement.target, &movement.source)
                .map_err(|_| recovery::INTERRUPTED)?;
        }
        intact(game, &digest)?;
        if wrote {
            if recovery::catalog(game)?.as_bytes() != next {
                return Err(recovery::INTERRUPTED);
            }
            assets::atomic_write(&index, old).map_err(|_| recovery::INTERRUPTED)?;
        }
        recovery::finish(game)?;
        return Err(error);
    }
    Ok(())
}
