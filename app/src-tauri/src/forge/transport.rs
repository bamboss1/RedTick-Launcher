//! Use Windows' proxy selection only for fixed release hosts.
//! No credentials, redirects, authentication, cookies or relaxed TLS options.
use super::{assets, check_pause, safe, Check, Item, STOP};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{w, Win32::Networking::WinHttp::*};

const INVALID: &str = "加载器资源地址或摘要不在受信任的下载范围内。";
const NETWORK: &str = "无法连接 加载器官方仓库，请检查网络、系统代理及证书后重试。";
const TIMEOUT: &str = "加载器官方资源下载超时，请检查网络后重试。";
const CORRUPT: &str = "加载器文件长度或摘要不符，已停止写入，请重试。";

struct Handle(*mut c_void);
impl Handle {
    fn new(ptr: *mut c_void) -> Check<Self> {
        if ptr.is_null() {
            return Err(network_error());
        }
        Ok(Self(ptr))
    }
    fn option(&self, option: u32, flags: u32) -> Check<()> {
        // SAFETY: the request owns its handle; both options take one DWORD
        // and WinHTTP consumes it synchronously before returning.
        win_result(unsafe { WinHttpSetOption(self.0, option, (&flags as *const u32).cast(), 4) })
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: created only from a successful call, no duplicated owner.
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn network_error() -> &'static str {
    if std::io::Error::last_os_error().raw_os_error() == Some(ERROR_WINHTTP_TIMEOUT as i32) {
        TIMEOUT
    } else {
        NETWORK
    }
}
fn win_result(ok: i32) -> Check<()> {
    if ok == 0 {
        Err(network_error())
    } else {
        Ok(())
    }
}
fn target(item: &Item) -> Check<(&'static str, String, usize)> {
    let (host, prefix, rel) = if let Some(rel) = item
        .url
        .strip_prefix("https://maven.neoforged.net/releases/")
    {
        ("maven.neoforged.net", "/releases/", rel)
    } else if let Some(rel) = item.url.strip_prefix("https://maven.minecraftforge.net/") {
        ("maven.minecraftforge.net", "/", rel)
    } else {
        return Err(INVALID);
    };
    let size = item
        .size
        .filter(|s| (1..=16 * 1024 * 1024).contains(s))
        .ok_or(INVALID)?;
    if rel.len() > 512
        || !safe(rel)
        || !(rel.ends_with(".jar") || rel.ends_with(".zip"))
        || !matches!(item.hash.len(), 40 | 64)
        || !item.hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(INVALID);
    }
    Ok((host, format!("{prefix}{rel}"), size as usize))
}

enum Limit {
    Exact(usize),
    Catalogue,
}

// Keep the session and connection alive until the synchronous request closes.
struct Response {
    request: Handle,
    _connection: Handle,
    _session: Handle,
    code: u32,
}

fn request(host: &str, path: &str) -> Check<Response> {
    let name: Vec<u16> = host.encode_utf16().chain([0]).collect();
    let route: Vec<u16> = path.encode_utf16().chain([0]).collect();
    // SAFETY: handles are local RAII objects created in parent-to-child
    // order. No async flags or callbacks. Strings are NUL-terminated and
    // live through their calls. All lengths below are bounded by the exact
    // size of their buffers. No caller-controlled server or request headers.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("RedTick Launcher"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        win_result(WinHttpSetTimeouts(session.0, 15000, 20000, 20000, 30000))?;
        let host = Handle::new(WinHttpConnect(session.0, name.as_ptr(), 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            host.0,
            w!("GET"),
            route.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        request.option(
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS,
        )?;
        request.option(
            WINHTTP_OPTION_AUTOLOGON_POLICY,
            WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH,
        )?;
        win_result(WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0))?;
        win_result(WinHttpReceiveResponse(request.0, null_mut()))?;
        let mut code = 0u32;
        let mut len = 4u32;
        win_result(WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut code as *mut u32).cast(),
            &mut len,
            null_mut(),
        ))?;
        Ok(Response {
            request,
            _connection: host,
            _session: session,
            code,
        })
    }
}

// Only the release URL constructed from bundled Temurin pins reaches this
// function. Return the Location without following it or persisting the query.
pub(crate) fn temurin_redirect(url: &str) -> Check<String> {
    let path = url
        .strip_prefix("https://github.com")
        .filter(|p| {
            p.starts_with("/adoptium/temurin")
                && p.len() <= 300
                && p.ends_with(".zip")
                && !p.contains("..")
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"/_.-%+".contains(&b))
        })
        .ok_or(INVALID)?;
    let response = request("github.com", path)?;
    if response.code != 302 {
        return Err(NETWORK);
    }
    let mut location = vec![0u16; 8193];
    let mut len = (location.len() * 2) as u32;
    // SAFETY: the response owns the synchronous handle, and len is the
    // writable size in bytes. WinHTTP excludes the NUL from the result.
    win_result(unsafe {
        WinHttpQueryHeaders(
            response.request.0,
            WINHTTP_QUERY_LOCATION,
            null(),
            location.as_mut_ptr().cast(),
            &mut len,
            null_mut(),
        )
    })?;
    if len == 0 || len > 16384 || !len.is_multiple_of(2) {
        return Err(INVALID);
    }
    String::from_utf16(&location[..len as usize / 2]).map_err(|_| INVALID)
}

fn stream(
    host: &str,
    path: &str,
    limit: Limit,
    mut consume: impl FnMut(&[u8]) -> Check<()>,
) -> Check<()> {
    let (size, timeout) = match limit {
        Limit::Exact(size) => (size, assets::file_timeout(size as u64)),
        Limit::Catalogue => (4 * 1024 * 1024, Duration::from_secs(30)),
    };
    let start = Instant::now();
    let response = request(host, path)?;
    let request = &response.request;
    // SAFETY: the request and its parents are alive throughout the synchronous
    // reads and the buffer capacity matches the requested byte count.
    unsafe {
        if response.code != 200 {
            return Err(NETWORK);
        }
        let mut total = 0;
        let mut buf = [0u8; 32768];
        loop {
            if start.elapsed() > timeout {
                return Err(TIMEOUT);
            }
            let mut got = 0;
            win_result(WinHttpReadData(
                request.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut got,
            ))?;
            let n = got as usize;
            if n == 0 {
                break;
            }
            if n > buf.len() || total + n > size {
                return Err(CORRUPT);
            }
            consume(&buf[..n])?;
            total += n;
        }
        if total == 0 || (matches!(limit, Limit::Exact(_)) && total != size) {
            return Err(CORRUPT);
        }
        Ok(())
    }
}

/// The repository serves these two public lists with chunked encoding.
/// No caller-provided URL. The catalogue is never treated as a verified file.
pub(crate) fn neo_catalogue(legacy: bool) -> Check<Vec<u8>> {
    let path = if legacy {
        "/releases/net/neoforged/forge/maven-metadata.xml"
    } else {
        "/releases/net/neoforged/neoforge/maven-metadata.xml"
    };
    let mut data = Vec::new();
    stream("maven.neoforged.net", path, Limit::Catalogue, |part| {
        data.extend_from_slice(part);
        Ok(())
    })?;
    Ok(data)
}

pub(crate) fn fetch_release(
    path: &str,
    size: u64,
    callback: impl FnMut(&[u8]) -> Check<()>,
) -> Check<()> {
    if !path.starts_with("/github-production-release-asset/")
        || path.len() > 8192
        || path.contains(['\\', '#'])
        || !path.bytes().all(|c| c.is_ascii_graphic())
        || !(1..=64 * 1024 * 1024).contains(&size)
    {
        return Err("release");
    }
    stream(
        "release-assets.githubusercontent.com",
        path,
        Limit::Exact(size as usize),
        callback,
    )
    .map_err(|e| match e {
        NETWORK | TIMEOUT => "network",
        CORRUPT => "release",
        other => other,
    })
}
fn read(host: &str, path: &str, size: usize) -> Check<Vec<u8>> {
    let mut data = Vec::with_capacity(size);
    stream(host, path, Limit::Exact(size), |part| {
        check_pause()?;
        data.extend_from_slice(part);
        Ok(())
    })?;
    Ok(data)
}

pub(crate) fn fetch_neo(item: &Item) -> Check<u64> {
    let (host, path, size) = target(item)?;
    let mut failure = NETWORK;
    for retry in 0..=crate::preferences::retries() {
        check_pause()?;
        for _ in 0..retry * 5 {
            std::thread::sleep(Duration::from_millis(100));
            check_pause()?;
        }
        match read(host, &path, size) {
            Ok(bytes) if bytes.len() == size && assets::hash_ok(&bytes, &item.hash) => {
                check_pause()?;
                assets::atomic_write(&item.file, &bytes)?;
                return Ok(bytes.len() as u64);
            }
            Ok(_) => failure = CORRUPT,
            Err(STOP) => return Err(STOP),
            Err(err) => failure = err,
        }
    }
    Err(failure)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn allows_only_fixed_host_paths_and_bounded_hashed_assets() {
        let mut item = Item {
            url: "https://maven.neoforged.net/releases/a/b/1/a-1.jar".into(),
            hash: "a".repeat(40),
            size: Some(44),
            file: Default::default(),
        };
        assert!(target(&item).is_ok());
        item.size = Some(50 * 1024 * 1024);
        assert!(target(&item).is_err());
        item.size = Some(44);
        for bad in [
            "https://maven.minecraftforge.net.evil.invalid/a.jar",
            "https://maven.minecraftforge.net/a/../../outside.jar",
            "https://maven.neoforged.net.example/releases/a.jar",
            "http://maven.neoforged.net/releases/a.jar",
            "https://maven.neoforged.net/releases/../a.jar",
            "https://maven.neoforged.net/releases/a?token=x.jar",
            "https://maven.neoforged.net/releases/a%0a.jar",
            "https://maven.neoforged.net/releases/a.exe",
        ] {
            item.url = bad.into();
            assert!(target(&item).is_err());
        }
        for bad in [
            "/other/path",
            "//localhost/a",
            "/github-production-release-asset/\r\n",
            "/github-production-release-asset/a#untrusted",
        ] {
            assert_eq!(
                fetch_release(bad, 1, |_| panic!("network must not be reached")),
                Err("release")
            );
        }
    }
}
