//! Only the five audited client transformations are allowed. The installer's
//! network task is replaced by a digest-pinned Mojang client mapping download.
use super::*;
use std::{
    collections::BTreeMap,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const PROCESS: &str = "加载器处理失败，请确认对应 Java 完整、磁盘空间充足，再重试。";
const TIMEOUT: &str = "生成加载器文件超时，请检查内存和磁盘占用后重试。";

fn checked(item: &Item) -> Check<()> {
    if !worlds::single_file(&item.file) || !assets::cached(&item.file, &item.hash, item.size) {
        return Err(BAD);
    }
    Ok(())
}

fn run(java: &Path, work: &Path, cp: &str, main: &str, args: &[String]) -> Check<()> {
    check_pause()?;
    let mut child = Command::new(java)
        .current_dir(work)
        .creation_flags(0x08000000)
        .env_clear()
        .env("SystemRoot", std::env::var_os("SystemRoot").ok_or(PROCESS)?)
        .envs(["TMP", "TEMP", "USERPROFILE", "APPDATA", "LOCALAPPDATA"].map(|k| (k, work)))
        .args([
            "-Xmx1024m",
            "-XX:ActiveProcessorCount=3",
            "-XX:-UsePerfData",
        ])
        .arg(format!("-Djava.io.tmpdir={}", path(work)?))
        .arg(format!("-Duser.home={}", path(work)?))
        .args(["-cp", cp, main])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| PROCESS)?;
    let time = Instant::now();
    loop {
        let err = match child.try_wait() {
            Ok(Some(s)) => return if s.success() { Ok(()) } else { Err(PROCESS) },
            Ok(None) if assets::paused() => STOP,
            Ok(None) if time.elapsed() >= Duration::from_secs(240) => TIMEOUT,
            Ok(None) => {
                thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(_) => PROCESS,
        };
        let _ = child.kill();
        let _ = child.wait();
        return Err(err);
    }
}

pub(super) fn library_source(cache: &Path, a: &Artifact) -> Check<PathBuf> {
    let shared = cache.parent().ok_or(BAD)?.join(format!("{}.jar", a.sha1));
    if worlds::single_file(&shared) && assets::cached(&shared, &a.sha1, Some(a.size)) {
        Ok(shared)
    } else {
        Ok(cache.join(format!("{}.dat", a.sha1)))
    }
}

pub(super) fn prepare(
    cache: &Path,
    recipe: &Recipe,
    client: &Item,
    mappings: &Value,
) -> Check<BTreeMap<String, Item>> {
    let mut items = BTreeMap::new();
    let mut jobs = BTreeMap::new();
    for lib in recipe
        .profile
        .libraries
        .iter()
        .chain(&recipe.version.libraries)
    {
        let a = &lib.downloads.artifact;
        let item = Item {
            file: library_source(cache, a)?,
            url: a.url.clone(),
            hash: a.sha1.clone(),
            size: Some(a.size),
        };
        if item.file.parent() == Some(cache) {
            jobs.insert(item.hash.clone(), lib.name.clone());
        }
        items.insert(lib.name.clone(), item);
    }
    // No processor is allowed to open an unverified URL.
    let url = mappings["url"].as_str().ok_or(BAD)?;
    let hash = mappings["sha1"].as_str().ok_or(BAD)?;
    let size = mappings["size"].as_u64().ok_or(BAD)?;
    if !digest(hash)
        || url != format!("https://piston-data.mojang.com/v1/objects/{hash}/client.txt")
        || !(1..=32 * 1024 * 1024).contains(&size)
    {
        return Err(BAD);
    }
    jobs.insert(hash.to_owned(), "{MOJMAPS}".into());
    items.insert(
        "{MOJMAPS}".into(),
        Item {
            file: cache.join(format!("{hash}.dat")),
            url: url.into(),
            hash: hash.into(),
            size: Some(size),
        },
    );
    let http = assets::http();
    let jobs: Vec<_> = jobs
        .values()
        .map(|key| items.get(key).ok_or(BAD))
        .collect::<Check<_>>()?;
    assets::loader_files(&jobs, &http)?;
    checked(client)?;
    Ok(items)
}

fn main_class(jar: &str) -> Check<&'static str> {
    match jar {
        "net.minecraftforge:installertools:1.4.1" => {
            Ok("net.minecraftforge.installertools.ConsoleTool")
        }
        "net.neoforged.installertools:installertools:2.1.2" => {
            Ok("net.neoforged.installertools.ConsoleTool")
        }
        "net.minecraftforge:jarsplitter:1.1.4" => Ok("net.minecraftforge.jarsplitter.ConsoleTool"),
        "net.neoforged.installertools:jarsplitter:2.1.2" => {
            Ok("net.neoforged.jarsplitter.ConsoleTool")
        }
        "net.minecraftforge:ForgeAutoRenamingTool:0.1.22:all" => Ok("net.minecraftforge.fart.Main"),
        "net.neoforged:AutoRenamingTool:2.0.3:all" => Ok("net.neoforged.art.Main"),
        "net.minecraftforge:binarypatcher:1.1.1" => {
            Ok("net.minecraftforge.binarypatcher.ConsoleTool")
        }
        "net.neoforged.installertools:binarypatcher:2.1.2:fatjar" => {
            Ok("net.neoforged.binarypatcher.ConsoleTool")
        }
        _ => Err(BAD),
    }
}

pub(super) fn process(
    java: &Path,
    work: &Path,
    recipe: &Recipe,
    items: &BTreeMap<String, Item>,
    client: &Path,
) -> Check<()> {
    let patch = work.join("client.lzma");
    assets::atomic_write(&patch, &recipe.binpatch)?;
    let resolve = |value: &str| -> Check<String> {
        let file = match value {
            "{MINECRAFT_JAR}" => client.to_owned(),
            "{BINPATCH}" => patch.clone(),
            "{MAPPINGS}" => work.join("MAPPINGS.txt"),
            "{MERGED_MAPPINGS}" => work.join("MERGED_MAPPINGS.txt"),
            "{MC_SLIM}" | "{MC_EXTRA}" | "{MC_SRG}" | "{PATCHED}" => {
                work.join(format!("{}.jar", value.trim_matches(['{', '}'])))
            }
            other if other.starts_with('[') || other == "{MOJMAPS}" => {
                let source = items.get(other.trim_matches(['[', ']'])).ok_or(BAD)?;
                checked(source)?;
                source.file.clone()
            }
            other
                if other.starts_with("--")
                    || matches!(other, "MCP_DATA" | "MERGE_MAPPING" | "mappings") =>
            {
                return Ok(other.into())
            }
            _ => return Err(BAD),
        };
        Ok(path(&file)?.to_owned())
    };
    let mut count = 0;
    for proc in &recipe.profile.processors {
        if !proc.sides.is_empty() && !proc.sides.iter().any(|side| side == "client") {
            continue;
        }
        if proc
            .args
            .get(1)
            .is_some_and(|arg| arg == "DOWNLOAD_MOJMAPS")
        {
            continue;
        }
        let main = main_class(&proc.jar)?;
        let mut cp = Vec::new();
        for key in std::iter::once(&proc.jar).chain(&proc.classpath) {
            let item = items.get(key).ok_or(BAD)?;
            checked(item)?;
            cp.push(path(&item.file)?);
        }
        let args: Vec<_> = proc.args.iter().map(|a| resolve(a)).collect::<Check<_>>()?;
        run(java, work, &cp.join(";"), main, &args)?;
        count += 1;
    }
    if count != 5 {
        return Err(BAD);
    }
    Ok(())
}
