//! Reversible edits of visual settings in a RedTick-owned game directory.
//! The undo journal contains only the four managed values. Unknown settings
//! (including keys added by mods) never go to the WebView or the journal.
use crate::{assets, lab::hex, library::regular, profiles, versions, worlds::single_file};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path};

type Check<T> = Result<T, &'static str>;
const BAD: &str = "无法安全读取画面设置。请检查 options.txt 的版本、格式和重复项。";
const HISTORY: &str = "画面设置备份损坏或写入中断，已保留原文件。";
const DISK: &str = "画面设置文件不可用，请检查文件权限、磁盘空间或链接。";
const STALE: &str = "设置已发生变化。请刷新后确认新预览。";
const INSTALL: &str = "请先在「版本安装」中安装或修复当前版本，再创建画面设置。";
const KEYS: [&str; 4] = ["renderDistance", "maxFps", "particles", "entityShadows"];
const CAP: u64 = 1024 * 1024;
const STEPS: usize = 12;
type Fields = [Option<String>; 4];

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Balanced,
    Performance,
    Quality,
    Afk,
    Undo,
}
impl Action {
    fn values(self) -> Fields {
        match self {
            Self::Balanced => ["12", "90", "1", "true"],
            Self::Performance => ["8", "120", "2", "false"],
            Self::Quality => ["18", "90", "0", "true"],
            Self::Afk => ["6", "30", "2", "false"],
            Self::Undo => return Fields::default(),
        }
        .map(|s| Some(s.to_owned()))
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Change {
    before: Fields,
    after: Fields,
}
#[derive(Serialize, Deserialize)]
struct Pending {
    old: String,
    new: String,
    steps: Vec<Change>,
}
#[derive(Serialize, Deserialize, Default)]
struct Journal {
    steps: Vec<Change>,
    pending: Option<Pending>,
}

#[derive(Serialize)]
pub struct View {
    exists: bool,
    current: Fields,
    presets: [Fields; 4],
    revision: String,
    undo: Option<Fields>,
    conflicts: usize,
    depth: usize,
}

fn read_file(path: &Path) -> Check<Option<String>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.len() <= CAP && single_file(path) => (),
        _ => return Err(DISK),
    }
    let mut text = String::new();
    fs::File::open(path)
        .map_err(|_| DISK)?
        .take(CAP + 1)
        .read_to_string(&mut text)
        .map_err(|_| BAD)?;
    if text.len() as u64 > CAP || text.contains('\0') {
        return Err(BAD);
    }
    Ok(Some(text))
}

// Malformed fields from either options.txt or the undo journal cannot become
// extra lines, user-controlled options, or paths.
fn valid(fields: &Fields) -> bool {
    fields.iter().enumerate().all(|(i, value)| {
        value.as_ref().is_none_or(|s| {
            if i == 3 {
                return matches!(s.as_str(), "true" | "false");
            }
            if s.len() > 5 || !s.bytes().all(|b| b.is_ascii_digit()) {
                return false;
            }
            s.parse::<u16>().is_ok_and(|n| match i {
                0 => n > 0,
                1 => true,
                _ => n <= 2,
            })
        })
    })
}

fn read_fields(text: Option<&str>) -> Check<Fields> {
    let mut fields = Fields::default();
    let Some(text) = text else { return Ok(fields) };
    let mut version = false;
    for line in text.lines() {
        if line.contains('\r') {
            return Err(BAD);
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key == "version" {
            if version || !value.parse::<u32>().is_ok_and(|v| v > 0) {
                return Err(BAD);
            }
            version = true;
        }
        if let Some(i) = KEYS.iter().position(|k| *k == key) {
            if fields[i].replace(value.to_owned()).is_some() {
                return Err(BAD);
            }
        }
    }
    if !version || !valid(&fields) {
        return Err(BAD);
    }
    Ok(fields)
}

// Keep per-line endings and preserve all unknown bytes. New lines go just
// before the last unterminated line if needed so undo can exactly recover it.
fn patch(text: &str, target: &Fields) -> Check<String> {
    if !valid(target) {
        return Err(HISTORY);
    }
    let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut seen = [false; 4];
    let mut out = String::with_capacity(text.len() + 128);
    let mut pos = 0;
    for raw in text.split_inclusive('\n') {
        if let Some(i) = raw
            .split_once(':')
            .and_then(|(key, _)| KEYS.iter().position(|&k| k == key))
        {
            seen[i] = true;
            if let Some(value) = &target[i] {
                out.push_str(KEYS[i]);
                out.push(':');
                out.push_str(value);
                out.push_str(&raw[raw.trim_end_matches(['\r', '\n']).len()..]);
            }
        } else {
            out.push_str(raw)
        }
        if raw.ends_with('\n') {
            pos = out.len();
        }
    }
    let mut extra = String::new();
    for (i, field) in target.iter().enumerate() {
        if let Some(value) = field.as_deref().filter(|_| !seen[i]) {
            extra.push_str(&format!("{}:{value}{ending}", KEYS[i]));
        }
    }
    out.insert_str(pos, &extra);
    if out.len() as u64 > CAP || &read_fields(Some(&out))? != target {
        return Err(BAD);
    }
    Ok(out)
}

fn digest(data: Option<&str>) -> String {
    data.map_or_else(
        || "absent".to_owned(),
        |s| hex(&Sha256::digest(s.as_bytes())),
    )
}
fn history(path: &Path, hash: &str) -> Check<Vec<Change>> {
    let Some(raw) = read_file(path)? else {
        return Ok(vec![]);
    };
    let mut journal: Journal = serde_json::from_str(&raw).map_err(|_| HISTORY)?;
    // If interrupted between the two atomic writes, use the side matching
    // the actual options file. Don't guess if a third party changed it.
    if let Some(p) = journal.pending {
        if p.new == hash {
            journal.steps = p.steps;
        } else if p.old != hash {
            return Err(HISTORY);
        }
    }
    if journal.steps.len() > STEPS
        || journal
            .steps
            .iter()
            .any(|c| !valid(&c.before) || !valid(&c.after))
    {
        return Err(HISTORY);
    }
    Ok(journal.steps)
}
fn store(path: &Path, journal: &Journal) -> Check<()> {
    if fs::symlink_metadata(path).is_ok() && !single_file(path) {
        return Err(DISK);
    }
    let bytes = serde_json::to_vec(journal).map_err(|_| HISTORY)?;
    assets::atomic_write(path, &bytes)
}

fn show(text: Option<&str>, steps: &[Change]) -> Check<View> {
    let current = read_fields(text)?;
    let mut conflicts = 0;
    let undo = steps.last().map(|change| {
        let mut previous = current.clone();
        for i in 0..KEYS.len() {
            if change.before[i] == change.after[i] {
                continue;
            }
            if current[i] == change.after[i] {
                previous[i] = change.before[i].clone()
            } else if current[i] != change.before[i] {
                conflicts += 1
            }
        }
        previous
    });
    let mut hash = Sha256::new();
    hash.update(digest(text));
    hash.update(serde_json::to_vec(steps).map_err(|_| HISTORY)?);
    Ok(View {
        exists: text.is_some(),
        current,
        undo,
        conflicts,
        depth: steps.len(),
        revision: hex(&hash.finalize()),
        presets: [
            Action::Balanced,
            Action::Performance,
            Action::Quality,
            Action::Afk,
        ]
        .map(Action::values),
    })
}

// Missing version metadata causes Minecraft to migrate/reset an options file.
// Get the exact data version for this release/snapshot from its verified client.
fn data_version(root: &Path, version: &str) -> Check<u32> {
    let plan = versions::plan(root, version).map_err(|_| INSTALL)?;
    let jar = plan.jars.last().ok_or(INSTALL)?;
    if !single_file(&jar.file) || !assets::cached(&jar.file, &jar.hash, jar.size) {
        return Err(INSTALL);
    }
    let mut archive = zip::ZipArchive::new(fs::File::open(&jar.file).map_err(|_| INSTALL)?)
        .map_err(|_| INSTALL)?;
    let mut bytes = Vec::new();
    archive
        .by_name("version.json")
        .map_err(|_| INSTALL)?
        .take(32 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INSTALL)?;
    if bytes.len() > 32 * 1024 {
        return Err(INSTALL);
    }
    let json: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| INSTALL)?;
    if json["id"] != version {
        return Err(INSTALL);
    }
    json["world_version"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or(INSTALL)
}

fn settings(
    game: &Path,
    action: Option<Action>,
    revision: Option<&str>,
    version: impl FnOnce() -> Check<u32>,
) -> Check<View> {
    let parent = game.parent().ok_or(DISK)?;
    if !regular(game, true) || !regular(parent, true) {
        return Err(DISK);
    }
    let options = game.join("options.txt");
    let backup = parent.join("video-settings.json");
    let _guard = if action.is_some() {
        Some(profiles::lease(game)?)
    } else {
        None
    };
    let old = read_file(&options)?;
    let original = digest(old.as_deref());
    let steps = history(&backup, &original)?;
    let view = show(old.as_deref(), &steps)?;
    let Some(action) = action else {
        return Ok(view);
    };
    if revision != Some(view.revision.as_str()) {
        return Err(STALE);
    }
    let mut next = steps.clone();
    let target = match action {
        Action::Undo => {
            next.pop().ok_or("当前实例暂无画面备份。")?;
            view.undo.ok_or(HISTORY)?
        }
        preset => {
            let after = preset.values();
            next.push(Change {
                before: view.current.clone(),
                after: after.clone(),
            });
            if next.len() > STEPS {
                next.remove(0);
            }
            after
        }
    };
    if target == view.current {
        if matches!(action, Action::Undo) {
            // A player may already have replaced all four options in-game.
            // Retire only this no-op step so earlier undo points remain usable.
            let updated = show(old.as_deref(), &next)?;
            store(
                &backup,
                &Journal {
                    steps: next,
                    pending: None,
                },
            )?;
            return Ok(updated);
        }
        return Err("当前设置与预览相同，无需写入。");
    }
    let base = match &old {
        Some(source) => source.clone(),
        None => format!("version:{}\n", version()?),
    };
    let new = patch(&base, &target)?;
    // Save both pre-change and proposed stacks before updating options.
    let mut journal = Journal {
        steps,
        pending: Some(Pending {
            old: original,
            new: digest(Some(&new)),
            steps: next.clone(),
        }),
    };
    store(&backup, &journal)?;
    let write = read_file(&options).and_then(|source| {
        if source != old {
            return Err(STALE);
        }
        assets::atomic_write(&options, new.as_bytes())
    });
    if let Err(e) = write {
        journal.pending = None;
        store(&backup, &journal)?;
        return Err(e);
    }
    let result = show(Some(&new), &next)?;
    // Pending state already contains a recoverable copy of the new stack.
    let _ = store(
        &backup,
        &Journal {
            steps: next,
            pending: None,
        },
    );
    Ok(result)
}

#[tauri::command]
pub async fn video_settings(
    id: String,
    action: Option<Action>,
    revision: Option<String>,
) -> Check<View> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = assets::lab_root()?;
        let instance = profiles::selected(&root, &id)?;
        let game = profiles::directory(&root, &instance)?;
        settings(&game, action, revision.as_deref(), || {
            data_version(&root, &instance.version)
        })
    })
    .await
    .map_err(|_| DISK)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn fixture() -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "rt-video-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let game = dir.join("game");
        fs::create_dir(&game).unwrap();
        (dir, game)
    }
    fn peek(game: &Path) -> View {
        settings(game, None, None, || {
            panic!("Preview must not load client JAR")
        })
        .unwrap()
    }
    fn update(game: &Path, action: Action) -> Check<View> {
        settings(game, Some(action), Some(&peek(game).revision), || Ok(4903))
    }

    #[test]
    fn rollback_preserves_unrelated_and_manual_changes() {
        let (dir, game) = fixture();
        let path = game.join("options.txt");
        let original="version:4903\r\nsimulationDistance:10\r\nrenderDistance:17\r\nmaxFps:150\r\nparticles:0\r\ncustom:item:value中文";
        fs::write(&path, original).unwrap();
        let initial = peek(&game);
        assert_eq!(initial.depth, 0);
        assert!(!dir.join("video-settings.json").exists());
        let after = update(&game, Action::Performance).unwrap();
        assert_eq!(after.current, Action::Performance.values());
        update(&game, Action::Afk).unwrap();
        assert_eq!(update(&game, Action::Undo).unwrap().current, after.current);
        assert_eq!(
            update(&game, Action::Undo).unwrap().current,
            initial.current
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        update(&game, Action::Performance).unwrap();
        let changed = fs::read_to_string(&path)
            .unwrap()
            .replace("maxFps:120", "maxFps:60")
            .replace("item:value", "item:changed");
        fs::write(&path, changed).unwrap();
        assert_eq!(peek(&game).conflicts, 1);
        update(&game, Action::Undo).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            original
                .replace("maxFps:150", "maxFps:60")
                .replace("item:value", "item:changed")
        );
        let log = fs::read_to_string(dir.join("video-settings.json")).unwrap();
        assert!(!log.contains("custom") && !log.contains("simulationDistance"));
        update(&game, Action::Balanced).unwrap();
        let manual =
            "version:4903\nrenderDistance:5\nmaxFps:180\nparticles:2\nentityShadows:false\n";
        fs::write(&path, manual).unwrap();
        assert_eq!(update(&game, Action::Undo).unwrap().depth, 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), manual);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn new_options_preview_stale_and_busy() {
        let (dir, game) = fixture();
        let path = game.join("options.txt");
        let initial = peek(&game);
        assert!(!initial.exists && !path.exists());
        let guard = profiles::lease(&game).unwrap();
        assert!(update(&game, Action::Balanced).is_err());
        drop(guard);
        assert!(matches!(
            settings(
                &game,
                Some(Action::Balanced),
                Some(&initial.revision),
                || Err(INSTALL)
            ),
            Err(INSTALL)
        ));
        assert!(!path.exists());
        update(&game, Action::Quality).unwrap();
        assert!(fs::read_to_string(&path)
            .unwrap()
            .starts_with("version:4903\n"));
        assert!(matches!(
            settings(&game, Some(Action::Afk), Some(&initial.revision), || Ok(
                4903
            )),
            Err(STALE)
        ));
        update(&game, Action::Undo).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "version:4903\n");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn malformed_or_linked_files_are_never_overwritten() {
        let (dir, game) = fixture();
        let path = game.join("options.txt");
        for text in [
            "maxFps:80",
            "version:4903\nparticles:2\nparticles:1",
            "version:4903\nentityShadows:invalid",
        ] {
            fs::write(&path, text).unwrap();
            assert!(settings(&game, None, None, || Ok(4903)).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
        fs::write(&path, "version:4903\n").unwrap();
        let backup = dir.join("video-settings.json");
        let bad = Change {
            before: Fields::default(),
            after: [Some("8\ncustom:injection".into()), None, None, None],
        };
        store(
            &backup,
            &Journal {
                steps: vec![bad],
                pending: None,
            },
        )
        .unwrap();
        assert!(matches!(
            settings(&game, None, None, || Ok(4903)),
            Err(HISTORY)
        ));
        fs::remove_file(&backup).unwrap();
        let valid = peek(&game);
        fs::hard_link(&path, dir.join("duplicate")).unwrap();
        assert!(settings(
            &game,
            Some(Action::Performance),
            Some(&valid.revision),
            || Ok(4903)
        )
        .is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "version:4903\n");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn interrupted_journal_resolves_by_fingerprint() {
        let (dir, _game) = fixture();
        let path = dir.join("video-settings.json");
        let step = Change {
            before: Fields::default(),
            after: Action::Balanced.values(),
        };
        store(
            &path,
            &Journal {
                steps: vec![],
                pending: Some(Pending {
                    old: "absent".into(),
                    new: "new".into(),
                    steps: vec![step],
                }),
            },
        )
        .unwrap();
        assert_eq!(history(&path, "absent").unwrap().len(), 0);
        assert_eq!(history(&path, "new").unwrap().len(), 1);
        assert!(history(&path, "unknown").is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "Requires the pinned independent official 26.2 client"]
    fn official_options_version() {
        let lab = crate::test_tools().join("redtick-lab");
        assert_eq!(data_version(&lab, "26.2"), Ok(4903));
    }
}
