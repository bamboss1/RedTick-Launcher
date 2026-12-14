//! A per-process Mojang Quick Play record, never a guess from a selected row,
//! the shared latest.log, or a pre-existing world timestamp.
use crate::{
    lab::{self, QuickSupport},
    server, worlds,
};
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
type Check<T> = Result<T, &'static str>;
const UNSUPPORTED: &str = "当前环境无法确认支持此目标的直达功能。请关闭直达后普通启动。";
const UNAVAILABLE: &str = "无法为本次游玩创建独立记录。请检查磁盘权限，或关闭直达后普通启动。";
const NO_ENTRY: &str = "未确认进入所选目标。可关闭直达后普通启动，在游戏内检查该目标。";
const DIFFERENT: &str = "最后确认的游玩目标与所选目标不同，已按游戏记录显示。";
const CAP: u64 = 32 * 1024;
const LOG: &str = "session.json";

#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "kind", content = "key", rename_all = "lowercase")]
pub(super) enum Recent {
    World(String),
    Server(String),
}
#[derive(Clone, Copy, Debug)]
pub(super) enum Target<'a> {
    Menu,
    World(&'a str),
    Server(&'a str),
}
impl<'a> Target<'a> {
    pub(super) fn request(
        world: Option<&'a str>,
        join: Option<&'a str>,
        online: bool,
    ) -> Check<Self> {
        match (world, join) {
            (None, None) => Ok(Self::Menu),
            (Some(name), None) if !name.trim().is_empty() => Ok(Self::World(name)),
            (None, Some(address)) if online => {
                server::address(address)?;
                Ok(Self::Server(address))
            }
            _ => Err("请选择一个有效目标。直达服务器需要正版登录。"),
        }
    }
    pub(super) fn attach(
        self,
        args: &mut Vec<String>,
        game: &Path,
        version: &str,
        support: Check<QuickSupport>,
    ) -> Check<Option<Record>> {
        if args.iter().any(|s| s.starts_with("--quickPlay")) {
            return Err(UNSUPPORTED);
        }
        let Ok(support) = support else {
            return if matches!(self, Self::Menu) {
                Ok(None)
            } else {
                Err(UNSUPPORTED)
            };
        };
        let pair = match self {
            Self::World(name) if support.singleplayer => {
                worlds::direct_world(game, name, version, Some(support.data_version))?;
                Some(("--quickPlaySingleplayer", name))
            }
            Self::Server(address) if support.multiplayer => {
                Some(("--quickPlayMultiplayer", address))
            }
            Self::Menu => None,
            _ => return Err(UNSUPPORTED),
        };
        let record = match Record::new(game) {
            Ok(record) => record,
            Err(_) if pair.is_none() => return Ok(None),
            Err(e) => return Err(e),
        };
        args.extend(["--quickPlayPath".into(), record.relative.clone()]);
        if let Some((flag, value)) = pair {
            args.extend([flag.to_owned(), value.to_owned()]);
        }
        Ok(Some(record))
    }

    pub(super) fn finish(
        self,
        record: Option<&Record>,
        code: i32,
        online: bool,
        start: SystemTime,
        end: SystemTime,
    ) -> (Option<Recent>, Option<&'static str>) {
        if let Some(record) = record {
            record.played_ms.set(None);
        }
        if code != 0 {
            return (
                None,
                Some("游戏进程异常结束，本次未更新最近游玩。可在诊断页查看原因。"),
            );
        }
        let mut recent = record.and_then(|r| r.read(start, end, online));
        let warning = match (self, &mut recent) {
            (Self::Menu, _) => None,
            (_, None) => Some(NO_ENTRY),
            (Self::World(requested), Some(Recent::World(found))) if requested == found.as_str() => {
                None
            }
            (Self::Server(requested), Some(Recent::Server(found)))
                if same_address(requested, found) =>
            {
                *found = requested.to_owned();
                None
            }
            _ => Some(DIFFERENT),
        };
        (recent, warning)
    }
}

fn same_address(a: &str, b: &str) -> bool {
    match (server::address(a), server::address(b)) {
        (Ok((host, port)), Ok((other, p))) => port == p && host.eq_ignore_ascii_case(other),
        _ => false,
    }
}

pub(super) struct Record {
    dir: PathBuf,
    relative: String,
    // Never substitute the launcher click, child process end or a file mtime.
    played_ms: Cell<Option<u64>>,
}
impl Record {
    pub(super) fn played_ms(&self) -> Option<u64> {
        self.played_ms.get()
    }
    fn new(game: &Path) -> Check<Self> {
        worlds::real_dir(game)?;
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce).map_err(|_| UNAVAILABLE)?;
        let fragment = format!(".redtick-quick-{}", lab::hex(&nonce));
        let dir = game.join(&fragment);
        fs::create_dir(&dir).map_err(|_| UNAVAILABLE)?;
        worlds::real_dir(&dir)?;
        Ok(Self {
            dir,
            relative: format!("{fragment}/{LOG}"),
            played_ms: Cell::new(None),
        })
    }
    fn read(&self, start: SystemTime, end: SystemTime, online: bool) -> Option<Recent> {
        worlds::real_dir(&self.dir).ok()?;
        let input = worlds::source(&self.dir.join(LOG)).ok()?;
        let meta = input.metadata().ok()?;
        if meta.len() > CAP
            || meta.created().ok()? < start
            || meta.modified().ok()? < start
            || meta.modified().ok()? > end
        {
            return None;
        }
        let mut raw = Vec::new();
        input.take(CAP + 1).read_to_end(&mut raw).ok()?;
        if raw.len() as u64 != meta.len() {
            return None;
        }
        let (entry, time) = parse(&raw, start, end, online)?;
        if let Recent::World(key) = &entry {
            if !worlds::world_exists(self.dir.parent()?, key) {
                return None;
            }
        }
        self.played_ms.set(Some(time));
        Some(entry)
    }
}
impl Drop for Record {
    fn drop(&mut self) {
        // Delete only the file generated for this one invocation. No recursive
        // cleanup and no fallback to a different game directory or old log.
        if worlds::real_dir(&self.dir).is_err() {
            return;
        }
        let log = self.dir.join(LOG);
        if worlds::single_file(&log) {
            let _ = fs::remove_file(log);
        }
        let _ = fs::remove_dir(&self.dir);
    }
}

// 26.x uses one flattened QuickPlayEntry with a Java-escaped id. Accept the
// documented identifier alias too, and reject duplicates, Realms and mixed lists.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    #[serde(rename = "type")]
    category: String,
    #[serde(alias = "identifier")]
    id: String,
    name: String,
    port: Option<u16>,
    gamemode: String,
    last_played_time: String,
}
fn parse(raw: &[u8], start: SystemTime, end: SystemTime, online: bool) -> Option<(Recent, u64)> {
    let [entry]: [Entry; 1] = serde_json::from_slice(raw).ok()?;
    if entry.name.is_empty()
        || !matches!(
            entry.gamemode.as_str(),
            "survival" | "creative" | "adventure" | "spectator"
        )
    {
        return None;
    }
    let time = OffsetDateTime::parse(&entry.last_played_time, &Rfc3339)
        .ok()?
        .unix_timestamp_nanos();
    let nanos = |t: SystemTime| {
        t.duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_nanos() as i128)
    };
    if time < nanos(start)? || time > nanos(end)? {
        return None;
    }
    let key = if entry.id.contains('\\') {
        serde_json::from_str::<String>(&format!("\"{}\"", entry.id)).ok()?
    } else {
        entry.id
    };
    let played = u64::try_from(time / 1_000_000).ok()?;
    match entry.category.as_str() {
        "singleplayer"
            if entry.port.is_none()
                && !key.is_empty()
                && !key.contains(['/', '\\', ':'])
                && !key.chars().any(char::is_control) =>
        {
            Some((Recent::World(key), played))
        }
        "multiplayer" if online => {
            let address = if let Some(port) = entry.port {
                format!("{key}:{port}")
            } else {
                key
            };
            server::address(&address).ok()?;
            Some((Recent::Server(address), played))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{io::Write, time::Duration};

    fn fixture() -> PathBuf {
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).unwrap();
        let game = std::env::temp_dir().join(format!("rt-quick-{}", lab::hex(&nonce)));
        fs::create_dir(&game).unwrap();
        game
    }
    fn add_world(game: &Path, name: &str) {
        let dir = game.join("saves").join(name);
        fs::create_dir_all(&dir).unwrap();
        let mut gzip = flate2::write::GzEncoder::new(
            fs::File::create_new(dir.join("level.dat")).unwrap(),
            flate2::Compression::fast(),
        );
        gzip.write_all(b"\x0a\0\0\x0a\0\x04Data\x08\0\x09LevelName\0\x04Demo\x03\0\x0bDataVersion\0\0\x13\x27\x0a\0\x07Version\x08\0\x04Name\0\x0426.2\0\0\0").unwrap();
        gzip.finish().unwrap();
    }
    fn support() -> Check<QuickSupport> {
        Ok(QuickSupport {
            singleplayer: true,
            multiplayer: true,
            data_version: 4903,
            protocol: None,
        })
    }
    fn entry(kind: &str, id: &str) -> serde_json::Value {
        json!({
            "type":kind,"id":id,"name":"Example","gamemode":"survival",
            "lastPlayedTime":"1970-01-01T00:16:40.500Z"
        })
    }

    #[test]
    fn menu_does_not_commit_a_selection_or_fabricate_play() {
        let game = fixture();
        assert!(worlds::targets(&game, "26.2", None).unwrap().is_empty());
        assert_eq!(fs::read_dir(&game).unwrap().count(), 0);
        let mut args = vec![];
        assert!(Target::Menu
            .attach(&mut args, &game, "26.2", Err(UNSUPPORTED))
            .unwrap()
            .is_none());
        assert!(args.is_empty());
        assert!(Target::World("missing")
            .attach(&mut args, &game, "26.2", support())
            .is_err());
        assert!(Target::World("missing")
            .attach(&mut args, &game, "26.2", Err(UNSUPPORTED))
            .is_err());
        assert!(Target::request(None, Some("example.invalid"), false).is_err());
        assert!(Target::request(Some("Demo"), Some("example.invalid"), true).is_err());
        let rec = Target::Menu
            .attach(&mut args, &game, "26.2", support())
            .unwrap()
            .unwrap();
        assert_eq!(args.len(), 2);
        assert_eq!(args[0], "--quickPlayPath");
        assert_eq!(game.join(&args[1]), rec.dir.join(LOG));
        assert_eq!(
            Target::Menu.finish(Some(&rec), 0, false, UNIX_EPOCH, SystemTime::now()),
            (None, None)
        );
        drop(rec);
        assert_eq!(fs::read_dir(&game).unwrap().count(), 0);
        fs::remove_dir(game).unwrap();
    }

    #[test]
    fn validates_world_ids_versions_and_read_only_icons() {
        let game = fixture();
        for name in ["演示 世界", "--server", "@args"] {
            add_world(&game, name)
        }
        let dir = game.join("saves/演示 世界");
        let mut png = Vec::new();
        png::Encoder::new(&mut png, 64, 64)
            .write_header()
            .unwrap()
            .write_image_data(&[1u8; 4096])
            .unwrap();
        fs::write(dir.join("icon.png"), &png).unwrap();
        let items =
            serde_json::to_value(worlds::targets(&game, "26.2", Some(4903)).unwrap()).unwrap();
        let world = items
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["folder"] == "演示 世界")
            .unwrap();
        assert_eq!(world["name"], "Demo");
        assert!(world["icon"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        assert!(world["reason"].is_null());
        assert_eq!(fs::read(dir.join("icon.png")).unwrap(), png);
        for folder in [
            "--server",
            "@args",
            "..",
            "../演示 世界",
            "Demo",
            "演示 世界/",
        ] {
            assert!(worlds::direct_world(&game, folder, "26.2", Some(4903)).is_err())
        }
        assert!(worlds::direct_world(&game, "演示 世界", "26.3", Some(4904)).is_err());
        let mut args = vec!["--disableMultiplayer".into()];
        let rec = Target::World("演示 世界")
            .attach(&mut args, &game, "26.2", support())
            .unwrap()
            .unwrap();
        assert_eq!(&args[3..], ["--quickPlaySingleplayer", "演示 世界"]);
        assert!(!args.iter().any(|s| s == "--quickPlayMultiplayer"));
        drop(rec);
        fs::remove_dir_all(game).unwrap();
    }

    #[test]
    fn session_identity_and_time_window_are_required() {
        let start = UNIX_EPOCH + Duration::from_secs(1000);
        let end = start + Duration::from_secs(1);
        let world = entry("singleplayer", r"\u7EA2\u77F3");
        let server = entry("multiplayer", "example.invalid:25565");
        let data = json!([world]).to_string();
        assert_eq!(
            parse(data.as_bytes(), start, end, false),
            Some((Recent::World("红石".into()), 1_000_500))
        );
        assert_eq!(parse(data.as_bytes(), end, end, false), None);
        assert_eq!(parse(data.as_bytes(), start, start, false), None);
        for value in [
            json!([server]),
            json!([world, world]),
            json!([entry("realms", "3")]),
            json!([entry("singleplayer", "../bad")]),
            world.clone(),
            json!([]),
        ] {
            assert_eq!(parse(value.to_string().as_bytes(), start, end, false), None)
        }
        let (actual, played) =
            parse(json!([server]).to_string().as_bytes(), start, end, true).unwrap();
        assert_eq!(played, 1_000_500);
        assert_eq!(
            serde_json::to_value(&actual).unwrap(),
            json!({"kind":"server","key":"example.invalid:25565"})
        );
        assert!(same_address("example.invalid", "EXAMPLE.INVALID:25565"));
        assert!(!same_address("example.invalid", "example.invalid:1234"));
    }

    #[test]
    fn latest_actual_world_only_after_clean_exit_of_this_run() {
        let game = fixture();
        add_world(&game, "Chosen");
        add_world(&game, "Other");
        let rec = Record::new(&game).unwrap();
        let old = Record::new(&game).unwrap();
        let target = Target::World("Chosen");
        let start = SystemTime::now() - Duration::from_secs(10);
        let utc = OffsetDateTime::now_utc();
        let time = format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            utc.year(),
            utc.month() as u8,
            utc.day(),
            utc.hour(),
            utc.minute(),
            utc.second()
        );
        let mut data = entry("singleplayer", "Other");
        data["lastPlayedTime"] = json!(time);
        let raw = json!([data]).to_string();
        fs::write(old.dir.join(LOG), &raw).unwrap();
        let end = SystemTime::now() + Duration::from_secs(2);
        let finish = |target: Target, code| target.finish(Some(&rec), code, false, start, end);
        assert_eq!(finish(target, 0), (None, Some(NO_ENTRY)));
        assert_eq!(rec.played_ms(), None);
        fs::write(rec.dir.join(LOG), &raw).unwrap();
        assert!(finish(target, 1).0.is_none());
        assert_eq!(rec.played_ms(), None);
        assert_eq!(
            finish(target, 0),
            (Some(Recent::World("Other".into())), Some(DIFFERENT))
        );
        assert_eq!(rec.played_ms(), Some(utc.unix_timestamp() as u64 * 1000));
        assert_eq!(
            finish(Target::Menu, 0),
            (Some(Recent::World("Other".into())), None)
        );
        fs::remove_file(game.join("saves/Other/level.dat")).unwrap();
        assert_eq!(finish(Target::Menu, 0), (None, None));
        assert_eq!(rec.played_ms(), None);
        drop(rec);
        drop(old);
        fs::remove_dir_all(game).unwrap();
    }
}
