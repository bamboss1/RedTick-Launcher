use super::*;
#[test]
fn only_platform_links() {
    assert_eq!(
        repo("https://github.com/bamboss1/RedTick-Launcher/"),
        Ok(SELF)
    );
    for id in [
        "../cmd",
        "abc/.",
        "a/b?token",
        "a/b/c",
        "https://github.com@invalid.com/x/y",
        "file:///x",
        "a/b#c",
        "test/a%2fb",
    ] {
        assert!(site("github", id).is_err());
    }
    assert_eq!(site("ftb", "001"), Err(INVALID));
    assert_eq!(site("technic", "a/b"), Err(INVALID));
    assert_eq!(site("custom", "http://example.com"), Err(INVALID));
}
#[test]
fn incompatible_routes_rejected_before_network() {
    for (p, q, n) in [
        (Ftb, "https://example.com/abc", 0),
        (Atlauncher, "", 200),
        (Github, "a/b\nc", 0),
        (Smithed, "file://local", 0),
    ] {
        assert!(tauri::async_runtime::block_on(source_search(p, q.into(), n, None)).is_err());
    }
}
#[test]
#[ignore = "Official public catalogue requests only"]
fn live_catalogues() {
    let mut failed = vec![];
    for (p, q) in [
        (Atlauncher, "MoonQuest"),
        (Ftb, "Evolution"),
        (Github, SELF),
        (Github, "FabricMC/fabric-api"),
    ] {
        let result = tauri::async_runtime::block_on(source_search(p, q.into(), 0, None));
        match result {
            Err(e) => failed.push(format!("{p:?} {e}")),
            Ok(data) => {
                let rows = data["rows"].as_array().unwrap();
                println!("{p:?} {q} {} projects", rows.len());
                let Some(row) = rows.first() else {
                    failed.push(format!("{p:?} empty"));
                    continue;
                };
                let releases = row["versions"].as_array().unwrap();
                println!("{} {} versions", row["title"], releases.len());
                if q != SELF && releases.is_empty() {
                    failed.push(format!("{p:?} empty versions"))
                }
            }
        }
    }
    match tauri::async_runtime::block_on(ftb_manifest("125".into(), "12575".into())) {
        Ok(meta) => {
            let files = meta["files"].as_array().unwrap();
            println!(
                "FTB 125/12575 {} client files, {} skipped",
                files.len(),
                meta["skipped"]
            );
            assert!(!files.is_empty())
        }
        Err(e) => failed.push(format!("FTB files {e}")),
    }
    assert!(failed.is_empty(), "{failed:?}");
}
