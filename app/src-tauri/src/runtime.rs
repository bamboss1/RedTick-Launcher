//! Independent Windows x64 runtimes. No environment or registry changes.
mod install;
mod pins;
#[cfg(test)]
mod tests;
mod verify;

use crate::{assets, journal::event, layout::runtime_dir, worlds};
use pins::{pin, Pin, PINS};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
type Check<T> = Result<T, &'static str>;
const DISK: &str = "独立 Java 目录不可用，请检查文件占用、磁盘空间和目录权限。";
const CHANGED: &str =
    "独立 Java 版本、架构或文件校验异常，已保留原目录。请在设置 → 游戏与性能中核对所需版本。";
const BUSY: &str = "正在安装或校验独立 Java，请稍后重试。";
const LEGACY_PATH: &str = "Java 8 无法识别当前目录的部分字符。请在设置中选择仅含英文字母和数字的独立游戏路径，重启后再安装。原目录不会迁移。";
static INSTALL: Mutex<()> = Mutex::new(());

pub(crate) fn validate_choice(value: Option<u16>) -> Check<()> {
    if let Some(major) = value {
        pin(major)?;
    }
    Ok(())
}

pub(crate) fn verify_major(dir: &Path, major: u16) -> Check<PathBuf> {
    verify::full(dir, pin(major)?)
}

pub(crate) fn present(root: &Path, major: u16) -> bool {
    let (Ok(tools), Ok(pin)) = (runtime_dir(root), pin(major)) else {
        return false;
    };
    verify::plausible(&pin.target(tools), pin)
}

fn mismatch(major: u16) -> &'static str {
    match major {
        8 => "此游戏版本需要 Java 8，请把实例或全局 Java 改为自动匹配或 Java 8。",
        17 => "此游戏版本需要 Java 17，请把实例或全局 Java 改为自动匹配或 Java 17。",
        21 => "此游戏版本需要 Java 21，请把实例或全局 Java 改为自动匹配或 Java 21。",
        _ => "此游戏版本需要 Java 25，请把实例或全局 Java 改为自动匹配或 Java 25。",
    }
}
fn missing(major: u16) -> &'static str {
    match major {
        8 => "缺少 Java 8，请在设置 → 游戏与性能 → 独立 Java 中安装或导入。",
        17 => "缺少 Java 17，请在设置 → 游戏与性能 → 独立 Java 中安装或导入。",
        21 => "缺少 Java 21，请在设置 → 游戏与性能 → 独立 Java 中安装或导入。",
        _ => "缺少 Java 25，请在设置 → 游戏与性能 → 独立 Java 中安装或导入。",
    }
}

fn exists(path: &Path) -> Check<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(DISK),
    }
}

fn legacy_path(dir: &Path, codepage: u32) -> bool {
    if codepage == 65001 {
        dir.as_os_str().as_encoded_bytes().is_ascii()
    } else {
        verify::encodable(dir, codepage)
    }
}

fn compatible_path(dir: &Path, major: u16) -> Check<()> {
    // HotSpot 8 can fail to load zip.dll even after a successful UTF-8
    // round trip. Modern runtimes support the same Unicode path.
    // SAFETY: GetACP reads the active Windows code page and takes no arguments.
    if major == 8 && !legacy_path(dir, unsafe { windows_sys::Win32::Globalization::GetACP() }) {
        return Err(LEGACY_PATH);
    }
    Ok(())
}

// Installation can check the selected major before the runtime exists.
pub(crate) fn check_selection(required: u16, selected: Option<u16>) -> Check<()> {
    if selected.is_some_and(|n| n != required) {
        return Err(mismatch(required));
    }
    Ok(())
}

// Launch is read-only. An explicit choice never silently falls back to a
// different Java or an untrusted system binary when it cannot be used.
pub(crate) fn resolve(root: &Path, required: u16, selected: Option<u16>) -> Check<PathBuf> {
    let runtime = pin(required)?;
    check_selection(required, selected)?;
    let dir = runtime.target(runtime_dir(root)?);
    if !exists(&dir)? {
        return Err(missing(required));
    }
    compatible_path(&dir, required)?;
    verify_major(&dir, required)
}

fn check(tools: &Path, pin: &Pin, install: bool, chosen: Option<&Path>) -> Check<&'static str> {
    perform(tools, pin, install, chosen, false)
}

fn perform(
    tools: &Path,
    pin: &Pin,
    install: bool,
    chosen: Option<&Path>,
    pausable: bool,
) -> Check<&'static str> {
    event(if install {
        "INFO JAVA_ENSURE"
    } else {
        "INFO JAVA_CHECK"
    });
    let result = (|| {
        worlds::real_dir(tools).map_err(|_| DISK)?;
        let dir = pin.target(tools);
        compatible_path(&dir, pin.major)?;
        if exists(&dir)? {
            return Ok(if verify::full(&dir, pin).is_ok() {
                "ready"
            } else {
                "changed"
            });
        }
        if !install {
            return Ok("missing");
        }
        install::install(tools, pin, chosen, pausable)?;
        Ok("ready")
    })();
    event(match result {
        Ok("ready") => "INFO JAVA_READY",
        Ok("missing") => "WARN JAVA_MISSING",
        Ok("changed") => "ERROR JAVA_CHANGED",
        Err("已暂停") => "INFO JAVA_PAUSED",
        _ => "ERROR JAVA_CHECK",
    });
    result
}

pub(crate) fn ensure(root: &Path, required: u16) -> Check<()> {
    let _guard = INSTALL.lock().map_err(|_| DISK)?;
    match perform(runtime_dir(root)?, pin(required)?, true, None, true)? {
        "ready" => Ok(()),
        "changed" => Err(CHANGED),
        _ => Err(missing(required)),
    }
}

#[derive(Serialize)]
pub struct RuntimeRow {
    major: u16,
    build: &'static str,
    size: u64,
    state: &'static str,
}

#[tauri::command]
pub async fn runtime_list() -> Check<Vec<RuntimeRow>> {
    tauri::async_runtime::spawn_blocking(|| {
        let root = assets::lab_root()?;
        let tools = runtime_dir(&root)?;
        PINS.iter()
            .map(|pin| {
                let state = if compatible_path(&pin.target(tools), pin.major).is_err() {
                    "path"
                } else if !exists(&pin.target(tools))? {
                    "missing"
                } else if present(&root, pin.major) {
                    "present"
                } else {
                    "changed"
                };
                Ok(RuntimeRow {
                    major: pin.major,
                    build: pin.build,
                    size: pin.size,
                    state,
                })
            })
            .collect()
    })
    .await
    .map_err(|_| DISK)?
}

#[tauri::command]
pub async fn runtime_check(install: bool, major: Option<u16>) -> Check<&'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = INSTALL.try_lock().map_err(|_| BUSY)?;
        let root = assets::lab_root()?;
        check(
            runtime_dir(&root)?,
            pin(major.unwrap_or(25))?,
            install,
            None,
        )
    })
    .await
    .map_err(|_| DISK)?
}

#[tauri::command]
pub async fn runtime_import(major: u16) -> Check<Option<&'static str>> {
    let runtime = pin(major)?;
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title(format!("选择官方 {}", runtime.archive))
        .add_filter("Temurin Windows x64 JRE", &["zip"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let path = file.path().to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = INSTALL.try_lock().map_err(|_| BUSY)?;
        let root = assets::lab_root()?;
        let tools = runtime_dir(&root)?;
        if exists(&runtime.target(tools))? {
            return Err("该版本的独立 Java 目录已存在，未覆盖。请先校验原目录。");
        }
        check(tools, runtime, true, Some(&path)).map(Some)
    })
    .await
    .map_err(|_| DISK)?
}
