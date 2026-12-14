use super::*;
use crate::packs::{
    safety::download,
    tests::{fixture, profile},
};
#[test]
fn manifest_only_round_trip_no_private_content_and_recheck_on_change() {
    let game = fixture();
    let root = game.parent().unwrap();
    let mut v = profile("00000000000000de");
    v.name = "PRIVATE USER".into();
    let d = download("project1", "version1", b"inert-private-bytes");
    fs::create_dir(game.join("mods")).unwrap();
    fs::write(d.item.paths(&game).0, b"inert-private-bytes").unwrap();
    fs::write(game.join("mods/private.jar"), b"unlisted").unwrap();
    fs::write(game.join("options.txt"), "private").unwrap();
    fs::write(game.join("servers.dat"), "private").unwrap();
    fs::create_dir(game.join("saves")).unwrap();
    fs::write(game.join("saves/world.dat"), b"world").unwrap();
    fs::write(
        game.join(market::INDEX),
        serde_json::to_vec(&[&d.item]).unwrap(),
    )
    .unwrap();
    let source = local(&game, &v).unwrap();
    assert_eq!(source.files.len(), 1);
    let mut plan = Plan {
        packwiz: false,
        ticket: "preview".into(),
        game: v.version.clone(),
        fabric: Some("0.20.1".into()),
        loader: v.loader,
        files: vec![d.clone()],
        optional: vec![],
        skipped: 0,
        config_size: 0,
        configs: vec![],
        size: d.item.size,
        project: None,
        version: None,
        archive_hash: "".into(),
        update: None,
        name: v.name.clone(),
        release: "".into(),
        created: Instant::now(),
    };
    assert!(unchanged(&source, &plan));
    for (loader, game_id) in [
        (Loader::Fabric201, "26.2"),
        (Loader::Forge, "1.20.1"),
        (Loader::NeoForge, "1.21.1"),
    ] {
        plan.loader = loader;
        plan.game = game_id.into();
        let bytes = encode(&plan).unwrap();
        let zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
        assert_eq!(zip.len(), 1);
        let plain = String::from_utf8_lossy(&bytes);
        for restricted in [
            "private",
            "PRIVATE",
            "server.dat",
            "world.dat",
            "secret",
            "勿导出实例标题",
            "unlisted",
        ] {
            assert!(!plain.contains(restricted));
        }
        let path = publish(root, &bytes).unwrap();
        assert!(path.starts_with(root.join("exports")));
        assert_eq!(archive(&fs::read(path).unwrap()).unwrap().loader, loader);
    }
    fs::write(d.item.paths(&game).0, b"inert-private-byteX").unwrap();
    assert!(local(&game, &v).is_err());
    assert_eq!(fs::read(game.join("saves/world.dat")).unwrap(), b"world");
    fs::remove_dir_all(root).unwrap();
}
#[test]
#[ignore = "Downloads one public Modrinth pack and six files to an isolated profile. Never launches them."]
fn online_pack_import_and_reference_export() {
    let _guard = assets::JOB_TEST.lock().unwrap();
    let digest="a5831c39aa26fb7461a0d5d46b5b1e29a5d12ecf3613b4f71b1a011e35071a1cfa0d9fa3a28d998e7084a71825b107fd7f13b067fde424cab2f1255e987fa746";
    let plan = tauri::async_runtime::block_on(market::browse::resource_pack(
        "Mo0nlQxI".into(),
        "cTLWJnW1".into(),
        digest.into(),
    ))
    .unwrap();
    assert_eq!(
        (plan.game.as_str(), plan.loader, plan.files.len()),
        ("26.2", Loader::Fabric193, 6)
    );
    let game = fixture();
    let root = game.parent().unwrap();
    let mut v = profile("000000000000000f");
    v.loader = Loader::Fabric193;
    let held = reserve(&v, Some(&plan.ticket)).unwrap().unwrap();
    let installed = prepare_new(root, v.clone(), Some(&held));
    finish(installed.as_ref().map(|_| ()).map_err(|e| *e));
    let result = installed.and_then(|_| {
        let game = profiles::directory(root, &v)?;
        market::verify_enabled(&game)?;
        let verified = resolve(local(&game, &v)?)?;
        let fresh = resolve(archive(&encode(&verified)?)?)?;
        if fresh.size != plan.size || fresh.files.len() != 6 {
            return Err(CHANGED);
        }
        println!(
            "Verified {} files, {} bytes; manifest re-imported",
            fresh.files.len(),
            fresh.size
        );
        if std::env::var_os("REDTICK_TEST_SEED").is_some() {
            let base = crate::test_tools().join("redtick-lab");
            let java = crate::runtime::resolve(&base, 25, None)?;
            let mut args = crate::lab::launch_args(&base, &v, root, &game, 2048)?;
            assert!(!args
                .iter()
                .any(|s| s.contains("accessToken") || s.contains("auth_") || s.contains("${")));
            args.insert(0, "--dry-run".to_owned());
            assert_eq!(crate::lab::run_java(&java, root, &args)?, 0);
            println!("26.2 Fabric 0.19.3 pack JVM dry run OK; mods not executed");
        }
        Ok(())
    });
    fs::remove_dir_all(root).unwrap();
    result.unwrap();
}
