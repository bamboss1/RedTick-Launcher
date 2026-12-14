//! Observe completed Java child processes. There is no event-submission IPC.
//! Only one RedTick process can own this data root. Serialize readers with
//! atomic updates while the launcher's root lock is held.
use super::Check;
use crate::{assets, worlds};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::Read,
    path::Path,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const FILE: &str = "game-stats.json";
const LIMIT: u64 = 2 * 1024 * 1024;
const RECENT: usize = 4096;
const BAD: &str =
    "游戏统计不可用，原记录未重置。请备份并检查 game-stats.json 和 game-stats.json.bak。";
const WRITE: &str = "本次进程统计未保存，请检查独立游戏目录、统计文件和磁盘空间。";
static LOCK: Mutex<()> = Mutex::new(());

pub(super) struct Observation<'a> {
    pub id: &'a str,
    pub spawned: SystemTime,
    pub elapsed: Duration,
    pub preparation_ms: u128,
    pub failed: bool,
    pub played_ms: Option<u64>,
    pub world: Option<&'a str>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Stats {
    totals: BTreeMap<String, Total>,
    recent: Vec<Run>,
}
#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Total {
    launches: u64,
    failed: u64,
    elapsed_ms: u64,
    preparation_ms: u64,
    played_ms: Option<u64>,
    world: Option<(String, u64)>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    id: String,
    start_ms: u64,
    elapsed_ms: u64,
    failed: bool,
}

fn valid_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Stats {
    fn validate(&self) -> Check<()> {
        // Keep integer arithmetic safe here and in the WebView, including
        // aggregation across the entire catalogue. Reject malformed histories.
        const MAX_TIME: u64 = 32_000_000_000_000;
        let invalid_total = self.totals.iter().any(|(id, total)| {
            !valid_id(id)
                || total.launches == 0
                || total.launches > 1_000_000_000
                || total.failed > total.launches
                || total.elapsed_ms > MAX_TIME
                || total.preparation_ms > MAX_TIME
                || total
                    .played_ms
                    .is_some_and(|time| time > MAX_TIME || total.launches == total.failed)
                || total.world.as_ref().is_some_and(|(folder, time)| {
                    folder.is_empty()
                        || folder.len() > 1024
                        || folder.contains(['/', '\\', ':'])
                        || folder.chars().any(char::is_control)
                        || total.played_ms.is_none_or(|last| *time > last)
                })
        });
        if self.totals.len() > 100 || invalid_total || self.recent.len() > RECENT {
            return Err(BAD);
        }
        let mut remaining = self
            .totals
            .iter()
            .map(|(id, total)| {
                (
                    id,
                    [
                        total.launches - total.failed,
                        total.failed,
                        total.elapsed_ms,
                    ],
                )
            })
            .collect::<BTreeMap<_, _>>();
        for run in &self.recent {
            if run.start_ms > MAX_TIME {
                return Err(BAD);
            }
            let values = remaining.get_mut(&run.id).ok_or(BAD)?;
            let kind = usize::from(run.failed);
            values[kind] = values[kind].checked_sub(1).ok_or(BAD)?;
            values[2] = values[2].checked_sub(run.elapsed_ms).ok_or(BAD)?;
        }
        if self.recent.len() < RECENT && remaining.values().any(|v| *v != [0, 0, 0]) {
            return Err(BAD);
        }
        Ok(())
    }

    fn push(&mut self, entry: Observation<'_>) -> Check<()> {
        let start_ms = entry
            .spawned
            .duration_since(UNIX_EPOCH)
            .map_err(|_| BAD)?
            .as_millis()
            .try_into()
            .map_err(|_| BAD)?;
        let elapsed_ms = entry.elapsed.as_millis().try_into().map_err(|_| BAD)?;
        let total = self.totals.entry(entry.id.to_owned()).or_default();
        total.launches += 1;
        total.elapsed_ms = total.elapsed_ms.checked_add(elapsed_ms).ok_or(BAD)?;
        if entry.failed {
            total.failed += 1;
        } else {
            let prep = u64::try_from(entry.preparation_ms).map_err(|_| BAD)?;
            total.preparation_ms = total.preparation_ms.checked_add(prep).ok_or(BAD)?;
            // A successful menu-only launch cannot invent or clear a visit.
            if let Some(time) = entry.played_ms {
                total.played_ms = Some(time.max(total.played_ms.unwrap_or(0)));
                if let Some(folder) = entry.world {
                    if total.world.as_ref().is_none_or(|(_, old)| *old <= time) {
                        total.world = Some((folder.to_owned(), time));
                    }
                }
            }
        }
        // Lifetime totals are independent of the bounded daily/weekly detail.
        if self.recent.len() == RECENT {
            self.recent.remove(0);
        }
        self.recent.push(Run {
            id: entry.id.to_owned(),
            start_ms,
            elapsed_ms,
            failed: entry.failed,
        });
        self.validate()
    }
}

fn read(path: &Path) -> Check<Stats> {
    if !assets::has_config(path, BAD)? {
        return Ok(Stats::default());
    }
    let mut bytes = vec![];
    worlds::source(path)
        .map_err(|_| BAD)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD)?;
    if bytes.len() as u64 > LIMIT {
        return Err(BAD);
    }
    let stats: Stats = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
    stats.validate()?;
    Ok(stats)
}

fn update(path: &Path, entry: Observation<'_>) -> Check<()> {
    let mut stats = read(path)?;
    let previous = serde_json::to_vec(&stats).map_err(|_| BAD)?;
    stats.push(entry)?;
    let next = serde_json::to_vec(&stats).map_err(|_| BAD)?;
    if next.len() as u64 > LIMIT {
        return Err(BAD);
    }
    assets::save_config(path, &previous, &next)
}

pub(super) fn record(entry: Observation<'_>) -> Check<()> {
    let _guard = LOCK.lock().map_err(|_| WRITE)?;
    let root = assets::existing_lab_root().map_err(|_| WRITE)?;
    update(&root.join(FILE), entry).map_err(|_| WRITE)
}

#[tauri::command]
pub async fn game_stats() -> Check<Stats> {
    tauri::async_runtime::spawn_blocking(|| {
        let _guard = LOCK.lock().map_err(|_| BAD)?;
        let root = assets::existing_lab_root()?;
        read(&root.join(FILE))
    })
    .await
    .map_err(|_| BAD)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    const A: &str = "0000000000000001";
    const B: &str = "0000000000000002";
    fn sample() -> Observation<'static> {
        Observation {
            id: A,
            spawned: UNIX_EPOCH + Duration::from_secs(10),
            elapsed: Duration::from_millis(1111),
            preparation_ms: 500,
            failed: false,
            played_ms: Some(10_555),
            world: Some("新世界"),
        }
    }

    #[test]
    fn aggregate_only_observed_exits_and_verified_visits() {
        let mut s = Stats::default();
        s.push(sample()).unwrap();
        s.push(Observation {
            failed: true,
            world: Some("失败"),
            played_ms: Some(11000),
            ..sample()
        })
        .unwrap();
        s.push(Observation {
            played_ms: None,
            world: None,
            ..sample()
        })
        .unwrap();
        s.push(Observation {
            id: B,
            world: None,
            ..sample()
        })
        .unwrap();
        let a = &s.totals[A];
        assert_eq!(
            (a.launches, a.failed, a.elapsed_ms, a.preparation_ms),
            (3, 1, 3333, 1000)
        );
        assert_eq!(a.world.as_ref().unwrap().0, "新世界");
        assert_eq!(a.played_ms, Some(10_555));
        assert!(s.totals[B].world.is_none());
        assert_eq!(s.totals[B].elapsed_ms, 1111);
        s.push(Observation {
            played_ms: Some(11_000),
            world: None,
            ..sample()
        })
        .unwrap();
        assert_eq!(s.totals[A].played_ms, Some(11_000));
        assert_eq!(s.totals[A].world.as_ref().unwrap().1, 10_555);
        s.recent[0].elapsed_ms += 1;
        assert!(s.validate().is_err());
    }

    #[test]
    fn bounded_detail_keeps_lifetime_totals() {
        let mut s = Stats::default();
        let n = RECENT as u64;
        s.totals.insert(
            A.into(),
            Total {
                launches: n,
                elapsed_ms: n,
                ..Total::default()
            },
        );
        s.recent = (0..n)
            .map(|start_ms| Run {
                id: A.into(),
                start_ms,
                elapsed_ms: 1,
                failed: false,
            })
            .collect();
        s.validate().unwrap();
        s.push(sample()).unwrap();
        assert_eq!(s.recent.len(), RECENT);
        assert_eq!(s.recent[0].start_ms, 1);
        assert_eq!(s.totals[A].elapsed_ms, n + 1111);
        assert_eq!(s.totals[A].launches, n + 1);
    }

    #[test]
    fn damaged_or_missing_file_never_resets_statistics() {
        let root = std::env::temp_dir().join(format!("rt-stats-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join(FILE);
        let backup = path.with_extension("json.bak");
        assert!(read(&path).unwrap().recent.is_empty());
        assert!(!path.exists());
        update(&path, sample()).unwrap();
        update(&path, Observation { id: B, ..sample() }).unwrap();
        assert_eq!(read(&path).unwrap().totals.len(), 2);
        assert_eq!(read(&backup).unwrap().totals.len(), 1);
        let previous = fs::read(&backup).unwrap();
        for damaged in [b"{bad".to_vec(), vec![0; LIMIT as usize + 1]] {
            fs::write(&path, &damaged).unwrap();
            assert!(update(&path, sample()).is_err());
            assert_eq!(fs::read(&path).unwrap(), damaged);
            assert_eq!(fs::read(&backup).unwrap(), previous);
        }
        fs::remove_file(&path).unwrap();
        assert!(update(&path, sample()).is_err());
        assert!(!path.exists());
        fs::remove_file(backup).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
