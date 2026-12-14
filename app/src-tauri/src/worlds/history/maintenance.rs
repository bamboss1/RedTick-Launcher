//! Verify and export use the exact V0.6 path + SHA-256 aggregate. No archive
//! path supplied by a user or ZIP file is ever used as a destination.
use super::*;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

pub(super) const CONFIRM: &str = "请重新核对该备份的名称和时间，确认后才能删除。";
const EXTRA: &str = "备份内有额外文件或不支持的内容，未删除。请先检查备份目录。";
const INCOMPLETE: &str =
    "删除备份时发生文件占用或权限异常。请检查实例目录内的 .rt-removing- 文件夹，原世界未改动。";

fn digest(
    snapshot: &Snapshot,
    mut visit: impl FnMut(usize, &Path, Option<u64>) -> Check<Option<[u8; 32]>>,
) -> Check<String> {
    let mut sum = Sha256::new();
    for (index, (rel, meta)) in snapshot.items.iter().enumerate() {
        advance(0)?;
        let name = rel.to_str().ok_or(LINKS)?;
        sum.update((name.len() as u64).to_be_bytes());
        sum.update(name.as_bytes());
        let hash = visit(index, rel, meta.map(|(size, _)| size))?;
        match (hash, meta) {
            (Some(value), Some(_)) => {
                sum.update([1]);
                sum.update(value);
            }
            (None, None) => sum.update([0]),
            _ => return Err(VERIFY),
        }
    }
    Ok(hex(&sum.finalize()))
}

fn checked(game: &Path, world: &Path) -> Check<Snapshot> {
    let (snap, _) = inspect(game, world, Action::Restore)?;
    let guard = Guard::acquire(world, &snap)?;
    let mut buf = vec![0; 256 * 1024];
    let sum = digest(&snap, |_, rel, size| {
        size.map(|len| stream(source(&world.join(rel))?, std::io::sink(), len, &mut buf))
            .transpose()
    })?;
    matches_backup(world, &sum, snap.total)?;
    guard.recheck(world)?;
    if inspect(game, world, Action::Restore)?.0 != snap {
        return Err(CHANGED);
    }
    Ok(snap)
}
pub(super) fn verify(game: &Path, world: &Path) -> Check<()> {
    checked(game, world).map(|_| ())
}

pub(super) fn export(game: &Path, world: &Path) -> Check<String> {
    let (snap, _) = inspect(game, world, Action::Restore)?;
    let guard = Guard::acquire(world, &snap)?;
    let overhead = snap
        .items
        .iter()
        .map(|(path, _)| 256 + path.as_os_str().len() as u64 * 2)
        .sum::<u64>();
    if room(game)? < snap.total + overhead + 64 * 1024 * 1024 {
        return Err("空间不足，请至少额外保留 64 MiB 用于导出。");
    }
    let dir = assets::folder(game.parent().ok_or(DISK)?, "exports")?;
    real_dir(&dir)?;
    disjoint(world, &dir)?;
    let key = nonce()?;
    let temp = dir.join(format!(".rt-{key}.part"));
    let target = dir.join(format!("RedTick-world-{key}.zip"));
    let mut stage = Staging::default();
    let mut zip = ZipWriter::new(stage.file(&temp)?);
    // Stored entries avoid unbounded compression time and preserve import
    // compatibility for highly compressible, already-compressed region data.
    let mode = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut buf = vec![0; 256 * 1024];
    let sum = digest(&snap, |_, rel, size| {
        let name = rel.to_str().ok_or(LINKS)?.replace('\\', "/");
        if let Some(len) = size {
            zip.start_file(name, mode.large_file(len >= u32::MAX as u64))
                .map_err(|_| DISK)?;
            Ok(Some(stream(
                source(&world.join(rel))?,
                &mut zip,
                len,
                &mut buf,
            )?))
        } else {
            zip.add_directory(format!("{name}/"), mode)
                .map_err(|_| DISK)?;
            Ok(None)
        }
    })?;
    zip.finish()
        .map_err(|_| DISK)?
        .sync_all()
        .map_err(|_| DISK)?;
    matches_backup(world, &sum, snap.total)?;
    guard.recheck(world)?;
    if inspect(game, world, Action::Restore)?.0 != snap {
        return Err(CHANGED);
    }
    let mut archive = ZipArchive::new(source(&temp)?).map_err(|_| VERIFY)?;
    if archive.len() != snap.items.len() {
        return Err(VERIFY);
    }
    let check = digest(&snap, |index, rel, size| {
        let mut entry = archive.by_index(index).map_err(|_| VERIFY)?;
        let mut name = rel.to_str().ok_or(LINKS)?.replace('\\', "/");
        if size.is_none() {
            name.push('/');
        }
        if entry.name_raw() != name.as_bytes() || entry.size() != size.unwrap_or(0) {
            return Err(VERIFY);
        }
        size.map(|len| stream(&mut entry, std::io::sink(), len, &mut buf))
            .transpose()
    })?;
    drop(archive);
    if check != sum {
        return Err(VERIFY);
    }
    advance(0)?;
    publish(&temp, &target)?;
    stage.0.clear();
    Ok(target.to_string_lossy().into_owned())
}

fn removable(base: &Path) -> Check<bool> {
    real_dir(base)?;
    for item in fs::read_dir(base).map_err(|_| DISK)? {
        let path = item.map_err(|_| DISK)?.path();
        match label(&path)?.as_str() {
            "world" if regular(&path, true) => (),
            "sha256" | MANIFEST if single_file(&path) => (),
            _ => return Err(EXTRA),
        }
    }
    if exists(&base.join("world/session.lock"))? {
        return Err(EXTRA);
    }
    exists(&base.join(MANIFEST))
}

// Only delete a validated backup after a current, explicit confirmation.
// Detach by a no-overwrite rename and revalidate before deleting any content.
// Unknown children are never traversed by a recursive directory deletion.
pub(super) fn remove(game: &Path, world: &Path, confirmed: bool, modified: u64) -> Check<()> {
    if !confirmed {
        return Err(CONFIRM);
    }
    let base = world.parent().ok_or(LINKS)?;
    let dir = base.parent().ok_or(LINKS)?;
    let location = if store(game, Location::Instance, false)?.as_deref() == Some(dir) {
        Location::Instance
    } else if store(game, Location::Archive, false)?.as_deref() == Some(dir) {
        Location::Archive
    } else {
        return Err(LINKS);
    };
    if world != base.join("world") || entry(base, location)?.modified != modified {
        return Err(CONFIRM);
    }
    let has_record = removable(base)?;
    let snap = checked(game, world)?;
    let digest = read_sum(base)?;
    let detached = game
        .parent()
        .ok_or(DISK)?
        .join(format!(".rt-removing-{}", nonce()?));
    advance(0)?;
    publish(base, &detached)?;
    let root = detached.join("world");
    let confirm = || -> Check<()> {
        if removable(&detached)? != has_record
            || entry(&detached, location)?.modified != modified
            || read_sum(&detached)? != digest
            || checked(game, &root)? != snap
        {
            return Err(CHANGED);
        }
        Ok(())
    };
    if let Err(err) = confirm() {
        publish(&detached, base).map_err(|_| INCOMPLETE)?;
        return Err(err);
    }
    for (rel, meta) in snap.items.iter().rev() {
        let path = root.join(rel);
        real_dir(path.parent().ok_or(LINKS)?)?;
        if meta.is_some() && single_file(&path) {
            fs::remove_file(path).map_err(|_| INCOMPLETE)?;
        } else if meta.is_none() && regular(&path, true) {
            fs::remove_dir(path).map_err(|_| INCOMPLETE)?;
        } else {
            return Err(INCOMPLETE);
        }
    }
    real_dir(&root)?;
    fs::remove_dir(root).map_err(|_| INCOMPLETE)?;
    for file in [Some("sha256"), has_record.then_some(MANIFEST)]
        .into_iter()
        .flatten()
    {
        real_dir(&detached)?;
        let path = detached.join(file);
        if !single_file(&path) {
            return Err(INCOMPLETE);
        }
        fs::remove_file(path).map_err(|_| INCOMPLETE)?;
    }
    fs::remove_dir(detached).map_err(|_| INCOMPLETE)
}
