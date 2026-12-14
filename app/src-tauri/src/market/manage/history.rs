//! Read only the most recent transaction receipts on demand. The rollback
//! payload contains an opaque digest, never a path, file name, or desired state.
use super::*;
use crate::worlds;
use transaction::{ChangeFile, ARCHIVE_DIR};

const INVALID: &str = "更新记录无效或与当前清单不符，未改动文件。";
const MAX_HISTORY: usize = 20;
#[derive(Default, Serialize)]
pub struct History {
    pub entries: Vec<Preview>,
    pub skipped: usize,
}
#[derive(Serialize)]
pub struct Preview {
    pub key: String,
    created: u64,
    rollback: bool,
    pub available: bool,
    pub files: Vec<PreviewFile>,
}
#[derive(Serialize)]
pub struct PreviewFile {
    title: String,
    number: String,
    kind: Kind,
    file: String,
    size: u64,
    from: &'static str,
    to: &'static str,
    #[serde(skip)]
    index: usize,
}
fn names(game: &Path) -> Check<Vec<String>> {
    let dir = game.join(ARCHIVE_DIR);
    if missing(&dir) {
        return Ok(Vec::new());
    }
    worlds::real_dir(&dir)?;
    let mut files = vec![];
    for (i, entry) in fs::read_dir(dir).map_err(|_| DISK)?.enumerate() {
        if i >= 16384 {
            return Err("更新记录超出单次检查范围，请先核对实例目录。");
        }
        let name = entry
            .map_err(|_| DISK)?
            .file_name()
            .into_string()
            .unwrap_or_default();
        if name.len() == 54
            && name.ends_with(".json")
            && name.as_bytes()[16] == b'-'
            && name.as_bytes()[..16].iter().all(u8::is_ascii_digit)
            && name.as_bytes()[17..49].iter().all(u8::is_ascii_hexdigit)
        {
            files.push(name);
        }
    }
    files.sort_unstable_by(|a, b| b.cmp(a));
    files.truncate(MAX_HISTORY);
    Ok(files)
}
fn preview(game: &Path, id: &str, name: &str, list: &[Entry]) -> Check<Preview> {
    // name comes only from names(), never from a command argument.
    let dir = game.join(ARCHIVE_DIR);
    worlds::real_dir(&dir)?;
    let data = recovery::read(&dir.join(name))?;
    let key = hex(&Sha512::digest(&data));
    let intent: recovery::Intent = serde_json::from_slice(&data).map_err(|_| INVALID)?;
    let snap = intent.snapshot.ok_or(INVALID)?;
    if snap.instance != id
        || name != format!("{:016}-{}.json", snap.created, &key[..32])
        || intent.before.is_empty()
        || intent.before.len() > 64
        || intent.before.len() != snap.after.len()
    {
        return Err(INVALID);
    }
    let mut files = vec![];
    let mut seen = HashSet::new();
    let mut available = true;
    for ((version, previous), after) in intent.before.iter().zip(&snap.after) {
        let (index, e) = list
            .iter()
            .enumerate()
            .find(|(_, e)| e.item.version == *version)
            .ok_or(INVALID)?;
        if !seen.insert(index) {
            return Err(INVALID);
        }
        // An added dependency stays on disk, disabled and reusable.
        let (from, to) = match (after.as_str(), previous.as_str()) {
            ("enabled", "disabled" | "new") => ("enabled", "disabled"),
            ("enabled", "removed") => ("enabled", "removed"),
            ("disabled", "enabled") => ("disabled", "enabled"),
            ("removed", "enabled") => ("removed", "enabled"),
            _ => return Err(INVALID),
        };
        available &= e.state == from;
        let item = &e.item;
        let file = item
            .paths(game)
            .0
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(INVALID)?
            .to_owned();
        files.push(PreviewFile {
            index,
            file,
            kind: item.kind,
            size: item.size,
            title: item.title.chars().take(96).collect(),
            number: item.number.chars().take(96).collect(),
            from,
            to,
        });
    }
    if transaction::fingerprint(files.iter().map(|f| &list[f.index].item))? != snap.fingerprint {
        return Err(INVALID);
    }
    Ok(Preview {
        key,
        created: snap.created / 1000,
        rollback: snap.rollback,
        available,
        files,
    })
}
pub(super) fn list(game: &Path, id: &str) -> Check<History> {
    let items = entries(game)?;
    let mut result = History::default();
    for name in names(game)? {
        match preview(game, id, &name, &items) {
            Ok(history) => result.entries.push(history),
            Err(_) => result.skipped += 1,
        }
    }
    Ok(result)
}
fn path(item: &Item, game: &Path, state: &str) -> Check<PathBuf> {
    let (on, off) = item.paths(game);
    match state {
        "enabled" => Ok(on),
        "disabled" => Ok(off),
        "removed" => Ok(removed_path(&off)),
        _ => Err(INVALID),
    }
}
fn validate(
    game: &Path,
    v: &profiles::Instance,
    result: &[Entry],
    changes: &[PreviewFile],
) -> Check<()> {
    // Include unrelated dependents and curated providers added since the update.
    let ids = active(game, result)?;
    let mut projects = HashSet::new();
    for e in result.iter().filter(|e| e.state == "enabled") {
        let item = &e.item;
        if !projects.insert(&item.project) || ids.get(&item.project) != Some(&item.version) {
            return Err(DUPLICATE);
        }
        for d in &item.deps {
            let id = d.project_id.as_deref().ok_or(BAD_INDEX)?;
            if ids.get(id).is_some_and(|v| valid(v) && d.matches(id, v)) != d.required() {
                return Err(BLOCKED);
            }
        }
    }
    if changes.iter().any(|f| f.kind == Kind::Mod) {
        let mut rows = report::scan(game, v, false)?.rows;
        let previous = report::problems(&rows);
        for f in changes.iter().filter(|f| f.kind == Kind::Mod) {
            let item = &result[f.index].item;
            let row = rows
                .iter_mut()
                .find(|r| r.managed() && r.release == item.version)
                .ok_or(CHANGED)?;
            if row.state != f.from {
                return Err(CHANGED);
            }
            if f.to == "enabled"
                && (row.meta.id.is_empty() || row.meta.server || !item.kind.supports(v.loader))
            {
                return Err(ARCHIVE);
            }
            row.state = f.to;
        }
        report::analyse(&mut rows, v);
        if !report::problems(&rows).is_subset(&previous) {
            return Err(BLOCKED);
        }
    }
    Ok(())
}
pub(super) fn undo(game: &Path, v: &profiles::Instance, key: &str) -> Check<()> {
    let _guard = batch::Commit::start();
    if !valid_sha512(key) {
        return Err(INVALID);
    }
    let name = names(game)?
        .into_iter()
        .find(|name| name[17..49] == key[..32])
        .ok_or(INVALID)?;
    let bytes = recovery::catalog(game)?;
    let mut items = entries(game)?;
    let wanted = preview(game, &v.id, &name, &items)?;
    if wanted.key != key || !wanted.available {
        return Err(CHANGED);
    }
    verify_enabled(game)?;
    for f in &wanted.files {
        items[f.index].state = f.to;
    }
    validate(game, v, &items, &wanted.files)?;
    let moves = wanted
        .files
        .iter()
        .rev()
        .map(|f| {
            let item = &items[f.index].item;
            if f.to == "enabled" && !item.kind.supports(v.loader) {
                return Err(ARCHIVE);
            }
            Ok(ChangeFile {
                item,
                before: f.from,
                after: f.to,
                source: path(item, game, f.from)?,
                target: path(item, game, f.to)?,
            })
        })
        .collect::<Check<Vec<_>>>()?;
    transaction::apply(
        game,
        bytes.as_bytes(),
        bytes.as_bytes(),
        &moves,
        Some((&v.id, true)),
    )
}
