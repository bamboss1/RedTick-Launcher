//! Bounded, on-demand diagnostics. Only static findings and the process exit
//! code cross IPC. No raw input is retained, uploaded or written to the report.
mod rules;

use crate::{assets, journal, profiles, worlds};
use rules::{analyze, Hint};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

type Check<T> = Result<T, &'static str>;
const IO: &str = "无法安全读取当前实例的日志，请检查文件权限和占用。";
const WRITE: &str = "无法写入诊断摘要，请检查日志目录权限和剩余空间。";
const STALE: &str = "分析结果已失效，请重新分析后导出。";
const BUSY: &str = "请等待游戏退出后再分析日志。";
const BUDGET: u64 = 2 * 1024 * 1024;
const MAX_ENTRIES: usize = 512;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Attempt {
    started: SystemTime,
    ended: SystemTime,
    outcome: Result<i32, Hint>,
}
static ATTEMPTS: Mutex<Vec<(String, Attempt)>> = Mutex::new(Vec::new());

// This is deliberately scoped to this launcher session. A later normal exit
// replaces the earlier failure, and another profile cannot inherit its status.
pub(crate) fn remember(id: &str, started: SystemTime, outcome: Check<i32>) {
    if id.len() != 16 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return;
    }
    let attempt = Attempt {
        started,
        ended: SystemTime::now(),
        outcome: outcome.map_err(rules::preparation),
    };
    if let Ok(mut list) = ATTEMPTS.lock() {
        list.retain(|(key, _)| key != id);
        if list.len() >= 100 {
            list.remove(0);
        }
        list.push((id.to_owned(), attempt));
    }
}

fn recent(id: &str) -> Option<Attempt> {
    ATTEMPTS
        .lock()
        .ok()?
        .iter()
        .find(|(k, _)| k == id)
        .map(|(_, a)| *a)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    source: &'static str,
    exit_code: Option<i32>,
    limited: bool,
    hints: Vec<Hint>,
}

#[derive(Serialize)]
pub struct Preview {
    key: String,
    report: Report,
}

// The export button publishes the exact preview, even if a log changes while
// the user reads it. IPC accepts neither a destination nor any report text.
static LAST: Mutex<Option<(String, Preview)>> = Mutex::new(None);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Latest,
    Crash,
    Jvm,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Latest => "最新游戏日志",
            Self::Crash => "游戏崩溃报告",
            Self::Jvm => "Java 崩溃报告",
        }
    }
}

struct Candidate {
    path: PathBuf,
    modified: SystemTime,
    kind: Kind,
}

fn regular_dir(path: &Path) -> Check<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => worlds::real_dir(path).map(|_| true).map_err(|_| IO),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(IO),
    }
}

fn inspect(game: &Path, attempt: Option<Attempt>) -> Check<Report> {
    // A preparation failure is evidence from the launcher itself. Do not
    // attach a previous world's crash dump to a failed pre-launch check.
    if let Some(Attempt {
        outcome: Err(hint), ..
    }) = attempt
    {
        return Ok(Report {
            source: "最近一次启动记录",
            exit_code: None,
            limited: false,
            hints: vec![hint],
        });
    }
    worlds::real_dir(game).map_err(|_| IO)?;
    let exit_code = attempt.and_then(|r| r.outcome.ok());
    let mut limited = false;
    let mut selected: Option<Candidate> = None;
    let mut consider = |path: PathBuf, kind: Kind| -> Check<()> {
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) => return Err(IO),
        };
        let modified = meta.modified().map_err(|_| IO)?;
        if attempt.is_some_and(|r| modified < r.started || modified > r.ended) {
            return Ok(());
        }
        // Prefer an associated crash report to benign shutdown messages in
        // latest.log. Without a launch record only use the newest source.
        let priority = |kind: Kind, time| (attempt.is_some() && kind != Kind::Latest, time);
        if selected
            .as_ref()
            .is_none_or(|old| priority(kind, modified) > priority(old.kind, old.modified))
        {
            selected = Some(Candidate {
                path,
                modified,
                kind,
            });
        }
        Ok(())
    };
    let logs = game.join("logs");
    if regular_dir(&logs)? {
        consider(logs.join("latest.log"), Kind::Latest)?;
    }
    for (dir, kind) in [
        (game.join("crash-reports"), Kind::Crash),
        (game.to_path_buf(), Kind::Jvm),
    ] {
        if !regular_dir(&dir)? {
            continue;
        }
        for (i, entry) in fs::read_dir(dir).map_err(|_| IO)?.enumerate() {
            if i >= MAX_ENTRIES {
                limited = true;
                break;
            }
            let entry = entry.map_err(|_| IO)?;
            let name = entry.file_name();
            let n = name.to_string_lossy();
            if (kind == Kind::Crash && n.starts_with("crash-") && n.ends_with(".txt"))
                || (kind == Kind::Jvm
                    && n.strip_prefix("hs_err_pid")
                        .and_then(|n| n.strip_suffix(".log"))
                        .is_some_and(|pid| {
                            !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit())
                        }))
            {
                consider(entry.path(), kind)?;
            }
        }
    }

    let mut report = Report {
        source: "暂无日志",
        exit_code,
        limited,
        hints: Vec::new(),
    };
    if let Some(candidate) = selected {
        worlds::real_dir(candidate.path.parent().ok_or(IO)?).map_err(|_| IO)?;
        let mut input = worlds::source(&candidate.path).map_err(|_| IO)?;
        let unchanged = |f: &File| -> Check<u64> {
            let meta = f.metadata().map_err(|_| IO)?;
            if meta.modified().map_err(|_| IO)? != candidate.modified || !worlds::single_handle(f) {
                return Err(IO);
            }
            Ok(meta.len())
        };
        let length = unchanged(&input)?;
        if candidate.kind == Kind::Latest && length > BUDGET {
            input
                .seek(SeekFrom::Start(length - BUDGET))
                .map_err(|_| IO)?;
        }
        let mut data = Vec::with_capacity(length.min(BUDGET) as usize);
        (&input)
            .take(BUDGET)
            .read_to_end(&mut data)
            .map_err(|_| IO)?;
        if data.len() as u64 != length.min(BUDGET) || unchanged(&input)? != length {
            return Err(IO);
        }
        report.source = candidate.kind.label();
        report.limited |= length > BUDGET;
        report.hints = analyze(&String::from_utf8_lossy(&data));
    }
    if report.hints.is_empty() && exit_code.is_some_and(|code| code != 0) {
        report.hints.push(rules::unknown_exit());
    }
    Ok(report)
}

fn preview(id: String, report: Report) -> Check<Preview> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| IO)?;
    let key = crate::lab::hex(&bytes);
    *LAST.lock().map_err(|_| IO)? = Some((
        id,
        Preview {
            key: key.clone(),
            report: report.clone(),
        },
    ));
    Ok(Preview { key, report })
}

fn approved(id: &str, key: &str) -> Check<Report> {
    let guard = LAST.lock().map_err(|_| STALE)?;
    guard
        .as_ref()
        .filter(|(owner, p)| owner == id && p.key == key)
        .map(|(_, p)| p.report.clone())
        .ok_or(STALE)
}

#[tauri::command]
pub async fn diagnose(id: String) -> Check<Preview> {
    tauri::async_runtime::spawn_blocking(move || {
        if crate::game::busy() {
            return Err(BUSY);
        }
        let root = assets::existing_lab_root()?;
        let profile = profiles::selected(&root, &id)?;
        let game = root.join("instances").join(&profile.id).join("game");
        let observed = recent(&id);
        let report = inspect(&game, observed)?;
        if crate::game::busy() || recent(&id) != observed {
            return Err(STALE);
        }
        preview(id, report)
    })
    .await
    .map_err(|_| IO)?
}

fn write_report(dir: &Path, report: &Report) -> Check<()> {
    worlds::real_dir(dir).map_err(|_| WRITE)?;
    let bytes = serde_json::to_vec_pretty(&serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "diagnosis": report,
    }))
    .map_err(|_| WRITE)?;
    let mut id = [0u8; 16];
    getrandom::fill(&mut id).map_err(|_| WRITE)?;
    let path = dir.join(format!("RedTick-game-{}.json", crate::lab::hex(&id)));
    let temp = path.with_extension("part");
    let mut file = File::create_new(&temp).map_err(|_| WRITE)?;
    let written = file.write_all(&bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = written
        .map_err(|_| WRITE)
        .and_then(|_| worlds::publish(&temp, &path).map_err(|_| WRITE));
    if result.is_err() && worlds::real_dir(dir).is_ok() && worlds::single_file(&temp) {
        let _ = fs::remove_file(temp);
    }
    result
}

#[tauri::command]
pub async fn export_game_diagnosis(id: String, key: String) -> Check<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let report = approved(&id, &key)?;
        let dir = journal::directory()?;
        write_report(&dir, &report)?;
        crate::desktop_open(dir.to_str().ok_or(WRITE)?)
            .map_err(|_| "摘要已保存到 logs，但未能自动打开目录。")
    })
    .await
    .map_err(|_| WRITE)?
}

#[cfg(test)]
mod tests;
