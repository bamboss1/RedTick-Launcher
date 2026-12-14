use super::super::{update, validate_xms};
use super::*;
const A: &str = "0000000000000001";
pub(super) fn setup() -> (PathBuf, PathBuf, Instance, PathBuf) {
    let root = std::env::temp_dir().join(format!("实例操作-{}", nonce().unwrap()));
    fs::create_dir(&root).unwrap();
    let mut v = read(&root).unwrap().entries.remove(0);
    let src = directory(&root, &v).unwrap();
    v.limit = Some(3072);
    v.xms = Some(512);
    v.java = Some(25);
    v.inherit = false;
    update(&root, v.clone()).unwrap();
    v.id.clear();
    v.name = "目标".into();
    let b = update(&root, v).unwrap().entries.remove(1);
    let dst = directory(&root, &b).unwrap();
    (root, src, b, dst)
}
pub(super) fn resources(game: &Path) {
    let mods = assets::folder(game, "mods").unwrap();
    fs::write(mods.join("中文模组.jar.disabled"), b"file").unwrap();
    let pack = assets::folder(game, "resourcepacks").unwrap();
    fs::write(pack.join("pack.zip"), b"textures").unwrap();
    let saves = assets::folder(game, "saves").unwrap();
    fs::write(saves.join("demo.dat"), b"private-world").unwrap();
    fs::write(game.join("servers.dat"), b"private-server").unwrap();
}
pub(super) fn request(target: Option<&Instance>) -> Request {
    Request {
        source: A.into(),
        mode: if target.is_some() {
            Mode::Transfer
        } else {
            Mode::Clone
        },
        name: target.is_none().then(|| "我的副本".into()),
        target: target.map(|v| v.id.clone()),
        kinds: vec![Kind::Mod, Kind::Resourcepack, Kind::Shader],
    }
}
#[test]
fn clone_keeps_config_separate_and_omits_private_content() {
    let (root, src, b, _) = setup();
    resources(&src);
    let stats = json(&inventory::summary(&src).unwrap()).unwrap();
    let stats: serde_json::Value = serde_json::from_slice(&stats).unwrap();
    assert_eq!(stats["resources"].as_array().unwrap().len(), 2);
    assert!(stats["total"].as_u64().unwrap() > 12);
    let (ticket, p) = preview(&root, request(None)).unwrap();
    assert_eq!(p.bytes, 12);
    let c = execute(&root, ticket).unwrap();
    assert_eq!(c.active, b.id);
    let new = &c.entries[2];
    assert_eq!(
        (new.java, new.xms, new.limit, new.inherit),
        (Some(25), Some(512), Some(3072), false)
    );
    let game = directory(&root, new).unwrap();
    assert!(!game.join("saves").exists() && !game.join("servers.dat").exists());
    let file = game.join("mods/中文模组.jar.disabled");
    assert!(worlds::single_file(&file));
    fs::write(file, b"different").unwrap();
    assert_eq!(
        fs::read(src.join("mods/中文模组.jar.disabled")).unwrap(),
        b"file"
    );
    for kind in [Export::Config, Export::Resources] {
        let bytes = export_data(&root, A, kind).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        for secret in [
            "private",
            "servers.dat",
            "demo.dat",
            A,
            root.to_str().unwrap(),
        ] {
            assert!(!text.contains(secret))
        }
        serde_json::from_str::<serde_json::Value>(&text).unwrap();
    }
    fs::remove_dir_all(root).unwrap()
}
#[test]
fn transfer_keeps_sources_and_rejects_changes_collisions_and_locks() {
    let (root, src, b, dst) = setup();
    resources(&src);
    let req = request(Some(&b));
    let lock = lease(&dst).unwrap();
    assert!(preview(&root, req.clone()).is_err());
    drop(lock);
    let (ticket, _) = preview(&root, req.clone()).unwrap();
    fs::write(src.join("resourcepacks/pack.zip"), b"modified").unwrap();
    assert!(execute(&root, ticket).is_err());
    assert!(!dst.join("mods").exists());
    let (ticket, _) = preview(&root, req.clone()).unwrap();
    let c = execute(&root, ticket).unwrap();
    assert_eq!(c.active, b.id);
    assert_eq!(c.entries.len(), 2);
    let pack = dst.join("resourcepacks/pack.zip");
    assert_eq!(fs::read(&pack).unwrap(), b"modified");
    assert_eq!(
        fs::read(src.join("resourcepacks/pack.zip")).unwrap(),
        b"modified"
    );
    assert!(preview(&root, req.clone()).is_err());
    fs::write(&pack, b"keep-original").unwrap();
    assert!(preview(&root, req).is_err());
    assert_eq!(fs::read(pack).unwrap(), b"keep-original");
    assert!(!interrupted(&dst).unwrap());
    fs::remove_dir_all(root).unwrap()
}
#[test]
fn invalid_resource_names_hardlinks_and_insufficient_space_fail_before_publish() {
    let (root, src, b, _) = setup();
    resources(&src);
    let req = request(Some(&b));
    let alias = src.join("mods/alias.jar");
    fs::hard_link(src.join("servers.dat"), &alias).unwrap();
    assert!(preview(&root, req.clone()).is_err());
    fs::remove_file(alias).unwrap();
    fs::write(src.join("mods/ALIAS~1.jar"), b"file").unwrap();
    assert!(preview(&root, req.clone()).is_err());
    let mut same = req;
    same.target = Some(A.into());
    assert!(preview(&root, same).is_err());
    assert!(check_space(1024, 4096, 1).is_err());
    assert!(check_space(u64::MAX, 4096, 1).is_ok());
    for n in [128, 256, 512, 768, 1024] {
        assert!(validate_xms(Some(n)).is_ok())
    }
    for n in [0, 127, 129, 1025, 65535] {
        assert!(validate_xms(Some(n)).is_err())
    }
    fs::remove_dir_all(root).unwrap()
}
#[test]
fn deep_transfer_does_not_depend_on_win32_max_path() {
    let (root, src, b, dst) = setup();
    let dir = assets::folder(&src, "resourcepacks").unwrap();
    let name = format!("{}.zip", "resource".repeat(24));
    let file = dir.join(&name);
    assert!(file.as_os_str().len() > 260);
    fs::write(&file, b"long path").unwrap();
    let (approval, _) = preview(&root, request(Some(&b))).unwrap();
    execute(&root, approval).unwrap();
    assert_eq!(
        fs::read(dst.join("resourcepacks").join(name)).unwrap(),
        b"long path"
    );
    assert_eq!(fs::read(file).unwrap(), b"long path");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn market_installations_remain_managed_and_hash_checked() {
    let (root, src, b, dst) = setup();
    let data = b"verified";
    let item = market::Item {
        kind: Kind::Resourcepack,
        project: "12345678".into(),
        version: "abcdefgh".into(),
        title: "item".into(),
        number: "1.0".into(),
        hash: digest(data),
        size: data.len() as u64,
        deps: vec![],
    };
    let (_, off) = item.paths(&src);
    assets::folder(&src, "resourcepacks").unwrap();
    fs::write(&off, data).unwrap();
    fs::write(src.join(market::INDEX), json(&[item]).unwrap()).unwrap();
    let (ticket, _) = preview(&root, request(Some(&b))).unwrap();
    execute(&root, ticket).unwrap();
    assert_eq!(market::entries(&dst).unwrap()[0].state, "disabled");
    fs::write(&off, b"changed!").unwrap();
    assert!(preview(&root, request(None)).is_err());
    fs::remove_dir_all(root).unwrap()
}
