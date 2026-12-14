//! ZIPs from a native picker or the official release endpoint enter the
//! same locked, length- and SHA-256-checked path. No arbitrary executable.
use super::{pins::Pin, verify, Check, DISK};
use crate::{assets, lab::hex, worlds};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{BufReader, Read, Seek, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Duration,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_DELETE_ON_CLOSE, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
};

pub(super) const BAD: &str =
    "Java 安装包不匹配。请选择标注版本的官方 Windows x64 JRE ZIP，检查文件是否完整。";
const NET: &str =
    "未能下载官方 Temurin JRE，请检查网络后重试，也可以在游戏与性能设置中导入官方 ZIP。";

fn unique(tools: &Path, suffix: &str) -> Check<PathBuf> {
    let mut nonce = [0u8; 12];
    getrandom::fill(&mut nonce).map_err(|_| DISK)?;
    Ok(tools.join(format!("runtime-{}{}", hex(&nonce), suffix)))
}
fn checked(mut file: File, pin: &Pin) -> Check<File> {
    if file.metadata().map_err(|_| DISK)?.len() != pin.size {
        return Err(BAD);
    }
    file.rewind().map_err(|_| DISK)?;
    let mut hash = Sha256::new();
    let mut buf = [0u8; 32768];
    loop {
        let n = file.read(&mut buf).map_err(|_| DISK)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    if hex(&hash.finalize()) != pin.sha256 {
        return Err(BAD);
    }
    file.rewind().map_err(|_| DISK)?;
    Ok(file)
}

fn local(path: &Path, pin: &Pin) -> Check<File> {
    let dir = path.parent().ok_or(BAD)?;
    worlds::real_dir(dir)?;
    let file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| BAD)?;
    if !worlds::single_handle(&file) {
        return Err(BAD);
    }
    checked(file, pin)
}

// Only accept redirects from the pinned release into its own repository.
// The signed query is ephemeral. Never log it, save it or send it to the UI.
pub(super) fn release_path<'a>(location: &'a str, pin: &Pin) -> Check<&'a str> {
    let path = location
        .strip_prefix("https://release-assets.githubusercontent.com")
        .ok_or(BAD)?;
    if path.len() > 8192
        || path.contains(['\\', '#'])
        || !path.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(BAD);
    }
    let (resource, query) = path.split_once('?').ok_or(BAD)?;
    let key = resource
        .strip_prefix(&format!(
            "/github-production-release-asset/{}/",
            pin.repository
        ))
        .ok_or(BAD)?;
    let expected = format!("attachment; filename={}", pin.archive);
    let mut names = url::form_urlencoded::parse(query.as_bytes()).filter(|(k, _)| k == "rscd");
    if key.len() != 36
        || !key.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
        || !names.next().is_some_and(|(_, name)| name == expected)
        || names.next().is_some()
    {
        return Err(BAD);
    }
    Ok(path)
}

fn direct_redirect(pin: &Pin) -> Check<String> {
    let response = assets::http()
        .get(pin.url())
        .config()
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .timeout_global(Some(Duration::from_secs(45)))
        .build()
        .call()
        .map_err(|_| NET)?;
    if response.status().as_u16() != 302 {
        return Err(NET);
    }
    let location = response
        .headers()
        .get("location")
        .and_then(|h| h.to_str().ok())
        .ok_or(BAD)?;
    Ok(location.to_owned())
}

fn fetch(tools: &Path, pin: &Pin, pausable: bool) -> Check<File> {
    // A temporary spool is deleted by Windows even if the launcher exits.
    let mut spool = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(0)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(unique(tools, ".part")?)
        .map_err(|_| DISK)?;
    let location = match crate::forge::transport::temurin_redirect(&pin.url()) {
        Ok(value) => value,
        Err(_) => direct_redirect(pin)?,
    };
    let location = location.as_str();
    let route = release_path(location, pin)?;
    let result = crate::forge::transport::fetch_release(route, pin.size, |chunk| {
        if pausable && assets::paused() {
            return Err("已暂停");
        }
        spool.write_all(chunk).map_err(|_| DISK)
    })
    .map_err(|e| match e {
        "release" => BAD,
        "network" => NET,
        other => other,
    });
    if result == Err(NET) {
        // A transient WinHTTP failure may leave a partial response. Restart
        // from zero using the exact same vetted GitHub URL and no redirects.
        if pausable && assets::paused() {
            return Err("已暂停");
        }
        spool
            .set_len(0)
            .and_then(|_| spool.rewind())
            .map_err(|_| DISK)?;
        let mut response =
            assets::download(&assets::http(), location, pin.size).map_err(|_| NET)?;
        if response.status().as_u16() != 200 {
            return Err(NET);
        }
        let mut reader = response.body_mut().as_reader().take(pin.size + 1);
        let mut buffer = [0; 32768];
        loop {
            if pausable && assets::paused() {
                return Err("已暂停");
            }
            let n = reader.read(&mut buffer).map_err(|_| NET)?;
            if n == 0 {
                break;
            }
            spool.write_all(&buffer[..n]).map_err(|_| DISK)?;
        }
    } else {
        result?;
    }
    checked(spool, pin)
}

fn download(tools: &Path, pin: &Pin, pausable: bool) -> Check<File> {
    for retry in 0..=crate::preferences::retries() {
        if retry != 0 {
            std::thread::sleep(Duration::from_millis(retry * 500));
        }
        if pausable && assets::paused() {
            return Err("已暂停");
        }
        match fetch(tools, pin, pausable) {
            Err(NET) => continue,
            result => return result,
        }
    }
    Err(NET)
}

fn unpack(file: File, pin: &Pin, stage: &Path) -> Check<()> {
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).map_err(|_| BAD)?;
    if zip.len() > 1024 {
        return Err(BAD);
    }
    fs::create_dir(stage).map_err(|_| DISK)?;
    let prefix = format!("{}-jre", pin.tag.replace("%2B", "+"));
    let mut remaining = pin.tree_bytes;
    for i in 0..zip.len() {
        let f = zip.by_index(i).map_err(|_| BAD)?;
        let path = f.enclosed_name().ok_or(BAD)?;
        if f.is_symlink() || path.to_string_lossy().contains(':') {
            return Err(BAD);
        }
        let mut parts = path.iter();
        if parts.next().and_then(|s| s.to_str()) != Some(prefix.as_str()) {
            return Err(BAD);
        }
        let mut components = parts.peekable();
        let mut dir = stage.to_owned();
        while let Some(component) = components.next() {
            let name = component.to_str().ok_or(BAD)?;
            if name.is_empty() || matches!(name, "." | "..") {
                return Err(BAD);
            }
            if components.peek().is_some() || f.is_dir() {
                dir = assets::folder(&dir, name)?;
            } else {
                let size = f.size();
                remaining = remaining.checked_sub(size).ok_or(BAD)?;
                let mut output = File::create_new(dir.join(name)).map_err(|_| DISK)?;
                if std::io::copy(&mut f.take(size + 1), &mut output).map_err(|_| DISK)? != size {
                    return Err(BAD);
                }
                break;
            }
        }
    }
    if remaining != 0 {
        return Err(BAD);
    }
    verify::full(stage, pin)?;
    Ok(())
}

pub(super) fn install(tools: &Path, pin: &Pin, chosen: Option<&Path>, pausable: bool) -> Check<()> {
    if pausable && assets::paused() {
        return Err("已暂停");
    }
    let file = if let Some(path) = chosen {
        assets::independent(path.parent().ok_or(BAD)?)?;
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
        {
            return Err(BAD);
        }
        local(path, pin)?
    } else {
        let cache = tools.join(format!("temurin{}.zip", pin.major));
        if let Ok(cached) = local(&cache, pin) {
            cached
        } else {
            download(tools, pin, pausable)?
        }
    };
    if pausable && assets::paused() {
        return Err("已暂停");
    }
    let stage = unique(tools, "")?;
    unpack(file, pin, &stage)?;
    // A failing or interrupted unpack is never visible as the active JRE.
    // Never replace a directory that appeared concurrently.
    worlds::publish(&stage, &pin.target(tools)).map_err(|_| DISK)
}
