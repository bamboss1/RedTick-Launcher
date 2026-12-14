//! Translate the verified local packwiz graph into our normal reviewed pack plan.
//! Never follow links in pack metadata, execute scripts, or extract into the source.
use super::*;
use serde_json::Value;
const BAD: &str = "packwiz 清单无效。请选择保留配套文件的 pack.toml（packwiz:1.1.0）。";
const CHANGED: &str = "packwiz 文件缺失、校验失败或路径不安全。未安装任何文件。";
const FORMAT:&str="只支持 SHA-1、SHA-256、SHA-512 索引和 Modrinth SHA-1 或 SHA-512 文件。无法验证的资源请先从作者处核实。";
const META:&str="只接受 mods、resourcepacks、shaderpacks 中可核验的 Modrinth .pw.toml 及安全文本配置。其他来源未自动下载。";

fn field<'a>(v: &'a Value, key: &str) -> Check<&'a str> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 2048 && !s.chars().any(char::is_control))
        .ok_or(BAD)
}
fn digest(data: &[u8], algo: &str) -> Check<String> {
    match algo {
        "sha1" => Ok(hex(&Sha1::digest(data))),
        "sha256" => Ok(hex(&sha2::Sha256::digest(data))),
        "sha512" => Ok(hex(&sha2::Sha512::digest(data))),
        _ => Err(FORMAT),
    }
}
fn read(root: &Path, path: &str, budget: &mut usize) -> Check<Vec<u8>> {
    if path.len() > 360 || path.split('/').count() > 8 || !path.split('/').all(overrides::component)
    {
        return Err(CHANGED);
    }
    let file = root.join(path);
    worlds::real_dir(file.parent().ok_or(CHANGED)?)?;
    let mut bytes = Vec::new();
    let limit = (*budget).min(512 * 1024);
    worlds::source(&file)
        .map_err(|_| CHANGED)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| CHANGED)?;
    if bytes.len() > limit {
        return Err(CHANGED);
    }
    *budget -= bytes.len();
    Ok(bytes)
}
fn checked(root: &Path, entry: &Value, default: &str, budget: &mut usize) -> Check<Vec<u8>> {
    let data = read(root, field(entry, "file")?, budget)?;
    let algo = entry
        .get("hash-format")
        .map(|_| field(entry, "hash-format"))
        .transpose()?
        .unwrap_or(default);
    if !digest(&data, algo)?.eq_ignore_ascii_case(field(entry, "hash")?) {
        return Err(CHANGED);
    }
    Ok(data)
}
fn document(data: &[u8]) -> Check<Value> {
    toml::from_str(std::str::from_utf8(data).map_err(|_| BAD)?).map_err(|_| BAD)
}
struct Ref {
    path: String,
    project: String,
    version: String,
    hash: String,
    algo: String,
    optional: bool,
}
fn reference(path: &str, doc: &Value) -> Check<Option<Ref>> {
    let (folder, filename) = path.split_once('/').ok_or(META)?;
    if filename.contains('/')
        || !filename.ends_with(".pw.toml")
        || !matches!(folder, "mods" | "resourcepacks" | "shaderpacks")
    {
        return Err(META);
    }
    match doc.get("side").map(|_| field(doc, "side")).transpose()? {
        Some("server") => return Ok(None),
        None | Some("both" | "client") => {}
        _ => return Err(BAD),
    }
    let name = field(doc, "filename")?;
    if !overrides::component(name) || doc.get("download").is_none() {
        return Err(META);
    }
    let dl = &doc["download"];
    let algo = field(dl, "hash-format")?;
    if !matches!(algo, "sha1" | "sha512") {
        return Err(FORMAT);
    }
    let hash = field(dl, "hash")?;
    if hash.len() != if algo == "sha512" { 128 } else { 40 }
        || !hash.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err(CHANGED);
    }
    let kind = match folder {
        "mods" => Kind::Mod,
        "resourcepacks" => Kind::Resourcepack,
        _ => Kind::Shader,
    };
    let (project, version) = coordinates(field(dl, "url").map_err(|_| META)?, kind).ok_or(META)?;
    if let Some(u) = doc.get("update").and_then(|u| u.get("modrinth")) {
        if field(u, "mod-id")? != project || field(u, "version")? != version {
            return Err(CHANGED);
        }
    }
    let optional = doc
        .get("option")
        .and_then(|v| v.get("optional"))
        .map(|v| v.as_bool().ok_or(BAD))
        .transpose()?
        .unwrap_or(false);
    Ok(Some(Ref {
        path: format!("{folder}/{name}"),
        project: project.into(),
        version: version.into(),
        hash: hash.into(),
        algo: algo.into(),
        optional,
    }))
}
// Obtain both hashes from Modrinth and check the pack's own hash before forming a request.
fn resource(r: &Ref, raw: &Value) -> Check<Value> {
    if raw["id"] != r.version || raw["project_id"] != r.project {
        return Err(CHANGED);
    }
    let file = raw["files"]
        .as_array()
        .and_then(|fs| {
            fs.iter().find(|f| {
                f["hashes"][&r.algo]
                    .as_str()
                    .is_some_and(|h| h.eq_ignore_ascii_case(&r.hash))
            })
        })
        .ok_or(CHANGED)?;
    Ok(
        json!({"path":r.path,"downloads":[file["url"]],"fileSize":file["size"],"hashes":file["hashes"],
        "env":{"client":if r.optional{"optional"}else{"required"},"server":"unsupported"}}),
    )
}

fn graph(root: &Path) -> Check<(Input, String)> {
    let mut budget = 12 * 1024 * 1024;
    let raw = read(root, "pack.toml", &mut budget)?;
    let pack = document(&raw)?;
    if field(&pack, "pack-format")? != "packwiz:1.1.0"
        || field(&pack["index"], "file")? != "index.toml"
        || pack
            .get("options")
            .is_some_and(|v| v.get("no-internal-hashes").is_some())
    {
        return Err(BAD);
    }
    let index = document(&checked(root, &pack["index"], "", &mut budget)?)?;
    let default = field(&index, "hash-format")?;
    let versions = pack["versions"].as_object().ok_or(BAD)?;
    let mut deps = json!({});
    for (key, v) in versions {
        let dest = match key.as_str() {
            "minecraft" | "forge" | "neoforge" => key.as_str(),
            "fabric" => "fabric-loader",
            "quilt" => "quilt-loader",
            _ => return Err(VERSION),
        };
        deps[dest] = v.clone();
    }
    loader(&serde_json::from_value(deps.clone()).map_err(|_| BAD)?)?;
    let entries = index["files"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 256)
        .ok_or(BAD)?;
    let mut refs = vec![];
    let mut skipped = 0;
    let mut seen = HashSet::new();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for entry in entries {
        let path = field(entry, "file")?;
        if !seen.insert(path.to_ascii_lowercase()) || entry.get("alias").is_some() {
            return Err(CHANGED);
        }
        if entry
            .get("metafile")
            .map(|v| v.as_bool().ok_or(BAD))
            .transpose()?
            .unwrap_or(false)
        {
            if !matches!(
                path.split('/').next(),
                Some("mods" | "resourcepacks" | "shaderpacks")
            ) || !path.ends_with(".pw.toml")
            {
                return Err(META);
            }
            let data = checked(root, entry, default, &mut budget)?;
            if let Some(r) = reference(path, &document(&data)?)? {
                refs.push(r)
            } else {
                skipped += 1
            }
        } else {
            if !path.starts_with("config/")
                && !path.starts_with("defaultconfigs/")
                && path != "options.txt"
            {
                return Err(META);
            }
            let data = checked(root, entry, default, &mut budget)?;
            zip.start_file(format!("overrides/{path}"), opts)
                .map_err(|_| BAD)?;
            zip.write_all(&data).map_err(|_| BAD)?;
        }
    }
    let http = assets::http();
    let mut files = vec![];
    for batch in refs.chunks(20) {
        let ids: Vec<_> = batch.iter().map(|r| &r.version).collect();
        let values: Vec<Value> =
            market::api(&http, "versions", &[("ids", &json!(ids).to_string())])?;
        for r in batch {
            let v = values
                .iter()
                .find(|v| v["id"] == r.version)
                .ok_or(UNVERIFIED)?;
            files.push(resource(r, v)?);
        }
    }
    let manifest = json!({"formatVersion":1,"game":"minecraft","name":field(&pack,"name")?,"versionId":field(&pack,"version")?,"dependencies":deps,"files":files});
    zip.start_file("modrinth.index.json", opts)
        .map_err(|_| BAD)?;
    zip.write_all(&serde_json::to_vec(&manifest).map_err(|_| BAD)?)
        .map_err(|_| BAD)?;
    let mut input = archive(&zip.finish().map_err(|_| BAD)?.into_inner())?;
    input.skipped += skipped;
    if input.files.is_empty() && input.configs.is_empty() {
        return Err(META);
    }
    Ok((input, digest(&raw, "sha512")?))
}
pub(super) fn preview(path: &Path) -> Check<Plan> {
    let (input, hash) = graph(path.parent().ok_or(BAD)?)?;
    let mut plan = resolve(input)?;
    plan.packwiz = true;
    plan.archive_hash = hash;
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_bound_project_and_rejects_replacement() {
        let doc = json!({"filename":"a.jar","download":{"url":"https://cdn.modrinth.com/data/1234ABCD/versions/ABC12345/a.jar","hash-format":"sha512","hash":"f".repeat(128)}});
        let r = reference("mods/test.pw.toml", &doc).unwrap().unwrap();
        let mut raw = json!({"id":"ABC12345","project_id":"1234ABCD","files":[{"hashes":{"sha512":"f".repeat(128)}}]});
        assert!(resource(&r, &raw).is_ok());
        raw["project_id"] = json!("00000000");
        assert!(resource(&r, &raw).is_err());
        assert!(reference("config/abc.pw.toml", &doc).is_err());
        let mut v = doc;
        v["filename"] = json!("../a.jar");
        assert!(reference("mods/test.pw.toml", &v).is_err())
    }
    #[test]
    fn verifies_chain_and_rejects_tamper_before_install() {
        let dir = std::env::temp_dir().join(format!("redtick-pw-{}", nonce().unwrap()));
        fs::create_dir(&dir).unwrap();
        let data = "difficulty:2\n";
        let index = format!(
            "hash-format='sha256'\n[[files]]\nfile='options.txt'\nhash='{}'\n",
            digest(data.as_bytes(), "sha256").unwrap()
        );
        let pack=format!("name='测试'\nversion='1'\npack-format='packwiz:1.1.0'\n[index]\nfile='index.toml'\nhash-format='sha256'\nhash='{}'\n[versions]\nminecraft='26.2'\n",digest(index.as_bytes(),"sha256").unwrap());
        fs::write(dir.join("pack.toml"), pack).unwrap();
        fs::write(dir.join("index.toml"), index).unwrap();
        fs::write(dir.join("options.txt"), data).unwrap();
        assert_eq!(graph(&dir).unwrap().0.configs.len(), 1);
        fs::write(dir.join("options.txt"), "altered").unwrap();
        assert!(graph(&dir).is_err());
        assert!(read(&dir, "../options.txt", &mut 8192).is_err());
        for name in ["options.txt", "index.toml", "pack.toml"] {
            fs::remove_file(dir.join(name)).unwrap()
        }
        fs::remove_dir(dir).unwrap()
    }
}
