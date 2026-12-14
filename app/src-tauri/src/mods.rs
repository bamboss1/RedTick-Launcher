use crate::{assets, library::regular, profiles};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

static UPDATE: Mutex<()> = Mutex::new(());
const ALTERED: &str = "已有同名文件且校验不一致，未覆盖。";
type Check<T> = Result<T, &'static str>;

#[derive(Deserialize, Serialize)]
pub struct Mod {
    slug: String,
    version: String,
    size: u64,
    api: bool,
    #[serde(skip_serializing)]
    url: String,
    #[serde(skip_serializing)]
    sha512: String,
    #[serde(skip_deserializing)]
    status: &'static str,
}
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Enable,
    Disable,
}

fn paths(root: &Path, m: &Mod) -> (PathBuf, PathBuf) {
    let jar = root.join(format!("redtick-{}.jar", m.slug));
    let off = jar.with_extension("jar.disabled");
    (jar, off)
}

fn catalogue(root: &Path) -> Check<Vec<Mod>> {
    let mut list: Vec<Mod> =
        serde_json::from_str(include_str!("mods-26.2.json")).map_err(|_| "模组目录读取失败。")?;
    for m in &mut list {
        let (on, off) = paths(root, m);
        m.status = match (on.try_exists(), off.try_exists()) {
            (Ok(false), Ok(false)) => "absent",
            (Ok(true), Ok(false)) if assets::cached(&on, &m.sha512, Some(m.size)) => "enabled",
            (Ok(false), Ok(true)) if assets::cached(&off, &m.sha512, Some(m.size)) => "disabled",
            _ => "conflict",
        };
    }
    Ok(list)
}
fn update(dir: &Path, slug: &str, action: Action) -> Check<Vec<Mod>> {
    crate::market::check_curated(dir, slug, matches!(action, Action::Enable))?;
    let list = catalogue(dir)?;
    let m = list
        .iter()
        .find(|m| m.slug == slug)
        .ok_or("未收录这个模组。")?;
    if m.status == "conflict" {
        return Err(ALTERED);
    }
    let (on, off) = paths(dir, m);
    match action {
        Action::Enable => {
            if m.api
                && !list
                    .iter()
                    .any(|v| v.slug == "fabric-api" && v.status == "enabled")
            {
                return Err("请先启用 Fabric API。");
            }
            if m.status == "absent" {
                crate::market::transfer::space(dir, m.size)?;
                let data =
                    crate::market::transfer::bytes(&assets::http(), &m.url, m.size, &m.sha512)?;
                if fs::symlink_metadata(&on).is_ok() || fs::symlink_metadata(&off).is_ok() {
                    return Err(ALTERED);
                }
                assets::atomic_write(&on, &data)?;
            } else if m.status == "disabled" {
                fs::rename(off, on).map_err(|_| "无法启用该文件。")?;
            }
        }
        Action::Disable => {
            if m.slug == "fabric-api" && list.iter().any(|v| v.api && v.status == "enabled") {
                return Err("请先停用依赖 Fabric API 的模组。");
            }
            if m.status == "enabled" {
                fs::rename(on, off).map_err(|_| "无法停用该文件。")?;
            }
        }
    }
    catalogue(dir)
}
#[tauri::command]
pub async fn manage_mods(id: String, change: Option<(String, Action)>) -> Result<Vec<Mod>, String> {
    tauri::async_runtime::spawn_blocking(move || -> Check<Vec<Mod>> {
        let _lock = UPDATE.lock().map_err(|_| "操作中断。")?;
        let root = assets::lab_root()?;
        let v = profiles::selected(&root, &id)?;
        if v.version != "26.2" || v.loader.version().is_none() {
            return Err("请选择 RedTick Launcher 自建的 Fabric 实例。");
        }
        let game = profiles::directory(&root, &v)?;
        let _lease = profiles::lease(&game)?;
        let dir = assets::folder(&game, "mods")?;
        if !regular(&dir, true) {
            return Err("模组目录不可用。");
        }
        if let Some((slug, action)) = change {
            update(&dir, &slug, action)
        } else {
            catalogue(&dir)
        }
    })
    .await
    .map_err(|_| "操作中断。".to_string())?
    .map_err(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Exercises pinned mod files in an isolated disposable directory"]
    fn curated_mods() {
        let root = std::env::temp_dir().join(format!("redtick-mods-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        update(&root, "fabric-api", Action::Enable).unwrap();
        for m in catalogue(&root).unwrap() {
            update(&root, &m.slug, Action::Enable).unwrap();
        }
        assert!(catalogue(&root)
            .unwrap()
            .iter()
            .all(|m| m.status == "enabled"));
        assert!(update(&root, "fabric-api", Action::Disable).is_err());
        for m in catalogue(&root).unwrap().into_iter().filter(|m| m.api) {
            update(&root, &m.slug, Action::Disable).unwrap();
        }
        update(&root, "fabric-api", Action::Disable).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn dependencies_and_conflicts() {
        let root = std::env::temp_dir().join(format!("redtick-modtest-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        assert_eq!(catalogue(&root).unwrap().len(), 7);
        assert!(update(&root, "dynamic-fps", Action::Enable).is_err());
        assert!(update(&root, "../invalid", Action::Enable).is_err());
        let foreign = root.join("redtick-sodium.jar");
        fs::write(&foreign, "original").unwrap();
        assert!(update(&root, "sodium", Action::Disable).is_err());
        assert_eq!(fs::read_to_string(&foreign).unwrap(), "original");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    #[ignore = "Downloads a single verified file into a disposable test folder"]
    fn install_cycle() {
        let root =
            std::env::temp_dir().join(format!("redtick-test-install-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for (action, status) in [
            (Action::Enable, "enabled"),
            (Action::Disable, "disabled"),
            (Action::Enable, "enabled"),
        ] {
            let result = update(&root, "ferrite-core", action).unwrap();
            assert_eq!(
                result
                    .iter()
                    .find(|m| m.slug == "ferrite-core")
                    .unwrap()
                    .status,
                status
            );
        }
        fs::remove_dir_all(root).unwrap();
    }
}
