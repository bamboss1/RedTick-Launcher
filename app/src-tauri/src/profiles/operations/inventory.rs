use super::*;
use std::collections::{BTreeMap, HashMap, HashSet};
const KINDS: [Kind; 3] = [Kind::Mod, Kind::Shader, Kind::Resourcepack];
const LARGE: &str = "实例扫描超过限制。请检查目录层级、文件数量或资源体积。";

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Resource {
    pub kind: Kind,
    pub name: String,
    pub size: u64,
    pub sha512: String,
    pub project: Option<String>,
    pub version: Option<String>,
    pub disabled: bool,
}
impl Resource {
    pub(super) fn path(&self, game: &Path) -> PathBuf {
        game.join(self.kind.folder()).join(&self.name)
    }
    pub(super) fn key(&self) -> String {
        let name = self.name.to_lowercase();
        format!(
            "{}/{}",
            self.kind.folder(),
            name.strip_suffix(".disabled").unwrap_or(&name)
        )
    }
    pub(super) fn valid(&self) -> bool {
        let path = Path::new(&self.name);
        !self.name.contains(['~', ':', '\\', '/'])
            && !self.name.starts_with('.')
            && self.name.len() <= 512
            && worlds::label(path).is_ok_and(|label| label == self.name)
            && eligible(self.kind, &self.name) == Some(self.disabled)
            && self.size > 0
            && self.size <= MAX_BYTES
            && self.sha512.len() == 128
            && self.sha512.bytes().all(|b| b.is_ascii_hexdigit())
    }
}
fn eligible(kind: Kind, name: &str) -> Option<bool> {
    let lower = name.to_ascii_lowercase();
    let ext = lower.strip_suffix(".disabled");
    ext.unwrap_or(&lower)
        .ends_with(kind.ext())
        .then_some(ext.is_some())
}
#[derive(Default, Serialize)]
pub struct Summary {
    interrupted: bool,
    total: u64,
    resources: Vec<Resource>,
    free: u64,
    ignored: usize,
}
fn usage(dir: &Path, depth: u8, budget: &mut usize) -> Check<u64> {
    if depth > 24 || !regular(dir, true) {
        return Err(INVALID);
    }
    let mut bytes = 0u64;
    for entry in fs::read_dir(dir).map_err(|_| DISK)? {
        *budget = budget.checked_sub(1).ok_or(LARGE)?;
        let path = entry.map_err(|_| DISK)?.path();
        let size = if regular(&path, true) {
            usage(&path, depth + 1, budget)?
        } else {
            // File attributes only. Do not inspect world, settings, or account data.
            let file = File::options()
                .access_mode(windows_sys::Win32::Storage::FileSystem::FILE_READ_ATTRIBUTES)
                .custom_flags(super::super::FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&path)
                .map_err(|_| INVALID)?;
            if !worlds::single_handle(&file) {
                return Err(INVALID);
            }
            file.metadata().map_err(|_| DISK)?.len()
        };
        bytes = bytes.checked_add(size).ok_or(LARGE)?;
    }
    Ok(bytes)
}
pub(super) fn summary(game: &Path) -> Check<Summary> {
    if interrupted(game)? {
        return Ok(Summary {
            interrupted: true,
            ..Default::default()
        });
    }
    let (resources, ignored) = list(game, false)?;
    let mut budget = 200_000;
    let total = usage(game.parent().ok_or(INVALID)?, 0, &mut budget)?;
    Ok(Summary {
        interrupted: false,
        total,
        resources,
        free: worlds::room(game)?,
        ignored,
    })
}
pub(super) fn stream(path: &Path, size: u64, mut out: impl Write) -> Check<String> {
    worlds::real_dir(path.parent().ok_or(INVALID)?)?;
    let input = File::options()
        .read(true)
        .share_mode(super::super::FILE_SHARE_READ)
        .custom_flags(super::super::FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| DISK)?;
    if !worlds::single_handle(&input) || input.metadata().map_err(|_| DISK)?.len() != size {
        return Err(STALE);
    }
    let mut data = input.take(size + 1);
    let mut buf = [0u8; 65536];
    let mut hash = Sha512::new();
    loop {
        let n = data.read(&mut buf).map_err(|_| DISK)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|_| DISK)?;
    }
    if data.limit() != 1 {
        return Err(STALE);
    }
    Ok(hex(&hash.finalize()))
}
use std::os::windows::fs::OpenOptionsExt;
pub(super) fn matches(resource: &Resource, game: &Path) -> Check<()> {
    if !resource.valid()
        || stream(&resource.path(game), resource.size, std::io::sink())? != resource.sha512
    {
        return Err(STALE);
    }
    Ok(())
}
fn list(game: &Path, hash: bool) -> Check<(Vec<Resource>, usize)> {
    let mut map = BTreeMap::new();
    let mut ignored = 0;
    let mut total = 0u64;
    let mut scanned = 0;
    for kind in KINDS {
        let dir = game.join(kind.folder());
        if !exists(&dir)? {
            continue;
        }
        worlds::real_dir(&dir)?;
        for item in fs::read_dir(&dir).map_err(|_| DISK)? {
            scanned += 1;
            if scanned > 8192 {
                return Err(LARGE);
            }
            let path = item.map_err(|_| DISK)?.path();
            if regular(&path, true) {
                ignored += 1;
                continue;
            }
            let file = worlds::source(&path)?;
            let name = worlds::label(&path)?;
            let Some(disabled) = eligible(kind, &name) else {
                ignored += 1;
                continue;
            };
            let size = file.metadata().map_err(|_| DISK)?.len();
            total = total.checked_add(size).ok_or(LARGE)?;
            if map.len() >= MAX_RESOURCES || total > MAX_BYTES {
                return Err(LARGE);
            }
            let mut file = Resource {
                kind,
                name,
                size,
                disabled,
                sha512: String::new(),
                project: None,
                version: None,
            };
            if hash {
                file.sha512 = stream(&path, size, std::io::sink())?;
                if !file.valid() {
                    return Err(INVALID);
                }
            }
            if map.insert(file.key(), file).is_some() {
                return Err(CONFLICT);
            }
        }
    }
    Ok((map.into_values().collect(), ignored))
}
struct Inventory {
    raw: Option<Vec<u8>>,
    entries: Vec<market::Entry>,
    files: Vec<Resource>,
}
pub(super) fn index(game: &Path) -> Check<Option<Vec<u8>>> {
    let path = game.join(market::INDEX);
    if exists(&path)? {
        Ok(Some(small(&path, INDEX_LIMIT)?))
    } else {
        Ok(None)
    }
}
fn inventory(game: &Path) -> Check<Inventory> {
    let raw = index(game)?;
    let entries = market::entries(game)?;
    let (mut files, _) = list(game, true)?;
    let mut by_path = HashMap::new();
    for e in &entries {
        let (on, off) = e.item.paths(game);
        let path = match e.state {
            "removed" => continue,
            "enabled" => on,
            "disabled" => off,
            _ => return Err(CONFLICT),
        };
        if by_path.insert(path, &e.item).is_some() {
            return Err(CONFLICT);
        }
    }
    for f in &mut files {
        if let Some(entry) = by_path.remove(&f.path(game)) {
            if f.size != entry.size || f.sha512 != entry.hash {
                return Err("已登记资源的内容有变动。请先检查资源管理。");
            }
            f.project = Some(entry.project.clone());
            f.version = Some(entry.version.clone());
        } else if f.name.to_ascii_lowercase().starts_with("redtick-mr-") {
            return Err(CONFLICT);
        }
    }
    if !by_path.is_empty() || index(game)? != raw {
        return Err(STALE);
    }
    Ok(Inventory {
        raw,
        entries,
        files,
    })
}
pub(super) fn manifest(game: &Path) -> Check<Vec<Resource>> {
    Ok(inventory(game)?.files)
}

#[derive(Deserialize)]
struct Pin {
    slug: String,
    id: String,
    url: String,
    sha512: String,
}
fn dependencies(files: &[Resource], items: &[&market::Item]) -> Check<()> {
    let pins: Vec<Pin> =
        serde_json::from_str(include_str!("../../mods-26.2.json")).map_err(|_| INVALID)?;
    let mut active = HashMap::new();
    let mut versions = HashSet::new();
    for item in items {
        if !item.valid() || !versions.insert(item.version.to_ascii_lowercase()) {
            return Err(CONFLICT);
        }
    }
    for f in files {
        if let (Some(id), Some(v)) = (&f.project, &f.version) {
            if !f.disabled && active.insert(id.clone(), v.clone()).is_some() {
                return Err(CONFLICT);
            }
        } else if f.kind == Kind::Mod {
            let name = f.name.to_ascii_lowercase();
            let normal = name.strip_suffix(".disabled").unwrap_or(&name);
            if let Some(p) = pins
                .iter()
                .find(|p| normal == format!("redtick-{}.jar", p.slug))
            {
                let v = p.url.split('/').nth_back(1).ok_or(INVALID)?;
                if p.sha512 != f.sha512
                    || (!f.disabled && active.insert(p.id.clone(), v.to_owned()).is_some())
                {
                    return Err(CONFLICT);
                }
            }
        }
    }
    for item in items {
        if active.get(&item.project) != Some(&item.version) {
            continue;
        }
        for dep in &item.deps {
            let project = dep.project_id.as_deref().ok_or(INVALID)?;
            let has = active.get(project).is_some_and(|v| dep.matches(project, v));
            if dep.required() != has {
                return Err("所选资源存在依赖缺失或已声明的冲突，请先调整资源或选择其他实例。");
            }
        }
    }
    Ok(())
}

pub(super) struct Transfer {
    pub files: Vec<Resource>,
    pub skipped: usize,
    pub old: Option<Vec<u8>>,
    pub updated: Option<Vec<u8>>,
    pub signature: String,
}
pub(super) fn plan(from: &Path, to: Option<&Path>, kinds: &[Kind]) -> Check<Transfer> {
    let source = inventory(from)?;
    let target = if let Some(dest) = to {
        inventory(dest)?
    } else {
        Inventory {
            raw: None,
            entries: vec![],
            files: vec![],
        }
    };
    let existing = target
        .files
        .iter()
        .map(|f| (f.key(), f))
        .collect::<HashMap<_, _>>();
    let mut hashes = target
        .files
        .iter()
        .map(|f| f.sha512.as_str())
        .collect::<HashSet<_>>();
    let mut items = target.entries.iter().map(|e| &e.item).collect::<Vec<_>>();
    let mut files = Vec::new();
    let mut skipped = 0;
    for f in &source.files {
        if !kinds.contains(&f.kind) {
            continue;
        }
        if let Some(old) = existing.get(&f.key()) {
            if json(f)? == json(old)? {
                skipped += 1;
                continue;
            }
            return Err(CONFLICT);
        }
        if !hashes.insert(&f.sha512) {
            return Err("存在同一内容的不同资源文件，已停止复制。");
        }
        if let Some(version) = &f.version {
            let e = source
                .entries
                .iter()
                .find(|e| e.item.version == *version)
                .ok_or(INVALID)?;
            items.push(&e.item);
        }
        files.push(f.clone());
    }
    let mut final_files = target.files.clone();
    final_files.extend(files.clone());
    if final_files.len() > MAX_RESOURCES
        || final_files.iter().map(|f| f.size).sum::<u64>() > MAX_BYTES
    {
        return Err(LARGE);
    }
    dependencies(&final_files, &items)?;
    let updated = if items.len() > target.entries.len() {
        let bytes = json(&items)?;
        if bytes.len() as u64 > INDEX_LIMIT {
            return Err(LARGE);
        }
        Some(bytes)
    } else {
        None
    };
    let signature = digest(&json(&(
        source.raw.as_ref().map(|b| digest(b)),
        target.raw.as_ref().map(|b| digest(b)),
        &target.files,
    ))?);
    Ok(Transfer {
        files,
        skipped,
        old: target.raw,
        updated,
        signature,
    })
}
