use super::*;
use zip::write::SimpleFileOptions;
fn document() -> serde_json::Value {
    json!({"formatVersion":1,"game":"minecraft","versionId":"1","name":"测试","dependencies":{"minecraft":"26.2","fabric-loader":"0.20.1"},"files":[]})
}
fn packed(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("modrinth.index.json", opts).unwrap();
    zip.write_all(document().to_string().as_bytes()).unwrap();
    for (path, bytes) in files {
        zip.start_file(*path, opts).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
#[test]
fn rejects_escapes_duplicates_executables_and_unbounded_configs() {
    for path in [
        "../config/x.cfg",
        "overrides/../config/x.cfg",
        "overrides/config/../../x.cfg",
        "overrides/C:/config/x.cfg",
        "overrides/config\\x.cfg",
        "overrides/config/x.cfg:ads",
        "overrides/config/CON.txt",
        "overrides/config/AUX.cfg",
        "overrides/config/lpt1.cfg",
        "overrides/mods/a.jar",
        "overrides/config/setup.cmd",
        "client-overrides/config/a.class",
        "overrides/saves/a.dat",
        "overrides/config/a. /b.cfg",
        "server-overrides/../x.txt",
        "overrides/servers.dat",
        "overrides/config/secret.env",
    ] {
        assert!(archive(&packed(&[(path, b"abc")])).is_err(), "{path}");
    }
    for bytes in [
        &b"xx\0zz"[..],
        b"\xff",
        b"file:///x",
        b"powershell.exe",
        b"../secret",
    ] {
        assert!(archive(&packed(&[("overrides/config/a.cfg", bytes)])).is_err());
    }
    assert!(archive(&packed(&[(
        "overrides/config/a.json",
        br#"{"a":"\u002e./escape"}"#
    )]))
    .is_err());
    assert!(archive(&packed(&[(
        "overrides/config/a.cfg",
        &vec![65; 512 * 1024 + 1]
    )]))
    .is_err());
    assert!(archive(&packed(&[
        ("overrides/config/a.cfg", b"1"),
        ("client-overrides/config/A.cfg", b"2")
    ]))
    .is_err());
    assert!(archive(&packed(&[
        ("overrides/config/a.cfg", b"1"),
        ("overrides/config/a.cfg/sub.cfg", b"2")
    ]))
    .is_err());
    let mut corrupt = packed(&[("overrides/config/a.cfg", b"XYZ")]);
    let pos = corrupt.windows(3).position(|v| v == b"XYZ").unwrap();
    corrupt[pos] = b'V';
    assert!(archive(&corrupt).is_err());
}
#[test]
fn server_entries_skip_client_kind_and_download_checks_only() {
    let mut m = document();
    let client = json!({
        "path":"mods/example.jar", "hashes":{"sha1":"a".repeat(40),"sha512":"b".repeat(128)},
        "downloads":["https://cdn.modrinth.com/data/Valid123/versions/Release1/example.jar"],
        "fileSize":42
    });
    let mut server = client.clone();
    server["env"] = json!({"client":"unsupported","server":"required"});
    server["downloads"] = json!(["https://example.invalid/server.toml"]);
    server["path"] = json!("defaultconfigs/server.toml");
    m["files"] = json!([server, client]);
    let check = |value: &serde_json::Value| parse(&serde_json::to_vec(value).unwrap());
    let parsed = check(&m).unwrap();
    assert_eq!((parsed.skipped, parsed.files.len()), (1, 1));
    assert_eq!(parsed.files[0].project, "Valid123");
    for path in [
        "../server.toml",
        "config/../server.toml",
        "/server.toml",
        "C:/server.toml",
        "server.toml:stream",
        "config\\server.toml",
        "config//server.toml",
        "config/NUL.toml",
        "MODS/EXAMPLE.jar",
    ] {
        let mut bad = m.clone();
        bad["files"][0]["path"] = json!(path);
        assert!(check(&bad).is_err(), "{path}");
    }
    for path in [
        "defaultconfigs/server.toml",
        "mods/inner/mod.jar",
        "mods/a.zip",
    ] {
        let mut bad = m.clone();
        bad["files"] = json!([client]);
        bad["files"][0]["path"] = json!(path);
        assert!(check(&bad).is_err(), "{path}");
    }
    m["files"][0]["env"]["server"] = json!("unknown");
    assert!(check(&m).is_err());
}

#[test]
fn manifest_uses_only_valid_cdn_coordinates_and_discards_queries() {
    let mut m = document();
    let valid = "https://cdn.modrinth.com/data/Valid123/versions/Release1/a%20file.jar?source=pack";
    m["files"] = json!([{
        "path":"mods/example.jar", "hashes":{"sha1":"a".repeat(40),"sha512":"b".repeat(128)},
        "downloads":[
            "https://example.invalid/mod.jar",
            "https://cdn.modrinth.com/data/legacy/project.jar",
            valid
        ],
        "fileSize":42
    }]);
    let parsed = parse(&serde_json::to_vec(&m).unwrap()).unwrap();
    assert_eq!(parsed.files.len(), 1);
    let file = &parsed.files[0];
    assert_eq!(
        (file.project.as_str(), file.version.as_str()),
        ("Valid123", "Release1")
    );
    assert_eq!(file.size, 42);
    assert_eq!(file.hash.sha1, "a".repeat(40));
    assert_eq!(file.hash.sha512, "b".repeat(128));
    for bad in [
        valid.replace("https://", "http://"),
        valid.replace(".com/", ".com.invalid/"),
        valid.replace(".com/", ".com@example.invalid/"),
        valid.replace("Valid123", "short"),
        valid.replace("Release1", "short"),
        valid.replace("Release1", "Release1/x"),
        valid.replace("/versions/", "?key=/versions/"),
        valid.replace("a%20file.jar", "../file.jar"),
        valid.replace("a%20file.jar", "file.zip?name=file.jar"),
        valid.replace("?source", "#source"),
        valid.replace("?source", "?\nsource"),
        valid.replace("%20", " "),
        format!("{valid}{}", "x".repeat(1024)),
    ] {
        m["files"][0]["downloads"] = json!([bad]);
        assert!(parse(&serde_json::to_vec(&m).unwrap()).is_err(), "{bad}");
    }
}

#[test]
fn respect_exact_loader_pins_and_no_implicit_substitution() {
    for (game, id, version, expected) in [
        ("1.20.1", "forge", FORGE, Loader::Forge),
        ("1.21.1", "neoforge", NEO, Loader::NeoForge),
        ("26.2", "fabric-loader", "0.20.1", Loader::Fabric201),
    ] {
        let mut m = document();
        m["dependencies"] = json!({"minecraft":game,id:version});
        let data = serde_json::to_vec(&m).unwrap();
        assert_eq!(parse(&data).unwrap().loader, expected);
        m["dependencies"][id] = json!("1.0.0");
        assert!(parse(&serde_json::to_vec(&m).unwrap()).is_err());
        m["dependencies"] = json!({"minecraft":game,"quilt-loader":"1"});
        assert!(parse(&serde_json::to_vec(&m).unwrap()).is_err());
    }
}
#[test]
fn installs_client_configuration_in_new_instance_and_rolls_back_only_its_own_files() {
    let _guard = assets::JOB_TEST.lock().unwrap();
    let game = tests::fixture();
    let root = game.parent().unwrap();
    let input = archive(&packed(&[
        ("client-overrides/config/ui/color.json", br#"{"color":2}"#),
        ("overrides/config/ui/color.json", br#"{"color":1}"#),
        ("overrides/options.txt", b"gamma:0.8\n"),
        ("overrides/defaultconfigs/setup.toml", b"ok = true"),
        ("server-overrides/config/server.cfg", b"server-not-client"),
    ]))
    .unwrap();
    assert_eq!((input.configs.len(), input.skipped), (3, 1));
    let plan = resolve(input).unwrap();
    assert!(!serde_json::to_string(&plan).unwrap().contains("gamma"));
    fs::write(game.join("options.txt"), "original").unwrap();
    assert!(overrides::write(&game, &plan.configs).is_err());
    assert_eq!(
        fs::read_to_string(game.join("options.txt")).unwrap(),
        "original"
    );
    assert!(!game.join("config").exists());
    let user = tests::profile("000000000000000a");
    reserve(&user, None).unwrap();
    prepare_new(root, user.clone(), Some(&plan)).unwrap();
    finish(Ok(()));
    let published = profiles::directory(root, &user).unwrap();
    assert_eq!(
        fs::read_to_string(published.join("config/ui/color.json")).unwrap(),
        r#"{"color":2}"#
    );
    assert!(!published.join("config/server.cfg").exists());
    assert_eq!(
        fs::read_to_string(published.join("options.txt")).unwrap(),
        "gamma:0.8\n"
    );
    let duplicate = tests::profile("000000000000000b");
    reserve(&duplicate, None).unwrap();
    assert!(prepare_new(root, duplicate, Some(&plan)).is_err());
    finish(Err(DISK));
    assert!(!root.join("instances/pending-000000000000000b").exists());
    assert_eq!(
        fs::read_to_string(game.join("options.txt")).unwrap(),
        "original"
    );
    fs::remove_dir_all(root).unwrap();
}

pub(super) fn download(project: &str, version: &str, bytes: &[u8]) -> Download {
    Download {
        url: format!("https://cdn.modrinth.com/data/{project}/versions/{version}/file.jar"),
        sha1: hex(&Sha1::digest(bytes)),
        item: Item {
            project: project.into(),
            version: version.into(),
            kind: Kind::Mod,
            title: "勿导出实例标题".into(),
            number: "secret".into(),
            size: bytes.len() as u64,
            hash: hex(&sha2::Sha512::digest(bytes)),
            deps: vec![],
        },
    }
}
#[test]
fn optional_dependency_closure_conflicts_and_stale_tickets() {
    let _guard = assets::JOB_TEST.lock().unwrap();
    let mut plan = resolve(parse(&serde_json::to_vec(&document()).unwrap()).unwrap()).unwrap();
    let mut base = download("project1", "version1", b"abc");
    base.item.deps.push(market::Dependency {
        project_id: Some("project2".into()),
        version_id: None,
        dependency_type: "required".into(),
    });
    base.item.deps.push(market::Dependency {
        project_id: Some("project3".into()),
        version_id: None,
        dependency_type: "incompatible".into(),
    });
    plan.files.push(base);
    plan.optional = vec![
        download("project2", "version2", b"a"),
        download("project3", "version3", b"b"),
        download("project4", "version4", b"c"),
    ];
    plan.skipped = 3;
    plan.select(&[]).unwrap();
    assert_eq!((plan.size, plan.skipped), (4, 2));
    *PREVIEW.lock().unwrap() = Some(plan.clone());
    assert!(select_pack_files(plan.ticket.clone(), vec!["version3".into()]).is_err());
    let selected = select_pack_files(plan.ticket.clone(), vec!["version4".into()]).unwrap();
    assert_eq!((selected.size, selected.skipped), (5, 1));
    assert!(select_pack_files(plan.ticket, vec![]).is_err());
    let restored = select_pack_files(selected.ticket, vec![]).unwrap();
    assert_eq!((restored.size, restored.skipped), (4, 2));
    *PREVIEW.lock().unwrap() = None;
}
