//! Fixed event vocabulary only. Never serialize user input, paths, stack traces,
//! downloaded text, authorization data or game logs into a diagnostic report.
use crate::{assets, layout, worlds};
use std::{
    fs::{self, File},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
const IO: &str = "无法写入诊断文件，请检查日志目录权限和可用空间。";
const LIMIT: u64 = 256 * 1024;
static SERIAL: Mutex<()> = Mutex::new(());
static EVENTS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
type Check<T> = Result<T, &'static str>;
pub fn directory() -> Check<PathBuf> {
    let base = if layout::data_mode()? == "legacy" {
        layout::root()?
    } else {
        layout::home()?
    };
    assets::folder(&base, "logs")
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn append(dir: &Path, event: &'static str) -> Check<()> {
    worlds::real_dir(dir)?;
    let path = dir.join("launcher.log");
    let old = dir.join("launcher.previous.log");
    match fs::symlink_metadata(&path) {
        Ok(m) => {
            if !worlds::single_file(&path) {
                return Err(IO);
            }
            if m.len() >= LIMIT {
                if fs::symlink_metadata(&old).is_ok() && !worlds::single_file(&old) {
                    return Err(IO);
                }
                fs::rename(&path, old).map_err(|_| IO)?;
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(_) => return Err(IO),
    }
    let mut f = File::options()
        .append(true)
        .create(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| IO)?;
    if !worlds::single_handle(&f) {
        return Err(IO);
    }
    writeln!(f, "{} {event}", now()).map_err(|_| IO)
}
pub fn event(code: &'static str) {
    let Ok(_guard) = SERIAL.lock() else { return };
    let failed = directory().and_then(|dir| append(&dir, code)).is_err();
    if let Ok(mut list) = EVENTS.lock() {
        list.push(code);
        if failed {
            list.push("WARN LOG_UNAVAILABLE")
        }
        let n = list.len().saturating_sub(40);
        list.drain(..n);
    }
}
#[tauri::command]
pub fn ui_failure() {
    event("ERROR UI_RENDER")
}
#[tauri::command]
pub async fn export_diagnostics() -> Check<()> {
    tauri::async_runtime::spawn_blocking(|| {
        let dir = directory()?;
        let root = layout::root()?;
        let mut id = [0u8; 8];
        getrandom::fill(&mut id).map_err(|_| IO)?;
        let path = dir.join(format!("RedTick-{}-{}.json", now(), crate::lab::hex(&id)));
        let events = EVENTS.lock().map_err(|_| IO)?.clone();
        let java_present = [8, 17, 21, 25]
            .into_iter()
            .any(|v| crate::runtime::present(&root, v));
        let report = serde_json::json!({
            "version":env!("CARGO_PKG_VERSION"),"arch":std::env::consts::ARCH,
            "layout":layout::data_mode()?,"recentEvents":events,
            "cataloguePresent":worlds::single_file(&root.join("profiles.json")),
            "settingsReadable":crate::preferences::read(&root).is_ok(),
            "javaFolderPresent":java_present,
            "gameBusy":crate::game::busy(),"unixTime":now()
        });
        let mut output = File::create_new(path).map_err(|_| IO)?;
        output
            .write_all(&serde_json::to_vec_pretty(&report).map_err(|_| IO)?)
            .and_then(|_| output.sync_all())
            .map_err(|_| IO)?;
        crate::desktop_open(dir.to_str().ok_or(IO)?)
    })
    .await
    .map_err(|_| IO)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotation_rejects_linked_logs() {
        let dir = std::env::temp_dir().join(format!("rt-log-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let log = dir.join("launcher.log");
        File::create_new(&log).unwrap().set_len(LIMIT).unwrap();
        append(&dir, "INFO START").unwrap();
        assert!(dir.join("launcher.previous.log").is_file());
        let before = fs::read(&log).unwrap();
        fs::hard_link(&log, dir.join("another")).unwrap();
        assert!(append(&dir, "ERROR UI_RENDER").is_err());
        assert_eq!(before, fs::read(log).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }
}
