use serde::Serialize;
use serde_json::Value;
use std::{fs, io::Read, os::windows::fs::MetadataExt, path::Path};

const MAX_JSON: u64 = 8 * 1024 * 1024;
const REPARSE_POINT: u32 = 0x400;
const CONFLICT: &str = "版本元数据冲突";
const UNSUPPORTED: &str = "元数据中的游戏版本不受支持";

#[derive(Serialize)]
pub struct Library {
    root: String,
    entries: Vec<Version>,
    skipped: usize,
    runtimes: Vec<crate::java::Runtime>,
}

#[derive(Serialize, Clone)]
struct Version {
    location: String,
    matched_game: Option<String>,
    name: String,
    id: String,
    loader: &'static str,
    base: Option<String>,
    loader_version: Option<String>,
    java: Option<u16>,
    entry_point: Option<String>,
    parent_issue: Option<&'static str>,
    local_mods: Option<usize>,
    local_config: bool,
    local_jar: bool,
}

fn loader_version(json: &Value, loader: &str) -> Option<String> {
    let prefixes: &[&str] = match loader {
        "Fabric" => &["net.fabricmc:fabric-loader:"],
        "Forge" => &[
            "net.minecraftforge:forge:",
            "net.minecraftforge:minecraftforge:",
        ],
        "NeoForge" => &["net.neoforged:neoforge:", "net.neoforged:forge:"],
        "Quilt" => &["org.quiltmc:quilt-loader:"],
        _ => return None,
    };
    json["libraries"].as_array()?.iter().find_map(|lib| {
        let name = lib["name"].as_str()?;
        let suffix = prefixes
            .iter()
            .find_map(|prefix| name.strip_prefix(prefix))?;
        suffix
            .split(':')
            .next()
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    })
}

fn count_mods(path: &Path) -> Option<usize> {
    if !regular(path, true) {
        return None;
    }
    let mut count = 0;
    for item in fs::read_dir(path).ok()? {
        let item = item.ok()?;
        if item
            .path()
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("jar"))
            && item.file_type().ok()?.is_file()
        {
            count += 1;
        }
    }
    Some(count)
}

// Resolve only profiles from this scan. Never turn a metadata ID into a path.
fn resolve(entries: &mut [Version]) {
    use std::collections::{HashMap, HashSet};
    let profiles = entries.to_vec();
    let mut index = HashMap::new();
    for (i, v) in profiles.iter().enumerate() {
        index
            .entry(v.id.as_str())
            .and_modify(|value| *value = None)
            .or_insert(Some(i));
    }
    for (i, v) in entries.iter_mut().enumerate() {
        // A conflicting manifest is not a missing value. Neither inheritance
        // nor a folder-name hint may override it.
        if v.parent_issue.is_some() {
            continue;
        }
        let mut visited = HashSet::from([i]);
        let mut parent = profiles[i].base.as_deref();
        while let Some(id) = parent {
            let k = match index.get(id) {
                Some(Some(k)) => *k,
                Some(None) => {
                    v.parent_issue = Some("父版本 ID 重复");
                    break;
                }
                None => {
                    v.parent_issue = Some("未找到父版本");
                    break;
                }
            };
            if !visited.insert(k) {
                v.parent_issue = Some("检测到循环继承");
                break;
            }
            if visited.len() > 32 {
                v.parent_issue = Some("继承层数过多");
                break;
            }
            let p = &profiles[k];
            if p.parent_issue.is_some()
                || matches!((&v.matched_game, &p.matched_game), (Some(a), Some(b)) if a != b)
            {
                v.matched_game = None;
                v.parent_issue = p.parent_issue.or(Some(CONFLICT));
                break;
            }
            if v.matched_game.is_none() {
                v.matched_game = p.matched_game.clone();
            }
            v.java = v.java.or(p.java);
            if v.entry_point.is_none() {
                v.entry_point = p.entry_point.clone();
            }
            if v.loader == "未确定" && p.loader != "疑似原版" {
                v.loader = p.loader;
                v.loader_version = p.loader_version.clone();
            }
            parent = p.base.as_deref();
        }
    }
}

fn classify(json: &Value) -> &'static str {
    let has = |prefix: &str| {
        json["libraries"].as_array().is_some_and(|libs| {
            libs.iter()
                .filter_map(|lib| lib["name"].as_str())
                .any(|s| s.starts_with(prefix))
        })
    };
    if has("org.quiltmc:quilt-loader:") {
        "Quilt"
    } else if has("net.neoforged:neoforge:") || has("net.neoforged:forge:") {
        "NeoForge"
    } else if has("net.minecraftforge:forge:") || has("net.minecraftforge:minecraftforge:") {
        "Forge"
    } else if has("net.fabricmc:fabric-loader:") {
        "Fabric"
    } else if json["mainClass"] == "net.minecraft.client.main.Main"
        && json.get("inheritsFrom").is_none()
    {
        "疑似原版"
    } else {
        "未确定"
    }
}

// Reject Windows junctions and symlinks, including the metadata file itself.
pub(crate) fn regular(path: &Path, directory: bool) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        m.file_attributes() & REPARSE_POINT == 0 && if directory { m.is_dir() } else { m.is_file() }
    })
}

// Only return a supported vanilla ID. Paths and launch arguments in external
// metadata never reach the installer. Ambiguous or conflicting evidence is rejected.
fn matched_game(json: &Value) -> Result<Option<String>, &'static str> {
    // These two fields identify an actual game release, unlike a profile
    // id, jar or parent, which may be an arbitrary launcher-specific alias.
    let mut found = json["clientVersion"].as_str();
    let mut fabric: Option<&str> = None;
    for lib in json["libraries"].as_array().into_iter().flatten() {
        let Some(name) = lib["name"].as_str() else {
            continue;
        };
        if let Some(id) = name.strip_prefix("net.fabricmc:intermediary:") {
            if found.is_some_and(|prev| prev != id) {
                return Err(CONFLICT);
            }
            found = Some(id);
        }
        if let Some(loader) = name.strip_prefix("net.fabricmc:fabric-loader:") {
            if fabric.is_some_and(|prev| prev != loader) {
                return Err(CONFLICT);
            }
            fabric = Some(loader);
        }
    }
    for id in [
        json["inheritsFrom"].as_str(),
        json["jar"].as_str(),
        json["id"].as_str(),
    ]
    .into_iter()
    .flatten()
    .filter(|id| crate::versions::supported(id))
    {
        if found.is_some_and(|prev| prev != id) {
            return Err(CONFLICT);
        }
        found = Some(id);
    }
    if found.is_some_and(|id| !crate::versions::supported(id)) {
        return Err(UNSUPPORTED);
    }
    Ok(found.map(str::to_owned))
}

fn read_version(path: &Path) -> Option<Version> {
    if !regular(path, true) {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    let file = path.join(format!("{name}.json"));
    let mut buf = String::new();
    crate::worlds::source(&file)
        .ok()?
        .take(MAX_JSON + 1)
        .read_to_string(&mut buf)
        .ok()?;
    if buf.len() as u64 > MAX_JSON {
        return None;
    }
    let json: Value = serde_json::from_str(buf.trim_start_matches('\u{feff}')).ok()?;
    let id = json["id"].as_str()?.trim();
    let base = json["inheritsFrom"]
        .as_str()
        .filter(|s| !s.trim().is_empty());
    if id.is_empty()
        || (base.is_none() && !json["mainClass"].is_string() && !json["libraries"].is_array())
    {
        return None;
    }
    let loader = classify(&json);
    let (matched_game, issue) = match matched_game(&json) {
        Ok(version) => (version, None),
        Err(issue) => (None, Some(issue)),
    };
    Some(Version {
        location: path.to_string_lossy().into_owned(),
        matched_game,
        name: name.to_owned(),
        id: id.to_owned(),
        loader,
        loader_version: loader_version(&json, loader),
        base: base.map(str::to_owned),
        java: json["javaVersion"]["majorVersion"]
            .as_u64()
            .and_then(|n| u16::try_from(n).ok())
            .filter(|n| *n > 0),
        entry_point: json["mainClass"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned),
        parent_issue: issue,
        local_mods: count_mods(&path.join("mods")),
        local_config: regular(&path.join("config"), true),
        local_jar: regular(&path.join(format!("{name}.jar")), false),
    })
}

fn scan(root: &Path) -> Result<Library, String> {
    let dir = if root
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("versions"))
    {
        root.to_path_buf()
    } else {
        root.join("versions")
    };
    if !root.is_absolute() || dir.ancestors().any(|p| !regular(p, true)) {
        return Err(
            "请选择包含 versions 文件夹的游戏目录，或直接选择 versions。暂不支持链接目录。".into(),
        );
    }
    let files = fs::read_dir(&dir).map_err(|_| "无法读取版本列表，请检查文件夹权限。")?;
    let mut entries = Vec::new();
    let mut skipped = 0;
    for item in files {
        if item
            .as_ref()
            .is_ok_and(|f| f.file_type().is_ok_and(|t| t.is_file()))
        {
            continue;
        }
        match item.ok().and_then(|f| read_version(&f.path())) {
            Some(v) => entries.push(v),
            None => skipped += 1,
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    resolve(&mut entries);
    let game = dir.parent();
    Ok(Library {
        root: game.map_or_else(String::new, |p| p.to_string_lossy().into_owned()),
        entries,
        skipped,
        runtimes: crate::java::detect(game),
    })
}

#[tauri::command]
pub async fn select_library() -> Result<Option<Library>, String> {
    let folder = rfd::AsyncFileDialog::new()
        .set_title("选择 .minecraft 或 versions 文件夹")
        .pick_folder()
        .await;
    let Some(folder) = folder else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || scan(folder.path()))
        .await
        .map_err(|_| "读取中断，请重新选择目录。".to_string())?
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_only_matching_official_ids() {
        use serde_json::json;
        for v in [
            json!({"id":"custom", "inheritsFrom":"26.2"}),
            json!({"id":"26.2"}),
            json!({"id":"example", "libraries":[{"name":"net.fabricmc:intermediary:26.2"}]}),
        ] {
            assert_eq!(matched_game(&v).unwrap().as_deref(), Some("26.2"));
        }
        for v in [
            json!({"id":"26.2-Fabric 0.19.3"}),
            json!({"id":"../../26.2"}),
        ] {
            assert_eq!(matched_game(&v), Ok(None));
        }
        for v in [
            json!({"id":"26.2","clientVersion":"26.3"}),
            json!({"clientVersion":"26.2","libraries":[{"name":"net.fabricmc:intermediary:26.3"}]}),
            json!({"libraries":[{"name":"net.fabricmc:intermediary:26.2"},{"name":"net.fabricmc:intermediary:26.3"}]}),
            json!({"libraries":[{"name":"net.fabricmc:fabric-loader:0.19.3"},{"name":"net.fabricmc:fabric-loader:0.20.1"}]}),
        ] {
            assert_eq!(matched_game(&v), Err(CONFLICT));
        }
        assert_eq!(
            matched_game(&json!({"clientVersion":"1.21"})),
            Ok(Some("1.21".to_owned()))
        );
        assert_eq!(
            matched_game(&json!({"clientVersion":"1.11.2"})),
            Ok(Some("1.11.2".to_owned()))
        );
        assert_eq!(
            matched_game(&json!({"clientVersion":"1.7.2"})),
            Err(UNSUPPORTED)
        );
    }

    #[test]
    fn import_rejects_conflicts_through_parent_chain_and_linked_json() {
        let root = std::env::temp_dir().join(format!("rt-scan-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let mut entries = vec![];
        for (name, data) in [
            ("base", r#"{"id":"26.2","mainClass":"Main"}"#),
            ("valid", r#"{"id":"valid","inheritsFrom":"26.2"}"#),
            (
                "conflict",
                r#"{"id":"conflict","inheritsFrom":"26.2","clientVersion":"26.3"}"#,
            ),
            ("child", r#"{"id":"child","inheritsFrom":"conflict"}"#),
            (
                "deep",
                r#"{"id":"deep","inheritsFrom":"valid","clientVersion":"26.3"}"#,
            ),
            (
                "merged",
                r#"{"id":"merged","clientVersion":"26.3","jar":"26.2","libraries":[{"name":"net.fabricmc:fabric-loader:0.19.3"}]}"#,
            ),
        ] {
            let folder = root.join(name);
            fs::create_dir(&folder).unwrap();
            let file = folder.join(format!("{name}.json"));
            fs::write(&file, data).unwrap();
            entries.push(read_version(&folder).unwrap());
            assert_eq!(fs::read_to_string(&file).unwrap(), data);
        }
        resolve(&mut entries);
        assert_eq!(entries[1].matched_game.as_deref(), Some("26.2"));
        assert_eq!(entries[1].parent_issue, None);
        for entry in &entries[2..] {
            assert_eq!(entry.parent_issue, Some(CONFLICT), "{}", entry.id);
            assert!(entry.matched_game.is_none());
        }
        let linked = root.join("linked");
        fs::create_dir(&linked).unwrap();
        let source = root.join("base/base.json");
        let original = fs::read(&source).unwrap();
        fs::hard_link(&source, linked.join("linked.json")).unwrap();
        assert!(read_version(&linked).is_none());
        assert_eq!(fs::read(&source).unwrap(), original);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn loaders() {
        for (lib, label) in [
            ("net.fabricmc:fabric-loader:0", "Fabric"),
            ("org.quiltmc:quilt-loader:0", "Quilt"),
            ("net.neoforged:neoforge:0", "NeoForge"),
            ("net.minecraftforge:forge:0", "Forge"),
        ] {
            assert_eq!(
                classify(&serde_json::json!({"libraries":[{"name":lib}]})),
                label
            );
        }
        assert_eq!(classify(&serde_json::json!({})), "未确定");
    }

    #[test]
    fn inherited_metadata_and_boundaries() {
        let root = std::env::temp_dir().join(format!("redtick-profiles-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let dir = root.join("versions");
        for (name, data) in [
            (
                "base",
                r#"{"id":"base","mainClass":"Main","javaVersion":{"majorVersion":25}}"#,
            ),
            (
                "fabric",
                r#"{"id":"fabric","inheritsFrom":"base","libraries":[{"name":"net.fabricmc:fabric-loader:0.20.1"}]}"#,
            ),
            (
                "custom",
                r#"{"id":"custom","inheritsFrom":"fabric","mainClass":"Override"}"#,
            ),
            ("loop", r#"{"id":"loop","inheritsFrom":"loop"}"#),
            ("missing", r#"{"id":"missing","inheritsFrom":"../outside"}"#),
        ] {
            fs::create_dir_all(dir.join(name)).unwrap();
            fs::write(dir.join(name).join(format!("{name}.json")), data).unwrap();
        }
        let mods = dir.join("custom/mods");
        fs::create_dir(&mods).unwrap();
        for name in ["sample.jar", "ignored.jar.disabled", "another.JAR"] {
            fs::write(mods.join(name), []).unwrap();
        }
        let lib = scan(&root).unwrap();
        let get = |id: &str| lib.entries.iter().find(|v| v.id == id).unwrap();
        let v = get("custom");
        assert_eq!(v.java, Some(25));
        assert_eq!(v.entry_point.as_deref(), Some("Override"));
        assert_eq!(v.loader_version.as_deref(), Some("0.20.1"));
        assert_eq!(v.local_mods, Some(2));
        assert_eq!(get("loop").parent_issue, Some("检测到循环继承"));
        assert_eq!(get("missing").parent_issue, Some("未找到父版本"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn isolated_profiles() {
        let root = std::env::temp_dir().join(format!(
            "redtick-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        assert!(scan(&root).is_err());
        let dir = root.join("versions");
        fs::create_dir(&dir).unwrap();
        assert!(scan(&dir).unwrap().entries.is_empty());
        for (name, data) in [
            (
                "中文整合包",
                r#"{"id":"custom","inheritsFrom":"1.21","libraries":[{"name":"net.fabricmc:fabric-loader:0.1"}]}"#,
            ),
            (
                "1.21",
                r#"{"id":"1.21","mainClass":"net.minecraft.client.main.Main"}"#,
            ),
            ("invalid", "{"),
            ("other", "{}"),
        ] {
            fs::create_dir(dir.join(name)).unwrap();
            fs::write(dir.join(name).join(format!("{name}.json")), data).unwrap();
        }
        let marker = root.join("saves");
        fs::write(&marker, "unchanged").unwrap();
        for path in [&root, &dir] {
            let lib = scan(path).unwrap();
            assert_eq!(lib.entries.len(), 2);
            assert_eq!(lib.skipped, 2);
            assert_eq!(lib.entries[0].loader, "疑似原版");
            assert_eq!(lib.entries[1].loader, "Fabric");
            assert_eq!(lib.entries[1].base.as_deref(), Some("1.21"));
        }
        assert_eq!(fs::read_to_string(marker).unwrap(), "unchanged");
        fs::remove_dir_all(root).unwrap();
    }
}
