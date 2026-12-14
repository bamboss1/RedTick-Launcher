//! Provider-specific catalogues. The release feed and installer allowlist
//! are deliberately independent. Only reviewed builds reach the installer.
use super::{get, json, label, Cache, Check, BAD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Fabric,
    Forge,
    Neoforge,
    Quilt,
    LegacyFabric,
    Ornithe,
}

#[derive(Default, Serialize)]
pub struct Builds {
    pub versions: Vec<String>,
    pub latest: Option<String>,
    pub recommended: Option<String>,
    pub profile_libraries: Option<usize>,
}

pub(super) trait LoaderProvider {
    fn catalogue(self, game: &str) -> Check<Builds>;
}

impl Source {
    pub(super) fn query(self, game: &str, build: Option<&str>) -> Check<Builds> {
        if let Some(build) = build {
            if self != Self::Fabric || !identifier(build) || !identifier(game) {
                return Err(BAD);
            }
            let profile = json(&format!(
                "https://meta.fabricmc.net/v2/versions/loader/{game}/{build}/profile/json"
            ))?;
            let libs = profile["libraries"].as_array().ok_or(BAD)?;
            if profile["inheritsFrom"] != game
                || !libs
                    .iter()
                    .any(|l| l["name"] == format!("net.fabricmc:fabric-loader:{build}"))
            {
                return Err(BAD);
            }
            return Ok(Builds {
                versions: vec![build.to_owned()],
                profile_libraries: Some(libs.len()),
                ..Default::default()
            });
        }
        self.catalogue(game)
    }
}

fn identifier(s: &str) -> bool {
    label(s)
        && !s.contains("..")
        && s != "."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
}

// Maven metadata has one flat <versions> element. Parse only literal version
// identifiers, never resolve entities, download a DTD, or evaluate an installer.
fn maven(bytes: &[u8]) -> Check<Vec<String>> {
    let text = std::str::from_utf8(bytes).map_err(|_| BAD)?;
    if text.contains("<!") || text.contains('&') {
        return Err(BAD);
    }
    let mut body = text
        .split_once("<versions>")
        .and_then(|(_, s)| s.split_once("</versions>"))
        .ok_or(BAD)?
        .0
        .trim();
    let mut entries = Vec::new();
    while !body.is_empty() {
        let (v, tail) = body
            .strip_prefix("<version>")
            .and_then(|x| x.split_once("</version>"))
            .ok_or(BAD)?;
        if !identifier(v) || entries.len() >= 50000 {
            return Err(BAD);
        }
        entries.push(v.to_owned());
        body = tail.trim_start();
    }
    if entries.is_empty() {
        return Err(BAD);
    }
    Ok(entries)
}

fn forge_index() -> Check<Vec<String>> {
    let xml = "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";
    get(xml, 4 * 1024 * 1024)
        .and_then(|bytes| maven(&bytes))
        .or_else(|_| {
            let backup = json(
                "https://files.minecraftforge.net/net/minecraftforge/forge/maven-metadata.json",
            )?;
            backup
                .as_object()
                .ok_or(BAD)?
                .values()
                .try_fold(Vec::new(), |mut rows, group| {
                    for item in group.as_array().ok_or(BAD)? {
                        let name = item.as_str().filter(|s| identifier(s)).ok_or(BAD)?;
                        if rows.len() >= 50000 {
                            return Err(BAD);
                        }
                        rows.push(name.to_owned());
                    }
                    Ok(rows)
                })
        })
}

fn forge(game: &str) -> Check<Builds> {
    static MAVEN: Cache<Vec<String>> = Cache::new();
    static PROMOS: Cache<Value> = Cache::new();
    let all = MAVEN.read(false, forge_index)?;
    let prefix = format!("{game}-");
    let mut out = Builds {
        versions: all
            .iter()
            .filter_map(|v| v.strip_prefix(&prefix).map(str::to_owned))
            .collect(),
        ..Default::default()
    };
    if !out.versions.is_empty() {
        if let Ok(meta) = PROMOS.read(false, || {
            json("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json")
        }) {
            let get = |tag: &str| {
                meta["promos"][format!("{game}-{tag}")]
                    .as_str()
                    .filter(|name| out.versions.iter().any(|v| v.as_str() == *name))
                    .map(str::to_owned)
            };
            out.recommended = get("recommended");
            out.latest = get("latest");
        }
    }
    Ok(out)
}

// https://docs.neoforged.net/docs/gettingstarted/versioning/
// 1.21 → 21.0.x, 1.21.1 → 21.1.x, 26.1 → 26.1.0.x. Snapshot
// qualifiers are explicit Maven build metadata and must never match GA.
fn neo_prefix(game: &str) -> Option<(String, Option<&str>)> {
    let (base, qualifier) = game
        .split_once('-')
        .map_or((game, None), |(base, q)| (base, Some(q)));
    let parts: Vec<_> = base
        .split('.')
        .map(str::parse::<u16>)
        .collect::<Result<_, _>>()
        .ok()?;
    let (line, minor, patch) = match parts.as_slice() {
        [a, b] => (*a, *b, 0),
        [a, b, c] => (*a, *b, *c),
        _ => return None,
    };
    match line {
        1 => Some((format!("{minor}.{patch}."), qualifier)),
        26.. => Some((format!("{line}.{minor}.{patch}."), qualifier)),
        _ => None,
    }
}

fn neo(game: &str) -> Check<Builds> {
    static OLD: Cache<Vec<String>> = Cache::new();
    static CURRENT: Cache<Vec<String>> = Cache::new();
    let legacy = game == "1.20.1";
    let (cache, prefix, qualifier) = if legacy {
        (&OLD, format!("{game}-"), None)
    } else {
        let Some((prefix, q)) = neo_prefix(game) else {
            return Ok(Builds::default());
        };
        (&CURRENT, prefix, q)
    };
    let rows = cache.read(false, || {
        maven(&crate::forge::transport::neo_catalogue(legacy)?)
    })?;
    let versions = rows
        .iter()
        .filter(|v| v.starts_with(&prefix) && v.split_once('+').map(|(_, q)| q) == qualifier)
        .cloned()
        .collect();
    Ok(Builds {
        versions,
        ..Default::default()
    })
}

impl LoaderProvider for Source {
    fn catalogue(self, game: &str) -> Check<Builds> {
        if !identifier(game) {
            return Err("该版本的命名不适用于此加载器查询。");
        }
        let base = match self {
            Self::Fabric => "https://meta.fabricmc.net/v2/versions/loader",
            Self::Quilt => "https://meta.quiltmc.org/v3/versions/loader",
            Self::LegacyFabric => "https://meta.legacyfabric.net/v2/versions/loader",
            Self::Ornithe => "https://meta.ornithemc.net/v3/versions/fabric-loader",
            Self::Forge => return forge(game),
            Self::Neoforge => return neo(game),
        };
        let feed = json(&format!("{base}/{game}"))?;
        let mut seen = HashSet::new();
        let mut out = Builds::default();
        for row in feed.as_array().ok_or(BAD)? {
            let version = row["loader"]["version"]
                .as_str()
                .filter(|s| identifier(s))
                .ok_or(BAD)?;
            if seen.insert(version) {
                out.versions.push(version.to_owned());
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_xml_and_exact_game_prefixes() {
        assert_eq!(maven(b"<versions>\n <version>1.20.1-47.1.0</version> <version>26.1.0.1-beta</version></versions>").unwrap().len(),2);
        for bad in [
            "<!DOCTYPE x><versions></versions>",
            "<versions><version>../../x</version></versions>",
            "<versions><version>v</versions>",
        ] {
            assert!(maven(bad.as_bytes()).is_err())
        }
        assert_eq!(neo_prefix("1.21"), Some(("21.0.".into(), None)));
        assert_eq!(neo_prefix("1.21.1"), Some(("21.1.".into(), None)));
        assert_eq!(
            neo_prefix("26.1-snapshot-10"),
            Some(("26.1.0.".into(), Some("snapshot-10")))
        );
        assert_eq!(neo_prefix("26.1.1"), Some(("26.1.1.".into(), None)));
        assert!(neo_prefix("25w14craftmine").is_none());
    }
}
