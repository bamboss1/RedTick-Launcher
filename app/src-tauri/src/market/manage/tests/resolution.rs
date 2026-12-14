//! Metadata-only fixtures. No network, game files or installation are required.
use super::*;

const A: &str = "ProjectA";
const B: &str = "ProjectB";
const SHARED: &str = "Shared01";
const OLD: &str = "Older001";
const NEW: &str = "Newest01";
const LINK: &str = "Bridge01";

fn root(id: &str) -> Requirement {
    Requirement {
        project: id.into(),
        version: Some(id.into()),
        role: "已选",
    }
}

fn item(project: &str, release: &str, deps: &[(&str, Option<&str>)]) -> Item {
    let mut file = simulated(project, &hex(&Sha512::digest(release.as_bytes())));
    file.version = release.into();
    file.deps = deps
        .iter()
        .map(|&(id, version)| Dependency {
            project_id: Some(id.into()),
            version_id: version.map(String::from),
            dependency_type: "required".into(),
        })
        .collect();
    file
}

fn solve(roots: Vec<Requirement>, installed: Option<Item>, files: Vec<Item>) -> Check<Plan> {
    let mut inv = Inventory {
        list: vec![],
        active: HashMap::new(),
    };
    if let Some(i) = installed {
        inv.active.insert(i.project.clone(), i.version.clone());
        inv.list.push(Entry {
            item: i,
            state: "enabled",
        });
    }
    let mut requests = HashSet::new();
    resolve(
        Path::new("preview-only"),
        "test".into(),
        inv,
        roots,
        |id, version| {
            assert!(requests.insert((id.to_string(), version.map(String::from))));
            let file = files
                .iter()
                .find(|f| f.project == id && version.is_none_or(|v| v == f.version))
                .ok_or(MISSING)?;
            Ok(Candidate {
                item: file.clone(),
                url: String::new(),
            })
        },
    )
}

#[test]
fn pinned_shared_dependency_wins_in_both_orders_and_replaces_unpinned_install() {
    let files = vec![
        item(A, A, &[(SHARED, None)]),
        item(B, B, &[(SHARED, Some(OLD))]),
        item(SHARED, NEW, &[]),
        item(SHARED, OLD, &[]),
    ];
    for roots in [vec![root(A), root(B)], vec![root(B), root(A)]] {
        for installed in [None, Some(files[2].clone()), Some(files[3].clone())] {
            let reused = installed.as_ref().is_some_and(|i| i.version == OLD);
            let plan = solve(roots.clone(), installed, files.clone()).unwrap();
            assert_eq!(plan.changes.len(), if reused { 2 } else { 3 });
            assert!(plan
                .changes
                .iter()
                .all(|c| c.item.project != SHARED || c.item.version == OLD));
        }
    }
}

#[test]
fn later_pin_drops_unreachable_dependencies_and_keeps_the_root_order() {
    let files = vec![
        item(A, A, &[(SHARED, None)]),
        item(B, B, &[(LINK, None)]),
        item(LINK, LINK, &[(SHARED, Some(OLD))]),
        item(SHARED, NEW, &[("Orphan01", None)]),
        item(SHARED, OLD, &[(A, None)]),
    ];
    let plan = solve(vec![root(A), root(B)], None, files).unwrap();
    let versions: Vec<_> = plan
        .changes
        .iter()
        .map(|c| c.item.version.as_str())
        .collect();
    assert_eq!(versions, [A, B, OLD, LINK]);
}

#[test]
fn conflicting_pins_never_replace_a_user_choice_or_another_pin() {
    let files = vec![
        item(A, A, &[(SHARED, Some(NEW))]),
        item(B, B, &[(SHARED, Some(OLD))]),
    ];
    for roots in [
        vec![root(A), root(B)],
        vec![root(B), root(A)],
        vec![root(A), root(SHARED)],
    ] {
        assert!(matches!(solve(roots, None, files.clone()), Err(DUP)));
    }
}

#[test]
fn exact_older_release_survives_many_newer_candidates_without_relaxing_checks() {
    let p = Project {
        id: A.into(),
        title: "Demo".into(),
        project_type: "mod".into(),
        status: "approved".into(),
        client_side: "required".into(),
    };
    let versions=(0..243).map(|n| {
        let id=format!("{n:08}");
        serde_json::from_value(json!({
            "id":id, "project_id":A, "version_number":id,
            "game_versions":["1.20.1"],"loaders":[if n==241 {"forge"} else {"fabric"}],
            "version_type":if n==242 {"beta"} else {"release"},"status":"listed",
            "dependencies":[], "files":[{"url":format!("https://cdn.modrinth.com/data/{A}/versions/{id}/mod.jar"),
            "filename":"mod.jar","primary":true,"size":3,"hashes":{"sha512":"a".repeat(128)}}]
        })).unwrap()
    }).collect();
    let releases = compatible_releases(
        &p,
        versions,
        "1.20.1",
        Kind::Mod,
        profiles::Loader::Fabric201,
    );
    assert_eq!(releases.len(), 241);
    assert_eq!(releases[80].item.version, "00000080");
    assert_eq!(releases[240].item.version, "00000240");
}
