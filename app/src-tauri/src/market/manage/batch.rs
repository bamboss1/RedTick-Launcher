//! Derive every source/destination from a fresh, leased listing. Never accept a path from IPC.
use super::*;
use crate::{profiles::Instance, worlds};
use report::{analyse, problems, scan, Row};
use std::sync::atomic::{AtomicUsize, Ordering};

const REVERT: &str = "文件被占用，部分状态未能恢复。请先关闭游戏，检查模组目录，未删除文件。";
const MISMATCH: &str =
    "操作会引入重复模组、缺少必要前置或版本冲突。请查看依赖关系，必要时一并选择相关模组。";
static WRITING: AtomicUsize = AtomicUsize::new(0);
pub(super) fn busy() -> bool {
    WRITING.load(Ordering::Acquire) > 0
}
pub(super) struct Commit;
impl Commit {
    pub(super) fn start() -> Self {
        WRITING.fetch_add(1, Ordering::AcqRel);
        Self
    }
}
impl Drop for Commit {
    fn drop(&mut self) {
        WRITING.fetch_sub(1, Ordering::AcqRel);
    }
}
fn destination(row: &Row, state: &str) -> Check<PathBuf> {
    let name = match row.state {
        "enabled" => &row.file[..],
        "disabled" => row
            .file
            .get(..row.file.len().saturating_sub(".disabled".len()))
            .ok_or(CONFLICT)?,
        "removed" => row.file.strip_suffix(".removed").ok_or(CONFLICT)?,
        _ => return Err(CONFLICT),
    };
    if !name.to_ascii_lowercase().ends_with(".jar") {
        return Err(CONFLICT);
    }
    let suffix = match state {
        "enabled" => "",
        "disabled" => ".disabled",
        "removed" => ".removed",
        _ => return Err(DATA),
    };
    Ok(row.path.with_file_name(format!("{name}{suffix}")))
}
fn check_catalogue(list: &[Entry], rows: &[Row]) -> Check<()> {
    let mut active = HashMap::new();
    for row in rows.iter().filter(|r| r.enabled() && !r.project.is_empty()) {
        if active.insert(&row.project, &row.release).is_some() {
            return Err(DUPLICATE);
        }
    }
    for e in list
        .iter()
        .filter(|e| e.item.kind != Kind::Mod && e.state == "enabled")
    {
        active.insert(&e.item.project, &e.item.version);
    }
    for e in list
        .iter()
        .filter(|e| active.get(&e.item.project) == Some(&&e.item.version))
    {
        for dep in &e.item.deps {
            let id = dep.project_id.as_ref().ok_or(DATA)?;
            if dep.required()
                != active
                    .get(id)
                    .is_some_and(|version| dep.matches(id, version))
            {
                return Err(BLOCKED);
            }
        }
    }
    Ok(())
}
fn verify_source(row: &Row, id: &str) -> Check<()> {
    worlds::real_dir(row.path.parent().ok_or(DISK)?)?;
    if !single_file(&row.path) || report::key(id, &row.path)? != row.key {
        return Err(CHANGED);
    }
    if let Some(hash) = &row.hash {
        if !assets::cached(&row.path, hash, Some(row.size)) {
            return Err(CONFLICT);
        }
    }
    Ok(())
}
// Unmanaged files have no catalogue identity. They may be toggled in place
// but no path supplied by them ever enters an automatic recovery journal.
fn toggle_local(id: &str, moves: &[(&Row, PathBuf)]) -> Check<()> {
    let _guard = Commit::start();
    for (i, (row, to)) in moves.iter().enumerate() {
        let result = verify_source(row, id).and_then(|()| move_new(&row.path, to));
        if let Err(error) = result {
            for (old, path) in moves[..i].iter().rev() {
                if !single_file(path)
                    || old
                        .hash
                        .as_ref()
                        .is_some_and(|h| !assets::cached(path, h, Some(old.size)))
                {
                    return Err(REVERT);
                }
                move_new(path, &old.path).map_err(|_| REVERT)?;
            }
            return Err(error);
        }
    }
    Ok(())
}
pub(super) fn apply(game: &Path, v: &Instance, keys: &[String], action: &str) -> Check<()> {
    if keys.is_empty()
        || keys.len() > 32
        || keys.iter().any(|k| k.len() != 48)
        || keys.iter().collect::<HashSet<_>>().len() != keys.len()
    {
        return Err(LIMITS);
    }
    let report = scan(game, v, false)?;
    let mut next = report.rows.clone();
    let mut moves = vec![];
    let mut paths = HashSet::new();
    for key in keys {
        let i = report
            .rows
            .iter()
            .position(|r| r.key == *key)
            .ok_or(CHANGED)?;
        let row = &report.rows[i];
        let state = match (action, row.state) {
            ("disable", "enabled") => "disabled",
            ("enable", "disabled") => "enabled",
            ("remove", "disabled" | "enabled") if row.managed() => "removed",
            ("restore", "removed") if row.managed() => "disabled",
            ("rollback", "enabled") if row.source == "modrinth" => "disabled",
            ("rollback", "disabled") if row.source == "modrinth" => "enabled",
            _ => return Err(CHANGED),
        };
        if state == "enabled"
            && (row.meta.id.is_empty() || row.meta.server || !Kind::Mod.supports(v.loader))
        {
            return Err(ARCHIVE);
        }
        if row.source == "curated"
            && state == "enabled"
            && (v.loader.version().is_none() || v.version != "26.2")
        {
            return Err(ARCHIVE);
        }
        let to = destination(row, state)?;
        if !missing(&to) || !paths.insert(to.clone()) {
            return Err(CONFLICT);
        }
        moves.push((row, to));
        next[i].state = state;
    }
    if action == "rollback"
        && (moves.len() != 2
            || !moves[0].0.enabled()
            || moves[1].0.state != "disabled"
            || moves[0].0.project != moves[1].0.project)
    {
        return Err(CHANGED);
    }
    analyse(&mut next, v);
    if !problems(&next).is_subset(&problems(&report.rows)) {
        return Err(MISMATCH);
    }
    let old = recovery::catalog(game)?;
    let list = entries(game)?;
    check_catalogue(&list, &next)?;
    // Recheck hashes of active managed dependencies, even outside the visible filter.
    verify_enabled(game)?;
    if moves.iter().all(|(row, _)| row.managed()) {
        let files = moves
            .into_iter()
            .map(|(r, target)| {
                let entry = list
                    .iter()
                    .find(|e| {
                        e.item.version == r.release
                            && e.state == r.state
                            && e.item.project == r.project
                            && Some(&e.item.hash) == r.hash.as_ref()
                    })
                    .ok_or(CHANGED)?;
                if report::key(&v.id, &r.path)? != r.key {
                    return Err(CHANGED);
                }
                let after = next.iter().find(|n| n.key == r.key).ok_or(CHANGED)?.state;
                Ok(transaction::ChangeFile {
                    item: &entry.item,
                    before: r.state,
                    after,
                    source: r.path.clone(),
                    target,
                })
            })
            .collect::<Check<Vec<_>>>()?;
        return transaction::apply(
            game,
            old.as_bytes(),
            old.as_bytes(),
            &files,
            (action == "rollback").then_some((&v.id, true)),
        );
    }
    for (r, _) in &moves {
        verify_source(r, &v.id)?
    }
    toggle_local(&v.id, &moves)
}
