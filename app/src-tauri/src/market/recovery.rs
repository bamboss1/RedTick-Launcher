//! A short write-ahead record protects multi-file changes. No path comes
//! from the journal: derive all names from the validated resource catalogue.
use super::*;
use crate::worlds;
pub(super) const RECORD: &str = ".redtick-install.json";
pub(super) const CAP: u64 = 3 * 1024 * 1024;
pub(super) const INTERRUPTED: &str =
    "资源安装中断。请到设置 → 数据与资源管理 → 存档与备份，选择本实例并恢复中断安装。";
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Intent {
    old: String,
    next: String,
    // version IDs and states prior to publication (new / enabled / disabled / removed)
    pub before: Vec<(String, String)>,
    // Optional so a V0.6 transaction interrupted during publication is still readable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<Snapshot>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    pub instance: String,
    pub created: u64,
    pub rollback: bool,
    pub after: Vec<String>,
    pub fingerprint: String,
}
pub(super) fn pending(game: &Path) -> bool {
    !missing(&game.join(RECORD))
}
pub(super) fn catalog(game: &Path) -> Check<String> {
    let path = game.join(INDEX);
    if missing(&path) {
        return Ok("[]".to_string());
    }
    let mut raw = String::new();
    worlds::source(&path)?
        .take(1048577)
        .read_to_string(&mut raw)
        .map_err(|_| BAD_INDEX)?;
    if raw.len() > 1048576 {
        return Err(BAD_INDEX);
    }
    Ok(raw)
}
#[cfg(test)]
pub(super) fn begin(
    game: &Path,
    old: &[u8],
    next: &[u8],
    before: Vec<(String, String)>,
) -> Check<()> {
    prepare(game, old, next, before, None).map(|_| ())
}
pub(super) fn prepare(
    game: &Path,
    old: &[u8],
    next: &[u8],
    before: Vec<(String, String)>,
    snapshot: Option<Snapshot>,
) -> Check<String> {
    if pending(game) {
        return Err(INTERRUPTED);
    }
    if before.is_empty() || before.len() > 64 {
        return Err(BAD_INDEX);
    }
    let record = Intent {
        old: String::from_utf8(old.to_vec()).map_err(|_| BAD_INDEX)?,
        next: hex(&Sha512::digest(next)),
        before,
        snapshot,
    };
    let body = serde_json::to_vec(&record).map_err(|_| BAD_INDEX)?;
    if body.len() as u64 > CAP {
        return Err(BAD_INDEX);
    }
    assets::atomic_write(&game.join(RECORD), &body)?;
    Ok(hex(&Sha512::digest(body)))
}
pub(super) fn finish(game: &Path) -> Check<()> {
    let file = game.join(RECORD);
    if !worlds::single_file(&file) {
        return Err(INTERRUPTED);
    }
    fs::remove_file(file).map_err(|_| INTERRUPTED)
}
pub(super) fn read(path: &Path) -> Check<Vec<u8>> {
    let mut bytes = Vec::new();
    worlds::source(path)?
        .take(CAP + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD_INDEX)?;
    if bytes.len() as u64 > CAP {
        return Err(BAD_INDEX);
    }
    Ok(bytes)
}
pub(super) fn rollback(game: &Path, id: &str) -> Check<()> {
    worlds::real_dir(game)?;
    let bytes = read(&game.join(RECORD))?;
    let intent: Intent = serde_json::from_slice(&bytes).map_err(|_| BAD_INDEX)?;
    let current = catalog(game)?;
    let applied = hex(&Sha512::digest(current.as_bytes())) == intent.next;
    if !applied && current != intent.old {
        return Err(CONFLICT);
    }
    let old: Vec<Item> = serde_json::from_str(&intent.old).map_err(|_| BAD_INDEX)?;
    let all: Vec<Item> = serde_json::from_str(&current).map_err(|_| BAD_INDEX)?;
    // Publication only ever appends to the index. Refuse a substituted backup.
    if old.len() > all.len()
        || intent.old.len() > 1048576
        || intent.before.len() > 64
        || intent.before.is_empty()
        || !all.iter().all(Item::valid)
        || serde_json::to_vec(&old).ok() != serde_json::to_vec(&all[..old.len()]).ok()
    {
        return Err(BAD_INDEX);
    }
    let mut seen = HashSet::new();
    if all
        .iter()
        .any(|i| !seen.insert(i.version.to_ascii_lowercase()))
    {
        return Err(BAD_INDEX);
    }
    if let Some(snapshot) = &intent.snapshot {
        if snapshot.instance != id || snapshot.after.len() != intent.before.len() {
            return Err(BAD_INDEX);
        }
        if applied {
            let items = intent
                .before
                .iter()
                .filter_map(|(version, _)| all.iter().find(|i| i.version == *version));
            if manage::transaction::fingerprint(items)? != snapshot.fingerprint {
                return Err(BAD_INDEX);
            }
        }
    }
    if current != intent.old {
        transfer::space(game, intent.old.len() as u64)?;
    }
    let mut moves = Vec::new();
    let mut unique = HashSet::new();
    for (sequence, (version, want)) in intent.before.iter().enumerate() {
        if !unique.insert(version) {
            return Err(BAD_INDEX);
        }
        let Some((index, item)) = all
            .iter()
            .enumerate()
            .find(|(_, it)| it.version == *version)
        else {
            if !applied && want == "new" {
                continue;
            }
            return Err(BAD_INDEX);
        };
        if (index >= old.len()) != (want == "new") {
            return Err(BAD_INDEX);
        }
        let (on, off) = item.paths(game);
        let removed = manage::removed_path(&off);
        worlds::real_dir(on.parent().ok_or(DISK)?)?;
        let dest = match want.as_str() {
            "enabled" => Some(on.clone()),
            "disabled" => Some(off.clone()),
            "removed" => Some(removed.clone()),
            "new" => None,
            _ => return Err(BAD_INDEX),
        };
        if dest.is_none() && missing(&on) && missing(&off) && missing(&removed) {
            continue;
        }
        let actual = state(game, item);
        if actual != want
            && (!applied
                || intent
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.after[sequence] != actual))
        {
            return Err(CONFLICT);
        }
        let src = match actual {
            "enabled" => on,
            "disabled" => off,
            "removed" => removed,
            _ => return Err(CONFLICT),
        };
        let guard = manage::transaction::lock_verified(&src, item)?;
        if dest.as_ref() != Some(&src) {
            moves.push((src, dest, guard))
        }
    }
    if all[old.len()..]
        .iter()
        .any(|i| !unique.contains(&i.version))
    {
        return Err(BAD_INDEX);
    }
    // Never delete a downloaded file. Quarantine only new files outside the
    // game. Retrying a second interruption is safe, even after a partial move.
    for (src, dst, guard) in moves.into_iter().rev() {
        let to = if let Some(dst) = dst {
            dst
        } else {
            let parent = game.parent().ok_or(DISK)?;
            let dir = assets::folder(parent, "recovered-resources")?;
            let mut nonce = [0; 16];
            getrandom::fill(&mut nonce).map_err(|_| DISK)?;
            dir.join(format!("{}.saved", hex(&nonce)))
        };
        manage::transaction::relocate(&guard, &src, &to)?;
    }
    if catalog(game)? != current || read(&game.join(RECORD))? != bytes {
        return Err(INTERRUPTED);
    }
    if current != intent.old {
        assets::atomic_write(&game.join(INDEX), intent.old.as_bytes())?
    }
    finish(game)
}
#[tauri::command]
pub async fn recover_install(id: String) -> Result<(), String> {
    background(move ||{
        let root=assets::lab_root()?;
        let profile=profiles::selected(&root,&id)?;
        let game=profiles::directory(&root,&profile)?;
        let _lease=profiles::lease(&game)?;
        if !pending(&game){return Err("此实例没有中断的资源安装。")}
        let before=read(&game.join(RECORD))?;
        if rfd::MessageDialog::new().set_title("RedTick Launcher").set_description(format!("恢复“{}”安装前的资源启用状态？新增文件将移至实例的 recovered-resources 文件夹。只恢复你信任的资源。",profile.name)).set_buttons(rfd::MessageButtons::YesNo).show()!=rfd::MessageDialogResult::Yes{
            return Err("已取消，文件未改变。")
        }
        if read(&game.join(RECORD))?!=before {return Err(CONFLICT);}
        rollback(&game,&id)
    }).await
}
