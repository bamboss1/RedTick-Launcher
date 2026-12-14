//! Read Windows x64 package metadata without following package URLs. A matching
//! version number alone never authorizes installing an arbitrary binary.
use super::{json, label, Cache, Check, BAD};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Mojang,
    Temurin,
    Zulu,
    Foojay,
    Liberica,
}

pub(super) trait RuntimeProvider {
    fn packages(self, major: u16) -> Check<Vec<String>>;
}

fn mojang(major: u16) -> Check<Vec<String>> {
    static RUNTIMES: Cache<Value> = Cache::new();
    let data=RUNTIMES.read(false,||json("https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json"))?;
    let mut found = vec![];
    for (component, versions) in data["windows-x64"].as_object().ok_or(BAD)? {
        if !label(component) || component == "minecraft-java-exe" {
            continue;
        }
        for v in versions.as_array().ok_or(BAD)? {
            let name = v["version"]["name"]
                .as_str()
                .filter(|s| label(s))
                .ok_or(BAD)?;
            let feature = name
                .trim_start_matches("1.")
                .split(['.', 'u', '-', '+'])
                .next()
                .and_then(|s| s.parse::<u16>().ok());
            if feature == Some(major) && v["manifest"]["sha1"].as_str().is_some_and(super::digest) {
                found.push(format!("{component}  {name}"));
            }
        }
    }
    Ok(found)
}

impl RuntimeProvider for Source {
    fn packages(self, major: u16) -> Check<Vec<String>> {
        if !(1..=255).contains(&major) {
            return Err("Java 主版本无效。");
        }
        let url=match self{
            Self::Mojang=>return mojang(major),
            Self::Temurin=>format!("https://api.adoptium.net/v3/assets/latest/{major}/hotspot?architecture=x64&image_type=jre&os=windows&vendor=eclipse"),
            Self::Zulu=>format!("https://api.azul.com/metadata/v1/zulu/packages/?java_version={major}&os=windows&arch=x64&archive_type=zip&java_package_type=jre&release_status=ga&availability_types=CA&latest=true"),
            Self::Foojay=>format!("https://api.foojay.io/disco/v3.0/packages?version={major}&operating_system=windows&architecture=x64&package_type=jre&archive_type=zip&release_status=ga&latest=available&directly_downloadable=true&free_use_in_production=true"),
            Self::Liberica=>format!("https://api.bell-sw.com/v1/liberica/releases?version-feature={major}&os=windows&arch=x86&bitness=64&package-type=zip&bundle-type=jre"),
        };
        let data = json(&url)?;
        let rows = if matches!(self, Self::Foojay) {
            &data["result"]
        } else {
            &data
        };
        let mut result = Vec::new();
        for item in rows.as_array().ok_or(BAD)? {
            let name = match self {
                Self::Temurin
                    if item["binary"]["architecture"] == "x64"
                        && item["binary"]["os"] == "windows"
                        && item["binary"]["image_type"] == "jre"
                        && item["version"]["major"] == major =>
                {
                    &item["binary"]["package"]["name"]
                }
                Self::Zulu
                    if item["availability_type"] == "CA"
                        && item["java_version"][0] == major
                        && item["name"]
                            .as_str()
                            .is_some_and(|s| s.ends_with("win_x64.zip")) =>
                {
                    &item["name"]
                }
                Self::Foojay
                    if item["free_use_in_production"] == true
                        && item["major_version"] == major
                        && item["architecture"] == "x64"
                        && item["operating_system"] == "windows"
                        && item["package_type"] == "jre" =>
                {
                    &item["filename"]
                }
                Self::Liberica
                    if item["os"] == "windows"
                        && item["bitness"] == 64
                        && item["architecture"] == "x86"
                        && item["GA"] == true
                        && item["featureVersion"] == major
                        && item["bundleType"] == "jre"
                        && item["EOL"] == false =>
                {
                    &item["filename"]
                }
                _ => continue,
            };
            if let Some(file) = name.as_str().filter(|s| label(s) && s.ends_with(".zip")) {
                result.push(file.to_owned());
            }
        }
        result.sort();
        result.dedup();
        Ok(result)
    }
}
