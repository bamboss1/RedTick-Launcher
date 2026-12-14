//! Validate both layers, then materialize one winning value per client configuration
//! in a fresh unpublished instance. No generic ZIP extraction or path normalization.
use super::*;
use std::{collections::BTreeMap, sync::Arc};
const LIMIT: &str =
    "整合包超过安全上限。压缩包限 16 MiB，解压后 12 MiB，配置单文件 512 KiB，最多 1024 项。";
const PATH: &str = "覆盖路径冲突或不安全。仅支持 config、defaultconfigs 的文本配置和 options.txt。";
const TEXT: &str = "配置文件含二进制、异常格式、路径或外部命令，未导入。";
const MAX_TOTAL: u64 = 12 * 1024 * 1024;
const MAX_TEXT: u64 = 512 * 1024;
#[derive(Clone, Serialize)]
pub(super) struct Config {
    pub path: String,
    pub size: u64,
    pub sha512: String,
    pub client: bool,
    #[serde(skip)]
    bytes: Arc<[u8]>,
}

pub(super) fn component(name: &str) -> bool {
    if name.is_empty()
        || name.len() > 96
        || name.starts_with(['.', ' '])
        || name.ends_with(['.', ' '])
        || name.contains("..")
        || !name.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || "_.-+ ()".contains(c)
                || ('\u{4e00}'..='\u{9fff}').contains(&c)
        })
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$")
        && !((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit())
}
fn safe_value(text: &str) -> bool {
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\r' | '\t' | '\n'))
    {
        return false;
    }
    let s = text.to_ascii_lowercase();
    ![
        "../",
        r"..\",
        "://",
        r":\",
        ":/",
        "file:",
        "jar:",
        "\u{24}{",
        "%appdata%",
        "powershell",
        "cmd.exe",
        "javaagent",
        "runtime.exec",
        "processbuilder",
        "prelaunchcommand",
        "postexitcommand",
        "access_token",
        "accesstoken",
        "refreshtoken",
        "!!java",
    ]
    .iter()
    .any(|k| s.contains(k))
}
fn safe_json(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::String(s) => safe_value(s),
        serde_json::Value::Array(a) => a.iter().all(safe_json),
        serde_json::Value::Object(m) => m.iter().all(|(k, v)| safe_value(k) && safe_json(v)),
        _ => true,
    }
}
fn text_file(path: &str, data: &[u8]) -> Check<()> {
    let s = std::str::from_utf8(data)
        .map_err(|_| TEXT)?
        .trim_start_matches('\u{feff}');
    if !safe_value(s) {
        return Err(TEXT);
    }
    if path == "options.txt" {
        if s.lines().any(|line| {
            let Some((name, value)) = line.split_once(':') else {
                return !line.trim().is_empty();
            };
            name.is_empty()
                || !name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.' || c == b'-')
                || matches!(name, "lastServer" | "resourcePack" | "serverIp")
                || value.contains(['\\', '/'])
        }) {
            return Err(TEXT);
        }
    } else {
        let extension = path.rsplit_once('.').ok_or(PATH)?.1.to_ascii_lowercase();
        match extension.as_str() {
            "json" => {
                let doc: serde_json::Value = serde_json::from_str(s).map_err(|_| TEXT)?;
                if !safe_json(&doc) {
                    return Err(TEXT);
                }
            }
            "toml" | "json5" | "cfg" | "properties" | "ini" | "txt" => {}
            _ => return Err(PATH),
        }
    }
    Ok(())
}

pub(super) fn archive(bytes: &[u8]) -> Check<Input> {
    if bytes.len() as u64 > MAX_ZIP {
        return Err(LIMIT);
    }
    if !bytes.starts_with(b"PK\x03\x04") {
        return Err(INVALID);
    }
    let mut zip =
        worlds::map_zip::bounded_archive(Cursor::new(bytes), 1024).map_err(|_| INVALID)?;
    if zip
        .decompressed_size()
        .is_none_or(|v| v > MAX_TOTAL as u128)
    {
        return Err(LIMIT);
    }
    if zip.has_overlapping_entries().map_err(|_| INVALID)? {
        return Err(INVALID);
    }
    let mut manifest = None;
    let mut seen = HashSet::new();
    let mut configs: BTreeMap<String, Config> = BTreeMap::new();
    let mut directories = BTreeMap::new();
    let mut ignored = 0;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|_| INVALID)?;
        let name = std::str::from_utf8(entry.name_raw())
            .map_err(|_| PATH)?
            .to_owned();
        let kind = entry.unix_mode().unwrap_or(0) & 0o170000;
        if entry.encrypted()
            || entry.is_symlink()
            || !matches!(kind, 0 | 0o100000 | 0o040000)
            || name != entry.name().map_err(|_| PATH)?.as_ref()
            || name.len() > 220
            || !seen.insert(name.to_ascii_lowercase())
        {
            return Err(PATH);
        }
        let is_index = name == "modrinth.index.json";
        let declared = entry.size();
        let max = if is_index { MAX_INDEX } else { MAX_TEXT };
        if declared > max
            || declared
                > entry
                    .compressed_size()
                    .saturating_mul(256)
                    .saturating_add(8192)
        {
            return Err(LIMIT);
        }
        let parts = name
            .strip_suffix('/')
            .unwrap_or(&name)
            .split('/')
            .collect::<Vec<_>>();
        if !(1..=10).contains(&parts.len()) || parts.iter().any(|p| !component(p)) {
            return Err(PATH);
        }
        let layer = parts[0];
        if !is_index && !matches!(layer, "overrides" | "client-overrides" | "server-overrides") {
            return Err(PATH);
        }
        if entry.is_dir() {
            if declared != 0 || is_index {
                return Err(PATH);
            }
            continue;
        }
        if !entry.is_file() || kind == 0o040000 {
            return Err(PATH);
        }
        if layer == "server-overrides" {
            ignored += 1;
            continue;
        }
        let mut data = Vec::new();
        entry
            .take(declared + 1)
            .read_to_end(&mut data)
            .map_err(|_| INVALID)?;
        if data.len() as u64 != declared {
            return Err(INVALID);
        }
        if is_index {
            manifest = Some(parse(&data)?);
            continue;
        }
        if !matches!(
            parts.as_slice(),
            [_, "options.txt"] | [_, "config" | "defaultconfigs", _, ..]
        ) {
            return Err(PATH);
        }
        let path = parts[1..].join("/");
        let key = path.to_ascii_lowercase();
        for n in 2..parts.len() {
            let dir = parts[1..n].join("/");
            let lower = dir.to_ascii_lowercase();
            if configs.contains_key(&lower)
                || directories
                    .insert(lower, dir.clone())
                    .is_some_and(|prior| prior != dir)
            {
                return Err(PATH);
            }
        }
        if directories.contains_key(&key) {
            return Err(PATH);
        }
        text_file(&path, &data)?;
        let client = layer == "client-overrides";
        if let Some(old) = configs.get(&key) {
            if old.path != path || old.client == client {
                return Err(PATH);
            }
            if old.client {
                continue;
            }
        }
        configs.insert(
            key,
            Config {
                path,
                size: declared,
                client,
                sha512: hex(&sha2::Sha512::digest(&data)),
                bytes: data.into(),
            },
        );
    }
    let mut input = manifest.ok_or(INVALID)?;
    input.configs = configs.into_values().collect();
    input.skipped += ignored;
    if input.files.is_empty() && input.configs.is_empty() {
        return Err("此整合包没有客户端内容。");
    }
    Ok(input)
}

pub(super) fn write(game: &Path, configs: &[Config]) -> Check<()> {
    real_directory(game)?;
    let mut made = HashSet::new();
    let mut acquired = Vec::new();
    let operation = (|| {
        for cfg in configs {
            cancelled()?;
            let mut dir = game.to_owned();
            let mut parts = cfg.path.split('/').peekable();
            while let Some(part) = parts.next() {
                if !component(part) {
                    return Err(PATH);
                }
                real_directory(&dir)?;
                dir.push(part);
                if parts.peek().is_some() {
                    if !made.contains(&dir) {
                        fs::create_dir(&dir).map_err(|_| DISK)?;
                        made.insert(dir.clone());
                    }
                } else {
                    let mut file = File::create_new(&dir).map_err(|_| DISK)?;
                    acquired.push(dir.clone());
                    file.write_all(&cfg.bytes)
                        .and_then(|_| file.sync_all())
                        .map_err(|_| DISK)?;
                    drop(file);
                    if !worlds::single_file(&dir)
                        || !assets::cached(&dir, &cfg.sha512, Some(cfg.size))
                    {
                        return Err(DISK);
                    }
                }
            }
        }
        Ok(())
    })();
    if operation.is_err() {
        for path in acquired {
            if path.parent().is_some_and(|d| real_directory(d).is_ok())
                && worlds::single_file(&path)
            {
                let _ = fs::remove_file(path);
            }
        }
        remove_empty(made);
    }
    operation
}
fn remove_empty(dirs: HashSet<PathBuf>) {
    let mut paths = dirs.into_iter().collect::<Vec<_>>();
    paths.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for path in paths {
        if real_directory(&path).is_ok() {
            let _ = fs::remove_dir(path);
        }
    }
}
pub(super) fn discard(game: &Path, configs: &[Config]) {
    let mut dirs = HashSet::new();
    for cfg in configs {
        let path = game.join(&cfg.path);
        if path.parent().is_some_and(|p| real_directory(p).is_ok())
            && worlds::single_file(&path)
            && assets::cached(&path, &cfg.sha512, Some(cfg.size))
        {
            let _ = fs::remove_file(&path);
            for p in path.ancestors().skip(1).take_while(|p| *p != game) {
                dirs.insert(p.to_owned());
            }
        }
    }
    remove_empty(dirs);
}
