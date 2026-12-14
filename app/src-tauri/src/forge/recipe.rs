use super::*;
use serde::Deserialize;
use std::io::{Cursor, Read};

pub(super) struct Pin {
    pub tag: &'static str,
    pub url: &'static str,
    pub sha: &'static str,
    pub size: u64,
    pub outputs: [(&'static str, u64, &'static str); 4],
}

// SHA-256 of the official installer and independently regenerated client outputs.
// Do not trust output fingerprints supplied by a local profile or earlier run.
const FORGE:Pin=Pin{
    tag:"forge",
    url:"https://maven.minecraftforge.net/net/minecraftforge/forge/1.20.1-47.4.28/forge-1.20.1-47.4.28-installer.jar",
    sha:"d615397a6b2f1e99d4b454e2db2b4ca2e94be91d5e0243c8c7e023d965db39e7",
    size:8859760,
    outputs:[
        ("MC_EXTRA",10436626,"f43d1ac034a8907edab190a17501fd4ca2b0af107d4231da364eeca8ab5ee317"),
        ("MC_SLIM",12592249,"b554e0780b332f4269b4f05586b19987a62cb3bd7917a8ef9c4c0bc92b642a8e"),
        ("MC_SRG",18842082,"e2e940fe7ca0a9fba5a5c11ad2cf3e2f7df91bbf51d12af22cdde7af18adc344"),
        ("PATCHED",4848997,"fcf268af27185c20922944615131a60bb31d5dc4dd08db31e5c19f75d8c81c83")
    ]
};
const NEO:Pin=Pin{
    tag:"neo",
    url:"https://maven.neoforged.net/releases/net/neoforged/neoforge/21.1.268/neoforge-21.1.268-installer.jar",
    sha:"6e9da1f350ab34b303ebdec2d446389bd176632d84b61f7ba52eb5a80086c8ff",
    size:6992416,
    outputs:[
        ("MC_EXTRA",12372293,"fd02f80f4eec9dfaa1714cb62595d013cbac03d52d19dd0623d1922b999c40b7"),
        ("MC_SLIM",14464635,"93224371dda52351038d0957e392729e692dce031f55ae29ea4b47d909433a5c"),
        ("MC_SRG",18725656,"a649bd3ce77f122d0f83ae1b37b4b303e662470f928b9bee5fbc76580805ffd4"),
        ("PATCHED",5698522,"374997701b28d3c9374d5dd5fa8bdd96e4143a6786ccba660246b4451a0be23d")
    ]
};
pub(super) fn pin(mc: &str, loader: Loader) -> Check<&'static Pin> {
    match (mc, loader) {
        ("1.20.1", Loader::Forge) => Ok(&FORGE),
        ("1.21.1", Loader::NeoForge) => Ok(&NEO),
        _ => Err("此版本不支持所选加载器，请重新选择游戏版本。"),
    }
}
#[derive(Deserialize)]
pub(super) struct Artifact {
    pub path: String,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}
#[derive(Deserialize)]
pub(super) struct Downloads {
    pub artifact: Artifact,
}
#[derive(Deserialize)]
pub(super) struct Library {
    pub name: String,
    pub downloads: Downloads,
}
#[derive(Deserialize)]
pub(super) struct Processor {
    #[serde(default)]
    pub sides: Vec<String>,
    pub jar: String,
    pub classpath: Vec<String>,
    pub args: Vec<String>,
}
#[derive(Deserialize)]
pub(super) struct Profile {
    minecraft: String,
    pub libraries: Vec<Library>,
    pub data: Value,
    pub processors: Vec<Processor>,
}
#[derive(Deserialize)]
pub(super) struct Args {
    pub jvm: Vec<String>,
    pub game: Vec<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Version {
    inherits_from: String,
    pub main_class: String,
    pub libraries: Vec<Library>,
    pub arguments: Args,
}
pub(super) struct Recipe {
    pub version: Version,
    pub profile: Profile,
    pub binpatch: Vec<u8>,
}
pub(super) fn digest(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
pub(super) fn safe(relative: &str) -> bool {
    relative.split('/').all(|part| {
        !part.is_empty()
            && !part.starts_with('.')
            && !part.ends_with('.')
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-+".contains(&c))
    })
}
pub(super) fn install_item(root: &Path, pin: &Pin) -> Item {
    Item {
        file: root.join(format!("{}-installer.jar", pin.tag)),
        url: pin.url.into(),
        hash: pin.sha.into(),
        size: Some(pin.size),
    }
}
pub(super) fn read_recipe(file: &Path, pin: &Pin, mc: &str, patch: bool) -> Check<Recipe> {
    let mut bytes = Vec::new();
    worlds::source(file)?
        .take(pin.size + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD)?;
    if bytes.len() as u64 != pin.size || !assets::hash_ok(&bytes, pin.sha) {
        return Err(BAD);
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| BAD)?;
    let mut entry = |name: &str, max: u64| -> Check<Vec<u8>> {
        let mut data = Vec::new();
        zip.by_name(name)
            .map_err(|_| BAD)?
            .take(max + 1)
            .read_to_end(&mut data)
            .map_err(|_| BAD)?;
        if data.len() as u64 > max {
            return Err(BAD);
        }
        Ok(data)
    };
    let version: Version =
        serde_json::from_slice(&entry("version.json", 512 * 1024)?).map_err(|_| BAD)?;
    let profile: Profile =
        serde_json::from_slice(&entry("install_profile.json", 512 * 1024)?).map_err(|_| BAD)?;
    let binpatch = if patch {
        entry("data/client.lzma", 12 * 1024 * 1024)?
    } else {
        Vec::new()
    };
    if profile.minecraft != mc
        || version.inherits_from != mc
        || version.main_class != "cpw.mods.bootstraplauncher.BootstrapLauncher"
    {
        return Err(BAD);
    }
    for lib in profile.libraries.iter().chain(&version.libraries) {
        let a = &lib.downloads.artifact;
        if !digest(&a.sha1)
            || !(1..=32 * 1024 * 1024).contains(&a.size)
            || !safe(&a.path)
            || ![
                "https://maven.minecraftforge.net/",
                "https://maven.neoforged.net/releases/",
                "https://libraries.minecraft.net/",
            ]
            .iter()
            .any(|base| a.url.strip_prefix(base) == Some(&a.path))
        {
            return Err(BAD);
        }
    }
    Ok(Recipe {
        version,
        profile,
        binpatch,
    })
}
pub(super) fn output_path(recipe: &Recipe, name: &str) -> Check<String> {
    let key = recipe.profile.data[name]["client"]
        .as_str()
        .ok_or(BAD)?
        .trim_matches(['[', ']']);
    let parts = key.split(':').collect::<Vec<_>>();
    let [group, artifact, version, classifier] = parts.as_slice() else {
        return Err(BAD);
    };
    let path = format!(
        "{}/{artifact}/{version}/{artifact}-{version}-{classifier}.jar",
        group.replace('.', "/")
    );
    if !safe(&path) {
        return Err(BAD);
    }
    Ok(path)
}
