//! Resolve once per session. No IPC accepts a path. Switching roots is effective
//! only after restart, so running transfers can never be redirected.
use crate::{assets, library::regular, worlds};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};
use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

type Check<T> = Result<T, &'static str>;
const INVALID: &str = "独立目录标记或配置损坏。请先还原原目录或备份，勿覆盖已有游戏文件。";
const IO: &str = "无法访问独立数据目录。请将整个 RedTick Launcher 目录解压到本地可写文件夹，检查权限和磁盘空间。";
const BUSY: &str = "独立目录已被占用或不可写。请退出同一目录的启动器和更新程序后重试。";
const OWNER: &str = ".redtick-owner";
const LOCATION: &str = "game-location.json";
const MARKER: &str = "RTL.portable";
const V1: &str = "RedTick-1";
const V2: &str = "RedTick-2";
const MIXED: &str =
    "便携包与旧目录混用或缺少目录标记。请完整解压到独立的新文件夹，不要覆盖游戏目录。";
static LAYOUT: OnceLock<Layout> = OnceLock::new();
static CHANGE: Mutex<()> = Mutex::new(());
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Location {
    version: u8,
    path: PathBuf,
    token: String,
    enabled: bool,
}
struct Layout {
    base: PathBuf,
    data: PathBuf,
    root: PathBuf,
    portable: bool,
    modern: bool,
    external: bool,
    identity: Option<String>,
    _local: File,
    _external: Option<File>,
}
fn exists(path: &Path) -> Check<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        _ => Err(IO),
    }
}
fn small(path: &Path) -> Check<String> {
    let mut text = String::new();
    worlds::source(path)?
        .take(16385)
        .read_to_string(&mut text)
        .map_err(|_| INVALID)?;
    if text.len() > 16384 {
        return Err(INVALID);
    }
    Ok(text)
}
fn claim(parent: &Path) -> Check<File> {
    let file = parent.join("launcher.lock");
    let new = !exists(&file)?;
    if !new && !regular(&file, false) {
        return Err(INVALID);
    }
    let guard = File::options()
        .read(true)
        .write(true)
        .create_new(new)
        .truncate(false)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .share_mode(0)
        .open(file)
        .map_err(|_| BUSY)?;
    if !worlds::single_handle(&guard) {
        return Err(INVALID);
    }
    Ok(guard)
}
fn location(data: &Path) -> Check<Option<Location>> {
    let path = data.join(LOCATION);
    if !exists(&path)? {
        return Ok(None);
    }
    let cfg: Location = serde_json::from_str(&small(&path)?).map_err(|_| INVALID)?;
    if cfg.version != 1
        || cfg.token.len() != 32
        || !cfg.token.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(INVALID);
    }
    Ok(Some(cfg))
}
fn external(cfg: &Location, base: &Path, modern: bool) -> Check<()> {
    assets::independent(&cfg.path).map_err(|_|"外部独立游戏盘不可用。请接回原盘，或关闭程序并备份、移出 game-location.json 以返回默认目录。")?;
    if modern {
        worlds::disjoint(base, &cfg.path)?;
    }
    if small(&cfg.path.join(OWNER))? != cfg.token {
        return Err(INVALID);
    }
    Ok(())
}
fn compatible(path: &Path) -> Check<()> {
    if path
        .to_str()
        .is_none_or(|s| s.contains([';', '"', '\n', '\r', '$']))
    {
        return Err(
            "请将 RedTick Launcher 放在路径不含分号或美元符号的目录中，Java 无法使用当前路径。",
        );
    }
    Ok(())
}
fn owned_game(root: &Path, identity: &str) -> Check<()> {
    worlds::real_dir(root)?;
    if small(&root.join(OWNER)).map_err(|_| INVALID)? != identity || assets::foreign_game(root)? {
        return Err(INVALID);
    }
    Ok(())
}

fn inspect_folder(root: &Path, control: &Path, identity: &str) -> Check<()> {
    let initialized = control.join(".rtl-initialized");
    let initialized_before = exists(&initialized)?;
    if initialized_before && small(&initialized)? != "1" {
        return Err(INVALID);
    }
    let present = exists(root)?;
    if present {
        owned_game(root, identity)?;
    }
    let mut used = initialized_before;
    for name in [
        "webview",
        "redtick-jre",
        "redtick-jre-8",
        "redtick-jre-17",
        "redtick-jre-21",
    ] {
        let dir = control.join(name);
        if exists(&dir)? {
            worlds::real_dir(&dir)?;
            used = true;
        }
    }
    if !present && used {
        return Err("原游戏目录已移动或丢失。请恢复原 .minecraft 文件夹后重试，未新建替代目录。");
    }
    Ok(())
}

fn init_folder(root: &Path, control: &Path, identity: &str) -> Check<()> {
    // Repeat the inspection under the launcher lock. Never claim an
    // existing .minecraft, even if it looks empty.
    inspect_folder(root, control, identity)?;
    if !exists(root)? {
        fs::create_dir(root).map_err(|_| IO)?;
        worlds::real_dir(root)?;
        write_new(&root.join(OWNER), identity.as_bytes())?;
    }
    owned_game(root, identity)?;
    let initialized = control.join(".rtl-initialized");
    if !exists(&initialized)? {
        write_new(&initialized, b"1")?;
    }
    Ok(())
}
fn write_new(path: &Path, bytes: &[u8]) -> Check<()> {
    let mut out = File::create_new(path).map_err(|_| IO)?;
    out.write_all(bytes)
        .and_then(|_| out.sync_all())
        .map_err(|_| IO)
}
fn open(base: PathBuf) -> Check<Layout> {
    open_build(base, env!("CARGO_PKG_VERSION_PRE"))
}
fn open_build(base: PathBuf, prerelease: &str) -> Check<Layout> {
    assets::independent(&base)?;
    if base.parent().is_none() {
        return Err(MIXED);
    }
    let v1 = exists(&base.join(MARKER))?;
    let modern = exists(&base.join("RedTick"))?;
    let portable = v1 || modern;
    if (modern && (v1 || exists(&base.join("data"))?))
        || (portable && exists(&base.join(".tools"))?)
        || (!modern && exists(&base.join(".minecraft"))?)
        // Candidate and beta builds must retain the alpha isolation boundary.
        || (!portable && (!prerelease.is_empty() || exists(&base.join("data"))?))
    {
        return Err(MIXED);
    }
    if exists(&base.join("logs"))? {
        worlds::real_dir(&base.join("logs"))?;
    }
    let data = if modern {
        let control = base.join("RedTick");
        assets::independent(&control)?;
        if small(&control.join(MARKER)).map_err(|_| MIXED)?.trim() != V2
            || exists(&control.join(".minecraft"))?
        {
            return Err(MIXED);
        }
        control
    } else if v1 {
        if small(&base.join(MARKER))?.trim() != V1 {
            return Err(INVALID);
        }
        let data = assets::folder(&base, "data")?;
        assets::independent(&data)?;
        data
    } else {
        let legacy = assets::isolated_tools(&base)?;
        worlds::real_dir(&legacy.join("redtick-lab")).map_err(|_| INVALID)?;
        legacy
    };
    let default_parent = if modern { &base } else { &data };
    let default_owner = if modern { V2 } else { V1 };
    let default_root = default_parent.join(".minecraft");
    if portable && exists(&default_root)? {
        owned_game(&default_root, default_owner)?;
    }
    let local = claim(&data)?;
    let mut guard = None;
    let (root, identity) = if portable {
        if let Some(cfg) = location(&data)?.filter(|v| v.enabled) {
            external(&cfg, &base, modern)?;
            compatible(&cfg.path)?;
            let root = cfg.path.join(".minecraft");
            inspect_folder(&root, &cfg.path, &cfg.token)?;
            guard = Some(claim(&cfg.path)?);
            init_folder(&root, &cfg.path, &cfg.token)?;
            (root, Some(cfg.token))
        } else {
            compatible(default_parent)?;
            init_folder(&default_root, &data, default_owner)?;
            (default_root, Some(default_owner.to_owned()))
        }
    } else {
        (data.join("redtick-lab"), None)
    };
    Ok(Layout {
        base,
        data,
        root,
        portable,
        modern,
        external: guard.is_some(),
        identity,
        _local: local,
        _external: guard,
    })
}
impl Layout {
    // External and v1 data keep their original siblings and WebView2 profile.
    // A v2 package keeps all auxiliary state under RedTick/, never next to the EXE.
    fn runtime_dir(&self) -> Check<&Path> {
        if self.external {
            self.root.parent().ok_or(IO)
        } else {
            Ok(&self.data)
        }
    }
    fn docs(&self) -> PathBuf {
        (if self.modern { &self.data } else { &self.base }).join("docs")
    }
    fn default_parent(&self) -> &Path {
        if self.modern {
            &self.base
        } else {
            &self.data
        }
    }
}
pub fn initialize() -> Check<Option<PathBuf>> {
    let exe = std::env::current_exe().map_err(|_| IO)?;
    let base = exe.parent().ok_or(IO)?.to_owned();
    let layout = open(base)?;
    let view = if layout.portable {
        Some(assets::folder(layout.runtime_dir()?, "webview")?)
    } else {
        None
    };
    LAYOUT.set(layout).map_err(|_| IO)?;
    Ok(view)
}
fn session() -> Check<&'static Layout> {
    LAYOUT.get().ok_or(IO)
}
pub(crate) fn uses_modern_layout(root: &Path) -> bool {
    #[cfg(test)]
    if LAYOUT.get().is_none() {
        return small(&root.join(OWNER)).is_ok_and(|id| id == V2);
    }
    LAYOUT.get().is_some_and(|s| s.modern && s.root == root)
}
pub(crate) fn runtime_dir(root: &Path) -> Check<&Path> {
    #[cfg(test)]
    if LAYOUT.get().is_none() {
        // Standalone Rust fixtures do not install the process-wide session.
        return root.parent().ok_or(IO);
    }
    let s = session()?;
    if root != s.root {
        return Err(INVALID);
    }
    s.runtime_dir()
}
pub(crate) fn docs() -> Check<PathBuf> {
    Ok(session()?.docs())
}
pub fn root() -> Check<PathBuf> {
    let layout = session()?;
    let root = &layout.root;
    worlds::real_dir(root)?;
    if let Some(token) = &layout.identity {
        if small(&root.join(OWNER))? != *token
            || (layout.external && small(&root.parent().ok_or(IO)?.join(OWNER))? != *token)
        {
            return Err(INVALID);
        }
    }
    Ok(root.clone())
}
pub fn home() -> Check<PathBuf> {
    let base = &session()?.base;
    worlds::real_dir(base)?;
    Ok(base.clone())
}
#[tauri::command]
pub fn data_mode() -> Check<&'static str> {
    let s = session()?;
    if !s.portable {
        return Ok("legacy");
    }
    if s.external {
        return Ok("custom");
    }
    Ok(if location(&s.data)?.is_some() {
        "linked"
    } else {
        "portable"
    })
}
fn attach(path: &Path) -> Check<Location> {
    compatible(path)?;
    assets::independent(path)?;
    if path.parent().is_none() || fs::read_dir(path).map_err(|_| IO)?.next().is_some() {
        return Err("请选择本地空文件夹。原有游戏目录不能用作独立数据目录。");
    }
    let mut id = [0u8; 16];
    getrandom::fill(&mut id).map_err(|_| IO)?;
    let token = crate::lab::hex(&id);
    write_new(&path.join(OWNER), token.as_bytes())?;
    Ok(Location {
        version: 1,
        path: path.to_owned(),
        token,
        enabled: true,
    })
}
#[tauri::command]
pub async fn switch_data_root() -> Check<()> {
    let s = session()?;
    if !s.portable {
        return Err("仅新便携包支持更改独立游戏目录。");
    }
    let old = location(&s.data)?;
    let path = if old.is_none() {
        Some(
            rfd::AsyncFileDialog::new()
                .set_title("请选择独立空文件夹，不会搬移原有游戏")
                .pick_folder()
                .await
                .ok_or("已取消，目录未变。")?
                .path()
                .to_path_buf(),
        )
    } else {
        None
    };
    let destination = if s.external {
        s.default_parent()
    } else {
        path.as_deref()
            .or_else(|| old.as_ref().map(|v| v.path.as_path()))
            .ok_or(INVALID)?
    };
    let message=format!("下次打开时使用以下独立目录及其中的 Java、设置与游戏。不会搬移或删除原文件。可再次切回。确定继续吗？\n{}",destination.display());
    if rfd::AsyncMessageDialog::new()
        .set_title("RedTick Launcher")
        .set_description(message)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        .await
        != rfd::MessageDialogResult::Yes
    {
        return Err("已取消，目录未变。");
    }
    let _guard = CHANGE.try_lock().map_err(|_| BUSY)?;
    worlds::real_dir(&s.data)?;
    if location(&s.data)?.is_some_and(|v| v.enabled) != s.external {
        return Err("目录已更新，请重新打开启动器。");
    }
    let next = if let Some(mut cfg) = old {
        cfg.enabled = !s.external;
        if cfg.enabled {
            external(&cfg, &s.base, s.modern)?
        }
        cfg
    } else {
        let path = path.as_deref().ok_or(INVALID)?;
        worlds::real_dir(path)?;
        worlds::disjoint(&s.base, path)?;
        attach(path)?
    };
    let bytes = serde_json::to_vec(&next).map_err(|_| IO)?;
    if bytes.len() > 16384 {
        return Err(IO);
    }
    assets::atomic_write(&s.data.join(LOCATION), &bytes)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn modern_fixture() -> (PathBuf, PathBuf, PathBuf) {
        let mut id = [0u8; 8];
        getrandom::fill(&mut id).unwrap();
        let temp = std::env::temp_dir().join(format!("rt-layout-{}", crate::lab::hex(&id)));
        fs::create_dir(&temp).unwrap();
        let base = assets::folder(&temp, "发行包").unwrap();
        let data = assets::folder(&base, "RedTick").unwrap();
        fs::write(data.join(MARKER), V2).unwrap();
        (temp, base, data)
    }

    #[test]
    fn markerless_legacy_lab_is_never_claimed_by_prereleases() {
        let (temp, _, _) = modern_fixture();
        let base = assets::folder(&temp, "旧开发目录").unwrap();
        let tools = assets::folder(&base, ".tools").unwrap();
        let legacy = assets::folder(&tools, "redtick-lab").unwrap();
        for pre in ["alpha.1", "beta.1", "rc.1", "rc.2"] {
            assert!(matches!(open_build(base.clone(), pre), Err(MIXED)));
            assert!(!tools.join("launcher.lock").exists());
            assert!(!tools.join("webview").exists());
            assert_eq!(fs::read_dir(&legacy).unwrap().count(), 0);
        }
        fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn modern_update_preserves_the_whole_game_and_browser_profile() {
        let (temp, base, data) = modern_fixture();
        let old = base.join("RedTick Launcher 0.5.0-alpha.1.exe");
        fs::write(&old, b"mock").unwrap();
        let first = open(base.clone()).unwrap();
        assert_eq!(first.root, base.join(".minecraft"));
        assert_eq!(first.runtime_dir().unwrap(), data);
        assert_eq!(first.docs(), data.join("docs"));
        assert_eq!(first.default_parent(), base);
        assert!(uses_modern_layout(&first.root));
        assert_eq!(small(&first.root.join(OWNER)).unwrap(), V2);
        assert_eq!(fs::read_dir(&first.root).unwrap().count(), 1);
        assert!(data.join("launcher.lock").is_file());
        assert!(data.join(".rtl-initialized").is_file());
        assert!(open(base.clone()).is_err());
        let view = assets::folder(first.runtime_dir().unwrap(), "webview").unwrap();
        assets::folder(first.runtime_dir().unwrap(), "redtick-jre-17").unwrap();
        assets::folder(&base, "logs").unwrap();
        let saves = first
            .root
            .join("instances/000000000000000a/game/saves/demo");
        fs::create_dir_all(&saves).unwrap();
        let keep = [
            first.root.join("profiles.json"),
            first.root.join("defaults.json"),
            saves.join("level.dat"),
            view.join("local-store"),
        ];
        for file in &keep {
            fs::write(file, b"unchanged").unwrap();
        }
        drop(first);
        fs::rename(old, base.join("RedTick Launcher 0.5.0-alpha.2.exe")).unwrap();
        let updated = open(base.clone()).unwrap();
        assert_eq!(updated.runtime_dir().unwrap(), data);
        assert_eq!(fs::read_dir(&base).unwrap().count(), 4);
        for file in keep {
            assert_eq!(fs::read(file).unwrap(), b"unchanged");
        }
        drop(updated);
        fs::rename(base.join(".minecraft"), temp.join("preserved")).unwrap();
        assert!(open(base.clone()).is_err());
        assert!(!base.join(".minecraft").exists());
        fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn modern_external_keeps_its_own_tools_and_locks() {
        let (temp, base, data) = modern_fixture();
        let local = open(base.clone()).unwrap();
        fs::write(local.root.join("sample"), b"local").unwrap();
        drop(local);
        let other = assets::folder(&temp, "external").unwrap();
        let mut cfg = attach(&other).unwrap();
        let write = |cfg: &Location| {
            fs::write(data.join(LOCATION), serde_json::to_vec(cfg).unwrap()).unwrap()
        };
        write(&cfg);
        let active = open(base.clone()).unwrap();
        assert!(active.modern && active.external);
        assert_eq!(active.root, other.join(".minecraft"));
        assert_eq!(active.runtime_dir().unwrap(), other);
        assert_eq!(active.docs(), data.join("docs"));
        assert_eq!(active.default_parent(), base);
        assert!(claim(&data).is_err());
        assert!(claim(&other).is_err());
        assert_eq!(small(&active.root.join(OWNER)).unwrap(), cfg.token);
        assert!(!active.root.join("sample").exists());
        drop(active);
        cfg.enabled = false;
        write(&cfg);
        let restored = open(base.clone()).unwrap();
        assert_eq!(small(&restored.root.join("sample")).unwrap(), "local");
        drop(restored);
        cfg.enabled = true;
        write(&cfg);
        fs::rename(&other, temp.join("detached")).unwrap();
        assert!(open(base.clone()).is_err());
        assert!(!other.exists());
        let inside = assets::folder(&data, "nested").unwrap();
        let nested = attach(&inside).unwrap();
        write(&nested);
        assert!(open(base).is_err());
        assert!(!inside.join(".minecraft").exists());
        fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn modern_rejects_foreign_and_mixed_folders_before_claiming() {
        let (temp, base, data) = modern_fixture();
        let root = assets::folder(&base, ".minecraft").unwrap();
        let untouched = || {
            assert!(open(base.clone()).is_err());
            assert!(!data.join("launcher.lock").exists());
            assert!(!data.join(".rtl-initialized").exists());
        };
        untouched();
        assert!(fs::read_dir(&root).unwrap().next().is_none());
        fs::write(root.join(OWNER), V1).unwrap();
        untouched();
        fs::write(root.join(OWNER), V2).unwrap();
        fs::write(root.join("launcher_profiles.json"), "foreign").unwrap();
        untouched();
        assert_eq!(
            small(&root.join("launcher_profiles.json")).unwrap(),
            "foreign"
        );
        fs::rename(&root, temp.join("original")).unwrap();
        for name in [MARKER, "data", ".tools", "PCL2.exe"] {
            fs::write(base.join(name), V1).unwrap();
            untouched();
            fs::remove_file(base.join(name)).unwrap();
        }
        fs::hard_link(data.join(MARKER), temp.join("alias")).unwrap();
        untouched();
        fs::remove_file(temp.join("alias")).unwrap();
        let pcl = assets::folder(&base, "PCL").unwrap();
        fs::write(pcl.join("Setup.ini"), "unchanged").unwrap();
        untouched();
        assert!(!root.exists());
        assert_eq!(small(&pcl.join("Setup.ini")).unwrap(), "unchanged");
        fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn portable_lifecycle() {
        let sandbox = std::env::temp_dir().join(format!("路径 (日本語) 🧱-{}", std::process::id()));
        fs::create_dir(&sandbox).unwrap();
        let base = assets::folder(&sandbox, "RTL 1").unwrap();
        assert!(open(base.clone()).is_err());
        fs::write(base.join("RTL.portable"), "RedTick-1\r\n").unwrap();
        let first = open(base.clone()).unwrap();
        assert!(open(base.clone()).is_err());
        let data = first.data.clone();
        assert!(first.root.ends_with("data/.minecraft"));
        fs::write(first.root.join("sample"), "test").unwrap();
        assert!(attach(&data).is_err());
        let other = assets::folder(&sandbox, "外置").unwrap();
        let linked = attach(&other).unwrap();
        assert!(attach(&other).is_err());
        fs::write(data.join(LOCATION), serde_json::to_vec(&linked).unwrap()).unwrap();
        drop(first);
        fs::rename(data.join(".minecraft"), data.join("previous")).unwrap();
        fs::remove_file(data.join(LOCATION)).unwrap();
        assert!(open(base.clone()).is_err());
        assert!(!data.join(".minecraft").exists());
        fs::rename(data.join("previous"), data.join(".minecraft")).unwrap();
        fs::write(data.join(LOCATION), serde_json::to_vec(&linked).unwrap()).unwrap();
        let next = open(base.clone()).unwrap();
        assert_eq!(next.root, other.join(".minecraft"));
        drop(next);
        fs::write(other.join(OWNER), "changed").unwrap();
        assert!(open(base.clone()).is_err());
        fs::write(data.join(LOCATION), "{").unwrap();
        assert!(open(base.clone()).is_err());
        fs::remove_file(data.join(LOCATION)).unwrap();
        let moved = sandbox.join("移动 测试");
        fs::rename(&base, &moved).unwrap();
        let next = open(moved).unwrap();
        assert_eq!(small(&next.root.join("sample")).unwrap(), "test");
        drop(next);
        fs::remove_dir_all(sandbox).unwrap();
    }
}
