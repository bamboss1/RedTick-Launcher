//! Build a client-only reference list. Never enumerate user folders, reuse local
//! URLs, or include arbitrary local files, display names or instance settings.
use super::*;
use serde_json::Value;
const CHANGED: &str = "实例资源已变化，请重新预览导出清单。";
const LIMIT: &str = "导出上限为 256 项、合计 1 GiB、单项 128 MiB。";
#[derive(Serialize)]
pub struct Preview {
    ticket: String,
    files: Vec<Download>,
    skipped: usize,
    size: u64,
}
struct Prepared {
    id: String,
    root: PathBuf,
    plan: Plan,
}
static EXPORT: Mutex<Option<Prepared>> = Mutex::new(None);

#[derive(Deserialize)]
struct Pin {
    slug: String,
    id: String,
    size: u64,
    sha512: String,
    url: String,
}
fn digest(path: &Path, size: u64, hash: &str) -> Check<Hashes> {
    real_directory(path.parent().ok_or(DISK)?)?;
    if !worlds::single_file(path) || !(1..=128 * 1024 * 1024).contains(&size) {
        return Err(CHANGED);
    }
    let mut file = File::open(path).map_err(|_| DISK)?.take(size + 1);
    let mut a = Sha1::new();
    let mut b = sha2::Sha512::new();
    let mut chunk = [0u8; 32768];
    loop {
        let n = file.read(&mut chunk).map_err(|_| DISK)?;
        if n == 0 {
            break;
        }
        a.update(&chunk[..n]);
        b.update(&chunk[..n]);
    }
    let sha512 = hex(&b.finalize());
    if file.limit() != 1 || !sha512.eq_ignore_ascii_case(hash) {
        return Err(CHANGED);
    }
    Ok(Hashes {
        sha1: hex(&a.finalize()),
        sha512,
    })
}
fn local(game: &Path, v: &profiles::Instance) -> Check<Input> {
    real_directory(game)?;
    let _lease = profiles::lease(game)?;
    let mut files = Vec::new();
    let mut skipped = 0;
    let mut seen = HashSet::new();
    let mut bytes = 0u64;
    let mut add = |path: PathBuf,
                   project: String,
                   version: String,
                   size: u64,
                   hash: String,
                   kind: Kind|
     -> Check<()> {
        if files.len() >= 256 || size > 128 * 1024 * 1024 || bytes + size > 1024 * 1024 * 1024 {
            return Err(LIMIT);
        }
        if !market::valid(&project)
            || !market::valid(&version)
            || !seen.insert(project.to_ascii_lowercase())
        {
            return Err(FILES);
        }
        bytes += size;
        files.push(Request {
            optional: false,
            project,
            version,
            kind,
            size,
            hash: digest(&path, size, &hash)?,
        });
        Ok(())
    };
    for entry in market::entries(game)? {
        if entry.state == "conflict" {
            return Err(CHANGED);
        }
        let item = entry.item;
        if entry.state != "enabled" || !market::valid(&item.project) {
            skipped += 1;
            continue;
        }
        add(
            item.paths(game).0,
            item.project,
            item.version,
            item.size,
            item.hash,
            item.kind,
        )?;
    }
    let mods = game.join("mods");
    if fs::symlink_metadata(&mods).is_ok() {
        real_directory(&mods)?;
        for pin in serde_json::from_str::<Vec<Pin>>(include_str!("../mods-26.2.json"))
            .map_err(|_| INVALID)?
        {
            let path = mods.join(format!("redtick-{}.jar", pin.slug));
            if fs::symlink_metadata(&path).is_ok() {
                let version = pin.url.split('/').nth_back(1).ok_or(INVALID)?;
                add(
                    path,
                    pin.id,
                    version.into(),
                    pin.size,
                    pin.sha512,
                    Kind::Mod,
                )?;
            }
        }
    }
    if files.is_empty() {
        return Err("没有可导出的已启用 Modrinth 资源。手动放入的文件和本地资源不会导出。");
    }
    files.sort_by(|a, b| a.project.cmp(&b.project));
    Ok(Input {
        name: "RedTick Client Pack".into(),
        release: "1".into(),
        game: v.version.clone(),
        loader: v.loader,
        configs: vec![],
        files,
        skipped,
    })
}
fn snapshot(root: &Path, id: &str) -> Check<Input> {
    let v = profiles::selected(root, id)?;
    let game = profiles::directory(root, &v)?;
    local(&game, &v)
}
fn unchanged(input: &Input, plan: &Plan) -> bool {
    input.game == plan.game
        && input.loader == plan.loader
        && input.files.len() == plan.files.len()
        && input.files.iter().zip(&plan.files).all(|(a, b)| {
            a.project == b.item.project
                && a.version == b.item.version
                && a.size == b.item.size
                && a.kind == b.item.kind
                && a.hash.sha1 == b.sha1
                && a.hash.sha512.eq_ignore_ascii_case(&b.item.hash)
        })
}

pub(super) fn preview(id: &str) -> Check<Preview> {
    let root = assets::lab_root()?;
    let plan = resolve(snapshot(&root, id)?)?;
    let result = Preview {
        ticket: plan.ticket.clone(),
        files: plan.files.clone(),
        skipped: plan.skipped,
        size: plan.size,
    };
    *EXPORT.lock().map_err(|_| STALE)? = Some(Prepared {
        id: id.into(),
        root,
        plan,
    });
    Ok(result)
}

fn manifest(plan: &Plan) -> Value {
    let mut dep = json!({"minecraft":plan.game});
    match plan.loader {
        Loader::Vanilla => {}
        Loader::Fabric193 | Loader::Fabric201 => {
            dep["fabric-loader"] = json!(plan.loader.version())
        }
        Loader::Forge => dep["forge"] = json!(FORGE),
        Loader::NeoForge => dep["neoforge"] = json!(NEO),
    }
    let files=plan.files.iter().map(|d|{
        let m=&d.item;
        json!({
            "path":format!("{}/redtick-mr-{}-{}{}",m.kind.folder(),m.project,m.version,m.kind.ext()),
            "hashes":{"sha1":d.sha1,"sha512":m.hash},
            "env":{"client":"required","server":"unsupported"},
            "downloads":[d.url],"fileSize":m.size
        })
    }).collect::<Vec<_>>();
    let mut value = json!({"formatVersion":1,"game":"minecraft","name":"RedTick Client Pack","dependencies":dep,"files":files});
    value["versionId"] =
        json!(hex(&sha2::Sha256::digest(value.to_string().as_bytes()))[..16].to_owned());
    value
}
fn encode(plan: &Plan) -> Check<Vec<u8>> {
    let value = manifest(plan);
    let data = serde_json::to_vec_pretty(&value).map_err(|_| INVALID)?;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "modrinth.index.json",
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
    )
    .map_err(|_| DISK)?;
    zip.write_all(&data).map_err(|_| DISK)?;
    let bytes = zip.finish().map_err(|_| DISK)?.into_inner();
    if !unchanged(&archive(&bytes)?, plan) {
        return Err(CHANGED);
    }
    Ok(bytes)
}
fn publish(root: &Path, bytes: &[u8]) -> Check<PathBuf> {
    real_directory(root)?;
    let folder = assets::folder(root, "exports")?;
    real_directory(&folder)?;
    let token = nonce()?;
    let temp = folder.join(format!(".{token}.pending"));
    let path = folder.join(format!("RedTick-{token}.mrpack"));
    let mut file = File::create_new(&temp).map_err(|_| DISK)?;
    let written = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if written.is_err()
        || !worlds::single_file(&temp)
        || !assets::cached(
            &temp,
            &hex(&sha2::Sha512::digest(bytes)),
            Some(bytes.len() as u64),
        )
        || market::move_new(&temp, &path).is_err()
    {
        if real_directory(&folder).is_ok() && worlds::single_file(&temp) {
            let _ = fs::remove_file(&temp);
        }
        return Err(DISK);
    }
    Ok(path)
}
pub(super) fn export(id: &str, ticket: &str) -> Check<String> {
    let prepared = {
        let mut guard = EXPORT.lock().map_err(|_| STALE)?;
        if guard
            .as_ref()
            .is_none_or(|p| p.id != id || p.plan.ticket != ticket || p.plan.created.elapsed() > TTL)
        {
            return Err(STALE);
        }
        guard.take().ok_or(STALE)?
    };
    if assets::lab_root()? != prepared.root
        || !unchanged(&snapshot(&prepared.root, id)?, &prepared.plan)
    {
        return Err(CHANGED);
    }
    let path = publish(&prepared.root, &encode(&prepared.plan)?)?;
    if let Some(folder) = path.parent().and_then(|p| p.to_str()) {
        let _ = crate::desktop_open(folder);
    }
    Ok(path.to_string_lossy().into_owned())
}
#[cfg(test)]
mod tests;
