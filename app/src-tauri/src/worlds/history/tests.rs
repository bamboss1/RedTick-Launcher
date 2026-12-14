use super::*;

fn fixture() -> (PathBuf, PathBuf, PathBuf) {
    let (root, origin, _) = crate::worlds::tests::fixture();
    let game = root.join("instances/0000000000000001/game");
    let world = game.join("saves/测试世界");
    fs::create_dir_all(world.parent().unwrap()).unwrap();
    fs::rename(origin, &world).unwrap();
    (root, game, world)
}
fn plan(game: &Path, world: &Path) -> Plan {
    prepare(game, "test".to_owned(), Action::Backup, world.into())
        .unwrap()
        .0
}

#[test]
fn protected_snapshot_blocks_writers_and_detects_added_members() {
    let (root, game, world) = fixture();
    let action = plan(&game, &world);
    let file = world.join("dimensions/minecraft/overworld/region/r.0.0.mca");
    for path in [&file, &world.join("session.lock")] {
        let writer = File::options().write(true).open(path).unwrap();
        assert_eq!(execute(&game, &action), Err(CHANGED));
        drop(writer);
        assert!(list(&game).unwrap().backups.is_empty());
    }
    let snapshot = inspect(&game, &world, Action::Backup).unwrap().0;
    let hold = Guard::acquire(&world, &snapshot).unwrap();
    assert!(File::options().write(true).open(&file).is_err());
    assert!(fs::remove_file(world.join("level.dat")).is_err());
    assert!(File::options()
        .write(true)
        .open(world.join("session.lock"))
        .is_err());
    drop(hold);
    fs::write(world.join("uid.dat"), b"after preview").unwrap();
    assert!(matches!(Guard::acquire(&world, &snapshot), Err(CHANGED)));
    assert_eq!(execute(&game, &action), Err(CHANGED));
    assert!(list(&game).unwrap().backups.is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn history_follows_location_without_moving_or_cleaning_existing_backups() {
    let (root, game, world) = fixture();
    let mut first = plan(&game, &world);
    first.backup = Request::manual(Some(" 重要进度 ".to_owned()), Some("manual".into())).unwrap();
    execute(&game, &first).unwrap();
    let data = list(&game).unwrap();
    let row = &data.backups[0];
    assert_eq!(row.bytes, data.worlds[0].bytes);
    assert!(row.bytes > 4);
    let details = row.backup.as_ref().unwrap();
    assert_eq!(details.world, "测试世界");
    assert_eq!(details.reason, Reason::Manual);
    assert_eq!(details.integrity, "unchecked");
    assert_eq!(details.note, "重要进度");
    let old = locate(&game, &first.target).unwrap();
    assert!(!old.join("session.lock").exists());
    let mut settings = Policy {
        keep: 2,
        location: Location::Archive,
        ..Policy::default()
    };
    save_policy(&game, &settings).unwrap();
    assert_eq!(policy(&game).unwrap().location, Location::Archive);
    let mut second = plan(&game, &world);
    second.backup = Request::manual(None, Some("upgrade".to_owned())).unwrap();
    execute(&game, &second).unwrap();
    let key = format!("{ARCHIVE}{}", second.target);
    let archive = locate(&game, &key).unwrap();
    assert!(archive.starts_with(root.join("world-archives/0000000000000001")));
    assert_eq!(list(&game).unwrap().backups.len(), 2);
    assert_eq!(execute(&game, &plan(&game, &world)), Err(QUOTA));
    assert!(locate(&game, "archive:../region").is_err());
    assert!(strategy_corrupt(&game, &mut settings));
    let data = list(&game).unwrap();
    assert!(data.policy_error.is_some());
    assert_eq!(data.backups.len(), 2);
    maintenance::verify(&game, &archive).unwrap();
    maintenance::verify(&game, &old).unwrap();
    fs::remove_dir_all(root).unwrap();
}

fn strategy_corrupt(game: &Path, settings: &mut Policy) -> bool {
    settings.keep = 0;
    assert_eq!(save_policy(game, settings), Err(INVALID_POLICY));
    assert_eq!(policy(game).unwrap().keep, 2);
    let path = game.parent().unwrap().join(POLICY);
    assert!(path.with_extension("json.bak").is_file());
    fs::write(path, b"{}").unwrap();
    matches!(policy(game), Err(BAD_POLICY))
}

#[test]
fn quota_is_checked_in_bytes_and_note_reason_are_restricted() {
    let (root, game, _) = fixture();
    let mut budget = Capacity::open(&game).unwrap();
    budget.policy.limit_mib = 64;
    budget.reserve("a", "name", 64 * 1024 * 1024).unwrap();
    assert_eq!(budget.reserve("b", "name", 1), Err(QUOTA));
    assert!(Request::manual(Some("测".repeat(120)), None).is_ok());
    assert!(Request::manual(Some("测".repeat(121)), None).is_err());
    assert!(Request::manual(Some("a\nb".to_owned()), None).is_err());
    assert!(Request::manual(None, Some("exit".to_owned())).is_err());
    assert!(Request::manual(None, Some("mods".to_owned())).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn exit_mod_and_upgrade_backups_run_under_existing_lease_and_fail_closed() {
    let (root, game, world) = fixture();
    let start = SystemTime::now();
    assert!(after_exit(&game, 0, start, start, Some("测试世界"), || panic!()).is_none());
    save_policy(
        &game,
        &Policy {
            on_exit: true,
            keep: 3,
            ..Policy::default()
        },
    )
    .unwrap();
    let lease = profiles::lease(&game).unwrap();
    assert!(after_exit(&game, 1, start, start, Some("测试世界"), || panic!()).is_none());
    let future = start + std::time::Duration::from_secs(20);
    assert!(after_exit(&game, 0, future, future, None, || ()).is_none());
    let level = world.join("level.dat");
    let bytes = fs::read(&level).unwrap();
    fs::write(&level, bytes).unwrap();
    let result = after_exit(
        &game,
        0,
        start - std::time::Duration::from_secs(1),
        SystemTime::now(),
        None,
        || (),
    );
    assert!(result.unwrap().starts_with("已备份"));
    before_mod_update(&game).unwrap();
    before_upgrade(&game).unwrap();
    assert_eq!(before_mod_update(&game), Err(QUOTA));
    assert!(
        after_exit(&game, 0, future, future, Some("测试世界"), || ())
            .unwrap()
            .starts_with("自动备份未完成")
    );
    assert!(world_progress().is_none());
    let rows = list(&game).unwrap().backups;
    assert_eq!(rows.len(), 3);
    for reason in [Reason::Exit, Reason::Mods, Reason::Upgrade] {
        assert!(rows
            .iter()
            .any(|row| row.backup.as_ref().unwrap().reason == reason));
    }
    drop(lease);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn legacy_zip_roundtrip_and_confirmed_deletion_preserve_world() {
    let (root, game, world) = fixture();
    let item = plan(&game, &world);
    execute(&game, &item).unwrap();
    let source = locate(&game, &item.target).unwrap();
    let base = source.parent().unwrap();
    fs::remove_file(base.join(MANIFEST)).unwrap();
    let row = list(&game).unwrap().backups.remove(0);
    assert_eq!(row.backup.unwrap().reason, Reason::Legacy);
    maintenance::verify(&game, &source).unwrap();
    let export = maintenance::export(&game, &source).unwrap();
    let mut zip = zip::ZipArchive::new(File::open(&export).unwrap()).unwrap();
    assert!(zip.by_name("session.lock").is_err());
    assert!(zip.by_name("history.json").is_err());
    let mut bytes = vec![];
    zip.by_name("level.dat")
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    assert_eq!(bytes, fs::read(world.join("level.dat")).unwrap());
    drop(zip);
    assert_eq!(
        maintenance::remove(&game, &source, false, row.modified),
        Err(maintenance::CONFIRM)
    );
    assert_eq!(
        maintenance::remove(&game, &source, true, row.modified + 1),
        Err(maintenance::CONFIRM)
    );
    assert!(maintenance::remove(&game, &world, true, row.modified).is_err());
    assert!(source.is_dir());
    maintenance::remove(&game, &source, true, row.modified).unwrap();
    assert!(!base.exists());
    assert!(world.join("level.dat").is_file());
    assert!(Path::new(&export).is_file());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn verification_rejects_same_length_corruption_unknown_files_and_invalid_records() {
    let (root, game, world) = fixture();
    let item = plan(&game, &world);
    execute(&game, &item).unwrap();
    let saved = locate(&game, &item.target).unwrap();
    let file = saved.join("dimensions/minecraft/overworld/region/r.0.0.mca");
    let modified = list(&game).unwrap().backups[0].modified;
    fs::write(&file, b"oops").unwrap();
    assert_eq!(maintenance::verify(&game, &saved), Err(VERIFY));
    assert!(maintenance::export(&game, &saved).is_err());
    assert!(maintenance::remove(&game, &saved, true, modified).is_err());
    assert!(fs::read_dir(game.parent().unwrap().join("exports"))
        .unwrap()
        .next()
        .is_none());
    fs::write(&file, b"test").unwrap();
    let unknown = saved.parent().unwrap().join("keep.txt");
    fs::write(&unknown, b"important").unwrap();
    assert!(maintenance::remove(&game, &saved, true, modified).is_err());
    assert!(unknown.is_file());
    let metadata_path = saved.parent().unwrap().join(MANIFEST);
    let mut metadata: Record = serde_json::from_slice(&fs::read(&metadata_path).unwrap()).unwrap();
    metadata.metadata.note = "altered".to_owned();
    fs::write(&metadata_path, serde_json::to_vec(&metadata).unwrap()).unwrap();
    assert_eq!(maintenance::verify(&game, &saved), Err(VERIFY));
    fs::write(saved.parent().unwrap().join(MANIFEST), b"bad").unwrap();
    let row = list(&game).unwrap().backups.remove(0);
    assert_eq!(row.backup.unwrap().integrity, "damaged");
    assert!(maintenance::verify(&game, &saved).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn interrupted_staging_is_neither_published_nor_pruned_and_retry_succeeds() {
    let (root, game, world) = fixture();
    let instance = game.parent().unwrap();
    let stage = instance.join(format!(".rt-copy-{}", nonce().unwrap()));
    // A normal error drops only this operation's staged outputs.
    {
        let mut rollback = Staging::default();
        rollback.dir(&stage).unwrap();
        rollback
            .file(&stage.join("sha256"))
            .unwrap()
            .write_all(b"partial")
            .unwrap();
    }
    assert!(!stage.exists());
    // Simulate the exact on-disk state after an ungraceful termination.
    fs::create_dir(&stage).unwrap();
    fs::write(stage.join("sha256"), b"partial").unwrap();
    let detached = instance.join(format!(".rt-removing-{}", nonce().unwrap()));
    fs::create_dir(&detached).unwrap();
    fs::write(detached.join("history.json"), b"keep").unwrap();
    let data = list(&game).unwrap();
    assert_eq!(data.interrupted, 2);
    assert!(data.backups.is_empty());
    execute(&game, &plan(&game, &world)).unwrap();
    let data = list(&game).unwrap();
    assert_eq!(data.interrupted, 2);
    assert_eq!(data.backups.len(), 1);
    assert_eq!(fs::read(stage.join("sha256")).unwrap(), b"partial");
    assert_eq!(fs::read(detached.join("history.json")).unwrap(), b"keep");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn preflight_checks_all_worlds_before_any_backup_publication() {
    let (root, game, original) = fixture();
    let other = game.join("saves/A");
    fs::create_dir(&other).unwrap();
    fs::copy(original.join("level.dat"), other.join("level.dat")).unwrap();
    save_policy(
        &game,
        &Policy {
            keep: 1,
            ..Policy::default()
        },
    )
    .unwrap();
    execute(&game, &plan(&game, &original)).unwrap();
    let _lock = profiles::lease(&game).unwrap();
    assert_eq!(before_upgrade(&game), Err(QUOTA));
    let data = list(&game).unwrap();
    assert_eq!(data.backups.len(), 1);
    assert_eq!(data.interrupted, 0);
    assert!(world_progress().is_none());
    drop(_lock);
    fs::remove_dir_all(root).unwrap();
}
