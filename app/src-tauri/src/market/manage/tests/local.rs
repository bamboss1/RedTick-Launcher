use super::*;
use crate::profiles::Loader;
use std::io::Cursor;

fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in files {
        z.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap().into_inner()
}
pub(super) fn jar(meta: Value) -> Vec<u8> {
    archive(&[("fabric.mod.json", meta.to_string().as_bytes())])
}
pub(super) fn profile() -> profiles::Instance {
    serde_json::from_value(json!({"id":"1234567812345678","version":"26.2","loader":"fabric201","mode":"light","name":"独立样例","color":0})).unwrap()
}
fn rows(game: &Path) -> Vec<report::Row> {
    report::scan(game, &profile(), true).unwrap().rows
}
pub(super) fn managed_item(project: &str, release: &str, data: &[u8]) -> Item {
    let mut item = simulated(project, &hex(&Sha512::digest(data)));
    item.size = data.len() as u64;
    item.version = release.into();
    item
}
#[test]
fn fabric_catalogue_resolves_aliases_embedded_jars_icon_and_conflicts() {
    let game = scratch();
    let dir = assets::folder(&game, "mods").unwrap();
    let inner = jar(json!({"id":"part","version":"3.0"}));
    let mut icon = vec![];
    let mut encoder = png::Encoder::new(&mut icon, 16, 16);
    encoder.set_color(png::ColorType::Rgb);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&[200; 16 * 16 * 3])
        .unwrap();
    let outer = json!({"id":"library","name":"工具库","version":"1.2","provides":["lib"],
        "icon":{"16":"assets/icon.png"},"jars":[{"file":"META-INF/jars/part.jar"}]});
    let file = archive(&[
        ("fabric.mod.json", outer.to_string().as_bytes()),
        ("META-INF/jars/part.jar", &inner),
        ("assets/icon.png", &icon),
    ]);
    fs::write(dir.join("a.jar"), file).unwrap();
    let needs = jar(
        json!({"id":"player","version":"2.0","depends":{"lib":"^1.0","part":[">=3.0","2"],"other":"*","minecraft":"1.20.*","fabricloader":">=0.20"},
        "suggests":{"optional":"*"},"breaks":{"library":"<2.0"},"conflicts":{"recommended":"*"}}),
    );
    fs::write(dir.join("b.jar"), needs).unwrap();
    fs::write(dir.join("c.jar"), jar(json!({"id":"player"}))).unwrap();
    let items = rows(&game);
    assert_eq!(items[0].meta.name, "工具库");
    assert!(items[0]
        .meta
        .icon
        .as_ref()
        .unwrap()
        .starts_with("data:image/png;base64,"));
    let rel = |id: &str| items[1].meta.relations.iter().find(|d| d.id == id).unwrap();
    assert_eq!(rel("part").provider.as_ref(), Some(&items[0].key));
    assert_eq!(rel("lib").status, "ok");
    assert_eq!(rel("fabricloader").status, "ok");
    assert_eq!(rel("optional").kind, "optional");
    assert_eq!(rel("minecraft").status, "version");
    assert_eq!(rel("library").status, "conflict");
    let issues = report::problems(&items);
    for code in ["duplicate", "missing", "version", "incompatible"] {
        assert!(issues
            .iter()
            .any(|(k, c, _)| k == &items[1].key && *c == code));
    }
    assert_eq!(issues.len(), 5);
    fs::remove_dir_all(game).unwrap();
}
#[test]
fn forge_and_neoforge_metadata_are_loader_scoped() {
    let root = scratch();
    let contents = br#"
[[mods]]
modId = "fixture"
displayName = "My Mod"
version = "$placeholder"
[[mods]]
modId = "included"
version = "2"
[[dependencies.fixture]]
modId = "minecraft"
versionRange = "[1.20.1,1.22)"
mandatory = true
[[dependencies.fixture]]
modId = "not_required"
mandatory = false
[[dependencies.fixture]]
modId = "ignored_server"
side = "SERVER"
[[dependencies.fixture]]
modId = "conflict"
type = "incompatible"
"#;
    for (name, loader, version) in [
        ("META-INF/mods.toml", Loader::Forge, "1.20.1"),
        ("META-INF/neoforge.mods.toml", Loader::NeoForge, "1.21.1"),
    ] {
        let bytes = archive(&[
            (name, contents),
            ("META-INF/MANIFEST.MF", b"Implementation-Version: 2.1\r\n"),
        ]);
        let meta = metadata::parse(
            Cursor::new(&bytes),
            loader,
            &mut metadata::Budget::new(false),
        )
        .unwrap();
        assert_eq!(meta.name, "My Mod");
        assert_eq!(meta.relations.len(), 4);
        assert!(meta
            .relations
            .iter()
            .any(|r| r.kind == "optional" && r.id == "not_required"));
        assert!(meta
            .relations
            .iter()
            .any(|r| r.kind == "incompatible" && r.id == "conflict"));
        let file = root.join("local.jar");
        fs::write(&file, bytes).unwrap();
        assert_eq!(
            local_item(&file, Kind::Mod, version, loader)
                .unwrap()
                .number,
            "2.1"
        );
        assert!(local_item(&file, Kind::Mod, "1.19", loader).is_err());
        assert!(local_item(&file, Kind::Mod, version, Loader::Fabric201).is_err());
    }
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn local_batch_checks_the_final_state_and_rejects_stale_keys() {
    let game = scratch();
    let dir = assets::folder(&game, "mods").unwrap();
    let a = jar(json!({"id":"library","version":"2.1"}));
    fs::write(dir.join("a.jar"), &a).unwrap();
    fs::write(
        dir.join("b.jar"),
        jar(json!({"id":"user","depends":{"library":">=2"}})),
    )
    .unwrap();
    let keys = || rows(&game).into_iter().map(|r| r.key).collect::<Vec<_>>();
    let old = keys();
    assert!(batch::apply(&game, &profile(), &old[..1], "disable").is_err());
    assert!(batch::apply(&game, &profile(), &old, "remove").is_err());
    assert!(dir.join("a.jar").exists() && dir.join("b.jar").exists());
    batch::apply(&game, &profile(), &old, "disable").unwrap();
    assert!(dir.join("b.jar.disabled").exists());
    assert_eq!(fs::read(dir.join("a.jar.disabled")).unwrap(), a);
    assert_eq!(
        batch::apply(&game, &profile(), &old, "enable"),
        Err(CHANGED)
    );
    let disabled = keys();
    assert!(batch::apply(&game, &profile(), &disabled[1..], "enable").is_err());
    batch::apply(&game, &profile(), &disabled, "enable").unwrap();
    assert_eq!(fs::read(dir.join("a.jar")).unwrap(), a);
    let current = keys();
    fs::write(dir.join("b.jar.disabled"), b"existing").unwrap();
    assert_eq!(
        batch::apply(&game, &profile(), &current, "disable"),
        Err(CONFLICT)
    );
    assert!(dir.join("a.jar").exists() && dir.join("b.jar").exists());
    assert_eq!(fs::read(dir.join("b.jar.disabled")).unwrap(), b"existing");
    fs::remove_dir_all(game).unwrap();
}
#[test]
fn rollback_and_restore_are_offline_non_destructive_and_hash_checked() {
    let game = scratch();
    assets::folder(&game, "mods").unwrap();
    let old = jar(json!({"id":"same","version":"1"}));
    let new = jar(json!({"id":"same","version":"2"}));
    let a = managed_item("Project1", "Version1", &old);
    let b = managed_item("Project1", "Version2", &new);
    let index = serde_json::to_vec(&[&a, &b]).unwrap();
    fs::write(game.join(INDEX), &index).unwrap();
    fs::write(a.paths(&game).1, &old).unwrap();
    fs::write(b.paths(&game).0, &new).unwrap();
    let select = |ids: &[&str]| {
        let items = rows(&game);
        ids.iter()
            .map(|id| items.iter().find(|r| r.release == *id).unwrap().key.clone())
            .collect::<Vec<_>>()
    };
    let pair = || select(&[&b.version, &a.version]);
    batch::apply(&game, &profile(), &pair(), "rollback").unwrap();
    assert_eq!(fs::read(a.paths(&game).0).unwrap(), old);
    assert_eq!(fs::read(b.paths(&game).1).unwrap(), new);
    let second = || select(&[&b.version]);
    batch::apply(&game, &profile(), &second(), "remove").unwrap();
    assert_eq!(fs::read(removed_path(&b.paths(&game).1)).unwrap(), new);
    batch::apply(&game, &profile(), &second(), "restore").unwrap();
    assert_eq!(fs::read(b.paths(&game).1).unwrap(), new);
    assert!(!recovery::pending(&game));
    assert_eq!(fs::read(game.join(INDEX)).unwrap(), index);
    let mut changed = new.clone();
    changed[0] ^= 1;
    fs::write(b.paths(&game).1, &changed).unwrap();
    assert!(batch::apply(&game, &profile(), &second(), "remove").is_err());
    assert_eq!(fs::read(b.paths(&game).1).unwrap(), changed);
    fs::remove_dir_all(game).unwrap();
}
#[test]
fn malformed_metadata_and_linked_files_cannot_escape_the_scan() {
    let game = scratch();
    let dir = assets::folder(&game, "mods").unwrap();
    fs::write(dir.join("one.jar"), jar(json!(true))).unwrap();
    fs::write(dir.join("two.jar"), b"broken").unwrap();
    fs::write(
        dir.join("three.jar"),
        jar(json!({"id":"server","environment":"server","icon":"../x.png"})),
    )
    .unwrap();
    let sentinel = game.join("sentinel");
    fs::write(&sentinel, b"untouched").unwrap();
    fs::hard_link(&sentinel, dir.join("linked.jar")).unwrap();
    let report = report::scan(&game, &profile(), true).unwrap();
    assert_eq!(report.rows.len(), 3);
    assert_eq!(report.skipped, 1);
    assert!(report.rows.iter().all(|r| r.meta.icon.is_none()));
    assert!(report.rows.iter().any(|r| r.meta.server));
    assert!(batch::apply(&game, &profile(), &["../sentinel".into()], "disable").is_err());
    assert_eq!(fs::read(sentinel).unwrap(), b"untouched");
    fs::remove_dir_all(game).unwrap();
}

#[test]
fn duplicate_file_ids_block_publication_and_late_move_failure_undoes_earlier_changes() {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
    let root = scratch();
    let game = assets::folder(&root, "game").unwrap();
    let dir = assets::folder(&game, "mods").unwrap();
    let a = jar(json!({"id":"core","version":"1"}));
    let b = jar(json!({"id":"extra","version":"1"}));
    let v = profile();
    let first = managed_item("Project1", "Version1", &a);
    let second = managed_item("Project2", "Version2", &b);
    let source = root.join("a.jar");
    fs::write(&source, &a).unwrap();
    let inv = Inventory::load(&game).unwrap();
    let change = inv
        .prepare(&game, first.clone(), "测试", Source::Local(source))
        .unwrap();
    assert_eq!(change.file, "redtick-mr-Project1-Version1.jar");
    assert!(change.before_file.is_none());
    let plan = register(inv.finish(v.id.clone(), vec![change]).unwrap()).unwrap();
    let stage = Stage::fetch(&game, &plan).unwrap();
    let manual = dir.join("manual.jar");
    fs::write(&manual, &a).unwrap();
    assert!(report::validate_stage(&game, &v, &plan, &stage).is_err());
    assert_eq!(fs::read(&manual).unwrap(), a);
    fs::rename(&manual, root.join("manual.jar")).unwrap();
    report::validate_stage(&game, &v, &plan, &stage).unwrap();
    stage.publish(&game, &plan).unwrap();
    drop(stage);
    fs::write(second.paths(&game).0, &b).unwrap();
    let index = serde_json::to_vec(&[&first, &second]).unwrap();
    fs::write(game.join(INDEX), &index).unwrap();
    let ids: Vec<_> = rows(&game).into_iter().map(|r| r.key).collect();
    let lock = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(second.paths(&game).0)
        .unwrap();
    assert_eq!(batch::apply(&game, &v, &ids, "disable"), Err(CONFLICT));
    drop(lock);
    assert_eq!(fs::read(first.paths(&game).0).unwrap(), a);
    assert_eq!(fs::read(second.paths(&game).0).unwrap(), b);
    assert_eq!(fs::read(game.join(INDEX)).unwrap(), index);
    assert!(!recovery::pending(&game));
    fs::remove_dir_all(root).unwrap();
}
