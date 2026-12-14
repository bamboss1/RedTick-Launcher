//! Allowlisted Mojang Java Edition versions. User input only selects a known record.
//! Each release has a small fixed SHA-256 manifest pin. JARs and large
//! assets live in RedTick's shared, content-addressed cache, never in PCL2.
use crate::{
    assets::{self, Item, Progress},
    lab,
    library::regular,
    packs, profiles, runtime,
};
use serde::Serialize;
use serde_json::Value;
use std::{fs, io::Read, path::Path};

type Check<T> = Result<T, &'static str>;
const UNSUPPORTED: &str = "该版本不在支持列表中。";
const BAD: &str = "官方版本文件缺失或校验失败，请重新安装或修复此版本。";
const FIELDS: &str = "此版本的文件清单不符合要求。";

#[derive(Clone, Copy)]
struct Pin {
    id: &'static str,
    date: &'static str,
    sha1: &'static str,
    sha256: &'static str,
    major: u16,
    snapshot: bool,
    series: Option<&'static str>,
}
fn pins() -> impl Iterator<Item = Pin> {
    static INDEX: std::sync::LazyLock<Vec<Pin>> = std::sync::LazyLock::new(|| {
        let mut versions: Vec<_> = PINS
            .lines()
            .chain(include_str!("historical.txt").lines())
            .chain(include_str!("additional.tsv").lines())
            .filter_map(|line| {
                // A few historical Mojang IDs contain spaces.
                let mut p = line.split(if line.contains('\t') { '\t' } else { ' ' });
                let id = p.next()?;
                Some(Pin {
                    id,
                    date: p.next()?,
                    sha1: p.next()?,
                    sha256: p.next()?,
                    major: p.next().unwrap_or("25").parse().ok()?,
                    snapshot: p
                        .next()
                        .map_or_else(|| id.contains('-'), |kind| kind == "snapshot"),
                    series: p.next(),
                })
            })
            .collect();
        versions.sort_by_key(|p| std::cmp::Reverse(p.date));
        versions
    });
    INDEX.iter().copied()
}
fn pin(id: &str) -> Check<Pin> {
    static BY_ID: std::sync::LazyLock<std::collections::HashMap<&'static str, Pin>> =
        std::sync::LazyLock::new(|| pins().map(|p| (p.id, p)).collect());
    BY_ID.get(id).copied().ok_or(UNSUPPORTED)
}
pub(crate) fn supported(id: &str) -> bool {
    pin(id).is_ok()
}

// Never treat a new upstream descriptor under an old ID as a verified install.
pub(crate) fn pinned_descriptor(id: &str, sha1: &str) -> Option<&'static str> {
    pin(id).ok().filter(|p| p.sha1 == sha1).map(|p| p.sha256)
}

pub(crate) fn required(version: &str) -> Check<u16> {
    // 1.17 specifies the short-lived Java 16. Use our verified Java 17 LTS.
    Ok(pin(version)?.runtime())
}
#[tauri::command]
pub fn runtime_required(version: String) -> Check<u16> {
    required(&version)
}

pub(crate) fn compatible(version: &str, loader: profiles::Loader) -> bool {
    use profiles::Loader::*;
    match loader {
        Vanilla => supported(version),
        Fabric193 | Fabric201 => {
            (version.starts_with("26.") && supported(version))
                || (loader == Fabric201 && supported(version) && intermediary(version).is_some())
        }
        Forge | NeoForge => crate::forge::supports(version, loader),
    }
}
// Only use intermediary builds present in the verified Fabric Maven lock.
fn intermediary(version: &str) -> Option<(&'static str, u64)> {
    static MAPPINGS: std::sync::LazyLock<
        std::collections::HashMap<&'static str, (&'static str, u64)>,
    > = std::sync::LazyLock::new(|| {
        include_str!("intermediary.txt")
            .lines()
            .filter_map(|line| {
                let mut p = line.split_ascii_whitespace();
                Some((p.next()?, (p.next()?, p.next()?.parse().ok()?)))
            })
            .collect()
    });
    MAPPINGS.get(version).copied()
}
pub(crate) fn mapping(root: &Path, version: &str) -> Option<Item> {
    let (hash, size) = intermediary(version)?;
    Some(Item{
        file:root.join(format!("{hash}.jar")),
        url:format!("https://maven.fabricmc.net/net/fabricmc/intermediary/{version}/intermediary-{version}.jar"),
        hash:hash.to_owned(),size:Some(size)
    })
}
impl Pin {
    fn runtime(self) -> u16 {
        if self.major == 16 {
            17
        } else {
            self.major
        }
    }
    fn manifest(self, root: &Path) -> Item {
        let name = if self.id == "26.2" {
            "version.json".to_owned()
        } else {
            format!("version-{}.json", self.id)
        };
        Item {
            file: root.join(name),
            url: format!(
                "https://piston-meta.mojang.com/v1/packages/{}/{}.json",
                self.sha1,
                self.id.replace(' ', "%20")
            ),
            hash: self.sha256.to_owned(),
            size: None,
        }
    }
}

pub(crate) struct Plan {
    pub json: Value,
    pub jars: Vec<Item>,
    pub index: Item,
    pub natives: Vec<std::path::PathBuf>,
}
fn artifact<'a>(value: &'a Value, host: &str) -> Check<(&'a str, &'a str, u64)> {
    let hash = value["sha1"].as_str().ok_or(FIELDS)?;
    let url = value["url"].as_str().ok_or(FIELDS)?;
    let size = value["size"].as_u64().ok_or(FIELDS)?;
    if hash.len() != 40
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
        || !url.starts_with(host)
        || url.contains("..")
        || !(1..=64 * 1024 * 1024).contains(&size)
    {
        return Err(FIELDS);
    }
    Ok((hash, url, size))
}

// Legacy manifests point at the previous Mojang hosts. Accept only the exact
// hash path and fetch the identical object from the current official CDN.
fn official_object(original: &str, hosts: &[&str; 2], path: &str) -> Option<String> {
    hosts
        .iter()
        .any(|host| original == format!("https://{host}{path}"))
        .then(|| format!("https://{}{path}", hosts[0]))
}

pub(crate) fn client_url(original: &str, hash: &str) -> Option<String> {
    if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    official_object(
        original,
        &["piston-data.mojang.com", "launcher.mojang.com"],
        &format!("/v1/objects/{hash}/client.jar"),
    )
}

pub(crate) fn plan(root: &Path, version: &str) -> Check<Plan> {
    let pin = pin(version)?;
    let manifest = pin.manifest(root);
    if !regular(root, true) || !regular(&manifest.file, false) {
        return Err(BAD);
    }
    let mut bytes = Vec::new();
    fs::File::open(&manifest.file)
        .map_err(|_| BAD)?
        .take(1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD)?;
    parse_plan(root, pin, &bytes)
}

fn parse_plan(root: &Path, pin: Pin, bytes: &[u8]) -> Check<Plan> {
    if !assets::hash_ok(bytes, pin.sha256) {
        return Err(BAD);
    }
    let json: Value = serde_json::from_slice(bytes).map_err(|_| FIELDS)?;
    if json["id"] != pin.id
        || json["mainClass"] != lab::MAIN
        || json["type"] != if pin.snapshot { "snapshot" } else { "release" }
        || json["javaVersion"]["majorVersion"] != pin.major
    {
        return Err(FIELDS);
    }
    let mut jars = vec![];
    let mut natives = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut add = |value: &Value, host: &str| -> Check<()> {
        let (hash, url, size) = artifact(value, host)?;
        if pin.major != 25 && !seen.insert(hash.to_owned()) {
            return Ok(());
        }
        jars.push(Item {
            file: root.join(format!("{hash}.jar")),
            url: url.to_owned(),
            hash: hash.to_owned(),
            size: Some(size),
        });
        Ok(())
    };
    for lib in json["libraries"].as_array().ok_or(FIELDS)? {
        if lab::enabled(lib)? {
            let host = "https://libraries.minecraft.net/";
            let artifact = &lib["downloads"]["artifact"];
            // Use the same patched API/core pair as Mojang 1.20.1 for legacy clients.
            let patched;
            if let Some(name) = lib["name"].as_str().filter(|s| {
                s.starts_with("org.apache.logging.log4j:")
                    && matches!(
                        s.rsplit(':').next(),
                        Some("2.0-beta9" | "2.0-rc2" | "2.8.1" | "2.14.1" | "2.17.0")
                    )
                    && !s.contains("slf4j")
            }) {
                let (id, sha1, size) = match name.split(':').nth(1) {
                    Some("log4j-api") => (
                        "log4j-api",
                        "ea1b37f38c327596b216542bc636cfdc0b8036fa",
                        317566,
                    ),
                    Some("log4j-core") => (
                        "log4j-core",
                        "3b6eeb4de4c49c0fe38a4ee27188ff5fee44d0bb",
                        1864386,
                    ),
                    _ => return Err(FIELDS),
                };
                patched = serde_json::json!({"url":format!("{host}org/apache/logging/log4j/{id}/2.19.0/{id}-2.19.0.jar"),"sha1":sha1,"size":size});
                add(&patched, host)?;
            } else if !artifact.is_null() {
                add(artifact, host)?;
            } else if lib["natives"]["windows"].is_null() {
                // 22w18a and 22w19a declare this Linux-only native without OS rules.
                if lib["name"] != "io.netty:netty-transport-native-epoll:4.1.77.Final"
                    || lib["natives"] != serde_json::json!({"linux":"linux-x86_64"})
                {
                    return Err(FIELDS);
                }
            }
            if let Some(classifier) = lib["natives"]["windows"].as_str() {
                let classifier = match classifier {
                    "natives-windows" => classifier,
                    "natives-windows-${arch}" => "natives-windows-64",
                    _ => return Err(FIELDS),
                };
                let item = &lib["downloads"]["classifiers"][classifier];
                add(item, host)?;
                natives.push(root.join(format!("{}.jar", item["sha1"].as_str().ok_or(FIELDS)?)));
            }
        }
    }
    let mut client = json["downloads"]["client"].clone();
    let hash = client["sha1"].as_str().ok_or(FIELDS)?;
    let url = client_url(client["url"].as_str().ok_or(FIELDS)?, hash).ok_or(FIELDS)?;
    client["url"] = Value::String(url);
    add(&client, "https://piston-data.mojang.com/v1/objects/")?;
    natives.sort();
    natives.dedup();
    let asset = &json["assetIndex"];
    let id = asset["id"].as_str().ok_or(FIELDS)?;
    let (hash, original, size) = artifact(asset, "https://")?;
    let url = official_object(
        original,
        &["piston-meta.mojang.com", "launchermeta.mojang.com"],
        &format!("/v1/packages/{hash}/{id}.json"),
    )
    .ok_or(FIELDS)?;
    if id.len() > 24
        || (!matches!(id, "1.14-af" | "1.9-aprilfools" | "14w31a" | "14w25a")
            && !id
                .split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())))
        || size > 4 * 1024 * 1024
    {
        return Err(FIELDS);
    }
    let index = Item {
        file: root.join("assets/indexes").join(format!("{id}.json")),
        url,
        hash: hash.to_owned(),
        size: Some(size),
    };
    Ok(Plan {
        json,
        jars,
        index,
        natives,
    })
}

#[derive(Serialize)]
pub struct Version {
    id: &'static str,
    snapshot: bool,
    date: &'static str,
    installed: bool,
    series: Option<&'static str>,
    java: u16,
    loaders: Vec<profiles::Loader>,
}

// Cheap local presence check for the list. The install and launch paths rehash every file.
fn present(root: &Path, pin: Pin) -> bool {
    if pin.id != "26.2" && !regular(&root.join(format!("verified-{}", pin.id)), false) {
        return false;
    }
    let Ok(plan) = plan(root, pin.id) else {
        return false;
    };
    let assets = root.join("assets");
    regular(&assets, true)
        && regular(&assets.join("indexes"), true)
        && regular(&assets.join("objects"), true)
        && regular(&plan.index.file, false)
        && plan.jars.iter().all(|jar| {
            regular(&jar.file, false)
                && fs::metadata(&jar.file).is_ok_and(|m| Some(m.len()) == jar.size)
        })
}

#[tauri::command]
pub async fn list_versions() -> Result<Vec<Version>, String> {
    tauri::async_runtime::spawn_blocking(|| -> Check<Vec<Version>> {
        let root = assets::lab_root()?;
        Ok(pins()
            .map(|pin| Version {
                id: pin.id,
                snapshot: pin.snapshot,
                date: pin.date,
                installed: present(&root, pin),
                series: pin.series,
                java: pin.runtime(),
                loaders: {
                    use profiles::Loader::*;
                    [Vanilla, Fabric201, Fabric193, Forge, NeoForge]
                        .into_iter()
                        .filter(|&l| compatible(pin.id, l))
                        .collect()
                },
            })
            .collect())
    })
    .await
    .map_err(|_| "检查版本时中断。")?
    .map_err(String::from)
}

// Cheap hint only. The actual launch path still revalidates every file.
pub(crate) fn needs_install(root: &Path, version: &str) -> bool {
    pin(version).is_ok_and(|p| !regular(&p.manifest(root).file, false))
        || !required(version).is_ok_and(|major| runtime::present(root, major))
}

fn install(root: &Path, pin: Pin, loader: Option<profiles::Loader>) -> Check<()> {
    if !regular(root, true) {
        return Err(BAD);
    }
    if loader.is_some_and(|l| !compatible(pin.id, l)) {
        return Err("该加载器不支持此游戏版本。");
    }
    let agent = assets::http();
    let downloaded = assets::fetch(&pin.manifest(root), &agent)?;
    let mut plan = plan(root, pin.id)?;
    if loader == Some(profiles::Loader::Fabric201) {
        if let Some(map) = mapping(root, pin.id) {
            plan.jars.push(map);
        }
    }
    assets::transfer_with(root, plan.index, plan.jars, &agent, downloaded, loader)?;
    if let Some(l @ (profiles::Loader::Forge | profiles::Loader::NeoForge)) = loader {
        let java = runtime::resolve(root, pin.runtime(), None)?;
        crate::forge::install(root, pin.id, l, &java)?;
    }
    if pin.id != "26.2" {
        assets::atomic_write(
            &root.join(format!("verified-{}", pin.id)),
            pin.sha256.as_bytes(),
        )?;
    }
    Ok(())
}

#[tauri::command]
pub async fn install_version(
    version: String,
    loader: Option<profiles::Loader>,
) -> Result<Progress, String> {
    let pin = pin(&version)?;
    if loader.is_some_and(|l| !compatible(pin.id, l)) {
        return Err("不兼容的加载器。".into());
    }
    assets::begin_repair(pin.id, loader)?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let root = assets::lab_root()?;
        runtime::ensure(&root, pin.runtime())?;
        install(&root, pin, loader)
    })
    .await
    .unwrap_or(Err("版本安装中断，请重试。"));
    Ok(assets::finish(result))
}

#[derive(Serialize)]
pub struct Target {
    id: String,
    game: String,
}

/// Preview the exact final path without creating an instance or accepting a path from IPC.
#[tauri::command]
pub fn installation_target() -> Check<Target> {
    let root = assets::lab_root()?;
    let instances = assets::folder(&root, "instances")?;
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).map_err(|_| "无法分配新实例 ID。")?;
    let id = lab::hex(&bytes);
    let game = instances
        .join(&id)
        .join("game")
        .to_string_lossy()
        .into_owned();
    Ok(Target { id, game })
}

// The draft is not in the catalogue yet. Mirror profiles::selected without
// replacing a hidden instance override or freezing a previous global choice.
fn check_install_java(root: &Path, profile: &profiles::Instance, required: u16) -> Check<()> {
    let selected = if profile.inherit {
        crate::preferences::read(root)?.java
    } else {
        profile.java
    };
    runtime::check_selection(required, selected)
}

/// Java, pinned game files and the optional pack must all succeed before publication.
#[tauri::command]
pub async fn create_installation(
    profile: profiles::Instance,
    ticket: Option<String>,
) -> Check<profiles::Catalogue> {
    let pin = pin(&profile.version)?;
    profiles::validate(&profile)?;
    assets::begin_install(pin.id, &profile, ticket.is_some())?;
    let plan = match packs::reserve(&profile, ticket.as_deref()) {
        Ok(plan) => plan,
        Err(error) => {
            assets::finish(Err(error));
            return Err(error);
        }
    };
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let root = assets::lab_root()?;
        // Resumed installations enter here too. Check before any downloads.
        check_install_java(&root, &profile, pin.runtime())?;
        runtime::ensure(&root, pin.runtime())?;
        packs::stage("game")?;
        install(&root, pin, Some(profile.loader))?;
        check_install_java(&root, &profile, pin.runtime())?;
        packs::prepare_new(&root, profile, plan.as_ref())
    })
    .await
    .unwrap_or(Err("安装中断，请重试。"));
    let result = outcome.as_ref().map(|_| ()).map_err(|error| *error);
    packs::finish(result);
    assets::finish(result);
    outcome
}

// Exported from https://piston-meta.mojang.com/mc/game/version_manifest_v2.json on 2026-12-13.
// id | releaseTime (UTC) | official SHA-1 URL key | SHA-256 of the verified descriptor.
const PINS:&str = "\
26.4.1-rc-1 2026-12-10 0199d159e77f2117eca92d91d901a339599b61fe c7fc3afd77298351c7b1178cc1bf049452362f271e6cc91a6274b9d6b33909fe
26.4 2026-12-08 3a6156214e8e872d28b5b9e8a0ec6d668db7508c aecd9e63fe0361b934a76b5e41332ef571c2e2977ee68fdc9f4cbb79b5a37c76
26.4-rc-2 2026-12-07 26b6d95dfd8834d35ea2b24d885c13e4a38c88da fdfb0c1ef5716afc896ca6462121224db558ecdf491910ce05142b1913e78ca6
26.4-rc-1 2026-12-03 0a6411171693b914eb9fd49015d41f6a6d843395 d2010587efd25ca951fa44a7eb2306684f3f1da7c03a5f12d3f3a98b8ba57261
26.4-pre-3 2026-12-01 6a8337e6a05582b876b3200c42b590cdfa7b79f8 cea730539afc306c8881c20c2aacd9c47582ec0c2ef92edcc84b860f1863057b
26.4-pre-2 2026-11-27 0d4e81636b6521c3cbc2488abbf6f964097b2d7e a61b97156a0f4e742c8ec07e4f38b328c19b8854f1c2c2025dc10f8e4b8c6b56
26.4-pre-1 2026-11-24 875908ec78b750947ea212ba241d2cb8330c25c0 a8b444821ba10ffa2c9dd13a232a2bb64e9bd62f78c5bbd875aaf8615823036f
26.4-snapshot-10 2026-11-17 0d982e186e78037806f08584771830137f6fd76c 815ddc104c508ad8fe75056f3020424d11f187951ed04a9456e239bfadb5cb50
26.4-snapshot-9 2026-11-17 811e9d1cf8687f76fef71bd994495b661a4a48bd a4c6c1ea82c1979802ee9cdedc4cb1a92a779839d650ce5957a610bb2210095d
26.4-snapshot-8 2026-11-10 1bc7f6e749fa90ffe5049113b7c6372d987b0620 78e3bc5eadb98c2b2301088b805294705bcd11380da7205224320aeaa52f559c
26.4-snapshot-7 2026-11-03 185f1de25c3b6f186346bfaa769983b776bf788c ddd6aef208a5beeb508ece0f719e3d7c639e849df5f6125502e6408511b8d9ce
26.4-snapshot-6 2026-10-27 87f9bb6faff5aa0fe36f228a749085b2fb4119f2 999351a6f61db7c9372b713a0062b799da4c8ac59555056abd1c86b30231971b
26.4-snapshot-5 2026-10-20 1eeebeaae3be35f7b6964befd9295388a3f41b4f 99adb3ae0d26ab80f5144d58be87e87cf5c12a0e10644802c1d1028209c42a78
26.4-snapshot-4 2026-10-13 e8b118cf4e986910b95bf372e932c23d71c62ad6 c53d4808f7a8a2b53605716bf56327ea9be199a752e538f89009f136e8a05fbe
26.4-snapshot-3 2026-10-06 f8bf5015e73fa127b4a8f9e58efa23ce2ea19129 4a7ca1156d8a4d76d51afbe0ff0dd66fe9020c78810638fcafd5ea442595c00c
26.4-snapshot-2 2026-09-29 3cfcb8cee0976fcf6b5dc760725f527c8336d029 a5bd575ef14fb46c53786ff1bd25764dfca99a2e3f5a82ea444d8069895b7f8c
26.4-snapshot-1 2026-09-22 a394c7c04720d75e00acf51f18e231fb2d627f57 71d2a05d6c52f0bb04cfe855c54b44c62ea4bf5f7a8b32c131a47ac2c0f2d086
26.3 2026-09-15 a49f7d618fe9028d0a983d6dc24c8194b0e5dfb7 c6507ef0176af6ab8a572d20b44f6f9818f0094c2c26ec99cbd20893941d1172
26.3-rc-3 2026-09-14 f3378ce2dcc77531ba4f768fb8b0a060b39c80ce 1db6355353b0a6dfd4f3bb827c17c7e75e2082437d3af282ce9926517f5410aa
26.3-rc-2 2026-09-11 6454cb31cf611f3dd9b035bed326ce7365f6356f 6a4509e0a87460249d4940d392aa190cc7986b9729141e88ce3e6483357527a9
26.3-rc-1 2026-09-10 a5a2cb96eea4c5e694f8f103f2e537d3f7aedd40 72e8fd7463dddb2f002a13211df832bdb1b86fb8773ea9530cf04fedcd9a9160
26.3-pre-3 2026-09-08 847091ff735cdbe9765f33049d0d6c11d87c104b 1972384a9cb4d1997dee5a35ae0e520e7eccc566c66f33d31bf1678942c45c02
26.3-pre-2 2026-09-04 244219d9d023e83c7ecc0b96eab49eb44c2d59d4 743077b1824f84c0a6dd717ef5e7e3ae206acbe2f80dadd513f4e1ee41c8909b
26.3-pre-1 2026-09-01 4dd2ea04684880453d7ea78d8e873e3bb3b0e196 ccdcaacf44377c055e9ba495f71207814b8d34fcd219f779b3ad4109cc8e1567
26.3-snapshot-10 2026-08-25 5d627c09e7ef616d2359425198531c32a4c9227f 752345cdd167f4bb2cf2e29156e3c22d26c961dd0236f555d4c885d345d2e06c
26.3-snapshot-9 2026-08-17 c6a7ad9bce5b44d6fa0f6beba08512fccef5c126 322200d7996dc4800c7a4ce1b7343c76885754ac42b0ae747661109001cbd4d7
26.3-snapshot-8 2026-08-12 7cf487d74466eb5fb4d9f0084eab79f61c29f445 9320ac52ff9fefb958ef622290bfdac14d2b05c24e42bbca3ef28814554ce5ec
26.3-snapshot-7 2026-08-04 be8cdc947423e960df0fa2abc08c593b3a5693ca c005164eff3f7aab976cfdc501ee8e00ee8743172b2711d66c02be632109c91b
26.3-snapshot-6 2026-07-28 30a7b8875f656453d928e36bd4a61c3d6dcd4d47 774757cc1846f2a731d63078edc4349c833d8a904082b0242bd2840b65d68dae
26.3-snapshot-5 2026-07-21 3c12727c474096da7b6558ee2bc3733242af0d6e b3d3bd0275b22fa415e0cfca088586edfbe43744de6f279012e71eb0c3722590
26.3-snapshot-4 2026-07-16 234aa45a68d0442317b2b70f452955b1fd6e834f c2af78c52dd153bbd25314a6fe3c5e9e087b46208dafcd6628b15a106bfeef46
26.3-snapshot-3 2026-07-07 50f12fd9635205fa8dc79440df2ad243c7a83904 43bab0288d18a905da19155af737e0c6cce80b5794088d566b572be9236850e0
26.3-snapshot-2 2026-06-30 1cd820338cd3c57f1ff8b5eacbad64a5fce764aa 0543004330bcecfb3464c6c0c59222b8062078cd4844c5b2b396d52b3546e8a6
26.3-snapshot-1 2026-06-23 2e83ac005ca00c97795db44014d7c7fe52df6f8b a7003929449ab0d9fb051deffb2b329c223d4d8400e6879e29ba5a38f6a4187c
26.2 2026-06-16 b8e468c898065999058a254550f4bfd8266ffa89 260abe9a23f9a195842ec243df21bfa4af8b38cd2f6a82e957b962ffd0cc5282
26.2-rc-2 2026-06-12 7eeb38eac0fafc4ab6d309a2b18b2c2147a78feb 7f425e1a6748ae878433d628f653ce3a625346a925f380356e07b8fe7ec3d20f
26.2-rc-1 2026-06-11 284a8f9e49616d8cd46ff357db201bb32eb3a8d3 cef48f823a989a1245bd0f780537a82231b2f3f7cfc2ad0b9141007e3ad9a1a8
26.2-pre-6 2026-06-10 c279c5d29c5c9d5c5e2e3022b7203e1599f86751 4a67a109050e838cf10dfd7b338a11fc245e1d79a1ff99c4f68633f3cee56fe5
26.2-pre-5 2026-06-08 4fbb62782dbcaf72e4a6a18bff4f0eecb198a036 262d628d5701ee2e74530f46773f79e28c0ddeca70c1b0805253142fd6d0fc64
26.2-pre-4 2026-06-04 efbe7cc5d094a6b238bddb4ab8255f4f7b510066 9f8067b03cc0ccab56519989951555fe93fcfc8d744415685eb03421ab645a25
26.2-pre-3 2026-06-02 52d9ca5aad5ed187985e1906c850af6aa237cfd1 cc1f12453e50a11aab6fa49e7cc44e2f39e5819a8b80d414b50bf29504acb764
26.2-pre-2 2026-05-28 21f7910e0e4f59d49f29a6fd1d5ff2b316b169f6 6920970b5fb4ccbf4ba1ec9b185522b6f9667b3edeb2871573e20a98bb1a5706
26.2-pre-1 2026-05-26 1af1005e7efd7e79e30ef66b74076d861bf27d60 0e474d13302132164cf2f26ad4f9b89dce4f6094bd669b975daf5e137cc983b6
26.2-snapshot-8 2026-05-19 a6712af501b61fc1ab534eb126802cdcf231ed05 a6bb8f163fd45b8cd4a61aaffbe0a24d181568c5eac6fdfcd493af025ef8950e
26.2-snapshot-7 2026-05-12 0a3e7d09195b9f20bcdc20b51030385958922f14 b3391aeeec604a78cab5eaaf689d9ac157f4d733cf732279ba75c6a7f0051d13
26.2-snapshot-6 2026-05-05 9eabc986a3d11627395c7aa73ba9e280795b0017 a08cd116b89ceaa01e813900ca62972a3e76c0d815e6b4f22148b58b23448949
26.2-snapshot-5 2026-04-28 44e78c83c2eb11636378cd85261d3a4b54fe87a2 afcfb5563ebcbc3fef38c20deb39485251403542320a863c61849e0310adfb34
26.2-snapshot-4 2026-04-21 337ecb0dba4888c9436df89a31f7ec6bdd8e83e0 5eb3d5ea384293bce434e9fc7b174a456f423f2040930eb3555f59b84e4779cb
26.2-snapshot-3 2026-04-14 49130cba0dd0f9aa95e2cf4d2b07a327a134e005 28c8dc56c662f4a01160bdf7e6e2135941ed1393dc7a66708e38eab1015b2724
26.2-snapshot-2 2026-04-09 f4bebc5d2f18616e654593fa0de0bcaad1421250 caf88ac8abb40d961f1944870af2564678b36ff35b49c3057dec842176e9f14a
26.1.2 2026-04-09 e8f220e0a86281990a85efb5691d99418186ebfb 07326d3dfb8b03f6bcf50de5e96c5215fe465cfdc13b497c68556d8306fd0dcc
26.1.2-rc-1 2026-04-08 df1100a4442ef57a6e114ee050efe2ca46bb375a dc45eb4a5bab1ffb5111b0b5896d7af3fa9ef3a5c78ea029db4895817be0591f
26.2-snapshot-1 2026-04-07 edd9f0e236af6ed8b8206aa858de49615d28278a d88f84d4bc82ec483c92ab108b98c1f6f82049f7155a937dbad86c497afeb37e
26.1.1 2026-04-01 46ff2a0c995667a92401450491326fb9455d2044 dc873cb4a476b6b36fdbe3ea40125a76922f583360267c4d1cd10c7ed1faeb33
26.1.1-rc-1 2026-03-31 90797df8df44508a38ab16298bd58199f6363f9a ffd733342c010b8e89dc62fde1180dbbd31bd0a2c7cb753f1b0dc2737c5144e4
26.1 2026-03-24 fd586a6602775d7cfa68bfddc6047a2b0868ef6a f80c974f43a08d7695431b6330e8e4bd17808a07a22893d163152d8b5f249a36
26.1-rc-3 2026-03-23 537853ae653822aa0d71f85ef185aab9b060097f 17612e28156ac9639117b80b1e94a30047d2bd350a498d6dc79ad3cdccf0e68a
26.1-rc-2 2026-03-20 3609617aa4e67b16bb5809cce8e2be5af65d0710 5dd0db17a09c99a1708216f46f61c8cb6806de1f35abdec6a82edaae7f4144aa
26.1-rc-1 2026-03-19 23b49737b5a401a6dc74420f3e8cafd50abfe883 bcaeba397923768684458b0ab488c359d3ad28922b693a60b77031aea9ec4ba5
26.1-pre-3 2026-03-17 1d5ff1b8291da2fd9dc6b82821378ec8c5d66527 3e0fb74cca9ea2922a7b68838de9c839f34d8e6c8a97ab135077ef39feb0f7d8
26.1-pre-2 2026-03-13 909845c7fd4ae24404168c181d048c408a46aeac 40c6a2215c3313d4da15da9f6f2a0fc1bdc78abc5431d0469ad8f0f165d8380c
26.1-pre-1 2026-03-10 eda13e907ae8e2190f47ffd95ea6b5d9831a005b 93e24c9d0506deecec9155a43a122ee891d6c888ac14e3a477f94e65a74a00a5
26.1-snapshot-11 2026-03-03 dc6cbd3d2df637ae5fc6880aa882fd16724ce24d afddd2304cbd4ead20742408dc40b71f0d560ad173574d0dd48f554bfc617b43
26.1-snapshot-10 2026-02-24 8e1d65ecbbbda540614c98976f2975099df00386 1174184801fdab7609793f0e6e112714cd85c810e1519e48df88cd49f16e8533
26.1-snapshot-9 2026-02-18 e49ea22d6d0b97351615d1404b765013996dce8a 9246088e3232f52cfd0e0181f3c590a7a044e8ae579fa7c6ef43cbd58124b8df
26.1-snapshot-8 2026-02-17 523efe7b876d1b29a5acde06a9143053c6b89330 80201d0412e9295127f0b05bb6d2e4a10afa694feefcc66cb844a58697480e03
26.1-snapshot-7 2026-02-11 6e75398eb9910c99ef3c3d06097b7af4ae69359d 5ce8594837af84dfd15944dba6da1b1a3fbb848397252f496310bd07d5ae300a
26.1-snapshot-6 2026-02-03 0e485f4ff30e8003cdf285d86ab2c7ffbb4b9eb8 db75d830fbfc19114819b7914c9876acdda5ff1ab24a1232c0e92c4d8c2f9aef
26.1-snapshot-5 2026-01-27 36c391816f0fc89f6a13f112df6d609b748758bb e6daa8f3358c90d091b3aba0cd0f23b675cbb0f2294f7328240f1c394821a80f
26.1-snapshot-4 2026-01-20 e0d71716f676bc697945b76edb29616fcf74a89e faf23f955d78f71bdb37b41a3b525e01dafb9f5bdf090fad1ece83abcb470ac6
26.1-snapshot-3 2026-01-13 7bc7a27b190950a8333e06c4964e4e8ced928447 db2cf73582785c27bb2ea4a5066c72277442727f9bc4811dfef96f4bbe6914e3
26.1-snapshot-2 2026-01-07 7f0d197ae6cf6741a6c9e90060b551c0df876fe9 0c6d209367c8af5e4b31b9dc23f3351e2202365f99445081adbda849159e90bd
26.1-snapshot-1 2025-12-16 f875e48d3d36027fe1024245eec5d8dad53e0f07 cf4d651aa544c816ef8b1d7618d267d278d2bf3f8e5e33c7a54280b6edfc90db
";

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn fresh_and_resumed_installations_check_the_effective_java_before_download() {
        let mut nonce = [0; 8];
        getrandom::fill(&mut nonce).unwrap();
        let root = std::env::temp_dir().join(format!("rt-install-java-{}", lab::hex(&nonce)));
        fs::create_dir(&root).unwrap();
        let path = root.join("defaults.json");
        let mut profile: profiles::Instance = serde_json::from_value(serde_json::json!({
            "id":"0000000000000010","name":"test","version":"26.2","mode":"balanced",
            "loader":"vanilla","inherit":true,"color":0,"java":21
        }))
        .unwrap();
        let major = required(&profile.version).unwrap();
        assert_eq!(check_install_java(&root, &profile, major), Ok(()));
        let set_global = |java| {
            let next = crate::preferences::Defaults {
                java: Some(java),
                ..Default::default()
            };
            fs::write(&path, serde_json::to_vec(&next).unwrap()).unwrap();
        };
        set_global(17);
        let error = check_install_java(&root, &profile, major).unwrap_err();
        assert!(error.contains("Java 25"));
        set_global(25);
        assert_eq!(check_install_java(&root, &profile, major), Ok(()));
        profile.inherit = false;
        assert_eq!(check_install_java(&root, &profile, major), Err(error));
        set_global(17);
        profile.java = None;
        assert_eq!(check_install_java(&root, &profile, major), Ok(()));
        profile.java = Some(25);
        assert_eq!(check_install_java(&root, &profile, major), Ok(()));
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    #[ignore = "Official downloads into the isolated historical test seed only"]
    fn repair_historical_cache() {
        assert!(std::env::var_os("REDTICK_TEST_SEED").is_some());
        let _guard = assets::JOB_TEST.lock().unwrap();
        let root = crate::test_tools().join("redtick-lab");
        for id in ["1.20.1", "1.21.1"] {
            let target = pin(id).unwrap();
            for step in 0..2 {
                assets::begin_for(target.id).unwrap();
                let result = install(&root, target, Some(profiles::Loader::Fabric201));
                let stats = assets::finish(result);
                eprintln!("{id} run={step} {stats:?}");
                result.unwrap();
                assert!(present(&root, target));
                if step == 1 {
                    assert_eq!(serde_json::to_value(stats).unwrap()["downloaded"], 0);
                }
            }
        }
    }
    #[test]
    #[ignore = "Downloads pinned runtimes, game files and audited processors into a fresh test seed. JVM dry runs only."]
    fn live_pinned_loaders() {
        use profiles::Loader;
        assert!(std::env::var_os("REDTICK_TEST_SEED").is_some());
        let _guard = assets::JOB_TEST.lock().unwrap();
        let root = crate::test_tools().join("redtick-lab");
        let mut profile = profiles::selected(&root, "0000000000000001").unwrap();
        let game = profiles::directory(&root, &profile).unwrap();
        let mut failures = vec![];
        for (id, loader) in [
            ("1.20.1", Loader::Fabric201),
            ("1.21.8", Loader::Fabric201),
            ("1.20.1", Loader::Forge),
            ("1.21.1", Loader::NeoForge),
        ] {
            let target = pin(id).unwrap();
            profile.version = id.into();
            profile.loader = loader;
            let run = || -> Check<()> {
                assets::begin_for(target.id)?;
                let result = runtime::ensure(&root, target.runtime())
                    .and_then(|_| install(&root, target, Some(loader)));
                eprintln!(
                    "{id} {loader:?} Java {} {:?}",
                    target.runtime(),
                    assets::finish(result)
                );
                result?;
                let java = runtime::resolve(&root, target.runtime(), None)?;
                let mut args = lab::launch_args(&root, &profile, &root, &game, 2048)?;
                assert!(!args
                    .iter()
                    .any(|s| s.contains("accessToken") || s.contains("auth_") || s.contains("${")));
                args.insert(0, "--dry-run".to_owned());
                assert_eq!(lab::run_java(&java, &root, &args)?, 0);
                eprintln!("{id} {loader:?} dry run OK");
                Ok(())
            };
            if let Err(reason) = run() {
                failures.push((id, loader, reason));
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }
    #[test]
    fn intermediary_versions_match_supported_releases() {
        let mut names = HashSet::new();
        for line in include_str!("intermediary.txt").lines() {
            let id = line.split_ascii_whitespace().next().unwrap();
            assert!(names.insert(id));
            assert!(compatible(id, profiles::Loader::Fabric201));
            assert!(!compatible(id, profiles::Loader::Fabric193));
            assert!(matches!(required(id), Ok(17 | 21)));
            let (hash, size) = intermediary(id).unwrap();
            assert!(hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(size > 0 && size < 1024 * 1024);
        }
        assert_eq!(names.len(), 27);
        assert!(!compatible("25w46a", profiles::Loader::Fabric201));
    }

    #[test]
    fn old_hosts_are_narrowly_mapped() {
        let sha = "a".repeat(40);
        let old = format!("https://launcher.mojang.com/v1/objects/{sha}/client.jar");
        assert_eq!(
            client_url(&old, &sha),
            Some(old.replace("launcher.", "piston-data."))
        );
        for invalid in [
            old.replace("launcher.", "other."),
            old.replace(&sha, &"b".repeat(40)),
            format!("{old}?extra"),
            old.replace("https:", "http:"),
        ] {
            assert!(client_url(&invalid, &sha).is_none());
        }
    }

    #[test]
    #[ignore = "Read SHA-pinned official JSON fixtures in .tools/tmp/rc3-source. No download or execution."]
    fn all_descriptors() {
        assert!(std::env::var_os("REDTICK_TEST_SEED").is_none());
        let base = crate::test_tools().join("tmp/rc3-source");
        let mut errors = vec![];
        for p in pins() {
            let bytes = fs::read(base.join(format!("{}.json", p.sha1))).unwrap();
            assert!(assets::hash_ok(&bytes, p.sha1));
            let result = parse_plan(&base, p, &bytes).and_then(|plan| {
                for jar in &plan.jars {
                    if jar.url.contains("/log4j-core/") || jar.url.contains("/log4j-api/") {
                        assert!(
                            !jar.url.contains("/2.0-")
                                && !jar.url.contains("/2.8.1/")
                                && !jar.url.contains("/2.14.1/")
                        );
                    }
                }
                lab::verify_template(&plan.json)
            });
            if let Err(err) = result {
                errors.push((p.id, err));
            }
        }
        eprintln!("total={} failed={}", pins().count(), errors.len());
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    #[ignore = "Actual Mojang downloads into a marked test seed. No account or game launch."]
    fn live_additional() {
        assert!(std::env::var_os("REDTICK_TEST_SEED").is_some());
        let _guard = assets::JOB_TEST.lock().unwrap();
        let root = crate::test_tools().join("redtick-lab");
        let mut profile = profiles::selected(&root, "0000000000000001").unwrap();
        profile.loader = profiles::Loader::Vanilla;
        let game = profiles::directory(&root, &profile).unwrap();
        let mut errors = vec![];
        for id in ["1.8.9", "1.7.10", "25w46a"] {
            let target = pin(id).unwrap();
            profile.version = id.into();
            let run = || -> Check<()> {
                assets::begin_for(id)?;
                let result = install(&root, target, Some(profile.loader));
                eprintln!("{id} {:?}", assets::finish(result));
                result?;
                assert!(present(&root, target));
                let work = root.join(format!("probe-{id}-{}", std::process::id()));
                fs::create_dir(&work).map_err(|_| BAD)?;
                lab::prepare_natives(&root, id, &work)?;
                let mut args = lab::launch_args(&root, &profile, &work, &game, 2048)?;
                assert!(!args
                    .iter()
                    .any(|s| s.contains("${") || s.contains("accessToken")));
                if target.runtime() != 8 {
                    let java = runtime::resolve(&root, target.runtime(), None)?;
                    args.insert(0, "--dry-run".into());
                    assert_eq!(lab::run_java(&java, &work, &args)?, 0);
                } else {
                    assert!(args
                        .windows(2)
                        .any(|pair| pair == ["--userProperties", "{}"]));
                }
                Ok(())
            };
            if let Err(err) = run() {
                eprintln!("{id} {err}");
                errors.push((id, err));
            }
        }
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn index_and_paths() {
        let mut ids = HashSet::new();
        for pin in pins() {
            assert!(matches!(required(pin.id), Ok(8 | 17 | 21 | 25)));
            assert!(pin
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._- ".contains(&c)));
            assert!(ids.insert(pin.id));
            assert_eq!(pin.sha1.len(), 40);
            assert_eq!(pin.sha256.len(), 64);
            assert_eq!(pin.date.len(), 10);
        }
        assert_eq!(
            ids.len(),
            PINS.lines().count() + 49 + include_str!("additional.tsv").lines().count()
        );
        for id in ["1.7.10", "1.8.9", "1.11.2"] {
            assert!(!pin(id).unwrap().snapshot);
            assert_eq!(required(id), Ok(8));
        }
        assert!(pin("24w14a").unwrap().snapshot);
        assert!(!supported("1.6.4"));
        assert!(pin("1.14 Pre-Release 4")
            .unwrap()
            .manifest(Path::new("cache"))
            .url
            .ends_with("1.14%20Pre-Release%204.json"));
        assert!(ids.contains("26.4"));
        assert!(ids.contains("26.3-snapshot-3"));
        for name in ["../26.2", "", "26.2/..", "26.2:extra", "26.2 ", "fabric201"] {
            assert!(!supported(name));
        }
        let base = Path::new("scratch");
        let local = pin("26.2").unwrap().manifest(base);
        assert_eq!(local.file, base.join("version.json"));
        assert_eq!(
            local.hash,
            "260abe9a23f9a195842ec243df21bfa4af8b38cd2f6a82e957b962ffd0cc5282"
        );
    }
    #[test]
    fn reject_unverified_manifest() {
        let dir = std::env::temp_dir().join(format!("redtick-manifest-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = pin("26.4").unwrap().manifest(&dir).file;
        fs::write(&file, b"{}").unwrap();
        assert!(plan(&dir, "26.4").is_err());
        assert_eq!(fs::read(&file).unwrap(), b"{}");
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    #[ignore = "Temporary 26.2 cache copy, official 26.3 snapshot and verified RedTick Java"]
    fn snapshot_probe() {
        use crate::profiles::{self, Loader};
        let _lock = assets::JOB_TEST.lock().unwrap();
        let tools = crate::test_tools();
        let root = std::env::temp_dir().join(format!("redtick-snapshot-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let run = || -> Check<()> {
            let java = lab::verify_java(&tools.join("redtick-jre"))?;
            assets::seed_for_test(&tools.join("redtick-lab"), &root)?;
            let mut profile = profiles::selected(&root, "0000000000000001")?;
            let game = profiles::directory(&root, &profile)?;
            for id in ["26.2", "26.3-snapshot-3"] {
                let target = pin(id)?;
                assert!(!present(&root, target));
                assets::begin_for(target.id)?;
                let result = install(&root, target, None);
                println!("{:?}", assets::finish(result));
                result?;
                assert!(present(&root, target));
                profile.version = id.to_owned();
                if id == "26.2" {
                    continue;
                }
                for loader in [Loader::Vanilla, Loader::Fabric193, Loader::Fabric201] {
                    profile.loader = loader;
                    let mut args = lab::launch_args(&root, &profile, &root, &game, 2048)?;
                    assert!(!args.iter().any(|s| s.contains("accessToken")
                        || s.contains("auth_")
                        || s.contains("${")
                        || s == "--dry-run"));
                    assert!(args.windows(2).any(|s| s == ["--version", id]));
                    assert!(args.windows(2).any(|s| s == ["--versionType", "snapshot"]));
                    args.insert(0, "--dry-run".to_owned());
                    assert_eq!(lab::run_java(&java, &root, &args)?, 0);
                    println!("{id} {loader:?} dry run OK");
                }
                let plan = plan(&root, id)?;
                let small = plan.jars.iter().min_by_key(|jar| jar.size).ok_or(BAD)?;
                fs::write(&small.file, b"incomplete").map_err(|_| BAD)?;
                assert!(lab::launch_args(&root, &profile, &root, &game, 2048).is_err());
                assets::begin_for(target.id)?;
                let result = install(&root, target, None);
                println!("Repair: {:?}", assets::finish(result));
                result?;
                assert!(assets::cached(&small.file, &small.hash, small.size));
            }
            Ok(())
        };
        let result = run();
        assert!(root.starts_with(std::env::temp_dir()) && regular(&root, true));
        fs::remove_dir_all(root).unwrap();
        result.unwrap();
    }
}
