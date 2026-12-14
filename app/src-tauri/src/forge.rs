//! Two client-only, digest-pinned distributions. Never run installer entry
//! points, expand entire archives or evaluate a locally supplied command.
mod install;
mod recipe;
pub(crate) mod transport;
use crate::{
    assets::{self, Item},
    profiles::Loader,
    versions, worlds,
};
use recipe::*;
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};
pub(crate) use transport::fetch_neo;

type Check<T> = Result<T, &'static str>;
const BAD: &str = "加载器文件缺失或校验失败，请重新安装对应版本。";
const STOP: &str = "已暂停";
const IO: &str = "无法写入加载器目录。请检查磁盘空间、权限与路径长度。";
const LONG: &str = "加载器路径过长或包含不支持的字符，请将便携版移到较短的本地目录。";

pub(crate) struct Launch {
    pub classpath: String,
    pub jvm: Vec<String>,
    pub main: String,
    pub game: Vec<String>,
    pub libraries: usize,
}
pub(crate) fn supports(version: &str, loader: Loader) -> bool {
    pin(version, loader).is_ok()
}

fn check_pause() -> Check<()> {
    if assets::paused() {
        Err(STOP)
    } else {
        Ok(())
    }
}
fn path(p: &Path) -> Check<&str> {
    let s = p.to_str().ok_or(LONG)?;
    if s.contains([';', '"', '\r', '\n', '$']) {
        return Err(LONG);
    }
    Ok(s)
}
fn key(name: &str) -> Check<String> {
    let mut parts = name.split(':');
    let group = parts.next().ok_or(BAD)?;
    let artifact = parts.next().ok_or(BAD)?;
    parts.next().ok_or(BAD)?;
    Ok(format!("{group}:{artifact}:{}", parts.next().unwrap_or("")))
}
struct Build<'a> {
    root: &'a Path,
    version: &'a str,
    plan: &'a versions::Plan,
    pin: &'static Pin,
    recipe: &'a Recipe,
}

impl Build<'_> {
    // The active tree contains only verified Maven coordinates and the
    // original client. The processors themselves stay in the download cache.
    fn materialize(&self, dir: &Path, work: Option<&Path>) -> Check<Launch> {
        let writing = work.is_some();
        let libdir = dir.join("l");
        if writing {
            assets::folder(dir, "l")?;
        }
        worlds::real_dir(&libdir)?;
        let mut classpath = Vec::new();
        let mut seen = HashSet::new();
        let copy = |rel: &str, sha: &str, size: u64, src: &Path| -> Check<String> {
            if !safe(rel) {
                return Err(BAD);
            }
            let dest = libdir.join(rel);
            if writing {
                check_pause()?;
                let mut parent = libdir.clone();
                let mut parts = rel.split('/').peekable();
                while let Some(component) = parts.next() {
                    if parts.peek().is_some() {
                        parent = assets::folder(&parent, component)?
                    }
                }
                let mut input = worlds::source(src)?;
                let mut output = fs::File::create_new(&dest).map_err(|_| IO)?;
                if std::io::copy(&mut input.by_ref().take(size + 1), &mut output).map_err(|_| IO)?
                    != size
                {
                    return Err(BAD);
                }
            }
            worlds::real_dir(dest.parent().ok_or(BAD)?)?;
            if !worlds::single_file(&dest) || !assets::cached(&dest, sha, Some(size)) {
                return Err(BAD);
            }
            Ok(path(&dest)?.to_owned())
        };
        for lib in self
            .recipe
            .version
            .libraries
            .iter()
            .chain(&self.recipe.profile.libraries)
        {
            let a = &lib.downloads.artifact;
            let runtime = self
                .recipe
                .version
                .libraries
                .iter()
                .any(|r| r.name == lib.name);
            // FML looks these up by Maven coordinate in libraryDirectory.
            if !runtime
                && !lib.name.ends_with(":universal")
                && ![
                    "fmlcore",
                    "javafmllanguage",
                    "lowcodelanguage",
                    "mclanguage",
                ]
                .contains(&lib.name.split(':').nth(1).unwrap_or_default())
            {
                continue;
            }
            if !seen.insert(key(&lib.name)?) {
                continue;
            }
            let src = if writing {
                install::library_source(&self.root.join("loader-downloads"), a)?
            } else {
                PathBuf::new()
            };
            let file = copy(&a.path, &a.sha1, a.size, &src)?;
            if runtime {
                classpath.push(file)
            }
        }
        for (name, size, sha) in self.pin.outputs {
            copy(
                &output_path(self.recipe, name)?,
                sha,
                size,
                &work.unwrap_or(dir).join(format!("{name}.jar")),
            )?;
        }
        for lib in self.plan.json["libraries"].as_array().ok_or(BAD)? {
            if !crate::lab::enabled(lib)? || !seen.insert(key(lib["name"].as_str().ok_or(BAD)?)?) {
                continue;
            }
            let a = &lib["downloads"]["artifact"];
            let hash = a["sha1"].as_str().ok_or(BAD)?;
            if !digest(hash) {
                return Err(BAD);
            }
            classpath.push(copy(
                a["path"].as_str().ok_or(BAD)?,
                hash,
                a["size"].as_u64().ok_or(BAD)?,
                &self.root.join(format!("{hash}.jar")),
            )?);
        }
        let client = self.plan.jars.last().ok_or(BAD)?;
        classpath.push(copy(
            &format!("{}.jar", self.version),
            &client.hash,
            client.size.ok_or(BAD)?,
            &client.file,
        )?);
        let libraries = classpath.len() - 1;
        let classpath = classpath.join(";");
        let mut jvm = vec![];
        for arg in &self.recipe.version.arguments.jvm {
            let expanded = arg
                .replace("${library_directory}", path(&libdir)?)
                .replace("${version_name}", self.version)
                .replace("${classpath_separator}", ";");
            if expanded.contains("${") {
                return Err(BAD);
            }
            jvm.push(expanded)
        }
        if classpath.encode_utf16().count()
            + jvm
                .iter()
                .map(|s| s.encode_utf16().count() + 3)
                .sum::<usize>()
            > 29500
        {
            return Err(LONG);
        }
        Ok(Launch {
            main: self.recipe.version.main_class.clone(),
            classpath,
            jvm,
            game: self.recipe.version.arguments.game.clone(),
            libraries,
        })
    }
}

fn active_dir(root: &Path, pin: &Pin) -> Check<PathBuf> {
    let base = root.join("fg");
    worlds::real_dir(&base)?;
    let mut id = String::new();
    worlds::source(&base.join(pin.tag))?
        .take(13)
        .read_to_string(&mut id)
        .map_err(|_| BAD)?;
    if id.len() != 12 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(BAD);
    }
    let dir = base.join(id);
    worlds::real_dir(&dir)?;
    Ok(dir)
}

pub(crate) fn launch(root: &Path, version: &str, loader: Loader) -> Check<Launch> {
    let pin = pin(version, loader)?;
    let dir = active_dir(root, pin).map_err(|_| BAD)?;
    let cache = root.join("loader-downloads");
    worlds::real_dir(&cache)?;
    let recipe = read_recipe(&install_item(&cache, pin).file, pin, version, false)?;
    let plan = versions::plan(root, version)?;
    Build {
        root,
        version,
        plan: &plan,
        pin,
        recipe: &recipe,
    }
    .materialize(&dir, None)
}

pub(crate) fn install(root: &Path, version: &str, loader: Loader, java: &Path) -> Check<()> {
    let pin = pin(version, loader)?;
    worlds::real_dir(root)?;
    path(root)?;
    check_pause()?;
    assets::processing();
    if launch(root, version, loader).is_ok() {
        return Ok(());
    }
    let cache = assets::folder(root, "loader-downloads")?;
    let item = install_item(&cache, pin);
    assets::fetch(&item, &assets::http())?;
    let recipe = read_recipe(&item.file, pin, version, true)?;
    let plan = versions::plan(root, version)?;
    let client = plan.jars.last().ok_or(BAD)?;
    let items = install::prepare(
        &cache,
        &recipe,
        client,
        &plan.json["downloads"]["client_mappings"],
    )?;
    check_pause()?;
    let base = assets::folder(root, "fg")?;
    let mut bytes = [0; 6];
    getrandom::fill(&mut bytes).map_err(|_| IO)?;
    let id = crate::lab::hex(&bytes);
    let dir = base.join(&id);
    fs::create_dir(&dir).map_err(|_| IO)?;
    let work = assets::folder(&dir, "work")?;
    let _clean = TemporaryProcessorFiles(&work);
    install::process(java, &work, &recipe, &items, &client.file)?;
    let build = Build {
        root,
        version,
        plan: &plan,
        pin,
        recipe: &recipe,
    };
    build.materialize(&dir, Some(&work))?;
    check_pause()?;
    // Publish only after every generated and copied runtime artifact matches.
    assets::atomic_write(&base.join(pin.tag), id.as_bytes())?;
    Ok(())
}

// Never recursively remove a generation. Only clean our own temporary files,
// and leave the directory in place if it contains any unknown entry.
struct TemporaryProcessorFiles<'a>(&'a Path);
impl Drop for TemporaryProcessorFiles<'_> {
    fn drop(&mut self) {
        if worlds::real_dir(self.0).is_err() {
            return;
        }
        for name in [
            "client.lzma",
            "MAPPINGS.txt",
            "MERGED_MAPPINGS.txt",
            "MC_SLIM.jar",
            "MC_SLIM.jar.cache",
            "MC_EXTRA.jar",
            "MC_EXTRA.jar.cache",
            "MC_SRG.jar",
            "PATCHED.jar",
        ] {
            let file = self.0.join(name);
            if worlds::single_file(&file) {
                let _ = fs::remove_file(file);
            }
        }
        let _ = fs::remove_dir(self.0);
    }
}
#[cfg(test)]
mod tests;
