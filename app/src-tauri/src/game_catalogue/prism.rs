//! Supplementary catalogue. Never dereference a link supplied by a
//! component, run a patch, or download an archive.
use super::*;
const COMPONENTS: &str = "https://meta.prismlauncher.org/v1/net.minecraft";
const EXPERIMENTS:&str="https://raw.githubusercontent.com/PrismLauncher/meta/main/meta/common/mojang-minecraft-experiments.json";

#[derive(Clone, Serialize, Deserialize)]
pub struct Row {
    version: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "releaseTime")]
    released: String,
    sha256: String,
    #[serde(skip_deserializing)]
    experiment: bool,
}

#[derive(Clone, Serialize)]
pub struct List {
    versions: Vec<Row>,
    matched: Option<usize>,
}

fn supplement(data: Value, official: &Index, experiments: Option<Value>) -> Check<List> {
    if data["formatVersion"] != 1 || data["uid"] != "net.minecraft" {
        return Err(BAD);
    }
    let rows = data["versions"]
        .as_array()
        .filter(|r| !r.is_empty() && r.len() <= 20000)
        .ok_or(BAD)?;
    let experiments = experiments
        .as_ref()
        .and_then(|e| e["experiments"].as_array())
        .map(|all| {
            all.iter()
                .filter_map(|e| e["id"].as_str())
                .filter(|id| label(id))
                .collect::<HashSet<_>>()
        });
    let official: HashSet<_> = official.versions.iter().map(|v| v.id.as_str()).collect();
    let mut ids = HashSet::new();
    let mut hashes = HashSet::new();
    let mut versions = vec![];
    for item in rows {
        let mut row: Row = serde_json::from_value(item.clone()).map_err(|_| BAD)?;
        if !label(&row.version)
            || !label(&row.released)
            || !label(&row.kind)
            || row.sha256.len() != 64
            || !row.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(BAD);
        }
        row.sha256.make_ascii_lowercase();
        if official.contains(row.version.as_str())
            || !ids.insert(row.version.clone())
            || !hashes.insert(row.sha256.clone())
        {
            continue;
        }
        row.experiment = row.kind == "experiment"
            && experiments
                .as_ref()
                .is_some_and(|all| all.contains(row.version.replace('.', "_").as_str()));
        versions.push(row);
    }
    Ok(List {
        matched: experiments.map(|_| versions.iter().filter(|v| v.experiment).count()),
        versions,
    })
}

pub(super) fn catalogue() -> Check<Arc<List>> {
    static DATA: Cache<List> = Cache::new();
    DATA.read(false, || {
        let official = index(false)?;
        supplement(
            json(&format!("{COMPONENTS}/index.json"))?,
            &official,
            json(EXPERIMENTS).ok(),
        )
    })
}

#[derive(Serialize)]
pub struct Component {
    sha1: Option<String>,
    size: Option<u64>,
    mojang: bool,
}

pub(super) fn component(list: &List, version: &str, sha256: &str) -> Check<Component> {
    let row = list
        .versions
        .iter()
        .find(|r| r.version == version && r.sha256 == sha256)
        .ok_or(STALE)?;
    if version.contains("..")
        || !version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"~._-+".contains(&b))
    {
        return Err(BAD);
    }
    let data = get(&format!("{COMPONENTS}/{version}.json"), 1024 * 1024)?;
    if !assets::hash_ok(&data, sha256) {
        return Err("Prism 组件的 SHA-256 校验未通过。");
    }
    let info: Value = serde_json::from_slice(&data).map_err(|_| BAD)?;
    if info["formatVersion"] != 1
        || info["uid"] != "net.minecraft"
        || info["version"] != version
        || info["type"] != row.kind
        || info["releaseTime"] != row.released
    {
        return Err(BAD);
    }
    let jar = &info["mainJar"]["downloads"]["artifact"];
    let sha1 = jar["sha1"]
        .as_str()
        .filter(|s| digest(s))
        .map(str::to_owned);
    let mojang = sha1.as_ref().is_some_and(|hash| {
        ["piston-data.mojang.com", "launcher.mojang.com"]
            .iter()
            .any(|host| jar["url"] == format!("https://{host}/v1/objects/{hash}/client.jar"))
    });
    Ok(Component {
        sha1,
        size: jar["size"].as_u64(),
        mojang,
    })
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Response {
    List(List),
    Detail(Component),
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn remove_official_ids_and_component_aliases() {
        let make = |id: &str, d: &str| json!({"version":id,"sha256":d.repeat(64),"type":"experiment","releaseTime":"2025-01-01"});
        let data = json!({"uid":"net.minecraft","formatVersion":1,"versions":[make("mc","a"),make("1.2","b"),make("alias","b"),make("1.2","c")]});
        let official = Index {
            latest: Latest {
                release: "mc".into(),
                snapshot: "mc".into(),
            },
            versions: vec![Record {
                id: "mc".into(),
                sha1: "d".repeat(40),
                kind: "release".into(),
                released: "2025".into(),
                url: String::new(),
                installable: false,
            }],
        };
        let list =
            supplement(data, &official, Some(json!({"experiments":[{"id":"1_2"}]}))).unwrap();
        assert_eq!(list.versions.len(), 1);
        assert_eq!(list.matched, Some(1));
        assert!(component(&list, "../other", "").is_err());
    }
}
