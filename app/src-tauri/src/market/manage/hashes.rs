//! Explicit opt-in lookup for the selected JARs. Never attach a path, name or player
//! identifier to a Modrinth request. Recognition does not adopt an unmanaged file.
use super::*;
use crate::market::transport::post_hashes;
use crate::profiles::Loader;

const MAX_ROWS: usize = 16;
const TOO_MANY: &str = "每批可核对 1 到 16 个文件，合计最多 512 MiB。";
struct Selected {
    key: String,
    hash: String,
    size: u64,
    known: Option<(String, String)>,
}
fn gather(game: &Path, profile: &profiles::Instance, keys: &[String]) -> Check<Vec<Selected>> {
    if !(1..=MAX_ROWS).contains(&keys.len())
        || keys
            .iter()
            .any(|k| k.len() != 48 || !k.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return Err(TOO_MANY);
    }
    let mut wanted = keys.iter().collect::<HashSet<_>>();
    if wanted.len() != keys.len() {
        return Err(CHANGED);
    }
    let mut total = 0;
    let mut selected = Vec::new();
    for row in report::scan(game, profile, false)?.rows {
        if !wanted.remove(&row.key) {
            continue;
        }
        if !matches!(row.state, "enabled" | "disabled")
            || row.source == "curated"
            || row.size > LIMIT
        {
            return Err(CHANGED);
        }
        total += row.size;
        if total > 512 * 1024 * 1024 {
            return Err(TOO_MANY);
        }
        let mut file = local_file(&row.path)?;
        if report::key(&profile.id, &row.path)? != row.key {
            return Err(CHANGED);
        }
        let hash = digest_file(&mut file, row.size)?;
        if row.hash.as_ref().is_some_and(|s| s != &hash) {
            return Err(CHANGED);
        }
        let known = (row.source == "modrinth").then_some((row.project, row.release));
        selected.push(Selected {
            key: row.key,
            hash,
            size: row.size,
            known,
        });
    }
    if !wanted.is_empty() {
        return Err(CHANGED);
    }
    Ok(selected)
}
fn matches(file: &Selected, release: &Release) -> bool {
    valid(&release.id)
        && valid(&release.project_id)
        && release.status == "listed"
        && file
            .known
            .as_ref()
            .is_none_or(|(pid, vid)| pid == &release.project_id && vid == &release.id)
        && release.files.iter().any(|f| {
            f.hashes.sha512 == file.hash
                && f.size == file.size
                && f.filename.to_ascii_lowercase().ends_with(".jar")
        })
}
fn describe(
    file: &Selected,
    p: &Project,
    current: &Release,
    next: Option<&Release>,
    game: &str,
    loader: Loader,
) -> Option<Value> {
    if p.id != current.project_id
        || p.project_type != "mod"
        || p.status != "approved"
        || !matches(file, current)
    {
        return None;
    }
    let latest = next.and_then(|r| {
        if r.id == current.id
            || current.date_published.is_empty()
            || r.date_published <= current.date_published
        {
            return None;
        }
        let item = candidate_for(p, r.clone(), game, Kind::Mod, loader)?.item;
        (item.hash != file.hash).then(|| {
            json!({"id":item.version,"number":item.number,"date":r.date_published,
            "size":item.size,"loaders":r.loaders,"games":r.game_versions,"hash":item.hash})
        })
    });
    Some(
        json!({"project":p.id,"title":p.title,"number":current.version_number,"version":current.id,"latest":latest}),
    )
}
fn query(files: &[Selected], game: &str, loader: Loader) -> Check<Value> {
    let http = assets::http();
    let hashes = files.iter().map(|f| &f.hash).collect::<HashSet<_>>();
    let current: HashMap<String, Release> =
        post_hashes(&http, false, &json!({"algorithm":"sha512","hashes":hashes}))?;
    let known = files
        .iter()
        .filter_map(|f| {
            let r = current.get(&f.hash)?;
            matches(f, r).then_some((f, r))
        })
        .collect::<Vec<_>>();
    if known.is_empty() {
        return Ok(json!({"matches":{},"checked":false}));
    }
    let ids = known
        .iter()
        .map(|(_, r)| &r.project_id)
        .collect::<HashSet<_>>();
    let projects: Vec<Project> = api(&http, "projects", &[("ids", &json!(ids).to_string())])?;
    let latest: Option<HashMap<String, Release>> =
        Kind::Mod.for_loader(loader).and_then(|target| {
            let hashes = known.iter().map(|(f, _)| &f.hash).collect::<HashSet<_>>();
            post_hashes(
                &http,
                true,
                &json!({"hashes":hashes,"algorithm":"sha512","game_versions":[game],
            "loaders":[target],"version_types":["release"]}),
            )
            .ok()
        });
    let mut rows = HashMap::new();
    for (file, r) in known {
        let Some(p) = projects.iter().find(|p| p.id == r.project_id) else {
            continue;
        };
        let candidate = latest.as_ref().and_then(|m| m.get(&file.hash));
        if let Some(hit) = describe(file, p, r, candidate, game, loader) {
            rows.insert(&file.key, hit);
        }
    }
    Ok(json!({"matches":rows,"checked":latest.is_some()}))
}
pub(super) fn lookup(id: String, keys: Vec<String>) -> Check<Value> {
    let root = assets::lab_root()?;
    let profile = profiles::selected(&root, &id)?;
    let game = profiles::directory(&root, &profile)?;
    let selected = {
        let _lease = profiles::lease(&game)?;
        gather(&game, &profile, &keys)?
    };
    query(&selected, &profile.version, profile.loader)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hash_is_not_a_grant_to_install_other_projects_or_loaders() {
        let sample = Selected {
            key: "fixture".to_owned(),
            hash: "a".repeat(128),
            size: 32,
            known: Some(("Pr0j3ct1".into(), "V3rsion1".into())),
        };
        let project:Project=serde_json::from_value(json!({"id":"Pr0j3ct1","title":"test","project_type":"mod","status":"approved","client_side":"required"})).unwrap();
        let current:Release=serde_json::from_value(json!({"id":"V3rsion1","project_id":"Pr0j3ct1","version_number":"1",
            "loaders":["fabric"],"game_versions":["26.2"],"version_type":"release","date_published":"2025-01-01","status":"listed","dependencies":[],
            "files":[{"hashes":{"sha512":sample.hash},"size":32,"primary":true,"filename":"app.jar","url":"https://cdn.modrinth.com/data/Pr0j3ct1/versions/V3rsion1/app.jar"}]})).unwrap();
        let mut newer = current.clone();
        newer.id = "V3rsion2".to_string();
        newer.files[0].url = newer.files[0].url.replace("V3rsion1", "V3rsion2");
        newer.files[0].hashes.sha512 = "b".repeat(128);
        newer.date_published = "2026-01-01".to_string();
        let result = |r: &Release| {
            describe(
                &sample,
                &project,
                &current,
                Some(r),
                "26.2",
                Loader::Fabric201,
            )
            .unwrap()
        };
        assert_eq!(result(&newer)["latest"]["id"], "V3rsion2");
        assert!(!matches(&sample, &newer));
        newer.loaders = vec!["forge".into()];
        assert!(result(&newer)["latest"].is_null());
        newer.project_id = "Pr0j3ct2".into();
        assert!(result(&newer)["latest"].is_null());
        let mut changed = current.clone();
        changed.files[0].size += 1;
        assert!(!matches(&sample, &changed));
    }
    #[test]
    #[ignore = "Only sends the SHA-512 published by Modrinth for a public Dynamic FPS release"]
    fn public_hash_roundtrip() {
        let r: Release = api(&assets::http(), "version/pC2JjFw1", &[]).unwrap();
        let f = r.files.iter().find(|v| v.primary).unwrap();
        let selected = Selected {
            key: "public".to_string(),
            hash: f.hashes.sha512.clone(),
            size: f.size,
            known: None,
        };
        let result = query(&[selected], "26.2", Loader::Fabric201).unwrap();
        assert_eq!(result["matches"]["public"]["version"], "pC2JjFw1");
        assert_eq!(result["matches"]["public"]["project"], "LQ3K71Q1");
        assert_eq!(result["checked"], true);
        assert!(result["matches"]["public"]["latest"]["id"].is_string());
    }
}
