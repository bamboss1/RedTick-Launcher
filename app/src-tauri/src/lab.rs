//! A version-pinned, independent Java preflight. No path or arbitrary
//! command-line arguments are accepted through IPC or from imported profiles.
use crate::{
    library::regular,
    performance::{memory_budget, Mode},
    profiles::{self, Instance, Loader},
};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const CLASSPATH: &str = "ca387f03cad499fb19162af51869f7691c11aed613660f5031f819fafcecfb4d";
pub(crate) const MAIN: &str = "net.minecraft.client.main.Main";
const FILES: &str = "独立游戏文件缺失或校验失败。请重新校验并修复此版本。";
const RUNTIME: &str =
    "独立 Java 尚未安装或校验失败。请前往设置 → 下载与网络 → 校验与修复，检查 Java 和游戏文件。";
static RUNNING: AtomicBool = AtomicBool::new(false);
type Check<T> = Result<T, &'static str>;

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(result, "{b:02x}");
    }
    result
}

#[derive(Serialize, Debug)]
pub struct Report {
    loader: Loader,
    libraries: usize,
    heap: u64,
    verification_ms: u128,
    java_ms: u128,
    exit_code: i32,
    mode: Mode,
}

fn digest(path: &Path, size: Option<u64>, buf: &mut [u8]) -> Check<String> {
    let expected = size.ok_or(FILES)?;
    let mut file = crate::worlds::source(path)
        .map_err(|_| FILES)?
        .take(expected.checked_add(1).ok_or(FILES)?);
    let mut hash = Sha256::new();
    loop {
        let n = file.read(buf).map_err(|_| FILES)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    if file.limit() != 1 {
        return Err(FILES);
    }
    Ok(hex(&hash.finalize()))
}

#[cfg(test)]
pub(crate) fn verify_java(jre: &Path) -> Check<PathBuf> {
    crate::runtime::verify_major(jre, 25)
}

// Only used with the Windows x64 rule subset of pinned Mojang descriptors.
pub(crate) fn enabled(value: &Value) -> Check<bool> {
    let Some(rules) = value.get("rules") else {
        return Ok(true);
    };
    let mut result = false;
    for rule in rules.as_array().ok_or(FILES)? {
        if let Some(features) = rule.get("features") {
            if !features
                .as_object()
                .ok_or(FILES)?
                .values()
                .all(|v| v == false)
            {
                continue;
            }
        }
        if let Some(os) = rule.get("os") {
            if os.get("name").is_some_and(|n| n != "windows")
                || os
                    .get("arch")
                    .is_some_and(|a| a != "x86_64" && a != "amd64")
            {
                continue;
            }
            if os.get("version").is_some_and(|v| v != r"^10\.") || os.get("versionRange").is_some()
            {
                return Err(FILES);
            }
        }
        result = match rule["action"].as_str() {
            Some("allow") => true,
            Some("disallow") => false,
            _ => return Err(FILES),
        };
    }
    Ok(result)
}

fn arguments(items: &Value) -> Check<Vec<String>> {
    let mut out = Vec::new();
    for item in items.as_array().ok_or(FILES)? {
        if !enabled(item)? {
            continue;
        }
        let v = item.get("value").unwrap_or(item);
        if let Some(values) = v.as_array() {
            for part in values {
                out.push(part.as_str().ok_or(FILES)?.to_owned());
            }
        } else {
            out.push(v.as_str().ok_or(FILES)?.to_owned());
        }
    }
    Ok(out)
}

#[derive(Copy, Clone, Debug)]
pub(crate) struct QuickSupport {
    pub singleplayer: bool,
    pub multiplayer: bool,
    pub data_version: u32,
    pub protocol: Option<u32>,
}
const QUICK: &str = "当前客户端不支持已验证的直达参数，请普通启动。";

// Only enable features whose rule and value exactly match the contract. A
// different placeholder, extra switch or ambiguous feature is never evaluated.
fn declared(items: &Value, feature: &str, arg: &str) -> bool {
    let Some(list) = items.as_array() else {
        return false;
    };
    let placeholder = ["$", "{", arg, "}"].concat();
    let expected = serde_json::json!({
        "rules":[{"action":"allow","features":{(feature):true}}],
        "value":[format!("--{arg}"),placeholder]
    });
    let mut related = list.iter().filter(|entry| {
        entry["rules"].as_array().is_some_and(|rules| {
            rules
                .iter()
                .any(|rule| rule["features"].get(feature).is_some())
        }) || entry["value"].get(0) == Some(&expected["value"][0])
    });
    related.next() == Some(&expected) && related.next().is_none()
}

// Read-only UI capability probe. The process path separately verifies every
// Java file, JAR and resource and rechecks these capabilities before spawn.
pub(crate) fn quick_support(root: &Path, v: &Instance) -> Check<QuickSupport> {
    let plan = crate::versions::plan(root, &v.version)?;
    quick_from_plan(root, v, &plan, None)
}

// The UI does its own checks. Launch borrows only files just verified for
// this call. No cache of previously trusted files survives across launches.
fn quick_from_plan(
    root: &Path,
    v: &Instance,
    plan: &crate::versions::Plan,
    verified_loader: Option<&[PathBuf]>,
) -> Check<QuickSupport> {
    use crate::worlds::{real_dir, single_file, source};
    let args = &plan.json["arguments"]["game"];
    if !declared(args, "has_quick_plays_support", "quickPlayPath") {
        return Err(QUICK);
    }
    let singleplayer = declared(args, "is_quick_play_singleplayer", "quickPlaySingleplayer");
    let multiplayer = declared(args, "is_quick_play_multiplayer", "quickPlayMultiplayer");
    if !singleplayer && !multiplayer {
        return Err(QUICK);
    }
    if matches!(v.loader, Loader::Forge | Loader::NeoForge) {
        return Err(QUICK);
    }
    let expected = crate::versions::required(&v.version)?;
    if v.java.is_some_and(|n| n != expected) || !crate::runtime::present(root, expected) {
        return Err(RUNTIME);
    }
    real_dir(&root.join("assets/indexes")).map_err(|_| FILES)?;
    real_dir(&root.join("assets/objects")).map_err(|_| FILES)?;
    if !single_file(&plan.index.file)
        || plan.jars.iter().any(|jar| {
            !regular(&jar.file, false)
                || fs::metadata(&jar.file)
                    .map(|m| Some(m.len()) != jar.size)
                    .unwrap_or(true)
        })
    {
        return Err(FILES);
    }
    if let Some(version) = v.loader.version() {
        let checked;
        let jars = if let Some(files) = verified_loader {
            files
        } else {
            checked = crate::assets::fabric_files(root, version)?;
            &checked
        };
        if !jars.iter().any(|file| {
            source(file)
                .ok()
                .and_then(|f| zip::ZipArchive::new(f).ok())
                .is_some_and(|mut archive| {
                    archive
                        .by_name("net/fabricmc/loader/impl/launch/knot/KnotClient.class")
                        .is_ok()
                })
        }) {
            return Err(QUICK);
        }
    }
    let client = &plan.jars.last().ok_or(FILES)?.file;
    let mut archive = zip::ZipArchive::new(source(client)?).map_err(|_| FILES)?;
    for class in [
        "net/minecraft/client/main/Main.class",
        "net/minecraft/client/quickplay/QuickPlay.class",
        "net/minecraft/client/quickplay/QuickPlayLog.class",
    ] {
        if archive.by_name(class).is_err() {
            return Err(QUICK);
        }
    }
    let mut bytes = Vec::new();
    archive
        .by_name("version.json")
        .map_err(|_| QUICK)?
        .take(32769)
        .read_to_end(&mut bytes)
        .map_err(|_| QUICK)?;
    if bytes.len() > 32768 {
        return Err(QUICK);
    }
    let meta: Value = serde_json::from_slice(&bytes).map_err(|_| QUICK)?;
    if meta["id"] != v.version || meta["java_version"] != expected {
        return Err(QUICK);
    }
    let data_version = meta["world_version"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or(QUICK)?;
    Ok(QuickSupport {
        singleplayer,
        multiplayer,
        data_version,
        protocol: meta["protocol_version"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0),
    })
}

struct Profile {
    version: String,
    kind: String,
    loader: Loader,
    jvm: Vec<String>,
    game: Vec<String>,
    classpath: String,
    custom: Option<crate::forge::Launch>,
    libraries: usize,
    index: String,
}

fn load(root: &Path, version: &str, verify_assets: bool) -> Check<Profile> {
    let plan = crate::versions::plan(root, version)?;
    load_from_plan(root, version, verify_assets, &plan)
}
fn load_from_plan(
    root: &Path,
    version: &str,
    verify_assets: bool,
    plan: &crate::versions::Plan,
) -> Check<Profile> {
    let json = &plan.json;
    // Libraries and objects are disjoint immutable inputs to this plan. Wait
    // for both checks, including on errors. No trust is cached across launches.
    let parts = if verify_assets && thread::available_parallelism().is_ok_and(|n| n.get() >= 4) {
        thread::scope(|scope| -> Check<_> {
            if let Ok(job) =
                thread::Builder::new().spawn_scoped(scope, || verified_jars(version, plan))
            {
                let resources = crate::assets::verify_resources(root, &plan.index);
                let jars = job.join().map_err(|_| FILES)??;
                resources?;
                return Ok(jars);
            }
            let jars = verified_jars(version, plan)?;
            crate::assets::verify_resources(root, &plan.index)?;
            Ok(jars)
        })?
    } else {
        let jars = verified_jars(version, plan)?;
        if verify_assets {
            crate::assets::verify_resources(root, &plan.index)?;
        }
        jars
    };
    let (jvm, game) = launch_template(json)?;
    Ok(Profile {
        version: version.to_owned(),
        kind: json["type"].as_str().ok_or(FILES)?.to_owned(),
        loader: Loader::Vanilla,
        jvm,
        game,
        libraries: parts.len().checked_sub(1).ok_or(FILES)?,
        classpath: parts.join(";"),
        index: json["assetIndex"]["id"].as_str().ok_or(FILES)?.to_owned(),
        custom: None,
    })
}

fn verified_jars(version: &str, plan: &crate::versions::Plan) -> Check<Vec<String>> {
    let mut parts = Vec::with_capacity(plan.jars.len());
    let mut hash = Sha256::new();
    let mut scratch = vec![0; if version == "26.2" { 128 * 1024 } else { 0 }];
    for jar in &plan.jars {
        if version == "26.2" {
            // Preserve the stronger aggregate SHA-256 fingerprint of the original version.
            hash.update(digest(&jar.file, jar.size, &mut scratch)?);
        } else if !crate::assets::cached(&jar.file, &jar.hash, jar.size) {
            return Err(FILES);
        }
        if plan.natives.contains(&jar.file) {
            continue;
        }
        parts.push(jar.file.to_str().ok_or(FILES)?.to_string());
    }
    if version == "26.2" && (hex(&hash.finalize()) != CLASSPATH || parts.len() != 89) {
        return Err(FILES);
    }
    Ok(parts)
}

fn launch_template(json: &Value) -> Check<(Vec<String>, Vec<String>)> {
    if let Some(template) = json["minecraftArguments"].as_str() {
        return Ok((
            vec![
                "-Djava.library.path=${natives_directory}".into(),
                "-cp".into(),
                "${classpath}".into(),
            ],
            template
                .split_ascii_whitespace()
                .map(str::to_owned)
                .collect(),
        ));
    }
    Ok((
        arguments(&json["arguments"]["jvm"])?,
        arguments(&json["arguments"]["game"])?,
    ))
}
#[cfg(test)]
pub(crate) fn verify_template(json: &Value) -> Check<()> {
    let (jvm, game) = launch_template(json)?;
    let stub = Profile {
        version: json["id"].as_str().ok_or(FILES)?.into(),
        kind: json["type"].as_str().ok_or(FILES)?.into(),
        loader: Loader::Vanilla,
        jvm,
        game,
        classpath: "client.jar".into(),
        custom: None,
        libraries: 0,
        index: json["assetIndex"]["id"].as_str().ok_or(FILES)?.into(),
    };
    let dir = Path::new("probe");
    let args = stub.base_args(dir, 2048, dir, dir, None)?;
    assert!(args.contains(&"-cp".to_owned()));
    assert!(stub.game.contains(&"--accessToken".to_owned()));
    assert!(!args.iter().any(|s| s.contains("${")));
    Ok(())
}
fn legacy_probe(java: &Path, work: &Path, classpath: &str) -> Check<i32> {
    use std::io::Write;
    let probe = work.join("RedTickProbe.class");
    let class = include_bytes!(concat!(env!("OUT_DIR"), "/RedTickProbe.class"));
    let mut handle = fs::File::create_new(&probe).map_err(|_| FILES)?;
    let result = handle.write_all(class).map_err(|_| FILES);
    drop(handle);
    let result = result.and_then(|_| {
        spawn_probe(
            java,
            work,
            &[
                "-XX:-UsePerfData".into(),
                "-Xmx128m".into(),
                "-cp".into(),
                format!("{};{classpath}", work.to_str().ok_or(FILES)?),
                "RedTickProbe".into(),
            ],
        )
    });
    let _ = fs::remove_file(probe);
    result
}
fn initial_memory(xms: Option<u16>, heap: u64) -> Check<String> {
    crate::profiles::validate_xms(xms)?;
    let mib = xms.unwrap_or(256);
    if u64::from(mib) > heap {
        return Err("初始内存超过本次可用上限，请降低初始内存。");
    }
    Ok(format!("-Xms{mib}m"))
}

#[test]
fn initial_memory_is_bounded_for_check_and_launch() {
    assert_eq!(initial_memory(None, 2048).unwrap(), "-Xms256m");
    for mib in [128, 256, 512, 768, 1024] {
        assert_eq!(
            initial_memory(Some(mib), 2048).unwrap(),
            format!("-Xms{mib}m")
        );
    }
    assert!(initial_memory(Some(1024), 512).is_err());
    assert!(initial_memory(Some(511), 2048).is_err());
}

impl Profile {
    fn configure(&mut self, root: &Path, loader: Loader) -> Check<Vec<PathBuf>> {
        if !crate::versions::compatible(&self.version, loader) {
            return Err("此版本与加载器不兼容。");
        }
        if matches!(loader, Loader::Forge | Loader::NeoForge) {
            let custom = crate::forge::launch(root, &self.version, loader)?;
            self.classpath = custom.classpath.clone();
            self.libraries = custom.libraries;
            self.loader = loader;
            self.custom = Some(custom);
        }
        if let Some(version) = loader.version() {
            let mut jars = crate::assets::fabric_files(root, version)?;
            if let Some(map) = crate::versions::mapping(root, &self.version) {
                if !crate::assets::cached(&map.file, &map.hash, map.size) {
                    return Err("Fabric 映射缺失或损坏，请校验修复。");
                }
                jars.push(map.file);
            }
            let mut paths = Vec::new();
            for file in &jars {
                paths.push(file.to_str().ok_or(FILES)?);
            }
            self.classpath = format!("{};{}", paths.join(";"), self.classpath);
            self.libraries += paths.len();
            self.loader = loader;
            return Ok(jars);
        }
        Ok(Vec::new())
    }
    fn dry_args(
        &self,
        work: &Path,
        heap: u64,
        game: &Path,
        assets: &Path,
        xms: Option<u16>,
    ) -> Check<Vec<String>> {
        let mut args = self.base_args(work, heap, game, assets, xms)?;
        args.insert(0, "--dry-run".into());
        Ok(args)
    }
    fn base_args(
        &self,
        work: &Path,
        heap: u64,
        game: &Path,
        assets: &Path,
        xms: Option<u16>,
    ) -> Check<Vec<String>> {
        let dir = work.to_str().ok_or(FILES)?;
        if [
            dir,
            game.to_str().ok_or(FILES)?,
            assets.to_str().ok_or(FILES)?,
        ]
        .iter()
        .any(|s| s.contains([';', '"', '\n', '\r', '$']))
        {
            return Err("独立目录路径包含不支持的字符。");
        }
        let mut args = vec![
            initial_memory(xms, heap)?,
            format!("-Xmx{heap}m"),
            "-XX:-UsePerfData".into(),
            format!("-Djava.io.tmpdir={dir}"),
            format!("-Duser.home={dir}"),
        ];
        for part in &self.jvm {
            let expanded = part
                .replace("${natives_directory}", dir)
                .replace("${launcher_name}", "RedTick Launcher")
                .replace("${launcher_version}", env!("CARGO_PKG_VERSION"))
                .replace("${classpath}", &self.classpath);
            if expanded.contains("${") {
                return Err(FILES);
            }
            args.push(expanded);
        }
        if let Some(custom) = &self.custom {
            args.extend(custom.jvm.iter().cloned());
            args.push(custom.main.clone());
            args.extend(custom.game.iter().cloned());
        } else if self.loader == Loader::Vanilla {
            args.push(MAIN.into());
        } else {
            args.extend(
                [
                    "-XX:+UnlockDiagnosticVMOptions",
                    "-XX:-UseBASE64Intrinsics",
                    "-DFabricMcEmu= net.minecraft.client.main.Main ",
                    "net.fabricmc.loader.impl.launch.knot.KnotClient",
                ]
                .map(String::from),
            );
        }
        // Never put account details in dry runs. The authenticated caller supplies its own session.
        let (pairs, remainder) = self.game.as_chunks::<2>();
        for pair in pairs {
            let value = match pair[0].as_str() {
                "--version" => self.version.clone(),
                "--gameDir" => game.to_str().ok_or(FILES)?.to_owned(),
                "--assetsDir" => assets.to_str().ok_or(FILES)?.to_owned(),
                "--assetIndex" => self.index.clone(),
                "--userType" => continue,
                "--userProperties" if pair[1] == "${user_properties}" => "{}".to_owned(),
                "--versionType" => self.kind.clone(),
                "--username" | "--uuid" | "--accessToken" | "--clientId" | "--xuid" => continue,
                _ => return Err(FILES),
            };
            args.extend([pair[0].clone(), value]);
        }
        if !remainder.is_empty() {
            return Err(FILES);
        }
        Ok(args)
    }
}

/// Old LWJGL classifiers contain root DLLs. Never extract arbitrary ZIP paths.
pub(crate) fn prepare_natives(root: &Path, version: &str, work: &Path) -> Check<()> {
    if version.starts_with("26.") {
        return Ok(());
    }
    crate::worlds::real_dir(work).map_err(|_| FILES)?;
    let plan = crate::versions::plan(root, version)?;
    let mut remaining = 128u64 * 1024 * 1024;
    for path in &plan.natives {
        let spec = plan
            .jars
            .iter()
            .find(|jar| jar.file == *path)
            .ok_or(FILES)?;
        let mut file = crate::worlds::source(path).map_err(|_| FILES)?;
        let mut bytes = Vec::new();
        (&mut file)
            .take(64 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| FILES)?;
        if Some(bytes.len() as u64) != spec.size || !crate::assets::hash_ok(&bytes, &spec.hash) {
            return Err(FILES);
        }
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| FILES)?;
        if zip.len() > 512 {
            return Err(FILES);
        }
        for i in 0..zip.len() {
            let entry = zip.by_index(i).map_err(|_| FILES)?;
            let name = entry.name().map_err(|_| FILES)?.into_owned();
            if !name.to_ascii_lowercase().ends_with(".dll") {
                continue;
            }

            if !entry.is_file()
                || entry.is_symlink()
                || name.len() > 128
                || name.contains("..")
                || !name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            {
                return Err(FILES);
            }
            let size = entry.size();
            remaining = remaining.checked_sub(size).ok_or(FILES)?;
            let mut out = fs::File::create_new(work.join(name)).map_err(|_| FILES)?;
            if std::io::copy(&mut entry.take(size + 1), &mut out).map_err(|_| FILES)? != size {
                return Err(FILES);
            }
        }
    }
    Ok(())
}
/// Shared verified launch plan. All input paths are RedTick-owned, never IPC values.
pub(crate) fn prepare_launch(
    root: &Path,
    instance: &Instance,
    work: &Path,
    game: &Path,
    heap: u64,
) -> Check<(Vec<String>, Check<QuickSupport>)> {
    let plan = crate::versions::plan(root, &instance.version)?;
    let mut profile = load_from_plan(root, &instance.version, true, &plan)?;
    let files = profile.configure(root, instance.loader)?;
    let args = profile.base_args(work, heap, game, &root.join("assets"), instance.xms)?;
    let support = quick_from_plan(root, instance, &plan, Some(&files));
    Ok((args, support))
}

#[cfg(test)]
pub(crate) fn launch_args(
    root: &Path,
    instance: &Instance,
    work: &Path,
    game: &Path,
    heap: u64,
) -> Check<Vec<String>> {
    prepare_launch(root, instance, work, game, heap).map(|(args, _)| args)
}

pub(crate) fn run_java(java: &Path, work: &Path, args: &[String]) -> Check<i32> {
    if args.first().map(String::as_str) != Some("--dry-run") {
        return Err("检查只允许使用 Java 主类预览。");
    }
    spawn_probe(java, work, args)
}
fn spawn_probe(java: &Path, work: &Path, args: &[String]) -> Check<i32> {
    let mut cmd = Command::new(java);
    cmd.args(args)
        .current_dir(work)
        .creation_flags(0x08000000)
        .env_clear()
        .env("SystemRoot", std::env::var_os("SystemRoot").ok_or(RUNTIME)?)
        .env("TMP", work)
        .env("TEMP", work)
        .env("USERPROFILE", work)
        .env("APPDATA", work)
        .env("LOCALAPPDATA", work)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|_| "独立 Java 进程未能启动。")?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code().ok_or("Java 意外中断。"),
            Ok(None) if start.elapsed() < Duration::from_secs(20) => {
                thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Java 检查超时或进程异常，已停止本次检查。");
            }
        }
    }
}

#[cfg(test)]
fn check(tools: &Path, mode: Mode, instance: Option<&Instance>) -> Check<Report> {
    check_root(&tools.join("redtick-lab"), mode, instance)
}
fn check_root(lab: &Path, mode: Mode, instance: Option<&Instance>) -> Check<Report> {
    let tools = lab.parent().ok_or(FILES)?;
    let start = Instant::now();
    if !regular(tools, true) {
        return Err(FILES);
    }
    let version = instance.map(|v| v.version.as_str()).unwrap_or("26.2");
    let required = crate::versions::required(version)?;
    let java = crate::runtime::resolve(lab, required, instance.and_then(|v| v.java))?;
    let mut profile = load(lab, version, false)?;
    if let Some(v) = instance {
        profile.configure(lab, v.loader)?;
    }
    let heap = memory_budget()
        .map_err(|_| "无法获取内存状态。")?
        .heap(mode)
        .ok_or("可用内存不足，请关闭部分应用后再试。")?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| FILES)?
        .as_nanos();
    let work = lab.join(format!("probe-{}-{stamp}", std::process::id()));
    let heap = heap.min(instance.and_then(|v| v.limit).unwrap_or(heap));
    let game = match instance {
        Some(v) => profiles::directory(lab, v)?,
        None => work.clone(),
    };
    let assets = lab.join("assets");
    if assets.exists() && !regular(&assets, true) {
        return Err(FILES);
    }
    let args = profile.dry_args(&work, heap, &game, &assets, instance.and_then(|v| v.xms))?;
    fs::create_dir(&work).map_err(|_| "无法创建独立临时目录。")?;
    let verification_ms = start.elapsed().as_millis();
    let clock = Instant::now();
    let result = if required == 8 {
        legacy_probe(&java, &work, &profile.classpath)
    } else {
        run_java(&java, &work, &args)
    };
    let java_ms = clock.elapsed().as_millis();
    // Only remove this newly created directory if it is still empty.
    let _ = fs::remove_dir(&work);
    Ok(Report {
        loader: profile.loader,
        libraries: profile.libraries,
        heap,
        verification_ms,
        java_ms,
        exit_code: result?,
        mode,
    })
}

struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::Release);
    }
}

#[tauri::command]
pub async fn preflight(id: String) -> Result<Report, String> {
    if RUNNING.swap(true, Ordering::AcqRel) {
        return Err("正在执行检查，请稍候。".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = Guard;
        let root = crate::assets::lab_root()?;
        let instance = profiles::selected(&root, &id)?;
        let result = check_root(&root, instance.mode, Some(&instance));
        crate::journal::event(if result.is_ok() {
            "INFO JAVA_PREFLIGHT"
        } else {
            "ERROR JAVA_PREFLIGHT"
        });
        result
    })
    .await
    .map_err(|_| "检查中断。".to_owned())?
    .map_err(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    #[ignore = "Requires marked independent Forge, NeoForge and Fabric fixtures"]
    fn historical_loaders() {
        assert!(std::env::var_os("REDTICK_TEST_SEED").is_some());
        let root = crate::test_tools().join("redtick-lab");
        for (version, loader) in [
            ("1.20.1", Loader::Forge),
            ("1.21.1", Loader::NeoForge),
            ("1.20.1", Loader::Fabric201),
            ("1.21.1", Loader::Fabric201),
        ] {
            let mut profile = profiles::selected(&root, "0000000000000001").unwrap();
            profile.version = version.into();
            profile.loader = loader;
            let report = check_root(&root, Mode::Light, Some(&profile))
                .unwrap_or_else(|e| panic!("{version} {loader:?} {e}"));
            eprintln!(
                "{} {:?} JVM={} verify={}ms java={}ms libs={}",
                version,
                loader,
                report.exit_code,
                report.verification_ms,
                report.java_ms,
                report.libraries
            );
            assert_eq!(report.exit_code, 0);
        }
    }

    #[test]
    #[ignore = "Requires complete independent game assets, never starts a game"]
    fn full_loader_preparation() {
        assert!(std::env::var_os("REDTICK_TEST_SEED").is_some());
        let root = crate::test_tools().join("redtick-lab");
        for (version, loader) in [
            ("1.20.1", Loader::Forge),
            ("1.21.1", Loader::NeoForge),
            ("1.20.1", Loader::Fabric201),
            ("1.21.1", Loader::Vanilla),
        ] {
            let mut profile = profiles::selected(&root, "0000000000000001").unwrap();
            profile.version = version.into();
            profile.loader = loader;
            let game = profiles::directory(&root, &profile).unwrap();
            let clock = Instant::now();
            let (args, support) = prepare_launch(&root, &profile, &root, &game, 2048)
                .unwrap_or_else(|e| panic!("{version} {loader:?} {e}"));
            assert!(support.is_err());
            assert!(args.contains(&"--assetIndex".to_owned()));
            assert!(!args.iter().any(|s| s.contains('$') || s == "--accessToken"));
            eprintln!(
                "{version} {loader:?} full verify {} ms",
                clock.elapsed().as_millis()
            );
        }
    }
    #[test]
    #[ignore = "Java 8 main-class probe for isolated historical installs only"]
    fn additional_java() {
        assert!(std::env::var_os("REDTICK_TEST_SEED").is_some());
        let source = crate::test_tools();
        let original = source.join("redtick-lab");
        let parent = std::env::temp_dir();
        assert!(parent.is_absolute() && parent.as_os_str().as_encoded_bytes().is_ascii());
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).unwrap();
        let fixture = parent.join(format!("RTL-QA-{}", hex(&random)));
        fs::create_dir(&fixture).unwrap();
        let lab = fixture.join("redtick-lab");
        fs::create_dir(&lab).unwrap();
        if std::env::var_os("REDTICK_TEST_ARCHIVE").is_some() {
            fs::copy(source.join("temurin8.zip"), fixture.join("temurin8.zip")).unwrap();
        }
        crate::runtime::ensure(&lab, 8).unwrap();
        let mut profile = profiles::selected(&original, "0000000000000001").unwrap();
        profile.loader = Loader::Vanilla;
        for id in ["1.8.9", "1.7.10"] {
            profile.version = id.into();
            let name = format!("version-{id}.json");
            fs::copy(original.join(&name), lab.join(&name)).unwrap();
            let plan = crate::versions::plan(&original, id).unwrap();
            for jar in &plan.jars {
                let to = lab.join(jar.file.file_name().unwrap());
                if !to.exists() {
                    fs::copy(&jar.file, to).unwrap();
                }
            }
            let report = check_root(&lab, Mode::Light, Some(&profile)).unwrap();
            eprintln!(
                "{id} Java 8 exit={} libraries={}",
                report.exit_code, report.libraries
            );
            assert_eq!(report.exit_code, 0);
        }
        assert_eq!(fixture.parent(), Some(parent.as_path()));
        crate::worlds::real_dir(&fixture).unwrap();
        fs::remove_dir_all(&fixture).unwrap();
    }
    #[test]
    fn loader_boundaries() {
        use crate::versions::{compatible, required};
        assert_eq!(required("1.12.2"), Ok(8));
        assert_eq!(required("1.17.1"), Ok(17));
        assert_eq!(required("1.20.5"), Ok(21));
        assert_eq!(required("26.4"), Ok(25));
        assert!(compatible("1.20.1", Loader::Forge));
        assert!(!compatible("1.20.1", Loader::NeoForge));
        assert!(compatible("1.21.1", Loader::NeoForge));
        assert!(!compatible("26.2", Loader::Forge));
        assert!(!compatible("1.12.2", Loader::Fabric201));
        assert!(compatible("1.21.1", Loader::Fabric201));
        assert!(!compatible("1.21.1", Loader::Fabric193));
        assert!(!compatible("26.invalid", Loader::Fabric201));
    }

    #[test]
    #[ignore = "Requires a marked isolated REDTICK_TEST_SEED containing all pinned historical descriptors"]
    fn historical_plans() {
        assert!(std::env::var_os("REDTICK_TEST_SEED").is_some());
        let lab = crate::test_tools().join("redtick-lab");
        for line in include_str!("historical.txt").lines() {
            let id = line.split_whitespace().next().unwrap();
            let plan = crate::versions::plan(&lab, id).unwrap_or_else(|e| panic!("{id} {e}"));
            let (jvm, game) = launch_template(&plan.json).unwrap();
            assert!(jvm.iter().any(|s| s == "-cp"));
            assert!(game.contains(&"--accessToken".to_owned()));
            let mut jobs = std::collections::HashSet::new();
            for jar in &plan.jars {
                assert!(jobs.insert(&jar.file), "{id} duplicate {}", jar.hash);
                assert!(
                    !jar.url.contains("log4j-core/2.8.") && !jar.url.contains("log4j-core/2.14.")
                );
            }
        }
    }

    #[test]
    #[ignore = "Requires independent historical game and runtime fixtures, never runs the game"]
    fn historical_java_checks() {
        assert!(std::env::var_os("REDTICK_TEST_SEED").is_some());
        for version in ["1.20.1", "1.21.1", "1.17.1", "1.12.2", "1.16.5"] {
            let root = if crate::versions::required(version).unwrap() == 8 {
                let path = PathBuf::from(std::env::var_os("REDTICK_QA_ASCII").unwrap());
                assert!(path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("RTL-QA-"));
                assert!(crate::worlds::single_file(&path.join(".fixture")));
                path
            } else {
                crate::test_tools()
            };
            let lab = root.join("redtick-lab");
            let mut profile = profiles::selected(&lab, "0000000000000001").unwrap();
            profile.version = version.to_owned();
            let report = check_root(&lab, Mode::Light, Some(&profile))
                .unwrap_or_else(|e| panic!("{version} {e}"));
            eprintln!(
                "{} JVM={} verify={}ms java={}ms libs={}",
                version, report.exit_code, report.verification_ms, report.java_ms, report.libraries
            );
            assert_eq!(report.exit_code, 0);
            let work = lab.join(format!("native-check-{}-{version}", std::process::id()));
            fs::create_dir(&work).unwrap();
            prepare_natives(&lab, version, &work).unwrap_or_else(|e| panic!("{version} {e}"));
            let files: Vec<_> = fs::read_dir(&work)
                .unwrap()
                .map(|file| file.unwrap().path())
                .collect();
            if matches!(version, "1.12.2" | "1.16.5" | "1.17.1") {
                assert!(!files.is_empty());
            }
            for path in files {
                assert!(path.extension().unwrap().eq_ignore_ascii_case("dll"));
                fs::remove_file(path).unwrap();
            }
            fs::remove_dir(work).unwrap();
        }
    }

    #[test]
    fn quick_play_rejects_fallback_rules_and_duplicate_feature() {
        let feature = "is_quick_play_singleplayer";
        let flag = "quickPlaySingleplayer";
        let placeholder = ["$", "{quickPlaySingleplayer}"].concat();
        let valid = json!({"rules":[{"action":"allow","features":{"is_quick_play_singleplayer":true}}],"value":["--quickPlaySingleplayer",placeholder]});
        assert!(declared(&json!(["--version", valid]), feature, flag));
        assert!(!declared(&json!([valid, valid]), feature, flag));
        let mut invalid = valid.clone();
        invalid["rules"][0]["action"] = json!("disallow");
        assert!(!declared(&json!([invalid]), feature, flag));
        invalid = valid.clone();
        invalid["value"][1] = json!("bad");
        assert!(!declared(&json!([invalid]), feature, flag));
    }
    #[test]
    #[ignore = "Read-only preparation measurements against verified RedTick 26.2 files, no JVM launch"]
    fn preparation_samples() {
        let _lock = crate::assets::JOB_TEST.lock().unwrap();
        let tools = crate::test_tools();
        let root = tools.join("redtick-lab");
        let scratch =
            std::env::temp_dir().join(format!("redtick-preparation-{}", std::process::id()));
        fs::create_dir(&scratch).unwrap();
        let mut instance = profiles::selected(&scratch, "0000000000000001").unwrap();
        let mut run = || -> Check<()> {
            for loader in [Loader::Vanilla, Loader::Fabric201] {
                instance.loader = loader;
                for i in 1..=3 {
                    let start = Instant::now();
                    verify_java(&tools.join("redtick-jre"))?;
                    let java = start.elapsed();
                    let (args, support) =
                        prepare_launch(&root, &instance, &scratch, &scratch, 2048)?;
                    let elapsed = start.elapsed();
                    let support = support?;
                    assert!(support.singleplayer && support.multiplayer);
                    assert_eq!(support.data_version, 4903);
                    assert!(args.iter().any(|v| v
                        == if loader.version().is_some() {
                            "net.fabricmc.loader.impl.launch.knot.KnotClient"
                        } else {
                            MAIN
                        }));
                    // Exercise the independent UI check as a cross-check, outside the measured launch.
                    let probe = Instant::now();
                    let ui = quick_support(&root, &instance)?;
                    assert_eq!(ui.data_version, support.data_version);
                    println!("{loader:?} #{i}: java_ms={} plan_files_ms={} total_ms={} separate_ui_probe_ms={}",
                        java.as_millis(), (elapsed-java).as_millis(), elapsed.as_millis(), probe.elapsed().as_millis());
                }
            }
            Ok(())
        };
        let result = run();
        fs::remove_dir(&scratch).unwrap();
        result.unwrap();
    }
    #[test]
    #[ignore = "Requires the independent JRE, 26.2 client, resources and both Fabric pins"]
    fn official_quick_capabilities() {
        let root = crate::test_tools().join("redtick-lab");
        let empty = std::env::temp_dir().join(format!("redtick-quick-{}", std::process::id()));
        fs::create_dir(&empty).unwrap();
        let mut v = profiles::selected(&empty, "0000000000000001").unwrap();
        fs::remove_dir(empty).unwrap();
        for loader in [Loader::Vanilla, Loader::Fabric193, Loader::Fabric201] {
            v.loader = loader;
            let supported = quick_support(&root, &v).unwrap();
            assert!(supported.singleplayer && supported.multiplayer);
            assert_eq!(supported.data_version, 4903);
        }
    }
    #[test]
    fn windows_rules() {
        let items = json!(["always",{"rules":[{"action":"allow","os":{"name":"windows"}}],"value":["windows"]},
        {"rules":[{"action":"allow","os":{"name":"linux"}}],"value":"linux"},
        {"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"demo"}]);
        assert_eq!(arguments(&items).unwrap(), vec!["always", "windows"]);
    }
    #[test]
    fn no_fallback_or_write() {
        let root = std::env::temp_dir().join(format!("redtick-isolation-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let marker = root.join("options.txt");
        fs::write(&marker, b"original").unwrap();
        let fake = root.join("redtick-jre");
        fs::create_dir(&fake).unwrap();
        fs::write(fake.join("release"), b"invalid").unwrap();
        assert!(check(&root, Mode::Light, None).is_err());
        assert_eq!(fs::read(&marker).unwrap(), b"original");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        assert!(!root.join("redtick-lab").exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    #[ignore = "30 isolated Java dry runs, no game session"]
    fn repeated_dry_runs() {
        assert!(std::env::var_os("REDTICK_TEST_SEED").is_some());
        let tools = crate::test_tools();
        for n in 1..=30 {
            let report = check(&tools, Mode::Light, None).unwrap();
            println!(
                "DRY {n} {} {} {}",
                report.verification_ms, report.java_ms, report.exit_code
            );
            assert_eq!(report.exit_code, 0);
        }
    }
    #[test]
    #[ignore = "Needs the separately prepared official Windows x64 runtime and client"]
    fn official_probe() {
        let tools = crate::test_tools();
        let profile = load(&tools.join("redtick-lab"), "26.2", false).unwrap();
        let args = profile
            .dry_args(&tools, 2048, &tools, &tools, None)
            .unwrap();
        assert_eq!(args[0], "--dry-run");
        assert!(args.iter().any(|s| s == MAIN));
        assert!(!args
            .iter()
            .any(|s| s.contains("accessToken") || s.contains("auth_") || s.contains("${")));
        for mode in [Mode::Light, Mode::Balanced] {
            let report = check(&tools, mode, None).unwrap();
            println!("{report:?}");
            assert_eq!(report.exit_code, 0);
            assert_eq!(report.libraries, 88);
        }
    }
    #[test]
    #[ignore = "Needs pinned Fabric libraries and the RedTick runtime"]
    fn fabric_probes() {
        let tools = crate::test_tools();
        let root = tools.join("redtick-lab");
        let java = verify_java(&tools.join("redtick-jre")).unwrap();
        for loader in [Loader::Fabric193, Loader::Fabric201] {
            let mut p = load(&root, "26.2", false).unwrap();
            p.configure(&root, loader).unwrap();
            let work = std::env::temp_dir().join(format!(
                "redtick-fabric-{}-{:?}",
                std::process::id(),
                loader
            ));
            fs::create_dir(&work).unwrap();
            let args = p
                .dry_args(&work, 2048, &work, &root.join("assets"), None)
                .unwrap();
            assert!(args.contains(&"net.fabricmc.loader.impl.launch.knot.KnotClient".into()));
            assert_eq!(p.libraries, 95);
            let result = run_java(&java, &work, &args);
            let _ = fs::remove_dir(&work);
            assert_eq!(result, Ok(0));
        }
    }
}
