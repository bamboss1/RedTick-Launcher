use super::*;
#[test]
fn strict_loader_matrix_and_maven_paths() {
    assert!(supports("1.20.1", Loader::Forge));
    assert!(supports("1.21.1", Loader::NeoForge));
    assert!(!supports("1.21.1", Loader::Forge));
    assert!(!supports("1.20.1", Loader::NeoForge));
    assert!(!supports("1.20.1", Loader::Vanilla));
    for s in [
        "", "../x", "x/../y", "x//y", "/x", "x:y", "x\\y", "x/./y", "x.", ".hidden",
    ] {
        assert!(!safe(s));
    }
    assert!(safe("a/b/1.2/b-1.2+test.jar"));
}

#[test]
fn rejects_changed_archive_and_pointer_and_keeps_unrelated_files() {
    let parent = crate::test_tools().join("tmp");
    worlds::real_dir(&parent).unwrap();
    let mut nonce = [0; 8];
    getrandom::fill(&mut nonce).unwrap();
    let root = assets::folder(
        &parent,
        &format!("forge-safety-{}", crate::lab::hex(&nonce)),
    )
    .unwrap();
    let pin = pin("1.20.1", Loader::Forge).unwrap();
    let fg = assets::folder(&root, "fg").unwrap();
    fs::write(fg.join(pin.tag), "../elsewhere").unwrap();
    assert!(active_dir(&root, pin).is_err());
    let item = install_item(&root, pin);
    fs::write(&item.file, b"invalid").unwrap();
    assert!(read_recipe(&item.file, pin, "1.20.1", true).is_err());
    let work = assets::folder(&fg, "work").unwrap();
    fs::write(work.join("PATCHED.jar"), b"temporary").unwrap();
    fs::write(work.join("keep.txt"), b"unrelated").unwrap();
    drop(TemporaryProcessorFiles(&work));
    assert!(!work.join("PATCHED.jar").exists());
    assert_eq!(fs::read(work.join("keep.txt")).unwrap(), b"unrelated");
}
#[test]
#[ignore = "Requires verified independent V0.5 fixtures. Does not start Minecraft."]
fn isolated_forge_dry_runs() {
    let fixture = crate::test_tools().join("tmp/forge05");
    for (version, loader, tag, major) in [
        ("1.20.1", Loader::Forge, "forge", 17),
        ("1.21.1", Loader::NeoForge, "neo", 21),
    ] {
        let root = fixture.join(tag);
        let java =
            crate::runtime::verify_major(&fixture.join(format!("java{major}")), major).unwrap();
        let now = std::time::Instant::now();
        install(&root, version, loader, &java).unwrap();
        let plan = launch(&root, version, loader).unwrap();
        let mut args = vec![
            "--dry-run".into(),
            "-XX:-UsePerfData".into(),
            format!("-Djava.io.tmpdir={}", root.display()),
            format!("-Duser.home={}", root.display()),
            "-cp".into(),
            plan.classpath,
        ];
        args.extend(plan.jvm);
        args.push(plan.main);
        args.extend(plan.game);
        let status = crate::lab::run_java(&java, &root, &args).unwrap();
        eprintln!(
            "{tag} {} libraries, {} ms, dry run code {status}",
            plan.libraries,
            now.elapsed().as_millis()
        );
        assert_eq!(status, 0);
    }
}

#[test]
#[ignore = "Downloads official digest-pinned installer archives, no execution."]
fn live_installers() {
    let parent = crate::test_tools().join("tmp");
    worlds::real_dir(&parent).unwrap();
    let mut nonce = [0; 8];
    getrandom::fill(&mut nonce).unwrap();
    let base = assets::folder(
        &parent,
        &format!("installer-check-{}", crate::lab::hex(&nonce)),
    )
    .unwrap();
    let http = assets::http();
    for (mc, loader) in [("1.21.1", Loader::NeoForge), ("1.20.1", Loader::Forge)] {
        let pin = pin(mc, loader).unwrap();
        let item = install_item(&base, pin);
        assert_eq!(assets::fetch(&item, &http).unwrap(), pin.size);
        let recipe = read_recipe(&item.file, pin, mc, true).unwrap();
        assert!(!recipe.binpatch.is_empty());
        eprintln!("{} verified {} bytes", pin.tag, pin.size);
    }
}
