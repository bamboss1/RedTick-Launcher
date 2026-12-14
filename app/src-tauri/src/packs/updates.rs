//! Compare against the original installation receipt, never against a user's
//! edited files. Updating always reuses the new-instance publication transaction.
use super::*;
const LOCAL: &str =
    "此实例没有可核对的 Modrinth 在线安装记录。请手动选择新版 .mrpack，或在线选择版本。";
#[derive(Deserialize)]
struct Entry {
    item: Reference,
}
#[derive(Deserialize)]
struct Reference {
    project: String,
    version: String,
}
#[derive(Deserialize)]
pub(super) struct Receipt {
    source: String,
    pub project: String,
    pub version: String,
    release: String,
    game: String,
    archive_sha512: String,
    files: Vec<Entry>,
}
fn receipt(path: &Path, game: &str) -> Check<Receipt> {
    real_directory(path.parent().ok_or(LOCAL)?)?;
    if !worlds::single_file(path) {
        return Err(LOCAL);
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| LOCAL)?
        .take(2 * MAX_INDEX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| LOCAL)?;
    if bytes.len() as u64 > 2 * MAX_INDEX {
        return Err(LOCAL);
    }
    let r: Receipt = serde_json::from_slice(&bytes).map_err(|_| LOCAL)?;
    if r.source != "Modrinth"
        || !market::valid(&r.project)
        || !market::valid(&r.version)
        || r.game != game
        || r.release.chars().count() > 128
        || r.release.chars().any(char::is_control)
        || r.archive_sha512.len() != 128
        || !r.archive_sha512.bytes().all(|c| c.is_ascii_hexdigit())
        || r.files.len() > 256
        || !r
            .files
            .iter()
            .all(|f| market::valid(&f.item.project) && market::valid(&f.item.version))
    {
        return Err(LOCAL);
    }
    Ok(r)
}
pub(super) fn read(id: &str) -> Check<Receipt> {
    let root = assets::lab_root()?;
    let v = profiles::selected(&root, id)?;
    let game = profiles::directory(&root, &v)?;
    receipt(
        &game.parent().ok_or(LOCAL)?.join("redtick-pack.json"),
        &v.version,
    )
}
#[derive(Clone, Serialize)]
pub(super) struct Comparison {
    #[serde(skip)]
    source: String,
    #[serde(skip)]
    receipt_hash: String,
    old_release: String,
    old_game: String,
    added: usize,
    changed: usize,
    omitted: usize,
    #[serde(skip)]
    original: Vec<(String, String)>,
}
impl Comparison {
    // The source is bound to the original preview ticket. Never use the active
    // profile or accept a backup path from the installation form.
    pub(super) fn protect_source(&self, root: &Path, new_version: &str) -> Check<()> {
        let original = profiles::selected(root, &self.source)?;
        let game = profiles::directory(root, &original)?;
        let _lease = profiles::lease(&game)?;
        let current = receipt(
            &game.parent().ok_or(LOCAL)?.join("redtick-pack.json"),
            &original.version,
        )?;
        if current.archive_sha512 != self.receipt_hash || original.version != self.old_game {
            return Err(STALE);
        }
        if new_version != self.old_game {
            worlds::before_upgrade(&game)?;
        }
        Ok(())
    }
    pub(super) fn compare(&mut self, files: &[Download]) {
        self.added = 0;
        self.changed = 0;
        self.omitted = self.original.len();
        for f in files {
            if let Some((_, id)) = self.original.iter().find(|(p, _)| *p == f.item.project) {
                self.changed += usize::from(id != &f.item.version);
                self.omitted -= 1;
            } else {
                self.added += 1;
            }
        }
    }
}
pub(super) fn compare(source: String, from: Receipt, plan: &Plan) -> Comparison {
    let mut diff = Comparison {
        source,
        receipt_hash: from.archive_sha512,
        old_release: from.release,
        old_game: from.game,
        added: 0,
        changed: 0,
        omitted: 0,
        original: from
            .files
            .into_iter()
            .map(|f| (f.item.project, f.item.version))
            .collect(),
    };
    diff.compare(&plan.files);
    diff
}
#[derive(Deserialize)]
struct Version {
    id: String,
    project_id: String,
    version_number: String,
    version_type: String,
    status: String,
    date_published: String,
    files: Vec<Artifact>,
    game_versions: Vec<String>,
    loaders: Vec<String>,
}
#[derive(Deserialize)]
struct Artifact {
    primary: bool,
    hashes: Hashes,
    size: u64,
    filename: String,
}
#[derive(Serialize)]
struct Choice {
    id: String,
    number: String,
    date: String,
    size: u64,
    hash: String,
    games: Vec<String>,
    loaders: Vec<String>,
    newer: bool,
}
#[derive(Serialize)]
pub struct Choices {
    release: String,
    project: String,
    versions: Vec<Choice>,
}
fn choices_from(r: Receipt, all: Vec<Version>) -> Check<Choices> {
    let parse_date =
        |s: &str| time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339);
    let date = all
        .iter()
        .find(|v| {
            v.id == r.version
                && v.project_id == r.project
                && v.files
                    .iter()
                    .any(|f| f.primary && f.hashes.sha512.eq_ignore_ascii_case(&r.archive_sha512))
        })
        .ok_or(LOCAL)?
        .date_published
        .clone();
    let date = parse_date(&date).map_err(|_| LOCAL)?;
    let mut versions = Vec::new();
    for v in all {
        if v.id == r.version
            || !market::valid(&v.id)
            || v.project_id != r.project
            || v.status != "listed"
            || v.version_type != "release"
        {
            continue;
        }
        let Some(file) = v.files.into_iter().find(|f| f.primary) else {
            continue;
        };
        if !file.filename.ends_with(".mrpack")
            || !(1..=MAX_ZIP).contains(&file.size)
            || file.hashes.sha512.len() != 128
            || !file.hashes.sha512.bytes().all(|c| c.is_ascii_hexdigit())
        {
            continue;
        }
        let Ok(timestamp) = parse_date(&v.date_published) else {
            continue;
        };
        versions.push((
            timestamp,
            Choice {
                id: v.id,
                number: v.version_number,
                newer: timestamp > date,
                date: v.date_published,
                size: file.size,
                hash: file.hashes.sha512,
                games: v.game_versions,
                loaders: v.loaders,
            },
        ));
    }
    versions.sort_by_key(|v| std::cmp::Reverse(v.0));
    versions.truncate(240);
    Ok(Choices {
        release: r.release,
        project: r.project,
        versions: versions.into_iter().map(|(_, choice)| choice).collect(),
    })
}
pub(super) fn choices(id: &str) -> Check<Choices> {
    let r = read(id)?;
    let http = assets::http();
    let all = market::api(
        &http,
        &format!("project/{}/version", r.project),
        &[("include_changelog", "false")],
    )?;
    choices_from(r, all)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::packs::{safety::download, tests::fixture};
    fn version(id: &str, date: &str) -> Version {
        Version {
            id: id.into(),
            project_id: "testpack".into(),
            version_number: "v".into(),
            version_type: "release".into(),
            status: "listed".into(),
            date_published: date.into(),
            files: vec![Artifact {
                primary: true,
                hashes: Hashes {
                    sha1: "a".repeat(40),
                    sha512: "f".repeat(128),
                },
                size: 100,
                filename: "sample.mrpack".into(),
            }],
            game_versions: vec!["26.2".into()],
            loaders: vec!["fabric".into()],
        }
    }
    #[test]
    fn version_change_requires_a_stable_unlocked_original_even_when_another_profile_is_active() {
        let root = std::env::temp_dir().join(format!("rt-guard-pack-{}", nonce().unwrap()));
        fs::create_dir(&root).unwrap();
        let owner = "0000000000000001";
        let active = "0000000000000002";
        let parent = root.join("instances").join(owner);
        let game = parent.join("game");
        fs::create_dir_all(game.join("saves/world/region")).unwrap();
        fs::create_dir_all(root.join("instances").join(active).join("game")).unwrap();
        let list = json!({"active":active,"entries":[crate::packs::tests::profile(owner),crate::packs::tests::profile(active)]});
        fs::write(root.join("profiles.json"), list.to_string()).unwrap();
        let path = parent.join("redtick-pack.json");
        let info = json!({"source":"Modrinth","project":"testpack","version":"release1","release":"R1","game":"26.2","archive_sha512":"f".repeat(128),"files":[]});
        fs::write(&path, info.to_string()).unwrap();
        let mut diff = Comparison {
            source: owner.into(),
            receipt_hash: "f".repeat(128),
            old_release: "R1".into(),
            old_game: "26.2".into(),
            added: 0,
            changed: 0,
            omitted: 0,
            original: vec![],
        };
        let lock = profiles::lease(&game).unwrap();
        assert!(diff.protect_source(&root, "26.2").is_err());
        drop(lock);
        diff.protect_source(&root, "26.2").unwrap();
        // An incomplete world must prevent cross-version publication.
        assert!(diff.protect_source(&root, "26.4").is_err());
        assert!(game.join("saves/world/region").is_dir());
        diff.receipt_hash = "e".repeat(128);
        assert_eq!(diff.protect_source(&root, "26.2"), Err(STALE));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn compares_against_original_receipt_and_orders_verified_versions() {
        let game = fixture();
        let root = game.parent().unwrap();
        let path = root.join("redtick-pack.json");
        let mut info = json!({"source":"Modrinth","project":"testpack","version":"release1","release":"R1","game":"26.2","archive_sha512":"f".repeat(128),
            "files":[{"item":{"project":"sample01","version":"version1"}},{"item":{"project":"sample02","version":"version2"}}]});
        fs::write(&path, info.to_string()).unwrap();
        let from = || receipt(&path, "26.2").unwrap();
        let mut other = version("release4", "2026-11-20T00:00:00Z");
        other.project_id = "unrelate".into();
        let choices = choices_from(
            from(),
            vec![
                version("release1", "2026-10-05T16:55:00Z"),
                version("release2", "2026-10-06T00:01:00+08:00"),
                version("release3", "2026-10-05T17:00:00Z"),
                other,
            ],
        )
        .unwrap();
        assert_eq!(choices.versions.len(), 2);
        assert_eq!(choices.versions[0].id, "release3");
        assert!(choices.versions[0].newer);
        assert!(!choices.versions[1].newer);
        let mut plan=resolve(parse(&serde_json::to_vec(&json!({"formatVersion":1,"game":"minecraft","name":"test","versionId":"v2","dependencies":{"minecraft":"26.2"},"files":[]})).unwrap()).unwrap()).unwrap();
        plan.files = vec![
            download("sample01", "version3", b"1"),
            download("sample03", "version4", b"2"),
        ];
        let diff = compare("0000000000000001".into(), from(), &plan);
        assert!(!serde_json::to_string(&diff)
            .unwrap()
            .contains("0000000000000001"));
        assert_eq!((diff.added, diff.changed, diff.omitted), (1, 1, 1));
        assert_eq!(fs::read_to_string(&path).unwrap(), info.to_string());
        info["source"] = json!("local-mrpack");
        fs::write(&path, info.to_string()).unwrap();
        assert!(receipt(&path, "26.2").is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
