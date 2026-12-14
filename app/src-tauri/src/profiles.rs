//! RedTick profiles use generated IDs. A display name never becomes a path.
pub mod operations;
use crate::{
    assets::{folder, has_config, lab_root, save_config},
    library::regular,
    performance::Mode,
    worlds,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::Mutex,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ};
static WRITE: Mutex<()> = Mutex::new(());
const BAD: &str =
    "实例配置不可用，未重置。请退出后备份 profiles.json，检查同目录的 profiles.json.bak。";
const MISSING: &str =
    "实例游戏目录缺失、被移动或无法安全访问。请检查原目录及权限，未新建替代目录。";
type Check<T> = Result<T, &'static str>;

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Loader {
    Vanilla,
    Fabric193,
    Fabric201,
    Forge,
    NeoForge,
}
impl Loader {
    pub fn version(self) -> Option<&'static str> {
        match self {
            Self::Vanilla | Self::Forge | Self::NeoForge => None,
            Self::Fabric193 => Some("0.19.3"),
            Self::Fabric201 => Some("0.20.1"),
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Instance {
    pub id: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub window: Option<[u16; 2]>,
    #[serde(default)]
    pub fullscreen: bool,
    pub name: String,
    pub loader: Loader,
    #[serde(default)]
    pub java: Option<u16>,
    #[serde(default)]
    pub xms: Option<u16>,
    pub mode: Mode,
    #[serde(default)]
    pub inherit: bool,
    pub color: u8,
    pub limit: Option<u64>,
}

fn default_version() -> String {
    "26.2".into()
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Catalogue {
    active: String,
    entries: Vec<Instance>,
}
pub(crate) fn validate_xms(xms: Option<u16>) -> Check<()> {
    match xms {
        None | Some(128 | 256 | 512 | 768 | 1024) => Ok(()),
        _ => Err("JVM 初始内存只支持 128、256、512、768 或 1024 MiB。"),
    }
}

pub(crate) fn validate(v: &Instance) -> Check<()> {
    if !crate::versions::supported(&v.version) {
        return Err("不支持此游戏版本，请先到版本安装页面查看。");
    }
    crate::runtime::validate_choice(v.java)?;
    validate_xms(v.xms)?;
    if !crate::versions::compatible(&v.version, v.loader) {
        return Err("该游戏版本不支持选中的加载器。");
    }
    crate::preferences::validate_display(v.fullscreen, v.window)?;
    if v.id.len() != 16 || !v.id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(BAD);
    }
    if v.name.trim().is_empty()
        || v.name.chars().count() > 36
        || v.name.chars().any(char::is_control)
    {
        return Err("请输入 1 到 36 个字符的实例名称。");
    }
    if v.color > 4
        || v.limit
            .is_some_and(|n| !(2048..=4096).contains(&n) || n % 256 != 0)
    {
        return Err("实例参数超出范围。");
    }
    Ok(())
}

pub fn directory(root: &Path, v: &Instance) -> Check<PathBuf> {
    validate(v)?;
    let game = root.join("instances").join(&v.id).join("game");
    if !has_config(&root.join("profiles.json"), BAD)?
        && v.id == "0000000000000001"
        && !crate::layout::uses_modern_layout(root)
    {
        // Only a first-run scratch/root can provision the built-in instance.
        return provision(root, v);
    }
    worlds::real_dir(&game).map_err(|_| MISSING)?;
    Ok(game)
}

fn provision(root: &Path, v: &Instance) -> Check<PathBuf> {
    validate(v)?;
    let profiles = folder(root, "instances")?;
    let dir = folder(&profiles, &v.id)?;
    folder(&dir, "game")
}

// Keep the OS lock alive for the complete operation, including other RedTick processes.
pub fn lease(game: &Path) -> Check<fs::File> {
    let lock = lease_raw(game)?;
    if operations::interrupted(game)? {
        return Err("上次复制资源时中断。请先打开该实例的「实例管理」并确认恢复。");
    }
    Ok(lock)
}
fn lease_raw(game: &Path) -> Check<fs::File> {
    if !regular(game, true) {
        return Err(BAD);
    }
    let lock = lock_file(&game.join(".redtick.lock"))?;
    // A crash in the tiny window between CreateProcess and attaching the
    // child's lease is ambiguous. Never guess whether Java is still running.
    match fs::symlink_metadata(game.join(STARTING)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(lock),
        _ => Err(START_INTERRUPTED),
    }
}

pub(crate) const STARTING: &str = ".redtick-starting";
pub(crate) const START_INTERRUPTED: &str =
    "上次启动可能中断。请重启电脑，确认游戏已退出后，将该实例游戏目录中的 .redtick-starting 移到其他目录再重试。";

fn lock_file(path: &Path) -> Check<fs::File> {
    const UNSAFE: &str = "独立锁文件不可用。请检查目录权限或链接，勿删除正在使用的锁。";
    worlds::real_dir(path.parent().ok_or(UNSAFE)?).map_err(|_| UNSAFE)?;
    // Never open an existing linked file for writing. If another process
    // creates the lock first, fail this attempt rather than opening its path.
    let new = match fs::symlink_metadata(path) {
        Ok(_) if worlds::single_file(path) => false,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        _ => return Err(UNSAFE),
    };
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(new)
        .truncate(false)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        // Keep an inspection handle possible, but deny writes and unlink
        // until even the game's zero-access handle is gone. A byte-range
        // lock alone would be released when the launcher exits abnormally.
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .map_err(|e| match e.raw_os_error() {
            Some(32 | 33) => "正在运行游戏或处理文件，结束后再试。",
            _ => UNSAFE,
        })?;
    if !worlds::single_handle(&file) {
        return Err(UNSAFE);
    }
    file.try_lock()
        .map_err(|_| "正在运行游戏或处理文件，结束后再试。")?;
    Ok(file)
}

// First-run provisioning creates two empty directories before it can commit
// profiles.json. Accept only this exact, empty structure after interruption.
fn empty_initial(path: &Path) -> bool {
    if !regular(path, true) {
        return false;
    }
    let Ok(mut items) = fs::read_dir(path) else {
        return false;
    };
    match items.next() {
        None => true,
        Some(Ok(entry)) if entry.file_name() == "game" && items.next().is_none() => {
            regular(&entry.path(), true)
                && fs::read_dir(entry.path()).is_ok_and(|mut game| game.next().is_none())
        }
        _ => false,
    }
}

// Never hide a published instance behind a missing or empty catalogue.
// A pending installation may exist while the first game is being prepared.
fn check_unpublished(root: &Path, modern: bool) -> Check<()> {
    let base = root.join("instances");
    match fs::symlink_metadata(&base) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Ok(_) if regular(&base, true) => {
            for entry in fs::read_dir(&base).map_err(|_| BAD)? {
                let entry = entry.map_err(|_| BAD)?;
                let name = entry.file_name();
                let id = name.to_str().ok_or(BAD)?;
                if !modern && id == "0000000000000001" && empty_initial(&entry.path()) {
                    continue;
                }
                if id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(BAD);
                }
            }
        }
        _ => return Err(BAD),
    }
    Ok(())
}

fn read(root: &Path) -> Check<Catalogue> {
    let path = root.join("profiles.json");
    if !has_config(&path, BAD)? {
        let modern = crate::layout::uses_modern_layout(root);
        check_unpublished(root, modern)?;
        if modern {
            return Ok(Catalogue {
                active: String::new(),
                entries: Vec::new(),
            });
        }
        let initial = Instance {
            id: "0000000000000001".into(),
            version: default_version(),
            archived: false,
            window: None,
            fullscreen: false,
            name: "原版探索".into(),
            loader: Loader::Vanilla,
            java: None,
            xms: None,
            mode: Mode::Balanced,
            inherit: true,
            color: 0,
            limit: None,
        };
        return Ok(Catalogue {
            active: initial.id.clone(),
            entries: vec![initial],
        });
    }
    let mut bytes = Vec::new();
    worlds::source(&path)
        .map_err(|_| BAD)?
        .take(256 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD)?;
    if bytes.len() > 256 * 1024 {
        return Err(BAD);
    }
    let data: Catalogue = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
    if data.entries.len() > 100 {
        return Err(BAD);
    }
    if data.entries.is_empty() && data.active.is_empty() && crate::layout::uses_modern_layout(root)
    {
        check_unpublished(root, true)?;
        return Ok(data);
    }
    let mut ids = std::collections::HashSet::new();
    let mut active = false;
    for v in &data.entries {
        validate(v)?;
        if !ids.insert(v.id.to_ascii_lowercase()) {
            return Err(BAD);
        }
        active |= !v.archived && v.id == data.active;
    }
    if !active {
        return Err(BAD);
    }
    Ok(data)
}
fn snapshot(c: &Catalogue) -> Check<Vec<u8>> {
    serde_json::to_vec_pretty(c).map_err(|_| BAD)
}

fn store(root: &Path, previous: &[u8], c: &Catalogue) -> Check<()> {
    save_config(&root.join("profiles.json"), previous, &snapshot(c)?)
}

#[tauri::command]
pub fn profiles() -> Check<Catalogue> {
    let _guard = WRITE.lock().map_err(|_| BAD)?;
    let root = lab_root()?;
    let _disk = lock_file(&root.join(".profiles.lock"))?;
    let c = read(&root)?;
    if !has_config(&root.join("profiles.json"), BAD)? {
        if let Some(first) = c.entries.first() {
            directory(&root, first)?;
        }
        store(&root, &snapshot(&c)?, &c)?;
    }
    Ok(c)
}

#[tauri::command]
pub fn switch_profile(id: String) -> Check<Catalogue> {
    let _guard = WRITE.lock().map_err(|_| BAD)?;
    let root = lab_root()?;
    let _disk = lock_file(&root.join(".profiles.lock"))?;
    let mut c = read(&root)?;
    let previous = snapshot(&c)?;
    let v = c
        .entries
        .iter()
        .find(|v| v.id == id && !v.archived)
        .ok_or("实例不存在或已归档")?;
    directory(&root, v)?;
    c.active = id;
    store(&root, &previous, &c)?;
    Ok(c)
}

fn update(root: &Path, mut v: Instance) -> Check<Catalogue> {
    let _disk = lock_file(&root.join(".profiles.lock"))?;
    if v.archived {
        return Err("请先恢复归档实例。");
    }
    let mut c = read(root)?;
    let previous = snapshot(&c)?;
    let new = v.id.is_empty();
    if new {
        if c.entries.len() >= 100 {
            return Err("最多创建 100 个独立实例。");
        }
        let mut key = [0u8; 8];
        getrandom::fill(&mut key).map_err(|_| "无法生成实例编号，请重试。")?;
        v.id = crate::lab::hex(&key);
    }
    v.name = v.name.trim().into();
    validate(&v)?;
    if c.entries
        .iter()
        .any(|old| old.id != v.id && old.name.eq_ignore_ascii_case(&v.name))
    {
        return Err("该实例名称已存在。");
    }
    if new {
        if c.entries
            .iter()
            .any(|old| old.id.eq_ignore_ascii_case(&v.id))
        {
            return Err("请重试创建。");
        }
        c.entries.push(v.clone());
    } else {
        let prev = c
            .entries
            .iter_mut()
            .find(|prev| prev.id == v.id)
            .ok_or("找不到原实例。")?;
        if prev.loader != v.loader || prev.version != v.version || prev.archived {
            return Err("版本或加载器不同，请新建实例或恢复归档。");
        }
        *prev = v.clone();
    }
    if new {
        let parent = folder(root, "instances")?.join(&v.id);
        fs::create_dir(&parent).map_err(|_| "实例目录已存在或不可写。请检查磁盘空间和权限。")?;
        folder(&parent, "game")?;
        c.active = v.id;
    } else {
        directory(root, &v)?;
    }
    store(root, &previous, &c)?;
    Ok(c)
}

fn archive(root: &Path, id: &str, archived: bool) -> Check<Catalogue> {
    let _disk = lock_file(&root.join(".profiles.lock"))?;
    let mut data = read(root)?;
    let previous = snapshot(&data)?;
    if id == data.active {
        return Err("先选用其他实例，再归档此实例。");
    }
    let v = data.entries.iter_mut().find(|v| v.id == id).ok_or(BAD)?;
    let _lease = lease(&directory(root, v)?)?;
    v.archived = archived;
    store(root, &previous, &data)?;
    Ok(data)
}

#[tauri::command]
pub fn archive_profile(id: String, archived: bool) -> Check<Catalogue> {
    let _guard = WRITE.lock().map_err(|_| BAD)?;
    archive(&lab_root()?, &id, archived)
}

#[tauri::command]
pub fn open_profile(id: String) -> Check<()> {
    let root = lab_root()?;
    let dir = directory(&root, &selected(&root, &id)?)?;
    crate::desktop_open(dir.to_str().ok_or(BAD)?)
}

#[tauri::command]
pub fn save_profile(profile: Instance) -> Check<Catalogue> {
    let _guard = WRITE.lock().map_err(|_| BAD)?;
    update(&lab_root()?, profile)
}

pub fn selected(root: &Path, id: &str) -> Check<Instance> {
    let _guard = WRITE.lock().map_err(|_| BAD)?;
    let mut v = read(root)?
        .entries
        .into_iter()
        .find(|v| v.id == id && !v.archived)
        .ok_or("找不到此实例。")?;
    if v.inherit {
        let defaults = crate::preferences::read(root)?;
        v.mode = defaults.mode;
        v.java = defaults.java;
        v.xms = defaults.xms;
        v.limit = defaults.limit;
        v.window = defaults.window;
        v.fullscreen = defaults.fullscreen;
    }
    Ok(v)
}

/// Publish an independently prepared game only after its last installation step.
/// Use non-replacing moves in both directions, including on catalogue write failure.
pub(crate) fn publish_new(root: &Path, mut v: Instance, stage: &Path) -> Check<Catalogue> {
    let _guard = WRITE.lock().map_err(|_| BAD)?;
    let _disk = lock_file(&root.join(".profiles.lock"))?;
    v.name = v.name.trim().into();
    validate(&v)?;
    let mut c = read(root)?;
    let previous = snapshot(&c)?;
    if c.entries.len() >= 100 {
        return Err("最多创建 100 个独立实例。");
    }
    if c.entries
        .iter()
        .any(|p| p.id.eq_ignore_ascii_case(&v.id) || p.name.eq_ignore_ascii_case(&v.name))
    {
        return Err("实例名称或编号已存在，请更换名称后重试。");
    }
    let base = folder(root, "instances")?;
    if v.archived
        || stage != base.join(format!("pending-{}", v.id))
        || !regular(stage, true)
        || !regular(&stage.join("game"), true)
    {
        return Err("安装目录不完整，尚未加入实例列表。");
    }
    let dest = base.join(&v.id);
    worlds::publish(stage, &dest)?;
    if c.entries.is_empty() {
        c.active = v.id.clone();
    }
    c.entries.push(v);
    if let Err(error) = store(root, &previous, &c) {
        worlds::publish(&dest, stage)
            .map_err(|_| "实例尚未登记，文件已保留。请检查磁盘和占用状态。")?;
        return Err(error);
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modern_first_run_is_empty_and_first_publication_becomes_active() {
        let root = lock_fixture();
        let mut profile = read(&root).unwrap().entries.remove(0);
        fs::write(root.join(".redtick-owner"), "RedTick-2").unwrap();
        let c = read(&root).unwrap();
        assert!(c.entries.is_empty() && c.active.is_empty());
        store(&root, &snapshot(&c).unwrap(), &c).unwrap();
        assert!(read(&root).unwrap().entries.is_empty());
        assert!(!root.join("instances").exists());
        let base = folder(&root, "instances").unwrap();
        for id in ["aaaabbbbccccdddd", "1111222233334444"] {
            profile.id = id.into();
            profile.name = id.into();
            let stage = folder(&base, &format!("pending-{id}")).unwrap();
            folder(&stage, "game").unwrap();
            let updated = publish_new(&root, profile.clone(), &stage).unwrap();
            assert_eq!(updated.active, "aaaabbbbccccdddd");
        }
        assert_eq!(read(&root).unwrap().entries.len(), 2);
        fs::write(root.join("profiles.json"), snapshot(&c).unwrap()).unwrap();
        assert!(read(&root).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fullscreen_inherits_as_a_pair_without_overwriting_instance_values() {
        let root = lock_fixture();
        let mut profile = read(&root).unwrap().entries.remove(0);
        assert!(profile.inherit && !profile.fullscreen);
        profile.java = Some(17);
        profile.xms = Some(512);
        profile.limit = Some(2560);
        profile.window = Some([1280, 720]);
        update(&root, profile.clone()).unwrap();
        let effective = || {
            let v = selected(&root, "0000000000000001").unwrap();
            (v.fullscreen, v.window)
        };
        let defaults = |fullscreen, window| {
            let config = crate::preferences::Defaults {
                java: Some(25),
                xms: Some(768),
                limit: Some(4096),
                fullscreen,
                window,
                ..Default::default()
            };
            fs::write(
                root.join("defaults.json"),
                serde_json::to_vec(&config).unwrap(),
            )
            .unwrap();
        };
        defaults(true, None);
        assert_eq!(selected(&root, "0000000000000001").unwrap().java, Some(25));
        let inherited = selected(&root, "0000000000000001").unwrap();
        assert_eq!((inherited.xms, inherited.limit), (Some(768), Some(4096)));
        assert_eq!(effective(), (true, None));
        assert_eq!(read(&root).unwrap().entries[0].window, profile.window);
        profile.inherit = false;
        update(&root, profile.clone()).unwrap();
        assert_eq!(selected(&root, "0000000000000001").unwrap().java, Some(17));
        let local = selected(&root, "0000000000000001").unwrap();
        assert_eq!((local.xms, local.limit), (Some(512), Some(2560)));
        assert_eq!(effective(), (false, Some([1280, 720])));
        profile.fullscreen = true;
        assert!(update(&root, profile.clone()).is_err());
        assert_eq!(effective(), (false, Some([1280, 720])));
        profile.window = None;
        update(&root, profile.clone()).unwrap();
        defaults(false, Some([1920, 1080]));
        assert_eq!(effective(), (true, None));
        profile.inherit = true;
        update(&root, profile).unwrap();
        assert_eq!(effective(), (false, Some([1920, 1080])));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn staged_publication_keeps_launch_target_and_checks_collisions() {
        let root = lock_fixture();
        let mut v = read(&root).unwrap().entries.remove(0);
        let original = v.id.clone();
        let base = folder(&root, "instances").unwrap();
        v.id = "aaaabbbbccccdddd".into();
        let stage = folder(&base, "pending-aaaabbbbccccdddd").unwrap();
        folder(&stage, "game").unwrap();
        assert!(publish_new(&root, v.clone(), &stage).is_err());
        v.name = "另一实例".into();
        assert!(publish_new(&root, v.clone(), &base).is_err());
        let c = publish_new(&root, v.clone(), &stage).unwrap();
        assert_eq!(c.active, original);
        assert_eq!(c.entries.len(), 2);
        assert!(!stage.exists());
        assert!(base.join(&v.id).join("game").is_dir());
        let config = crate::preferences::Defaults {
            limit: Some(2304),
            ..Default::default()
        };
        fs::write(
            root.join("defaults.json"),
            serde_json::to_vec(&config).unwrap(),
        )
        .unwrap();
        assert_eq!(selected(&root, &v.id).unwrap().limit, Some(2304));
        v.inherit = false;
        v.limit = Some(3072);
        assert_eq!(update(&root, v.clone()).unwrap().active, original);
        assert_eq!(selected(&root, &v.id).unwrap().limit, Some(3072));
        fs::remove_dir_all(root).unwrap();
    }

    fn lock_fixture() -> PathBuf {
        let mut key = [0u8; 8];
        getrandom::fill(&mut key).unwrap();
        let root = std::env::temp_dir().join(format!("rt-lock-{}", crate::lab::hex(&key)));
        fs::create_dir(&root).unwrap();
        root
    }

    #[test]
    fn first_run_interruption_recovers_only_an_empty_builtin_directory() {
        let root = lock_fixture();
        let v = read(&root).unwrap().entries.remove(0);
        let dir = folder(&folder(&root, "instances").unwrap(), &v.id).unwrap();
        assert!(read(&root).is_ok());
        let game = folder(&dir, "game").unwrap();
        assert!(read(&root).is_ok());
        fs::write(game.join("world-data"), b"keep").unwrap();
        assert!(read(&root).is_err());
        assert!(!root.join("profiles.json").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn catalogue_rejects_aliases_and_never_resets_a_lost_or_corrupt_primary() {
        let root = lock_fixture();
        let path = root.join("profiles.json");
        let bak = root.join("profiles.json.bak");
        let mut v = read(&root).unwrap().entries.remove(0);
        v.name = "旧名称".into();
        update(&root, v.clone()).unwrap();
        fs::write(directory(&root, &v).unwrap().join("world-data"), b"keep").unwrap();
        let old = fs::read(&path).unwrap();
        v.name = "新名称".into();
        update(&root, v.clone()).unwrap();
        assert_eq!(fs::read(&bak).unwrap(), old);
        let mut collision = read(&root).unwrap();
        for id in ["aabbccdd11111111", "AABBCCDD11111111"] {
            let mut clone = v.clone();
            clone.id = id.into();
            collision.entries.push(clone);
        }
        fs::write(&path, snapshot(&collision).unwrap()).unwrap();
        assert!(read(&root).is_err());
        fs::write(&path, b"partial").unwrap();
        assert!(update(&root, v.clone()).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"partial");
        assert_eq!(fs::read(&bak).unwrap(), old);
        fs::remove_file(&path).unwrap();
        assert!(read(&root).is_err());
        fs::rename(&bak, root.join("saved.json")).unwrap();
        assert!(read(&root).is_err()); // pre-backup versions still have instances/
        fs::write(&path, &old).unwrap();
        assert_eq!(read(&root).unwrap().entries[0].name, "旧名称");
        let game = directory(&root, &v).unwrap();
        let moved = root.join("moved");
        fs::rename(&game, &moved).unwrap();
        assert_eq!(directory(&root, &v), Err(MISSING));
        assert!(update(&root, v).is_err());
        assert!(!game.exists());
        assert!(moved.is_dir());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn catalogue_write_failure_keeps_primary_and_rolls_back_published_game() {
        let root = lock_fixture();
        let mut v = read(&root).unwrap().entries.remove(0);
        update(&root, v.clone()).unwrap();
        let path = root.join("profiles.json");
        let previous = fs::read(&path).unwrap();
        let held = fs::File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&path)
            .unwrap();
        let base = root.join("instances");
        v.id = "100000000000000a".into();
        v.name = "测试资料".into();
        let stage = folder(&base, &format!("pending-{}", v.id)).unwrap();
        let game = folder(&stage, "game").unwrap();
        fs::write(game.join("marker"), b"keep").unwrap();
        assert!(publish_new(&root, v.clone(), &stage).is_err());
        assert_eq!(fs::read(&path).unwrap(), previous);
        assert_eq!(fs::read(game.join("marker")).unwrap(), b"keep");
        assert!(!base.join(&v.id).exists());
        drop(held);
        publish_new(&root, v, &stage).unwrap();
        assert_eq!(read(&root).unwrap().entries.len(), 2);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn lock_rejects_hard_links_and_directories_without_touching_target() {
        let root = lock_fixture();
        let marker = root.join("marker");
        fs::write(&marker, b"unchanged").unwrap();
        for name in [".profiles.lock", ".redtick.lock"] {
            let path = root.join(name);
            fs::hard_link(&marker, &path).unwrap();
            assert!(lock_file(&path).is_err());
            assert_eq!(fs::read(&marker).unwrap(), b"unchanged");
            fs::remove_file(&path).unwrap();
            fs::create_dir(&path).unwrap();
            assert!(lock_file(&path).is_err());
            fs::remove_dir(&path).unwrap();
        }
        fs::remove_file(&marker).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn lock_allows_inspection_and_reacquisition_without_truncation() {
        let root = lock_fixture();
        let path = root.join(".redtick.lock");
        drop(lease(&root).unwrap());
        fs::write(&path, b"existing").unwrap();
        let active = lease(&root).unwrap();
        assert!(worlds::single_file(&path));
        assert!(lease(&root).is_err());
        drop(active);
        drop(lease(&root).unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"existing");
        fs::remove_file(&path).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn lock_does_not_follow_symbolic_links_when_supported() {
        use std::os::windows::fs::{symlink_dir, symlink_file};
        let root = lock_fixture();
        let marker = root.join("marker");
        let lock = root.join(".redtick.lock");
        fs::write(&marker, b"unchanged").unwrap();
        match symlink_file(&marker, &lock) {
            Ok(()) => {
                assert!(lease(&root).is_err());
                assert_eq!(fs::read(&marker).unwrap(), b"unchanged");
                fs::remove_file(&lock).unwrap();
                let dir = root.join("real");
                let alias = root.join("alias");
                fs::create_dir(&dir).unwrap();
                symlink_dir(&dir, &alias).unwrap();
                assert!(lock_file(&alias.join(".profiles.lock")).is_err());
                assert!(fs::read_dir(&dir).unwrap().next().is_none());
                fs::remove_dir(&alias).unwrap();
                fs::remove_dir(&dir).unwrap();
            }
            // Windows requires the symlink privilege without Developer Mode.
            // The handle-attribute test in worlds.rs always runs.
            Err(e) if e.raw_os_error() == Some(1314) => {
                eprintln!("Skipping live symlink fixture: Windows symlink privilege unavailable.");
            }
            Err(e) => panic!("Cannot create isolated test symlink: {e}"),
        }
        fs::remove_file(&marker).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn old_format_archive_and_lock() {
        let root = std::env::temp_dir().join(format!("rt-archive-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let old = r#"{"active":"0000000000000001","entries":[{"id":"0000000000000001","name":"A","loader":"vanilla","mode":"light","color":0,"limit":null}]}"#;
        fs::write(root.join("profiles.json"), old).unwrap();
        let mut a = read(&root).unwrap().entries.remove(0);
        let id = a.id.clone();
        assert_eq!(a.version, "26.2");
        assert!(!a.fullscreen);
        let game = provision(&root, &a).unwrap();
        fs::write(game.join("marker"), "unchanged").unwrap();
        assert!(archive(&root, &id, true).is_err());
        a.name = "B".into();
        a.id.clear();
        update(&root, a).unwrap();
        let lock = lease(&game).unwrap();
        assert!(lease(&game).is_err());
        assert!(archive(&root, &id, true).is_err());
        drop(lock);
        assert!(archive(&root, &id, true).unwrap().entries[0].archived);
        assert!(selected(&root, &id).is_err());
        assert!(!archive(&root, &id, false).unwrap().entries[0].archived);
        assert_eq!(fs::read(game.join("marker")).unwrap(), b"unchanged");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn profile_roundtrip() {
        let root = std::env::temp_dir().join(format!("rt-profiles-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let mut v = read(&root).unwrap().entries.remove(0);
        v.id.clear();
        v.name = "测试/目录与名称分开".into();
        v.loader = Loader::Fabric201;
        let c = update(&root, v.clone()).unwrap();
        assert_eq!(read(&root).unwrap().entries.len(), 2);
        assert!(root.join("instances").join(&c.active).join("game").is_dir());
        assert!(update(&root, v.clone()).is_err());
        v.id = "../other".into();
        assert!(directory(&root, &v).is_err());
        v.id = c.active;
        v.limit = Some(40960);
        assert!(update(&root, v.clone()).is_err());
        v.limit = Some(2304);
        v.name = "名字已更新".into();
        update(&root, v).unwrap();
        assert_eq!(read(&root).unwrap().entries[1].limit, Some(2304));
        fs::write(root.join("profiles.json"), "invalid").unwrap();
        assert!(read(&root).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
