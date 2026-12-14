//! Local single player and authenticated sessions are separate, explicit requests.
//! A login failure never causes a local launch.
use crate::{
    assets, auth, lab, library::regular, performance::memory_budget, profiles, server, worlds,
};
#[path = "quickplay.rs"]
mod quickplay;
pub mod stats;
use serde::Serialize;
use std::{
    fs,
    io::Write,
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{Foundation::DuplicateHandle, System::Threading::GetCurrentProcess};
type Check<T> = Result<T, &'static str>;
const BRIDGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/RedTickBootstrap.class"));
const IO: &str = "独立游戏进程异常，请检查 Java 和安装文件。";
const LINKS: &str = "实例中存在链接或无法安全读取的文件，已停止启动。";
static BUSY: AtomicBool = AtomicBool::new(false);
static PHASE: Mutex<&'static str> = Mutex::new("idle");
fn phase(value: &'static str) {
    *PHASE.lock().unwrap_or_else(|e| e.into_inner()) = value;
}
#[tauri::command]
pub fn launch_status() -> (&'static str, usize, usize) {
    let current = *PHASE.lock().unwrap_or_else(|e| e.into_inner());
    let (done, total) = assets::verification_progress();
    (current, done, total)
}
pub fn busy() -> bool {
    BUSY.load(Ordering::Acquire)
}
struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        phase("idle");
        BUSY.store(false, Ordering::Release);
    }
}
#[derive(Serialize)]
pub struct Exit {
    code: i32,
    seconds: u64,
    preparation_ms: u128,
    recent: Option<quickplay::Recent>,
    played_ms: Option<u64>,
    warning: Option<String>,
    backup: Option<String>,
}

#[derive(Serialize)]
pub struct PlayTargets {
    worlds: Vec<worlds::Target>,
    needs_install: bool,
    singleplayer: bool,
    multiplayer: bool,
    protocol: Option<u32>,
    reason: Option<&'static str>,
}

fn existing_game(root: &Path, profile: &profiles::Instance) -> Check<PathBuf> {
    // The ID came from the validated catalogue. Viewing a list or launching
    // a missing target must never silently provision another game directory.
    let game = root.join("instances").join(&profile.id).join("game");
    worlds::real_dir(&game).map_err(|_| "当前实例的独立目录不可用，未新建或替换游戏目录。")?;
    Ok(game)
}

#[tauri::command]
pub async fn play_targets(id: String) -> Check<PlayTargets> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = assets::existing_lab_root()?;
        let profile = profiles::selected(&root, &id)?;
        let game = existing_game(&root, &profile)?;
        let support = lab::quick_support(&root, &profile);
        Ok(PlayTargets {
            needs_install: crate::versions::needs_install(&root, &profile.version),
            worlds: worlds::targets(
                &game,
                &profile.version,
                support.ok().map(|s| s.data_version),
            )?,
            singleplayer: support.is_ok_and(|s| s.singleplayer),
            multiplayer: support.is_ok_and(|s| s.multiplayer),
            protocol: support.ok().and_then(|s| s.protocol),
            reason: support.err(),
        })
    })
    .await
    .map_err(|_| IO)?
}

fn check_tree(path: &Path, depth: u8) -> Check<()> {
    if depth > 64 || !regular(path, true) {
        return Err(LINKS);
    }
    for e in fs::read_dir(path).map_err(|_| LINKS)? {
        let path = e.map_err(|_| LINKS)?.path();
        if regular(&path, true) {
            check_tree(&path, depth + 1)?;
        } else if !crate::worlds::single_file(&path) {
            return Err(LINKS);
        }
    }
    Ok(())
}
fn bridge(args: &mut Vec<String>, work: &Path) -> Check<()> {
    let pos = args.iter().position(|s| s == "-cp").ok_or(IO)? + 1;
    if args.iter().any(|v| {
        matches!(
            v.as_str(),
            "--dry-run" | "--accessToken" | "--username" | "--uuid"
        )
    }) {
        return Err(IO);
    }
    let main = args
        .iter()
        .position(|s| {
            matches!(
                s.as_str(),
                "net.minecraft.client.main.Main"
                    | "net.fabricmc.loader.impl.launch.knot.KnotClient"
                    | "cpw.mods.bootstraplauncher.BootstrapLauncher"
            )
        })
        .ok_or(IO)?;
    if main <= pos {
        return Err(IO);
    }
    let dir = work
        .to_str()
        .filter(|s| !s.contains([';', '"', '\r', '\n']))
        .ok_or(IO)?;
    let path = work.join("RedTickBootstrap.class");
    fs::File::create_new(&path)
        .and_then(|mut f| f.write_all(BRIDGE))
        .map_err(|_| IO)?;
    args[pos] = format!("{dir};{}", args[pos]);
    args.insert(main, "RedTickBootstrap".to_string());
    Ok(())
}

enum Play {
    Online {
        join: Option<String>,
        player: String,
    },
    Local {
        name: String,
    },
}

impl Play {
    fn validate(&self) -> Check<()> {
        match self {
            Play::Local { name } => {
                if !(3..=16).contains(&name.len())
                    || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                {
                    return Err("离线角色名用 3 至 16 个英文字母、数字或下划线。");
                }
            }
            Play::Online {
                join: Some(address),
                ..
            } => {
                server::address(address)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn configure(&self, args: &mut Vec<String>, work: &Path) -> Check<Option<auth::Session>> {
        self.validate()?;
        if args.iter().any(|s| {
            s.starts_with("--quickPlay")
                || matches!(
                    s.as_str(),
                    "--server"
                        | "--port"
                        | "--accessToken"
                        | "--username"
                        | "--uuid"
                        | "--clientId"
                        | "--xuid"
                        | "--dry-run"
                        | "RedTickBootstrap"
                )
        }) {
            return Err(IO);
        }
        match self {
            Self::Local { name } => {
                // The client derives its local player ID from the name. Supply no
                // Microsoft identity, token, server address or online session.
                args.extend(
                    [
                        "--username",
                        name,
                        "--disableMultiplayer",
                        "--accessToken",
                        "",
                    ]
                    .map(String::from),
                );
                Ok(None)
            }
            Self::Online { player, .. } => {
                let session = auth::active_for(player)?;
                bridge(args, work)?;
                if args.windows(2).any(|pair| {
                    pair[0] == "--version"
                        && !pair[1].starts_with("26.")
                        && crate::versions::supported(&pair[1])
                }) {
                    args.extend(["--userType".into(), "msa".into()]);
                }
                args.extend(
                    [
                        "--username",
                        &session.username,
                        "--uuid",
                        &session.uuid,
                        "--clientId",
                        session.client,
                        "--xuid",
                        &session.xuid,
                    ]
                    .map(String::from),
                );
                Ok(Some(session))
            }
        }
    }
}

// Only clean the fresh private scratch tree. Never recurse into game files.
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        if check_tree(&self.0, 0).is_ok() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

// Both launch modes use these client flags. Never edit the game's options.txt.
fn append_display_args(args: &mut Vec<String>, v: &profiles::Instance) {
    if v.fullscreen {
        args.push("--fullscreen".into());
    } else if let Some([w, h]) = v.window {
        args.extend([
            "--width".into(),
            w.to_string(),
            "--height".into(),
            h.to_string(),
        ]);
    }
}

// The launcher can disappear while Java continues playing. Keep the same
// file object (and its share-deny-write mode) alive in the child without
// granting file access or passing handles on to Java's children.
fn retain_lease(lock: &fs::File, child: &Child) -> bool {
    let mut remote = std::ptr::null_mut();
    // SAFETY: the borrowed handles live through this call. 'remote' is a
    // handle in the child only. Windows closes it when that process exits.
    unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            lock.as_raw_handle(),
            child.as_raw_handle(),
            &mut remote,
            0,
            0,
            0,
        ) != 0
    }
}

// The marker only spans spawning and handing off the lease. If handoff
// fails, retain it until we have actually observed this game's exit.
fn spawn_guarded(cmd: &mut Command, game: &Path, lock: &fs::File) -> Check<(Child, bool)> {
    let marker = game.join(profiles::STARTING);
    let file = fs::File::create_new(&marker)
        .map_err(|_| "无法保护此次启动，请检查实例目录权限、磁盘空间和文件占用。")?;
    let result = file.sync_all().and_then(|_| cmd.spawn());
    drop(file);
    let child = match result {
        Ok(child) => child,
        Err(_) => {
            clear_marker(game)?;
            return Err(IO);
        }
    };
    let pending = !retain_lease(lock, &child) || clear_marker(game).is_err();
    Ok((child, pending))
}

fn clear_marker(game: &Path) -> Check<()> {
    let path = game.join(profiles::STARTING);
    if !worlds::single_file(&path) {
        return Err(profiles::START_INTERRUPTED);
    }
    fs::remove_file(path).map_err(|_| profiles::START_INTERRUPTED)
}

fn launch(
    id: &str,
    mode: Play,
    world: Option<&str>,
    minimize: bool,
    window: tauri::WebviewWindow,
) -> Check<Exit> {
    let start = Instant::now();
    phase("instance");
    mode.validate()?;
    let online = matches!(mode, Play::Online { .. });
    let join = match &mode {
        Play::Online { join, player } => {
            auth::active_for(player)?;
            join.as_deref()
        }
        Play::Local { .. } => None,
    };
    let target = quickplay::Target::request(world, join, online)?;
    let root = assets::existing_lab_root()?;
    let v = profiles::selected(&root, id)?;
    let game = existing_game(&root, &v)?;
    let lease = profiles::lease(&game)?;
    let v = profiles::selected(&root, id)?;
    check_tree(&game, 0)?;
    crate::market::verify_enabled(&game)?;
    phase("java");
    let java = crate::runtime::resolve(&root, crate::versions::required(&v.version)?, v.java)?;
    let heap = memory_budget()
        .map_err(|_| IO)?
        .heap(v.mode)
        .ok_or("当前可用内存不足，请先关闭部分应用。")?
        .min(v.limit.unwrap_or(u64::MAX));
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| IO)?
        .as_nanos();
    let work = game.parent().ok_or(IO)?.join(format!("run-{stamp}"));
    phase("files");
    let (mut args, support) = lab::prepare_launch(&root, &v, &work, &game, heap)?;
    phase("starting");
    fs::create_dir(&work).map_err(|_| IO)?;
    let _scratch = Scratch(work.clone());
    lab::prepare_natives(&root, &v.version, &work)?;
    let session = mode.configure(&mut args, &work)?;
    let record = target.attach(&mut args, &game, &v.version, support)?;
    append_display_args(&mut args, &v);
    let started = SystemTime::now();
    let mut cmd = Command::new(java);
    cmd.args(args)
        .current_dir(&game)
        .creation_flags(0x08000000)
        .env_clear()
        .env("SystemRoot", std::env::var_os("SystemRoot").ok_or(IO)?)
        .env("TMP", &work)
        .env("TEMP", &work)
        .env("USERPROFILE", &work)
        .env("LOCALAPPDATA", &work)
        .env("APPDATA", &work)
        .stdin(if session.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let (mut child, pending) = spawn_guarded(&mut cmd, &game, &lease)?;
    let clock = Instant::now();
    let spawned = SystemTime::now();
    let preparation_ms = start.elapsed().as_millis();
    let sent = session.as_ref().is_none_or(|s| {
        child
            .stdin
            .take()
            .is_some_and(|mut pipe| writeln!(pipe, "{}", s.access).is_ok())
    });
    drop(session);
    if !sent {
        child.wait().map_err(|_| IO)?;
        if pending {
            clear_marker(&game)?;
        }
        return Err(IO);
    }
    phase("running");
    if minimize {
        let _ = window.minimize();
    }
    let status = child.wait();
    let ended = SystemTime::now();
    let elapsed = clock.elapsed();
    if minimize {
        let _ = window.unminimize();
    }
    let code = status.map_err(|_| IO)?.code().unwrap_or(-1);
    let (recent, warning) = target.finish(record.as_ref(), code, online, started, ended);
    let played_ms = record.as_ref().and_then(quickplay::Record::played_ms);
    let warning = if pending {
        clear_marker(&game)?;
        Some("本次启动使用临时文件保护实例，游戏已退出。请检查目录权限和占用。")
    } else {
        warning
    };
    // Java has terminated, but the parent still holds this instance's lease.
    // Keep launch status busy until the final snapshot has been verified.
    let confirmed_world = match &recent {
        Some(quickplay::Recent::World(folder)) => Some(folder.as_str()),
        _ => None,
    };
    let backup = worlds::history::after_exit(&game, code, started, ended, confirmed_world, || {
        phase("backup")
    });
    // A stats write cannot invalidate a completed launch or suppress a backup warning.
    let recorded = stats::record(stats::Observation {
        id,
        spawned,
        elapsed,
        preparation_ms,
        failed: code != 0,
        played_ms,
        world: confirmed_world,
    });
    let warning = match (warning, recorded.err()) {
        (Some(a), Some(b)) => Some(format!("{a} {b}")),
        (a, b) => a.or(b).map(str::to_string),
    };
    Ok(Exit {
        code,
        seconds: elapsed.as_secs(),
        preparation_ms,
        recent,
        played_ms,
        warning,
        backup,
    })
}
#[tauri::command]
pub async fn play(
    id: String,
    player: String,
    join: Option<String>,
    world: Option<String>,
    minimize: bool,
    window: tauri::WebviewWindow,
) -> Check<Exit> {
    run(id, Play::Online { join, player }, world, minimize, window).await
}
#[tauri::command]
pub async fn play_local(
    id: String,
    name: String,
    world: Option<String>,
    minimize: bool,
    window: tauri::WebviewWindow,
) -> Check<Exit> {
    run(id, Play::Local { name }, world, minimize, window).await
}
async fn run(
    id: String,
    mode: Play,
    world: Option<String>,
    minimize: bool,
    window: tauri::WebviewWindow,
) -> Check<Exit> {
    if BUSY.swap(true, Ordering::AcqRel) {
        return Err("已有游戏进程。");
    }
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _reset = Reset;
        crate::journal::event("INFO GAME_LAUNCH");
        let started = SystemTime::now();
        let result = launch(&id, mode, world.as_deref(), minimize, window);
        crate::diagnostic::remember(
            &id,
            started,
            result.as_ref().map(|r| r.code).map_err(|e| *e),
        );
        result
    })
    .await
    .unwrap_or(Err(IO));
    crate::journal::event(match &result {
        Ok(exit) if exit.code != 0 => "ERROR GAME_EXIT",
        Ok(exit) if exit.warning.is_some() => "WARN GAME_EXIT",
        Ok(_) => "INFO GAME_EXIT",
        Err(_) => "ERROR GAME_LAUNCH",
    });
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn child_lease_survives_launcher_exit() {
        // Use two isolated test processes. The first drops out without
        // unwinding, while the second simulates a game left running.
        use std::{env, thread, time::Duration};
        let child_cmd = |root: &Path, role: &str| {
            let mut cmd = Command::new(env::current_exe().unwrap());
            cmd.current_dir(root)
                .args(["--exact", "game::tests::child_lease_survives_launcher_exit"])
                .env("REDTICK_LEASE_TEST", role)
                .creation_flags(0x08000000)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            cmd
        };
        if let Ok(role) = env::var("REDTICK_LEASE_TEST") {
            let root = env::current_dir().unwrap();
            assert_eq!(root.parent(), Some(env::temp_dir().as_path()));
            assert!(root
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("rt-game-lock-"));
            if role == "launcher" {
                let lease = profiles::lease(&root).unwrap();
                let (_child, pending) =
                    spawn_guarded(&mut child_cmd(&root, "game"), &root, &lease).unwrap();
                assert!(!pending);
                std::process::exit(77);
            }
            assert_eq!(role, "game");
            let start = Instant::now();
            while !root.join("stop").exists() && start.elapsed() < Duration::from_secs(10) {
                thread::sleep(Duration::from_millis(25));
            }
            return;
        }
        let root = env::temp_dir().join(format!("rt-game-lock-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let status = child_cmd(&root, "launcher").status().unwrap();
        assert_eq!(status.code(), Some(77));
        assert!(!root.join(profiles::STARTING).exists());
        assert!(profiles::lease(&root).is_err());
        fs::write(root.join("stop"), b"").unwrap();
        let start = Instant::now();
        while profiles::lease(&root).is_err() {
            assert!(start.elapsed() < Duration::from_secs(12));
            thread::sleep(Duration::from_millis(25));
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_spawn_releases_marker_but_unknown_start_stays_blocked() {
        let root = std::env::temp_dir().join(format!("rt-marker-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let lock = profiles::lease(&root).unwrap();
        let mut cmd = Command::new(root.join("missing-java.exe"));
        assert!(spawn_guarded(&mut cmd, &root, &lock).is_err());
        drop(lock);
        drop(profiles::lease(&root).unwrap());
        let marker = root.join(profiles::STARTING);
        fs::write(&marker, b"keep").unwrap();
        assert_eq!(
            profiles::lease(&root).unwrap_err(),
            profiles::START_INTERRUPTED
        );
        assert_eq!(fs::read(&marker).unwrap(), b"keep");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fullscreen_client_flag_never_combines_with_window_dimensions() {
        let mut profile: profiles::Instance = serde_json::from_value(serde_json::json!({
            "id": "0000000000000001", "name": "测试", "loader": "vanilla",
            "mode": "balanced", "color": 0, "limit": null
        }))
        .unwrap();
        let base = [lab::MAIN, "--quickPlaySingleplayer", "fixture"].map(String::from);
        let mut args = base.to_vec();
        append_display_args(&mut args, &profile);
        assert_eq!(args, base);
        profile.window = Some([1280, 720]);
        append_display_args(&mut args, &profile);
        assert_eq!(&args[base.len()..], ["--width", "1280", "--height", "720"]);
        profile.window = None;
        profile.fullscreen = true;
        let mut args = base.to_vec();
        append_display_args(&mut args, &profile);
        assert_eq!(&args[..base.len()], &base);
        assert_eq!(&args[base.len()..], ["--fullscreen"]);
    }

    #[test]
    fn local_role_never_selects_an_account_or_server() {
        for name in ["abc", "Player_02", "abc1234567890123"] {
            let mode = Play::Local { name: name.into() };
            let mut args = vec![lab::MAIN.to_owned()];
            assert!(mode.configure(&mut args, Path::new(".")).unwrap().is_none());
            assert_eq!(
                args,
                [
                    lab::MAIN,
                    "--username",
                    name,
                    "--disableMultiplayer",
                    "--accessToken",
                    ""
                ]
            );
            for bad in [
                "--quickPlayMultiplayer",
                "--quickPlayRealms",
                "--server",
                "--xuid",
                "--accessToken",
                "--uuid",
                "RedTickBootstrap",
            ] {
                let mut args = vec![lab::MAIN.into(), bad.to_owned()];
                assert!(mode.configure(&mut args, Path::new(".")).is_err());
            }
        }
    }
    #[test]
    fn rejects_ambiguous_names_and_never_downgrades_online_play() {
        for name in [
            "",
            "ab",
            "abc12345678901234",
            "姓名",
            "abc xyz",
            "../saves",
            "--demo",
            "@args",
            "abc\n",
        ] {
            assert!(Play::Local { name: name.into() }.validate().is_err());
        }
        let mut args = vec![lab::MAIN.to_owned()];
        assert!(Play::Online {
            join: None,
            player: "Sample".into()
        }
        .configure(&mut args, Path::new("."))
        .is_err());
        assert_eq!(args, [lab::MAIN]);
    }
    #[test]
    fn rejects_unrecognized_entry_and_command_line_secrets() {
        let mut a = vec!["-cp".into(), "classpath".into(), "other.Main".into()];
        assert!(bridge(&mut a, Path::new(".")).is_err());
        a[2] = "net.minecraft.client.main.Main".into();
        a.push("--accessToken".into());
        assert!(bridge(&mut a, Path::new(".")).is_err());
    }
    #[test]
    #[ignore = "Requires the isolated RedTick JRE and pinned original game files"]
    fn bridge_stops_before_main_when_pipe_is_empty() {
        let tools = crate::test_tools();
        let java = lab::verify_java(&tools.join("redtick-jre")).unwrap();
        let root = std::env::temp_dir().join(format!("rt-bridge-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let v = profiles::selected(&root, "0000000000000001").unwrap();
        let mut args =
            lab::launch_args(&tools.join("redtick-lab"), &v, &root, &root, 2048).unwrap();
        bridge(&mut args, &root).unwrap();
        let output = Command::new(java)
            .args(&args)
            .current_dir(&root)
            .env_clear()
            .env("SystemRoot", std::env::var_os("SystemRoot").unwrap())
            .env("TMP", &root)
            .env("TEMP", &root)
            .env("USERPROFILE", &root)
            .env("LOCALAPPDATA", &root)
            .env("APPDATA", &root)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(!output.status.success());
        let msg = String::from_utf8_lossy(&output.stderr);
        assert!(msg.contains("Missing session"), "{msg}");
        assert!(!root.join("logs").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
