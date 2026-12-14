use crate::library::regular;
use serde::Serialize;
use std::{
    collections::HashSet,
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Serialize, Debug)]
pub struct Runtime {
    version: String,
    major: u16,
    source: &'static str,
}

fn read_release(home: &Path, source: &'static str) -> Option<Runtime> {
    if crate::worlds::real_dir(&home.join("bin")).is_err()
        || !crate::worlds::single_file(&home.join("bin/java.exe"))
    {
        return None;
    }
    // Never execute a binary found in a user-selected folder.
    let text = release_text(home)?;
    if text.lines().any(|line| {
        line.strip_prefix("OS_ARCH=")
            .is_some_and(|arch| !matches!(arch.trim_matches('"'), "amd64" | "x86_64"))
    }) {
        return None;
    }
    parse_release(&text, source)
}

fn release_text(home: &Path) -> Option<String> {
    let mut data = String::new();
    crate::worlds::source(&home.join("release"))
        .ok()?
        .take(65537)
        .read_to_string(&mut data)
        .ok()?;
    (data.len() <= 65536).then_some(data)
}

fn parse_release(text: &str, source: &'static str) -> Option<Runtime> {
    let version = text
        .lines()
        .find_map(|l| l.strip_prefix("JAVA_VERSION="))?
        .trim()
        .trim_matches('"');
    if version.len() > 64
        || !version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_+".contains(&b))
    {
        return None;
    }
    let modern = version.strip_prefix("1.").unwrap_or(version);
    let major = modern.split(['.', '-', '_', '+']).next()?.parse().ok()?;
    if major == 0 {
        return None;
    }
    Some(Runtime {
        version: version.into(),
        major,
        source,
    })
}

#[derive(Default)]
struct Search {
    seen: HashSet<PathBuf>,
    found: Vec<Runtime>,
    inspected: usize,
}

// Hints for our own packaged runtimes only. Neither Java discovered in
// system folders nor an imported executable can enter the launch command.
pub(crate) fn matches_release(home: &Path, expected: &str) -> bool {
    let Some(data) = release_text(home) else {
        return false;
    };
    let field = |key: &str| {
        let mut values = data.lines().filter_map(|line| line.strip_prefix(key));
        let value = values.next()?.strip_prefix('"')?.strip_suffix('"')?;
        values.next().is_none().then_some(value)
    };
    field("JAVA_VERSION=") == Some(expected)
        && matches!(field("OS_ARCH="), Some("amd64" | "x86_64"))
        && field("OS_NAME=") == Some("Windows")
}

impl Search {
    fn check(&mut self, home: PathBuf, source: &'static str) {
        if self.seen.len() < 512
            && home.is_absolute()
            && !home.starts_with(r"\\")
            && self.seen.insert(home.clone())
        {
            if let Some(runtime) = read_release(&home, source) {
                self.found.push(runtime)
            }
        }
    }

    fn children(&mut self, dir: &Path, source: &'static str, depth: u8) {
        if depth == 0 || self.inspected >= 512 || crate::worlds::real_dir(dir).is_err() {
            return;
        }
        let Ok(items) = fs::read_dir(dir) else { return };
        for item in items.flatten().take(64) {
            // Count unsuccessful candidates too. Otherwise a tree with no
            // release files can expand to 64^3 directory probes.
            if self.inspected >= 512 {
                break;
            }
            self.inspected += 1;
            let path = item.path();
            if !regular(&path, true) {
                continue;
            }
            if regular(&path.join("release"), false) {
                self.check(path, source);
            } else if depth > 1 {
                self.children(&path, source, depth - 1);
            }
        }
    }
}

pub fn detect(game: Option<&Path>) -> Vec<Runtime> {
    let mut search = Search::default();
    if let Some(game) = game.filter(|g| regular(g, true)) {
        search.children(&game.join("runtime"), "游戏目录", 3);
    }
    if let Some(dir) = env::var_os("APPDATA") {
        search.children(
            &PathBuf::from(dir).join(".minecraft/runtime"),
            "Minecraft 运行环境",
            3,
        );
    }
    if let Some(dir) = env::var_os("LOCALAPPDATA") {
        search.children(
            &PathBuf::from(dir)
                .join("Packages/Microsoft.4297127D64EC6_8wekyb3d8bbwe/LocalCache/Local/runtime"),
            "Minecraft 运行环境",
            3,
        );
    }
    if let Some(dir) = env::var_os("JAVA_HOME") {
        search.check(dir.into(), "JAVA_HOME");
    }
    if let Some(dirs) = env::var_os("PATH") {
        for dir in env::split_paths(&dirs)
            .filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("bin")))
        {
            if let Some(parent) = dir.parent() {
                search.check(parent.to_owned(), "系统路径");
            }
        }
    }
    if let Some(dir) = env::var_os("ProgramFiles") {
        for folder in ["Java", "Eclipse Adoptium", "Microsoft", "Zulu", "BellSoft"] {
            search.children(&Path::new(&dir).join(folder), "本机安装", 1);
        }
    }
    search.found.sort_by_key(|v| std::cmp::Reverse(v.major));
    search.found
}

#[tauri::command]
pub async fn inspect_java() -> Result<Vec<Runtime>, String> {
    tauri::async_runtime::spawn_blocking(|| detect(None))
        .await
        .map_err(|_| "Java 检查中断，请重试。".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_formats() {
        for (version, major) in [
            ("1.8.0_391", 8),
            ("25.0.1", 25),
            ("21-ea", 21),
            ("17+12", 17),
        ] {
            assert_eq!(
                parse_release(&format!("JAVA_VERSION=\"{version}\"\r\n"), "test")
                    .unwrap()
                    .major,
                major
            );
        }
        for text in [
            "JAVA_VERSION=0",
            "OTHER=17",
            "JAVA_VERSION=unknown",
            "JAVA_VERSION=25/invalid",
        ] {
            assert!(parse_release(text, "test").is_none());
        }
    }

    #[test]
    fn runtime_requires_pair() {
        let dir = env::temp_dir().join(format!("redtick-java-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let home = dir.join("jre/windows-x64/jre");
        fs::create_dir_all(home.join("bin")).unwrap();
        fs::write(home.join("release"), "JAVA_VERSION=\"25.0.1\"").unwrap();
        let mut search = Search::default();
        search.children(&dir, "test", 3);
        assert!(search.found.is_empty());
        fs::write(home.join("bin/java.exe"), "never execute this marker").unwrap();
        let mut search = Search::default();
        search.children(&dir, "test", 3);
        search.children(&dir, "test", 3);
        assert_eq!(search.found.len(), 1);
        assert_eq!(search.found[0].major, 25);
        let release = home.join("release");
        fs::write(&release, "JAVA_VERSION=\"25.0.1\"\nOS_ARCH=\"x86\"").unwrap();
        assert!(read_release(&home, "test").is_none());
        fs::write(
            &release,
            format!("JAVA_VERSION=\"25.0.1\"\n{}", "a".repeat(65537)),
        )
        .unwrap();
        assert!(read_release(&home, "test").is_none());
        let mut search = Search {
            inspected: 511,
            ..Default::default()
        };
        search.children(&dir, "test", 3);
        assert_eq!(search.inspected, 512);
        assert!(search.found.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
