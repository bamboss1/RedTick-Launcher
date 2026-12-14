//! A bounded durable ledger of user-approved game operations. No path, URL,
//! pack ticket or trust decision is replayed. Retrying enters the normal
//! installation/repair commands and rechecks the shared content by hash.
use super::{atomic_write, Check, STOP};
use crate::profiles::{self, Instance, Loader};
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::Path, sync::Mutex};

const FILE: &str = "download-tasks.json";
const BAD: &str =
    "无法安全读取下载任务。已保留 download-tasks.json，请检查独立目录中的记录与权限。";
const MAX_BYTES: u64 = 128 * 1024;
const CAPACITY: usize = 32;
const BUSY: &str = "任务仍在运行，请先暂停或取消。";
const STALE: &str = "下载目标已变化，请重新打开下载任务。";
const EXISTS: &str = "目标目录已存在或无法安全检查。请核对实例列表，原目录已保留，不会覆盖。";

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum Phase {
    Running,
    Complete,
    Paused,
    Failed,
    Cancelled,
    // Derived when displaying a previous session, never trusted on disk.
    #[serde(skip_deserializing)]
    Interrupted,
    #[serde(skip_deserializing)]
    Blocked,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Record {
    key: String,
    version: String,
    loader: Option<Loader>,
    profile: Option<Instance>,
    pack: bool,
    phase: Phase,
    message: String,
}

impl Record {
    pub(super) fn repair(version: &str, loader: Option<Loader>) -> Self {
        let choice = serde_json::to_value(loader).unwrap_or_default();
        Self {
            key: format!("repair-{version}-{}", choice.as_str().unwrap_or("all")),
            version: version.to_owned(),
            loader,
            profile: None,
            pack: false,
            phase: Phase::Running,
            message: String::new(),
        }
    }
    pub(super) fn installation(profile: &Instance, pack: bool) -> Self {
        Self {
            key: format!("install-{}", profile.id),
            version: profile.version.clone(),
            loader: Some(profile.loader),
            profile: Some(profile.clone()),
            pack,
            phase: Phase::Running,
            message: String::new(),
        }
    }
    fn valid(&self) -> bool {
        if !crate::versions::supported(&self.version)
            || (self.loader.is_none() && !self.version.starts_with("26."))
            || self
                .loader
                .is_some_and(|loader| !crate::versions::compatible(&self.version, loader))
            || self.message.len() > 1024
            || self.message.chars().any(char::is_control)
        {
            return false;
        }
        if let Some(v) = &self.profile {
            !v.archived
                && profiles::validate(v).is_ok()
                && self.version == v.version
                && self.loader == Some(v.loader)
                && self.key == format!("install-{}", v.id)
        } else {
            !self.pack && self.key == Self::repair(&self.version, self.loader).key
        }
    }
    fn vacant(&self, root: &Path) -> bool {
        let Some(v) = &self.profile else { return true };
        let dir = root.join("instances");
        let absent = |p| matches!(fs::symlink_metadata(p), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
        absent(dir.clone())
            || (crate::worlds::real_dir(&dir).is_ok()
                && absent(dir.join(&v.id))
                && absent(dir.join(format!("pending-{}", v.id))))
    }
    fn finished(&self) -> bool {
        matches!(self.phase, Phase::Complete | Phase::Cancelled)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    schema: u8,
    entries: Vec<Record>,
}
impl Ledger {
    fn read(root: &Path) -> Check<Self> {
        let path = root.join(FILE);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    schema: 1,
                    entries: vec![],
                })
            }
            Ok(m) if m.len() <= MAX_BYTES => (),
            _ => return Err(BAD),
        }
        let input = crate::worlds::source(&path).map_err(|_| BAD)?;
        let value: Self = serde_json::from_reader(input.take(MAX_BYTES + 1)).map_err(|_| BAD)?;
        let mut keys = std::collections::HashSet::new();
        if value.schema != 1
            || value.entries.len() > CAPACITY
            || value
                .entries
                .iter()
                .any(|r| !r.valid() || !keys.insert(r.key.to_ascii_lowercase()))
        {
            return Err(BAD);
        }
        Ok(value)
    }
    fn save(&self, root: &Path) -> Check<()> {
        let data = serde_json::to_vec(self).map_err(|_| BAD)?;
        if data.len() as u64 > MAX_BYTES {
            return Err(BAD);
        }
        atomic_write(&root.join(FILE), &data)
    }
    fn claim(&mut self, root: &Path, record: Record) -> Check<()> {
        if !record.valid() {
            return Err(STALE);
        }
        if !record.vacant(root) {
            return Err(EXISTS);
        }
        if let Some(pos) = self
            .entries
            .iter()
            .position(|e| e.key.eq_ignore_ascii_case(&record.key))
        {
            let old = &self.entries[pos];
            if old.key != record.key
                || old.version != record.version
                || old.loader != record.loader
                || old.pack != record.pack
            {
                return Err(STALE);
            }
            self.entries.remove(pos);
        }
        self.entries.insert(0, record);
        // Never silently evict an interrupted, failed or paused target.
        let mut history = 0;
        self.entries.retain(|e| {
            if !e.finished() {
                return true;
            }
            history += 1;
            history <= 12
        });
        if self.entries.len() > CAPACITY {
            let Some(last) = self.entries.iter().rposition(Record::finished) else {
                return Err("未完成任务过多，请先在下载任务中继续或移除部分记录。");
            };
            self.entries.remove(last);
        }
        self.save(root)
    }
    fn display(self, root: &Path, live: Option<&Active>) -> Vec<Record> {
        self.entries
            .into_iter()
            .map(|mut r| {
                if live.is_some_and(|a| a.key == r.key) {
                    r.phase = Phase::Running;
                } else if !r.finished() && !r.vacant(root) {
                    r.phase = Phase::Blocked;
                    r.message = EXISTS.into();
                } else if r.phase == Phase::Running {
                    r.phase = Phase::Interrupted;
                    r.message =
                        "上次任务中断。继续时会重新校验本地文件，仅补齐缺失或损坏的部分。".into();
                }
                r
            })
            .collect()
    }
}

struct Active {
    key: String,
    id: Option<String>,
    version: String,
    loader: Option<Loader>,
    cancel: Option<bool>,
}

#[derive(Default)]
struct Session {
    current: Option<Active>,
    // A failed final write must never hide the actual result behind the
    // previous "running" marker. Flush this result with the next valid change.
    unsaved: Option<(String, Phase, String)>,
}
static SESSION: Mutex<Session> = Mutex::new(Session {
    current: None,
    unsaved: None,
});
fn session() -> std::sync::MutexGuard<'static, Session> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

impl Session {
    fn read(&self, root: &Path) -> Check<Ledger> {
        let mut ledger = Ledger::read(root)?;
        if let Some((key, phase, message)) = &self.unsaved {
            if let Some(entry) = ledger.entries.iter_mut().find(|r| &r.key == key) {
                entry.phase = *phase;
                entry.message.clone_from(message);
            }
        }
        Ok(ledger)
    }
    fn begin(&mut self, root: &Path, record: Record) -> Check<()> {
        if self.current.is_some() {
            return Err(BUSY);
        }
        let current = Active {
            key: record.key.clone(),
            id: record.profile.as_ref().map(|p| p.id.clone()),
            version: record.version.clone(),
            loader: record.loader,
            cancel: None,
        };
        self.read(root)?.claim(root, record)?;
        self.unsaved = None;
        self.current = Some(current);
        Ok(())
    }
    fn list(&self, root: &Path) -> Check<Vec<Record>> {
        let mut records = self.read(root)?.display(root, self.current.as_ref());
        if let Some((key, ..)) = &self.unsaved {
            if let Some(r) = records.iter_mut().find(|r| &r.key == key) {
                r.message
                    .push_str(" 任务记录未能写入磁盘，重启后请核对实例。");
            }
        }
        Ok(records)
    }
    fn forget(&mut self, root: &Path, key: &str) -> Check<()> {
        if self.current.as_ref().is_some_and(|a| a.key == key) {
            return Err(BUSY);
        }
        let mut ledger = self.read(root)?;
        ledger.entries.retain(|r| r.key != key);
        ledger.save(root)?;
        self.unsaved = None;
        Ok(())
    }
    fn interrupt(
        &mut self,
        root: Check<&Path>,
        id: Option<&str>,
        version: &str,
        loader: Option<Loader>,
        cancel: bool,
    ) -> Check<()> {
        let job = self
            .current
            .as_mut()
            .filter(|a| a.id.as_deref() == id && a.version == version && a.loader == loader)
            .ok_or(STALE)?;
        if job.cancel.is_none() {
            let phase = if cancel {
                Phase::Cancelled
            } else {
                Phase::Paused
            };
            // A full disk is a reason to stop, never a reason to keep writing.
            job.cancel = Some(cancel);
            if root.and_then(|r| update(r, &job.key, phase, "")).is_err() {
                crate::journal::event("WARN DOWNLOAD_STOP_WRITE");
            }
        }
        Ok(())
    }
    fn finish(
        &mut self,
        root: Check<&Path>,
        result: Check<()>,
    ) -> Option<(&'static str, &'static str, bool)> {
        let job = self.current.take()?;
        let (phase, message) = outcome(result, job.cancel);
        let status = match phase {
            Phase::Complete => "complete",
            Phase::Paused => "paused",
            Phase::Cancelled => "cancelled",
            _ => "failed",
        };
        if root
            .and_then(|r| update(r, &job.key, phase, message))
            .is_err()
        {
            self.unsaved = Some((job.key, phase, message.into()));
            crate::journal::event("WARN DOWNLOAD_HISTORY_WRITE");
        }
        Some((status, message, job.id.is_none() && job.loader.is_none()))
    }
}

fn update(root: &Path, key: &str, phase: Phase, message: &str) -> Check<()> {
    let mut ledger = Ledger::read(root)?;
    let entry = ledger
        .entries
        .iter_mut()
        .find(|r| r.key == key)
        .ok_or(STALE)?;
    entry.phase = phase;
    entry.message = message
        .chars()
        .filter(|ch| !ch.is_control())
        .take(256)
        .collect();
    ledger.save(root)
}

fn outcome(result: Check<()>, cancel: Option<bool>) -> (Phase, &'static str) {
    match result {
        Ok(()) => (Phase::Complete, ""),
        Err(STOP | "已取消安装。") if cancel == Some(true) => {
            (Phase::Cancelled, "已取消，已校验的游戏文件可复用。")
        }
        Err(STOP | "已取消安装。") => {
            (Phase::Paused, "已暂停，继续时会复用已校验的游戏文件。")
        }
        Err(e) => (Phase::Failed, e),
    }
}

pub(super) fn begin(record: Record) -> Check<()> {
    session().begin(&super::lab_root()?, record)
}
pub(super) fn list() -> Check<Vec<Record>> {
    session().list(&super::lab_root()?)
}
pub(super) fn forget(key: &str) -> Check<()> {
    session().forget(&super::lab_root()?, key)
}
pub(super) fn interrupt(
    id: Option<&str>,
    version: &str,
    loader: Option<Loader>,
    cancel: bool,
) -> Check<()> {
    let root = super::lab_root();
    session().interrupt(root.as_deref().map_err(|e| *e), id, version, loader, cancel)?;
    super::PAUSE.store(true, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}
pub(super) fn finish(result: Check<()>) -> Option<(&'static str, &'static str, bool)> {
    let root = super::lab_root();
    session().finish(root.as_deref().map_err(|e| *e), result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let mut id = [0; 8];
            getrandom::fill(&mut id).unwrap();
            let root = std::env::temp_dir().join(format!("rt-download-{}", crate::lab::hex(&id)));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            // Only the exact test-owned files and empty folders are removed.
            let _ = fs::remove_file(self.0.join(FILE));
            let _ = fs::remove_dir(self.0.join("instances/pending-1234567890abcdef"));
            let _ = fs::remove_dir(self.0.join("instances"));
            let _ = fs::remove_dir(&self.0);
        }
    }
    fn profile() -> Instance {
        serde_json::from_value(json!({
            "id":"1234567890abcdef","name":"离线队列测试","version":"26.2",
            "loader":"fabric193","color":1,"mode":"balanced","limit":null
        }))
        .unwrap()
    }

    #[test]
    fn download_resume_keeps_original_target_and_ignores_missing_tickets() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let profile = profile();
        let mut first = Ledger::read(root).unwrap();
        first
            .claim(root, Record::installation(&profile, true))
            .unwrap();
        let saved = fs::read_to_string(root.join(FILE)).unwrap();
        assert!(!["ticket", "url", "token", "path"]
            .iter()
            .any(|s| saved.contains(s)));
        let entries = Ledger::read(root).unwrap().display(root, None);
        assert_eq!(entries[0].phase, Phase::Interrupted);
        assert!(entries[0].pack);
        assert_eq!(entries[0].profile.as_ref().unwrap().id, profile.id);
        assert_eq!(entries[0].loader, Some(Loader::Fabric193));
        assert_eq!(
            first.claim(root, Record::installation(&profile, false)),
            Err(STALE)
        );
        let other = Instance {
            loader: Loader::Vanilla,
            ..profile.clone()
        };
        assert_eq!(
            first.claim(root, Record::installation(&other, true)),
            Err(STALE)
        );
        fs::create_dir(root.join("instances")).unwrap();
        fs::create_dir(root.join(format!("instances/pending-{}", profile.id))).unwrap();
        assert_eq!(
            first.claim(root, Record::installation(&profile, true)),
            Err(EXISTS)
        );
        assert_eq!(
            Ledger::read(root).unwrap().display(root, None)[0].phase,
            Phase::Blocked
        );
        assert_eq!(fs::read_to_string(root.join(FILE)).unwrap(), saved);
    }

    #[test]
    fn download_ledger_survives_retries_and_rejects_forged_data() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let mut jobs = Ledger::read(root).unwrap();
        for choice in [
            None,
            Some(Loader::Vanilla),
            Some(Loader::Fabric193),
            Some(Loader::Fabric201),
        ] {
            jobs.claim(root, Record::repair("26.2", choice)).unwrap();
        }
        jobs.claim(root, Record::repair("26.2", Some(Loader::Vanilla)))
            .unwrap();
        assert_eq!(jobs.entries.len(), 4);
        jobs.entries[0].phase = Phase::Paused;
        jobs.entries[1].phase = Phase::Cancelled;
        jobs.save(root).unwrap();
        let records = Ledger::read(root).unwrap().display(root, None);
        assert_eq!(records[0].phase, Phase::Paused);
        assert_eq!(records[1].phase, Phase::Cancelled);
        let mut bad = serde_json::to_value(Record::installation(&profile(), false)).unwrap();
        bad["profile"]["id"] = json!("../remote");
        let installer = serde_json::to_value(Record::installation(&profile(), false)).unwrap();
        let mut forged = installer.clone();
        forged["url"] = json!("https://invalid.invalid/override");
        for data in [
            json!({"schema":2,"entries":[]}),
            json!({"schema":1,"entries":[bad]}),
            json!({"schema":1,"entries":[forged]}),
            json!({"schema":1,"entries":[installer,installer]}),
        ] {
            fs::write(root.join(FILE), data.to_string()).unwrap();
            assert!(matches!(Ledger::read(root), Err(BAD)));
            assert_eq!(
                fs::read_to_string(root.join(FILE)).unwrap(),
                data.to_string()
            );
        }
    }

    #[test]
    fn download_outcomes_distinguish_stop_publish_failure_and_storage_full() {
        assert_eq!(outcome(Err(STOP), Some(true)).0, Phase::Cancelled);
        assert_eq!(outcome(Err("已取消安装。"), Some(false)).0, Phase::Paused);
        assert_eq!(outcome(Ok(()), Some(true)).0, Phase::Complete);
        assert_eq!(outcome(Err("网络中断"), Some(true)).0, Phase::Failed);
        assert_eq!(
            super::super::disk_error(std::io::Error::from_raw_os_error(112)),
            super::super::FULL
        );
    }

    #[test]
    fn download_sessions_pause_resume_cancel_and_recover_without_live_state() {
        let fixture = Fixture::new();
        let root = fixture.0.as_path();
        let mut session = Session::default();
        let profile = profile();
        let make = || Record::installation(&profile, false);
        let key = make().key;
        session.begin(root, make()).unwrap();
        assert_eq!(session.begin(root, make()), Err(BUSY));
        assert_eq!(session.forget(root, &key), Err(BUSY));
        let loader = Some(profile.loader);
        assert_eq!(
            session.interrupt(Ok(root), None, "26.2", loader, false),
            Err(STALE)
        );
        assert_eq!(
            session.interrupt(Ok(root), Some(&profile.id), "26.2", None, false),
            Err(STALE)
        );
        session
            .interrupt(Ok(root), Some(&profile.id), "26.2", loader, false)
            .unwrap();
        assert_eq!(session.list(root).unwrap()[0].phase, Phase::Running);
        assert_eq!(
            Session::default().list(root).unwrap()[0].phase,
            Phase::Paused
        );
        assert_eq!(session.finish(Ok(root), Err(STOP)).unwrap().0, "paused");
        // Reopen from bytes only. No implicit worker or changed target.
        let mut restarted = Session::default();
        let resumed = restarted.list(root).unwrap().remove(0);
        assert_eq!(resumed.key, key);
        assert_eq!(resumed.phase, Phase::Paused);
        restarted
            .begin(
                root,
                Record::installation(resumed.profile.as_ref().unwrap(), false),
            )
            .unwrap();
        assert_eq!(restarted.list(root).unwrap().len(), 1);
        restarted
            .interrupt(Ok(root), Some(&profile.id), "26.2", loader, true)
            .unwrap();
        assert_eq!(
            restarted.finish(Ok(root), Err("已取消安装。")).unwrap().0,
            "cancelled"
        );
        let mut next = Session::default();
        assert_eq!(next.list(root).unwrap()[0].phase, Phase::Cancelled);
        next.forget(root, &key).unwrap();
        assert!(next.list(root).unwrap().is_empty());
    }

    #[test]
    fn download_final_write_failure_keeps_real_result_and_next_change_flushes_it() {
        let fixture = Fixture::new();
        let root = fixture.0.as_path();
        let mut session = Session::default();
        session.begin(root, Record::repair("26.2", None)).unwrap();
        assert_eq!(
            session.finish(Err(BAD), Err("磁盘空间不足")).unwrap().0,
            "failed"
        );
        let row = session.list(root).unwrap().remove(0);
        assert_eq!(row.phase, Phase::Failed);
        assert!(row.message.contains("磁盘空间不足") && row.message.contains("未能写入"));
        session
            .begin(root, Record::repair("26.2", Some(Loader::Vanilla)))
            .unwrap();
        let records = Session::default().list(root).unwrap();
        assert_eq!(records[0].phase, Phase::Interrupted);
        assert_eq!(records[1].phase, Phase::Failed);
        assert_eq!(records[1].message, "磁盘空间不足");
    }
}
