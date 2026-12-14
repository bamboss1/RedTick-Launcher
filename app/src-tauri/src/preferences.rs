//! Only known values are persisted. No JVM switches, credentials or caller-provided paths.
use crate::{assets, worlds};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
};

type Check<T> = Result<T, &'static str>;
const BAD: &str =
    "启动器设置不可用，未重置。请退出后备份 defaults.json，检查同目录的 defaults.json.bak。";
const IO: &str = "无法保存启动器设置，请检查目录权限和磁盘空间。";
static WRITE: Mutex<()> = Mutex::new(());
static WORKERS: AtomicUsize = AtomicUsize::new(6);
static RETRIES: AtomicUsize = AtomicUsize::new(2);
pub(crate) fn parallelism() -> usize {
    WORKERS.load(Ordering::Relaxed)
}
pub(crate) fn retries() -> u64 {
    RETRIES.load(Ordering::Relaxed) as u64
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    #[serde(default)]
    pub java: Option<u16>,
    #[serde(default)]
    pub xms: Option<u16>,
    pub mode: crate::performance::Mode,
    pub limit: Option<u64>,
    pub window: Option<[u16; 2]>,
    #[serde(default)]
    pub fullscreen: bool,
    pub parallelism: usize,
    pub retries: usize,
    pub compact: bool,
    pub animation: bool,
    pub skin: bool,
    pub direct: bool,
    pub notifications: bool,
}
impl Default for Defaults {
    fn default() -> Self {
        Self {
            java: None,
            xms: None,
            mode: crate::performance::Mode::Balanced,
            limit: None,
            window: None,
            fullscreen: false,
            parallelism: 6,
            retries: 2,
            compact: false,
            animation: true,
            skin: true,
            direct: false,
            notifications: true,
        }
    }
}
pub(crate) fn validate_display(fullscreen: bool, window: Option<[u16; 2]>) -> Check<()> {
    if let Some([width, height]) = window {
        if fullscreen {
            return Err("全屏启动时不能同时指定窗口尺寸。");
        }
        if !(640..=7680).contains(&width) || !(360..=4320).contains(&height) {
            return Err("游戏窗口尺寸超出范围。");
        }
    }
    Ok(())
}

impl Defaults {
    fn validate(&self) -> Check<()> {
        crate::runtime::validate_choice(self.java)?;
        crate::profiles::validate_xms(self.xms)?;
        if !(1..=6).contains(&self.parallelism)
            || self.retries > 4
            || self
                .limit
                .is_some_and(|x| !(2048..=4096).contains(&x) || x % 256 != 0)
        {
            return Err("设置超出可用范围，未作更改。");
        }
        validate_display(self.fullscreen, self.window)
    }
}

fn load(file: &Path) -> Check<Defaults> {
    let mut bytes = Vec::new();
    worlds::source(file)
        .map_err(|_| BAD)?
        .take(8193)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD)?;
    if bytes.len() > 8192 {
        return Err(BAD);
    }
    let config: Defaults = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
    config.validate()?;
    Ok(config)
}
pub(crate) fn read(root: &Path) -> Check<Defaults> {
    let path = root.join("defaults.json");
    if assets::has_config(&path, BAD)? {
        load(&path)
    } else {
        Ok(Defaults::default())
    }
}
fn apply(root: &Path, value: Option<Defaults>) -> Check<Defaults> {
    let _write = WRITE.lock().map_err(|_| IO)?;
    let prev = read(root)?;
    let config = if let Some(next) = value {
        next.validate()?;
        let previous = serde_json::to_vec_pretty(&prev).map_err(|_| IO)?;
        let output = serde_json::to_vec_pretty(&next).map_err(|_| IO)?;
        assets::save_config(&root.join("defaults.json"), &previous, &output)?;
        next
    } else {
        prev
    };
    WORKERS.store(config.parallelism, Ordering::Relaxed);
    RETRIES.store(config.retries, Ordering::Relaxed);
    Ok(config)
}
#[tauri::command]
pub fn preferences(value: Option<Defaults>) -> Check<Defaults> {
    apply(&assets::lab_root()?, value)
}

#[tauri::command]
pub fn open_location(kind: &str) -> Check<()> {
    // An unavailable external game disk must not hide local help or logs.
    let target = match kind {
        "profiles" => assets::folder(&assets::lab_root()?, "instances")?,
        "docs" => crate::layout::docs()?,
        "launcher" => crate::layout::home()?,
        "game" => assets::lab_root()?,
        "logs" => crate::journal::directory()?,
        "cache" => assets::lab_root()?.join("assets"),
        _ => return Err(BAD),
    };
    worlds::real_dir(&target).map_err(|_| "这个目录尚未生成或不可用。")?;
    crate::desktop_open(target.to_str().ok_or(BAD)?)
}
#[tauri::command]
pub async fn transfer_preferences(importing: bool) -> Check<Option<Defaults>> {
    let root = assets::lab_root()?;
    if importing {
        let file = rfd::AsyncFileDialog::new()
            .set_title("选择 RedTick Launcher 默认设置")
            .add_filter("RedTick Launcher", &["json"])
            .pick_file()
            .await;
        if let Some(f) = file {
            let path = f.path();
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_none_or(|n| !n.to_ascii_lowercase().starts_with("redtick-defaults"))
            {
                return Err("请选择导出的 redtick-defaults 文件。");
            }
            worlds::real_dir(path.parent().ok_or(BAD)?)?;
            return load(path).map(Some);
        }
        Ok(None)
    } else {
        let config = read(&root)?;
        let folder = assets::folder(&root, "exports")?;
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| IO)?
            .as_millis();
        let mut file = fs::File::create_new(folder.join(format!("redtick-defaults-{id}.json")))
            .map_err(|_| IO)?;
        std::io::Write::write_all(
            &mut file,
            &serde_json::to_vec_pretty(&config).map_err(|_| IO)?,
        )
        .and_then(|_| file.sync_all())
        .map_err(|_| IO)?;
        drop(file);
        crate::desktop_open(folder.to_str().ok_or(IO)?)?;
        Ok(Some(config))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fullscreen_defaults_are_backward_compatible_and_exclusive() {
        let mut legacy = serde_json::to_value(Defaults::default()).unwrap();
        legacy.as_object_mut().unwrap().remove("fullscreen");
        legacy["window"] = serde_json::json!([1280, 720]);
        let mut config: Defaults = serde_json::from_value(legacy).unwrap();
        assert!(!config.fullscreen);
        assert_eq!(config.window, Some([1280, 720]));
        config.validate().unwrap();
        config.fullscreen = true;
        assert!(config.validate().is_err());
        config.window = None;
        config.validate().unwrap();
        let encoded = serde_json::to_value(config).unwrap();
        assert_eq!(encoded["fullscreen"], true);
        assert!(encoded["window"].is_null());
        for size in [[640, 360], [7680, 4320]] {
            assert!(validate_display(false, Some(size)).is_ok());
        }
        for size in [[639, 360], [640, 359], [7681, 4320], [7680, 4321]] {
            assert!(validate_display(false, Some(size)).is_err());
        }
    }

    #[test]
    fn concurrent_changes_keep_a_valid_backup_and_reject_unknown_files() {
        let root =
            std::env::temp_dir().join(format!("rt-pref-并发 (日本語) {}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let primary = root.join("defaults.json");
        let backup = root.join("defaults.json.bak");
        std::thread::scope(|s| {
            for i in 0..8 {
                let dir = &root;
                s.spawn(move || {
                    let next = Defaults {
                        limit: Some(2048 + 256 * i),
                        ..Default::default()
                    };
                    apply(dir, Some(next)).unwrap();
                });
            }
        });
        let last = load(&primary).unwrap().limit.unwrap();
        let prior = load(&backup).unwrap().limit.unwrap();
        assert_ne!(last, prior);
        fs::remove_file(&primary).unwrap();
        assert!(apply(&root, Some(Defaults::default())).is_err());
        assert!(!primary.exists());
        fs::copy(&backup, &primary).unwrap();
        assert_eq!(read(&root).unwrap().limit, Some(prior));
        let unknown = root.join("foreign");
        fs::hard_link(&backup, &unknown).unwrap();
        let bytes = fs::read(&backup).unwrap();
        assert!(apply(&root, Some(Defaults::default())).is_err());
        assert_eq!(fs::read(&unknown).unwrap(), bytes);
        assert_eq!(fs::read(&primary).unwrap(), bytes);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn scoped_defaults_are_validated_and_atomic() {
        let root = std::env::temp_dir().join(format!("rt-pref-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let mut config = read(&root).unwrap();
        config.limit = Some(2560);
        apply(&root, Some(config.clone())).unwrap();
        config.limit = Some(1);
        assert!(apply(&root, Some(config)).is_err());
        assert_eq!(read(&root).unwrap().limit, Some(2560));
        fs::write(root.join("defaults.json"), "invalid").unwrap();
        assert!(apply(&root, Some(Defaults::default())).is_err());
        assert_eq!(fs::read(root.join("defaults.json")).unwrap(), b"invalid");
        fs::remove_dir_all(root).unwrap();
    }
}
