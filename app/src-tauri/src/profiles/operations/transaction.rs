//! Clone publication is a single non-replacing directory move. Migration
//! appends separately to the target with a durable receipt, never removing
//! originals. A new catalogue is published last while the game is locked.
use super::*;
use inventory::{index, matches, stream};
use std::collections::HashSet;

pub(super) const RECORD: &str = ".redtick-copy.json";
const INTERRUPTED: &str = "资源复制中断。文件已保留，请在目标实例的「实例管理」中确认恢复。";
const RECEIPT_LIMIT: u64 = 4 * 1024 * 1024;
// MoveFileW otherwise fails for staging paths over MAX_PATH. Canonicalise
// only verified local directories, never an untrusted file or final link.
fn move_staged(from: &Path, to: &Path) -> Check<()> {
    fn file(path: &Path) -> Check<PathBuf> {
        let parent = path.parent().ok_or(INVALID)?;
        worlds::real_dir(parent)?;
        let dir = fs::canonicalize(parent).map_err(|_| DISK)?;
        worlds::real_dir(&dir)?;
        Ok(dir.join(worlds::label(path)?))
    }
    worlds::publish(&file(from)?, &file(to)?)
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    ticket: String,
    files: Vec<Resource>,
    before: Option<String>,
    after: Option<String>,
}
struct Staging {
    base: PathBuf,
    game: PathBuf,
    paths: Vec<(PathBuf, FileKey)>,
    dirs: Vec<PathBuf>,
    keep: bool,
}
impl Staging {
    fn new(path: PathBuf) -> Check<Self> {
        worlds::real_dir(path.parent().ok_or(DISK)?)?;
        fs::create_dir(&path).map_err(|_| DISK)?;
        let game = path.join("game");
        let mut temp = Self {
            base: path.clone(),
            game: game.clone(),
            paths: vec![],
            dirs: vec![path],
            keep: false,
        };
        temp.directory(&game)?;
        Ok(temp)
    }
    fn directory(&mut self, path: &Path) -> Check<()> {
        if !self.dirs.iter().any(|d| d == path) {
            worlds::real_dir(path.parent().ok_or(DISK)?)?;
            fs::create_dir(path).map_err(|_| DISK)?;
            self.dirs.push(path.to_owned());
        }
        worlds::real_dir(path)
    }
    fn output(&mut self, path: PathBuf) -> Check<File> {
        self.directory(path.parent().ok_or(DISK)?)?;
        let file = File::create_new(&path).map_err(|_| DISK)?;
        self.paths.push((path, file_key(&file)?));
        Ok(file)
    }
    fn stage(&mut self, job: &Job) -> Check<()> {
        for f in &job.preview.files {
            let mut sink = self.output(f.path(&self.game))?;
            if stream(&f.path(&job.game), f.size, &mut sink)? != f.sha512 {
                return Err(STALE);
            }
            sink.sync_all().map_err(|_| DISK)?;
        }
        if job.clone.is_some() {
            if let Some(data) = &job.updated {
                let mut file = self.output(self.game.join(market::INDEX))?;
                file.write_all(data)
                    .and_then(|_| file.sync_all())
                    .map_err(|_| DISK)?;
            }
        }
        self.validate(job)
    }
    fn validate(&self, job: &Job) -> Check<()> {
        // A directory move must never accidentally publish unplanned files.
        let expected = self
            .paths
            .iter()
            .map(|(path, _)| path)
            .chain(self.dirs.iter())
            .collect::<HashSet<_>>();
        for dir in &self.dirs {
            worlds::real_dir(dir)?;
            for entry in fs::read_dir(dir).map_err(|_| DISK)? {
                let path = entry.map_err(|_| DISK)?.path();
                if !expected.contains(&path) {
                    return Err(STALE);
                }
            }
        }
        for f in &job.preview.files {
            matches(f, &self.game)?
        }
        if job.clone.is_some() && index(&self.game)? != job.updated {
            return Err(STALE);
        }
        Ok(())
    }
}
impl Drop for Staging {
    fn drop(&mut self) {
        if self.keep {
            return;
        }
        // Never recursively remove a tree: unknown files and links stay put.
        for (file, key) in &self.paths {
            if file.parent().is_some_and(|p| worlds::real_dir(p).is_ok())
                && worlds::source(file)
                    .and_then(|f| file_key(&f))
                    .is_ok_and(|fresh| fresh == *key)
            {
                let _ = fs::remove_file(file);
            }
        }
        for dir in self.dirs.iter().rev() {
            if worlds::real_dir(dir).is_ok() {
                let _ = fs::remove_dir(dir);
            }
        }
    }
}
type FileKey = (u32, u32, u32);
fn file_key(file: &File) -> Check<FileKey> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle belongs to the live File and info is writable for this call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(DISK);
    }
    Ok((
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ))
}
fn stage_path(game: &Path, ticket: &str) -> Check<PathBuf> {
    if ticket.len() != 32 || !ticket.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(INVALID);
    }
    Ok(game
        .parent()
        .ok_or(DISK)?
        .join(format!("resource-copy-{ticket}")))
}
fn receipt(game: &Path) -> Check<(Receipt, String)> {
    let bytes = small(&game.join(RECORD), RECEIPT_LIMIT)?;
    let r: Receipt = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    let mut names = HashSet::new();
    if r.files.is_empty()
        || r.files.len() > MAX_RESOURCES
        || r.files.iter().any(|f| !f.valid() || !names.insert(f.key()))
        || r.files.iter().map(|f| f.size).sum::<u64>() > MAX_BYTES
    {
        return Err(INVALID);
    }
    Ok((r, digest(&bytes)))
}
fn current(game: &Path) -> Check<Option<String>> {
    Ok(index(game)?.map(|b| digest(&b)))
}

pub(super) fn review(game: &Path) -> Check<(Vec<Resource>, bool, String)> {
    let (r, stamp) = receipt(game)?;
    let stage = stage_path(game, &r.ticket)?.join("game");
    worlds::real_dir(&stage)?;
    let hash = current(game)?;
    let mut moved = Vec::new();
    for f in &r.files {
        let staged = f.path(&stage);
        let dest = f.path(game);
        worlds::real_dir(staged.parent().ok_or(INVALID)?)?;
        worlds::real_dir(dest.parent().ok_or(INVALID)?)?;
        if exists(&staged)? {
            // A conflicting destination was not created by this transaction.
            matches(f, &stage)?;
        } else {
            matches(f, game)?;
            moved.push(f.clone());
        }
    }
    let complete = hash == r.after && moved.len() == r.files.len();
    if !complete && hash != r.before {
        return Err(CONFLICT);
    }
    if complete {
        market::verify_enabled(game)?
    }
    let state = digest(&json(&(stamp, &moved, complete))?);
    Ok((moved, complete, state))
}
fn close(game: &Path, hash: &str) -> Check<()> {
    let path = game.join(RECORD);
    if digest(&small(&path, RECEIPT_LIMIT)?) != hash {
        return Err(INTERRUPTED);
    }
    fs::remove_file(path).map_err(|_| INTERRUPTED)
}
pub(super) fn recover(game: &Path, expected: &str) -> Check<()> {
    let (r, stamp) = receipt(game)?;
    let (moved, complete, state) = review(game)?;
    if state != expected {
        return Err(STALE);
    }
    if !complete {
        let stage = stage_path(game, &r.ticket)?.join("game");
        for f in moved.iter().rev() {
            matches(f, game)?;
            move_staged(&f.path(game), &f.path(&stage))?;
        }
    }
    close(game, &stamp)
}
fn publish(stage: &mut Staging, game: &Path, job: &Job) -> Check<()> {
    let mut made = Vec::new();
    for f in &job.preview.files {
        let dir = game.join(f.kind.folder());
        if !exists(&dir)? {
            fs::create_dir(&dir).map_err(|_| DISK)?;
            made.push(dir.clone());
        }
        worlds::real_dir(&dir)?;
        if exists(&f.path(game))? {
            return Err(CONFLICT);
        }
    }
    if index(game)? != job.old || interrupted(game)? {
        return Err(STALE);
    }
    let before = job.old.as_ref().map(|v| digest(v));
    let after = job
        .updated
        .as_ref()
        .map(|v| digest(v))
        .or_else(|| before.clone());
    let receipt = json(&Receipt {
        ticket: job.preview.ticket.clone(),
        files: job.preview.files.clone(),
        before,
        after,
    })?;
    if receipt.len() as u64 > RECEIPT_LIMIT {
        return Err(INVALID);
    }
    let marker = stage.base.join("intent");
    let mut file = stage.output(marker.clone())?;
    file.write_all(&receipt)
        .and_then(|_| file.sync_all())
        .map_err(|_| DISK)?;
    drop(file);
    let stamp = digest(&receipt);
    if digest(&small(&marker, RECEIPT_LIMIT)?) != stamp {
        return Err(STALE);
    }
    move_staged(&marker, &game.join(RECORD))?;
    stage.keep = true;
    let result = (|| {
        for f in &job.preview.files {
            move_staged(&f.path(&stage.game), &f.path(game))?;
        }
        if index(game)? != job.old {
            return Err(STALE);
        }
        if let Some(bytes) = &job.updated {
            if job.old.is_some() {
                assets::atomic_write(&game.join(market::INDEX), bytes)?;
            } else {
                let staged = stage.game.join(market::INDEX);
                let mut out = stage.output(staged.clone())?;
                out.write_all(bytes)
                    .and_then(|_| out.sync_all())
                    .map_err(|_| DISK)?;
                drop(out);
                move_staged(&staged, &game.join(market::INDEX))?;
            }
        }
        Ok(())
    })();
    if let Err(err) = result {
        let (_, _, fingerprint) = review(game).map_err(|_| INTERRUPTED)?;
        recover(game, &fingerprint).map_err(|_| INTERRUPTED)?;
        stage.keep = false;
        for dir in made {
            if worlds::real_dir(&dir).is_ok() {
                let _ = fs::remove_dir(dir);
            }
        }
        return Err(err);
    }
    close(game, &stamp)?;
    stage.keep = false;
    Ok(())
}
pub(super) fn copy(root: &Path, job: &Job) -> Check<Catalogue> {
    if let Some(v) = &job.clone {
        let path = root.join("instances").join(format!("pending-{}", v.id));
        let mut stage = Staging::new(path)?;
        stage.stage(job)?;
        market::verify_enabled(&stage.game)?;
        let c = super::super::publish_new(root, v.clone(), &stage.base)?;
        stage.keep = true;
        Ok(c)
    } else {
        let game = job.to.as_deref().ok_or(INVALID)?;
        let mut stage = Staging::new(stage_path(game, &job.preview.ticket)?)?;
        stage.stage(job)?;
        publish(&mut stage, game, job)?;
        read(root)
    }
}
#[cfg(test)]
mod recovery_tests {
    use super::super::tests::{request, resources, setup};
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    #[test]
    fn second_file_locked_rolls_back_the_first() {
        let (root, src, b, dst) = setup();
        resources(&src);
        {
            let job = prepare(&root, &request(Some(&b)), &nonce().unwrap()).unwrap();
            let mut stage = Staging::new(stage_path(&dst, &job.preview.ticket).unwrap()).unwrap();
            stage.stage(&job).unwrap();
            let blocked = job.preview.files.last().unwrap().path(&stage.game);
            let lock = File::options()
                .read(true)
                .share_mode(1)
                .open(&blocked)
                .unwrap();
            assert!(publish(&mut stage, &dst, &job).is_err());
            assert!(!interrupted(&dst).unwrap());
            for f in &job.preview.files {
                assert!(!f.path(&dst).exists());
                assert!(f.path(&src).exists());
            }
            drop(lock);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn interrupted_publication_requires_preview_and_rejects_changed_files() {
        let (root, src, b, dst) = setup();
        resources(&src);
        let job = prepare(&root, &request(Some(&b)), &nonce().unwrap()).unwrap();
        let mut stage = Staging::new(stage_path(&dst, &job.preview.ticket).unwrap()).unwrap();
        stage.stage(&job).unwrap();
        stage.keep = true;
        for f in &job.preview.files {
            assets::folder(&dst, f.kind.folder()).unwrap();
        }
        let moved = job.preview.files[0].clone();
        let r = Receipt {
            ticket: job.preview.ticket.clone(),
            files: job.preview.files.clone(),
            before: None,
            after: None,
        };
        fs::write(dst.join(RECORD), json(&r).unwrap()).unwrap();
        worlds::publish(&moved.path(&stage.game), &moved.path(&dst)).unwrap();
        drop(job);
        assert!(lease(&dst).is_err());
        let req = Request {
            source: b.id,
            mode: Mode::Recover,
            name: None,
            target: None,
            kinds: vec![],
        };
        let (approval, p) = preview(&root, req.clone()).unwrap();
        assert!(!p.completed && p.files.len() == 1);
        fs::write(moved.path(&dst), b"oops").unwrap();
        assert!(execute(&root, approval).is_err());
        assert_eq!(fs::read(moved.path(&dst)).unwrap(), b"oops");
        fs::copy(moved.path(&src), moved.path(&dst)).unwrap();
        execute(&root, preview(&root, req).unwrap().0).unwrap();
        assert!(lease(&dst).is_ok());
        assert!(moved.path(&stage.game).exists());
        assert!(!moved.path(&dst).exists());
        fs::remove_dir_all(root).unwrap();
    }
}
