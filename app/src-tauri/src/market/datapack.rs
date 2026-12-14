//! A per-instance library. Applying a pack only publishes a new world copy.
use super::*;
use crate::worlds;
use serde_json::Value;
use std::{
    fs::File,
    io::Seek,
    sync::atomic::{AtomicBool, Ordering},
};

const MAX: u64 = 32 * 1024 * 1024;
const INVALID: &str = "需要完整的 Java 版数据包 ZIP，根目录应包含 pack.mcmeta 和 data。";
const LIMITS: &str = "数据包超过上限，压缩文件最多 32 MiB，展开后最多 128 MiB、10000 项。";
const CHANGED: &str = "数据包已变更或文件不完整，请重新核对。";
const SHELF: &str = "redtick-datapacks";
static WRITING: AtomicBool = AtomicBool::new(false);
pub(crate) fn busy() -> bool {
    WRITING.load(Ordering::Acquire)
}
struct WriteGuard;
impl Drop for WriteGuard {
    fn drop(&mut self) {
        WRITING.store(false, Ordering::Release)
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Record {
    pub(crate) key: String,
    title: String,
    pub(crate) game: String,
    pub(crate) size: u64,
    pub(crate) hash: String,
    number: String,
    local: bool,
}
fn valid_key(key: &str) -> bool {
    key.split_once('-')
        .is_some_and(|(a, b)| valid(a) && valid(b))
}

pub(crate) fn inspect<R: Read + Seek>(mut reader: R) -> Check<()> {
    let size = reader
        .seek(std::io::SeekFrom::End(0))
        .map_err(|_| INVALID)?;
    reader.rewind().map_err(|_| INVALID)?;
    let expected = worlds::map_zip::directory_count(&mut reader, size).map_err(|_| INVALID)?;
    if expected > 10000 || size > MAX {
        return Err(LIMITS);
    }
    let mut zip = zip::ZipArchive::new(reader).map_err(|_| INVALID)?;
    if zip.len() != expected
        || zip.offset() != 0
        || zip.has_duplicate_names()
        || zip.has_overlapping_entries().map_err(|_| INVALID)?
    {
        return Err(INVALID);
    }
    let mut seen = HashSet::new();
    let mut total = 0;
    let (mut meta, mut data) = (false, false);
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|_| INVALID)?;
        let raw = std::str::from_utf8(file.name_raw()).map_err(|_| INVALID)?;
        let dir = file.is_dir();
        let kind = file.unix_mode().unwrap_or(0) & 0o170000;
        let name = raw.strip_suffix('/').unwrap_or(raw).to_owned();
        if raw != file.name().map_err(|_| INVALID)?.as_ref()
            || dir != raw.ends_with('/')
            || (kind != 0 && kind != if dir { 0o040000 } else { 0o100000 })
            || file.enclosed_name().is_none()
            || name.contains(['\\', ':', '\0'])
            || name.len() > 480
            || name.split('/').any(|p| {
                p.is_empty() || p == "." || p == ".." || worlds::label(Path::new(p)).is_err()
            })
            || !seen.insert(name.to_lowercase())
            || file.encrypted()
            || file.is_symlink()
        {
            return Err(INVALID);
        }
        if dir {
            if file.size() != 0 {
                return Err(INVALID);
            }
            continue;
        }
        let size = file.size();
        if size > 32 * 1024 * 1024 || total + size > 128 * 1024 * 1024 {
            return Err(LIMITS);
        }
        total += size;
        let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        if matches!(
            ext.as_str(),
            "jar"
                | "class"
                | "exe"
                | "dll"
                | "ps1"
                | "cmd"
                | "bat"
                | "vbs"
                | "js"
                | "msi"
                | "lnk"
                | "scr"
                | "zip"
                | "com"
        ) {
            return Err(INVALID);
        }
        if name == "pack.mcmeta" {
            if size > 128 * 1024 {
                return Err(LIMITS);
            }
            let mut bytes = Vec::new();
            file.by_ref()
                .take(size + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| INVALID)?;
            let v: Value = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
            let pack = &v["pack"];
            meta = bytes.len() as u64 == size
                && pack.is_object()
                && (pack["pack_format"].is_u64()
                    || (format_number(&pack["min_format"]) && format_number(&pack["max_format"])));
        } else {
            data |= name.starts_with("data/") && name.matches('/').count() >= 3 && size > 0;
            if std::io::copy(&mut file.take(size + 1), &mut std::io::sink()).map_err(|_| INVALID)?
                != size
            {
                return Err(INVALID);
            }
        }
    }
    if !meta || !data {
        return Err(INVALID);
    }
    Ok(())
}
fn format_number(v: &Value) -> bool {
    v.is_u64()
        || v.as_array()
            .is_some_and(|a| (1..=2).contains(&a.len()) && a.iter().all(Value::is_u64))
}
fn record(game: &Path, key: &str) -> Check<Record> {
    if !valid_key(key) {
        return Err(INVALID);
    }
    let dir = game.join(SHELF).join(key);
    worlds::real_dir(&dir)?;
    let mut json = Vec::new();
    worlds::source(&dir.join("record.json"))?
        .take(16385)
        .read_to_end(&mut json)
        .map_err(|_| CHANGED)?;
    if json.len() > 16384 {
        return Err(CHANGED);
    }
    let r: Record = serde_json::from_slice(&json).map_err(|_| CHANGED)?;
    let file = dir.join("pack.zip");
    if r.key != key
        || !valid_sha512(&r.hash)
        || !(1..=MAX).contains(&r.size)
        || !worlds::single_file(&file)
        || fs::metadata(file).map_err(|_| CHANGED)?.len() != r.size
    {
        return Err(CHANGED);
    }
    Ok(r)
}
pub(crate) fn checked(game: &Path, key: &str) -> Check<(Record, File)> {
    let r = record(game, key)?;
    let mut f = worlds::source(&game.join(SHELF).join(key).join("pack.zip"))?;
    let mut digest = Sha512::new();
    let mut buf = [0u8; 32768];
    let mut total = 0;
    loop {
        let n = f.read(&mut buf).map_err(|_| CHANGED)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > r.size {
            return Err(CHANGED);
        }
        digest.update(&buf[..n]);
    }
    if total != r.size || hex(&digest.finalize()) != r.hash {
        return Err(CHANGED);
    }
    f.rewind().map_err(|_| CHANGED)?;
    inspect(&mut f)?;
    f.rewind().map_err(|_| CHANGED)?;
    Ok((r, f))
}
fn list(game: &Path) -> Check<Vec<Record>> {
    let dir = game.join(SHELF);
    if missing(&dir) {
        return Ok(Vec::new());
    }
    worlds::real_dir(&dir)?;
    let mut rows = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|_| DISK)?.take(1001) {
        let name = worlds::label(&entry.map_err(|_| DISK)?.path())?;
        if valid_key(&name) {
            rows.push(record(game, &name)?)
        }
    }
    rows.sort_by_key(|r| r.title.to_lowercase());
    Ok(rows)
}
fn game(id: &str) -> Check<(PathBuf, profiles::Instance)> {
    let root = assets::lab_root()?;
    let v = profiles::selected(&root, id)?;
    let dir = profiles::directory(&root, &v)?;
    Ok((dir, v))
}
#[tauri::command]
pub async fn data_library(id: String) -> Result<Vec<Record>, String> {
    background(move || list(&game(&id)?.0)).await
}
fn smithed_record(mc: &str, title: String, number: String, bytes: &[u8]) -> Record {
    let hash = hex(&Sha512::digest(bytes));
    Record {
        key: format!("smithed0-{}", &hash[..8]),
        title: format!("Smithed  {title}"),
        game: mc.to_owned(),
        size: bytes.len() as u64,
        hash,
        number,
        local: true,
    }
}
pub(crate) fn save_smithed(
    id: &str,
    mc: &str,
    title: String,
    number: String,
    bytes: &[u8],
) -> Check<()> {
    let (dir, profile) = game(id)?;
    if profile.version != mc {
        return Err(CHANGED);
    }
    commit(&dir, &smithed_record(mc, title, number, bytes), bytes)
}
#[cfg(test)]
pub(crate) fn verify_smithed_fixture(bytes: &[u8]) {
    let root = std::env::temp_dir().join(format!("rt-smithed-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let game = root.join("game");
    fs::create_dir(&game).unwrap();
    let r = smithed_record("26.2", "Standard SkyBlock".into(), "2.1.8".into(), bytes);
    commit(&game, &r, bytes).unwrap();
    assert_eq!(checked(&game, &r.key).unwrap().0.hash, r.hash);
    assert!(commit(&game, &r, bytes).is_err());
    assert!(!game.join("saves").exists());
    fs::remove_dir_all(&root).unwrap();
}
fn commit(game: &Path, r: &Record, bytes: &[u8]) -> Check<()> {
    if !valid_key(&r.key)
        || bytes.len() as u64 != r.size
        || !(1..=MAX).contains(&r.size)
        || hex(&Sha512::digest(bytes)) != r.hash
    {
        return Err(CHANGED);
    }
    inspect(std::io::Cursor::new(bytes))?;
    if WRITING.swap(true, Ordering::AcqRel) {
        return Err("正在保存数据包，请稍后重试。");
    }
    let _guard = WriteGuard;
    let _lease = profiles::lease(game)?;
    let shelf = assets::folder(game, SHELF)?;
    worlds::real_dir(&shelf)?;
    if !missing(&shelf.join(&r.key)) {
        return Err("数据包库已有这个版本，未覆盖。");
    }
    if list(game)?.len() >= 1000 {
        return Err(LIMITS);
    }
    if worlds::room(&shelf)? < r.size + 64 * 1024 * 1024 {
        return Err(DISK);
    }
    let mut id = [0; 12];
    getrandom::fill(&mut id).map_err(|_| DISK)?;
    let temp = shelf.join(format!(".stage-{}", hex(&id)));
    fs::create_dir(&temp).map_err(|_| DISK)?;
    let result = (|| {
        let zip = temp.join("pack.zip");
        for (path, data) in [
            (&zip, bytes),
            (
                &temp.join("record.json"),
                serde_json::to_vec(r).map_err(|_| DATA)?.as_slice(),
            ),
        ] {
            let mut f = File::create_new(path).map_err(|_| DISK)?;
            f.write_all(data)
                .and_then(|()| f.sync_all())
                .map_err(|_| DISK)?;
        }
        if !assets::cached(&zip, &r.hash, Some(r.size)) {
            return Err(CHANGED);
        }
        worlds::publish(&temp, &shelf.join(&r.key))
    })();
    if result.is_err() && worlds::real_dir(&temp).is_ok() {
        for name in ["pack.zip", "record.json"] {
            let path = temp.join(name);
            if worlds::single_file(&path) {
                let _ = fs::remove_file(path);
            }
        }
        let _ = fs::remove_dir(temp);
    }
    result
}

fn download(project: &str, version: &str, hash: &str, mc: &str) -> Check<(Record, Vec<u8>)> {
    if !valid(project) || !valid(version) || !valid_sha512(hash) {
        return Err(DATA);
    }
    let http = assets::http();
    let p: Value = api(&http, &format!("project/{project}"), &[])?;
    if p["id"] != project
        || p["status"] != "approved"
        || !matches!(p["project_type"].as_str(), Some("mod" | "datapack"))
    {
        return Err(DATA);
    }
    let v: Release = api(&http, &format!("version/{version}"), &[])?;
    if v.id != version
        || v.project_id != project
        || v.status != "listed"
        || v.version_type != "release"
        || !v.loaders.iter().any(|l| l == "datapack")
        || !v.game_versions.iter().any(|g| g == mc)
    {
        return Err("此数据包版本与所选实例不匹配。");
    }
    if v.dependencies.iter().any(Dependency::required) {
        return Err("此数据包需要额外前置，暂不支持自动组合。");
    }
    let f = v.files.iter().find(|f| f.primary).ok_or(DATA)?;
    let name = f
        .url
        .strip_prefix(&format!(
            "https://cdn.modrinth.com/data/{project}/versions/{version}/"
        ))
        .ok_or(DATA)?;
    if name.contains(['\\', '/', '#', '?'])
        || name.contains("..")
        || !name.to_ascii_lowercase().ends_with(".zip")
        || f.hashes.sha512 != hash
        || !(1..=MAX).contains(&f.size)
    {
        return Err(DATA);
    }
    let bytes = transfer::bytes(&http, &f.url, f.size, hash)?;
    Ok((
        Record {
            title: p["title"].as_str().ok_or(DATA)?.chars().take(160).collect(),
            key: format!("{project}-{version}"),
            number: v.version_number.chars().take(100).collect(),
            local: false,
            game: mc.into(),
            size: f.size,
            hash: hash.into(),
        },
        bytes,
    ))
}
#[tauri::command]
pub async fn add_datapack(
    id: String,
    project: String,
    version: String,
    hash: String,
) -> Result<(), String> {
    background(move || {
        let (dir, p) = game(&id)?;
        let (r, bytes) = download(&project, &version, &hash, &p.version)?;
        if game(&id)?.0 != dir {
            return Err(CHANGED);
        }
        commit(&dir, &r, &bytes)
    })
    .await
}
#[tauri::command]
pub async fn import_datapack(id: String) -> Result<bool, String> {
    let Some(choice) = rfd::AsyncFileDialog::new()
        .add_filter("数据包 ZIP", &["zip"])
        .set_title("选择要导入的数据包 ZIP")
        .pick_file()
        .await
    else {
        return Ok(false);
    };
    let path = choice.path().to_owned();
    let name = worlds::label(&path)?;
    let (dir, p) = game(&id)?;
    if rfd::AsyncMessageDialog::new()
        .set_title("RedTick Launcher")
        .set_description(format!(
            "将 {name} 复制到「{}」的数据包库？本地包兼容性未知，仅选择可信来源。不会改动世界。",
            p.name
        ))
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        .await
        != rfd::MessageDialogResult::Yes
    {
        return Ok(false);
    }
    background(move || {
        if !name.to_ascii_lowercase().ends_with(".zip") {
            return Err(INVALID);
        }
        worlds::real_dir(path.parent().ok_or(INVALID)?)?;
        let mut bytes = Vec::new();
        worlds::source(&path)?
            .take(MAX + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| DISK)?;
        if bytes.len() as u64 > MAX {
            return Err(LIMITS);
        }
        let hash = hex(&Sha512::digest(&bytes));
        let r = Record {
            key: format!("localzip-{}", &hash[..8]),
            title: name,
            number: "本地 ZIP".into(),
            local: true,
            game: p.version,
            size: bytes.len() as u64,
            hash,
        };
        if game(&id)?.0 != dir {
            return Err(CHANGED);
        }
        commit(&dir, &r, &bytes)?;
        Ok(true)
    })
    .await
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;
    fn archive(extra: &str) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, value) in [
            ("pack.mcmeta", r#"{"pack":{"pack_format":80}}"#),
            ("data/demo/function/test.mcfunction", "# test"),
            (extra, "test"),
        ] {
            writer
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(value.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }
    pub(crate) fn fixture(game: &Path) -> Record {
        let bytes = archive("pack.png");
        let r = Record {
            key: "Pr0ject1-Vers0001".into(),
            title: "Demo".into(),
            game: "26.2".into(),
            size: bytes.len() as u64,
            hash: hex(&Sha512::digest(&bytes)),
            number: "1".into(),
            local: false,
        };
        commit(game, &r, &bytes).unwrap();
        assert!(commit(game, &r, &bytes).is_err());
        assert_eq!(list(game).unwrap().len(), 1);
        r
    }
    #[test]
    fn data_pack_rejects_ambiguous_directories_and_file_names() {
        let ordinary = archive("data/demo/中文.json");
        inspect(Cursor::new(&ordinary)).unwrap();
        let mut with_dir = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let mode = zip::write::SimpleFileOptions::default();
        with_dir.add_directory("data/", mode).unwrap();
        with_dir.start_file("pack.mcmeta", mode).unwrap();
        with_dir
            .write_all(br#"{"pack":{"pack_format":80}}"#)
            .unwrap();
        with_dir
            .start_file("data/demo/function/test.mcfunction", mode)
            .unwrap();
        with_dir.write_all(b"# test").unwrap();
        let mut bytes = with_dir.finish().unwrap().into_inner();
        inspect(Cursor::new(&bytes)).unwrap();
        let offset = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        // A directory must not declare file data that bypasses the total budget.
        bytes[offset + 24..offset + 28].copy_from_slice(&4u32.to_le_bytes());
        assert!(inspect(Cursor::new(&bytes)).is_err());

        // Reject non-UTF8 raw names even when the decoder supplies a fallback.
        let mut encoded = archive("demo.png");
        let last = encoded.windows(8).rposition(|w| w == b"demo.png").unwrap();
        encoded[last] = 0xfe;
        assert!(inspect(Cursor::new(encoded)).is_err());
    }

    #[test]
    fn datapack_rejects_traversal_duplicates_and_executables() {
        for name in [
            "../pack.png",
            "PACK.MCMETA",
            "stuff/bad.jar",
            "foo.cmd",
            "data/nul/foo",
            "zip:stream",
        ] {
            assert!(inspect(Cursor::new(archive(name))).is_err(), "{name}");
        }
        assert!(inspect(Cursor::new(b"bad zip")).is_err());
        assert!(!valid_key("../other/version"));
    }
    #[test]
    #[ignore = "Reads and verifies public Modrinth metadata and ZIP in an isolated test directory"]
    fn live_datapack() {
        let version = "4klb3qNE";
        let release: Release = api(&assets::http(), &format!("version/{version}"), &[]).unwrap();
        let hash = &release
            .files
            .iter()
            .find(|f| f.primary)
            .unwrap()
            .hashes
            .sha512;
        let (r, bytes) = download("OhduvhIc", version, hash, "26.2").unwrap();
        let root = std::env::temp_dir().join(format!("rt-verified-data-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let game = root.join("game");
        fs::create_dir(&game).unwrap();
        let result = commit(&game, &r, &bytes).and_then(|()| checked(&game, &r.key).map(|_| ()));
        fs::remove_dir_all(&root).unwrap();
        result.unwrap();
    }
}
