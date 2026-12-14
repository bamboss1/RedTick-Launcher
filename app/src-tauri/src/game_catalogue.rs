//! Read-only online discovery. Remote metadata is never a launch recipe or a file path.
//! Creation still goes exclusively through versions::create_installation.
mod loaders;
mod prism;
mod runtimes;
#[cfg(test)]
mod tests;

use crate::{assets, versions};
use runtimes::RuntimeProvider;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashSet,
    io::Read,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

type Check<T> = Result<T, &'static str>;
const MOJANG: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const BAD: &str = "上游元数据不符合预期，已停止读取。";
const BUSY: &str = "正在读取该来源的清单，请稍后重试。";
const INTERRUPTED: &str = "目录查询中断，请重试。";
const STALE: &str = "当前版本已变化，请刷新官方目录。";
const NETWORK: &str = "暂时无法连接此来源，请检查网络后重试。";

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(assets::http);

// Bounded, RAM-only, and per provider. A slow Maven response never holds
// the Minecraft index lock or prevents showing already supported releases.
struct Cache<T>(Mutex<Option<(Instant, Arc<T>)>>);
impl<T> Cache<T> {
    const fn new() -> Self {
        Self(Mutex::new(None))
    }
    fn read(&self, fresh: bool, fetch: impl FnOnce() -> Check<T>) -> Check<Arc<T>> {
        let mut entry = self.0.try_lock().map_err(|_| BUSY)?;
        if let Some((when, data)) = &*entry {
            if when.elapsed() < Duration::from_secs(if fresh { 10 } else { 600 }) {
                return Ok(Arc::clone(data));
            }
        }
        let next = Arc::new(fetch()?);
        *entry = Some((Instant::now(), Arc::clone(&next)));
        Ok(next)
    }
}

// No caller-supplied hosts, no ambient credentials or redirects. Never
// return remote error text, an arbitrary response URL or HTTP headers.
fn get(url: &str, max: u64) -> Check<Vec<u8>> {
    let response = AGENT
        .get(url)
        .config()
        .timeout_global(Some(Duration::from_secs(25)))
        .timeout_connect(Some(Duration::from_secs(10)))
        .build()
        .call()
        .map_err(|error| match error {
            ureq::Error::StatusCode(429) => "该来源当前限制请求频率，请稍后重试。",
            ureq::Error::StatusCode(400 | 404) => "该来源未提供这一版本，或接口已变更。",
            _ => NETWORK,
        })?;
    if response.status().as_u16() != 200 {
        return Err(NETWORK);
    }
    let mut result = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(max + 1)
        .read_to_end(&mut result)
        .map_err(|_| NETWORK)?;
    if result.len() as u64 > max {
        return Err("来源响应超过大小限制。");
    }
    Ok(result)
}

fn json(url: &str) -> Check<Value> {
    serde_json::from_slice(&get(url, 4 * 1024 * 1024)?).map_err(|_| BAD)
}

fn label(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= 128 && !text.chars().any(char::is_control)
}
fn digest(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Record {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "releaseTime")]
    released: String,
    sha1: String,
    #[serde(skip_serializing)]
    url: String,
    #[serde(skip_deserializing)]
    installable: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Index {
    versions: Vec<Record>,
    latest: Latest,
}
#[derive(Serialize, Deserialize, Clone)]
struct Latest {
    release: String,
    snapshot: String,
}

fn parse_index(bytes: &[u8]) -> Check<Index> {
    let mut index: Index = serde_json::from_slice(bytes).map_err(|_| BAD)?;
    if index.versions.is_empty() || index.versions.len() > 20000 {
        return Err(BAD);
    }
    let mut ids = HashSet::new();
    for v in &mut index.versions {
        if !label(&v.id)
            || !label(&v.kind)
            || !label(&v.released)
            || !digest(&v.sha1)
            || !ids.insert(v.id.clone())
        {
            return Err(BAD);
        }
        v.installable = versions::pinned_descriptor(&v.id, &v.sha1).is_some();
    }
    if !ids.contains(&index.latest.release) || !ids.contains(&index.latest.snapshot) {
        return Err(BAD);
    }
    Ok(index)
}

fn index(fresh: bool) -> Check<Arc<Index>> {
    static VERSIONS: Cache<Index> = Cache::new();
    VERSIONS.read(fresh, || parse_index(&get(MOJANG, 4 * 1024 * 1024)?))
}

fn lookup<'a>(index: &'a Index, id: &str, hash: &str) -> Check<&'a Record> {
    index
        .versions
        .iter()
        .find(|r| r.id == id && r.sha1 == hash)
        .ok_or(STALE)
}

fn package_url(link: &str, hash: &str) -> bool {
    let Some(name) = link.strip_prefix(&format!(
        "https://piston-meta.mojang.com/v1/packages/{hash}/"
    )) else {
        return false;
    };
    digest(hash)
        && name.len() <= 400
        && name.ends_with(".json")
        && !name.contains("..")
        && name
            .replace("%20", "")
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
}

#[derive(Serialize)]
pub struct Detail {
    client: Option<u64>,
    client_sha1: Option<String>,
    #[serde(skip)]
    client_url: Option<String>,
    reachable: Option<bool>,
    libraries: Option<usize>,
    assets: Option<String>,
    logging: bool,
    java: Option<u64>,
    runtime: Option<String>,
    installable: bool,
}

fn descriptor(record: &Record, bytes: &[u8]) -> Check<Detail> {
    if !assets::hash_ok(bytes, &record.sha1) {
        return Err("版本 JSON 的 SHA-1 校验失败，请刷新后再试。");
    }
    let value: Value = serde_json::from_slice(bytes).map_err(|_| BAD)?;
    if value["id"] != record.id || value["type"] != record.kind {
        return Err(BAD);
    }
    let client = &value["downloads"]["client"];
    let hash = client["sha1"].as_str().filter(|h| digest(h));
    let url = hash.and_then(|h| versions::client_url(client["url"].as_str()?, h));
    let size = url
        .as_ref()
        .and_then(|_| client["size"].as_u64())
        .filter(|n| *n > 0);
    let pin = versions::pinned_descriptor(&record.id, &record.sha1);
    let installable = size.is_some() && pin.is_some_and(|sha| assets::hash_ok(bytes, sha));
    Ok(Detail {
        client: size,
        client_sha1: hash.map(str::to_owned),
        client_url: url,
        reachable: None,
        libraries: value["libraries"].as_array().map(Vec::len),
        assets: value["assetIndex"]["id"]
            .as_str()
            .filter(|s| label(s))
            .map(str::to_owned),
        logging: value["logging"]["client"]["file"].is_object(),
        java: value["javaVersion"]["majorVersion"].as_u64(),
        runtime: value["javaVersion"]["component"]
            .as_str()
            .filter(|s| label(s))
            .map(str::to_owned),
        installable,
    })
}
fn inspect(record: &Record, probe: bool) -> Check<Detail> {
    if !package_url(&record.url, &record.sha1) {
        return Err(BAD);
    }
    let mut detail = descriptor(record, &get(&record.url, 1024 * 1024)?)?;
    if probe {
        // Only the normalized Mojang object URL validated by descriptor() can
        // reach this HEAD. A match is not a content or runtime verification.
        if let (Some(url), Some(size)) = (&detail.client_url, detail.client) {
            detail.reachable = Some(
                AGENT
                    .head(url.as_str())
                    .config()
                    .timeout_global(Some(Duration::from_secs(15)))
                    .build()
                    .call()
                    .is_ok_and(|r| {
                        r.status().as_u16() == 200
                            && r.headers()
                                .get("content-length")
                                .and_then(|v| v.to_str().ok())
                                .and_then(|v| v.parse::<u64>().ok())
                                == Some(size)
                    }),
            );
        }
    }
    Ok(detail)
}

#[tauri::command]
pub async fn prism_catalogue(
    version: Option<String>,
    sha256: Option<String>,
) -> Check<prism::Response> {
    tauri::async_runtime::spawn_blocking(move || {
        let list = prism::catalogue()?;
        match (version, sha256) {
            (None, None) => Ok(prism::Response::List((*list).clone())),
            (Some(id), Some(hash)) => {
                prism::component(&list, &id, &hash).map(prism::Response::Detail)
            }
            _ => Err(BAD),
        }
    })
    .await
    .map_err(|_| INTERRUPTED)?
}

#[tauri::command]
pub async fn official_versions(refresh: bool) -> Check<Index> {
    tauri::async_runtime::spawn_blocking(move || index(refresh).map(|i| (*i).clone()))
        .await
        .map_err(|_| INTERRUPTED)?
}

#[tauri::command]
pub async fn official_version_detail(
    version: String,
    sha1: String,
    probe: Option<bool>,
) -> Check<Detail> {
    tauri::async_runtime::spawn_blocking(move || {
        let index = index(false)?;
        inspect(lookup(&index, &version, &sha1)?, probe.unwrap_or(false))
    })
    .await
    .map_err(|_| INTERRUPTED)?
}

#[tauri::command]
pub async fn loader_catalogue(
    version: String,
    sha1: String,
    provider: loaders::Source,
    build: Option<String>,
) -> Check<loaders::Builds> {
    tauri::async_runtime::spawn_blocking(move || {
        let index = index(false)?;
        let game = lookup(&index, &version, &sha1)?;
        provider.query(&game.id, build.as_deref())
    })
    .await
    .map_err(|_| INTERRUPTED)?
}

#[tauri::command]
pub async fn java_catalogue(major: u16, provider: runtimes::Source) -> Check<Vec<String>> {
    tauri::async_runtime::spawn_blocking(move || provider.packages(major))
        .await
        .map_err(|_| INTERRUPTED)?
}
