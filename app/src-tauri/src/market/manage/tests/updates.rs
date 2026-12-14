//! Synthetic archives and game directories only. No downloads or real launch.
use super::*;
use local::{jar, managed_item, profile};

struct Example {
    root: PathBuf,
    game: PathBuf,
    instance: profiles::Instance,
    old: Item,
    new: Item,
    dependency: Item,
    plan: Plan,
}
impl Example {
    fn new() -> Self {
        let root = scratch();
        let game = assets::folder(&root, "game").unwrap();
        assets::folder(&game, "mods").unwrap();
        let instance = profile();
        let old_bytes = jar(json!({"id":"sample","version":"1"}));
        let new_bytes = jar(json!({"id":"sample","version":"2","depends":{"library":"*"}}));
        let dep_bytes = jar(json!({"id":"library","version":"1"}));
        let old = managed_item("Project1", "Release1", &old_bytes);
        let mut new = managed_item("Project1", "Release2", &new_bytes);
        let dependency = managed_item("Project2", "Library1", &dep_bytes);
        new.deps.push(Dependency {
            project_id: Some(dependency.project.clone()),
            version_id: Some(dependency.version.clone()),
            dependency_type: "required".into(),
        });
        fs::write(old.paths(&game).0, old_bytes).unwrap();
        fs::write(game.join(INDEX), serde_json::to_vec(&[&old]).unwrap()).unwrap();
        let inv = Inventory::load(&game).unwrap();
        let mut changes = vec![];
        for (item, data) in [(&new, new_bytes), (&dependency, dep_bytes)] {
            let source = root.join(&item.version);
            fs::write(&source, data).unwrap();
            changes.push(
                inv.prepare(&game, item.clone(), "test", Source::Local(source))
                    .unwrap(),
            );
        }
        let plan = register(inv.finish(instance.id.clone(), changes).unwrap()).unwrap();
        Self {
            root,
            game,
            instance,
            old,
            new,
            dependency,
            plan,
        }
    }
    fn update(&self) -> Check<()> {
        let stage = Stage::fetch(&self.game, &self.plan)?;
        report::validate_stage(&self.game, &self.instance, &self.plan, &stage)?;
        stage.publish(&self.game, &self.plan)
    }
    fn history(&self) -> history::History {
        history::list(&self.game, &self.instance.id).unwrap()
    }
    fn state(&self) -> [&'static str; 3] {
        [&self.old, &self.new, &self.dependency].map(|item| state(&self.game, item))
    }
}
impl Drop for Example {
    fn drop(&mut self) {
        if self.root.parent() == Some(std::env::temp_dir().as_path()) && regular(&self.root, true) {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }
}
#[test]
fn undo_and_redo_updates_with_new_dependency_and_bound_instance() {
    let env = Example::new();
    env.update().unwrap();
    let history = env.history();
    assert_eq!(history.entries.len(), 1);
    let receipt = &history.entries[0];
    assert_eq!(receipt.files.len(), 3);
    assert!(receipt.available);
    assert_eq!(history::list(&env.game, "another").unwrap().skipped, 1);
    assert!(history::undo(&env.game, &env.instance, "../file").is_err());
    let updated = ["disabled", "enabled", "enabled"];
    assert_eq!(env.state(), updated);
    history::undo(&env.game, &env.instance, &receipt.key).unwrap();
    assert_eq!(env.state(), ["enabled", "disabled", "disabled"]);
    assert!(history::undo(&env.game, &env.instance, &receipt.key).is_err());
    let receipts = env.history();
    assert_eq!(receipts.entries.len(), 2);
    let redo = receipts.entries.iter().find(|r| r.available).unwrap();
    history::undo(&env.game, &env.instance, &redo.key).unwrap();
    assert_eq!(env.state(), updated);
    assert_eq!(env.history().entries.len(), 3);
    assert!(!recovery::pending(&env.game));
}
#[test]
fn tampered_backup_receipt_and_new_dependents_do_not_allow_a_destructive_undo() {
    let env = Example::new();
    env.update().unwrap();
    let history = env.history();
    let key = &history.entries[0].key;
    let old = env.old.paths(&env.game).1;
    let bytes = fs::read(&old).unwrap();
    let mut corrupt = bytes.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 1;
    fs::write(&old, &corrupt).unwrap();
    assert!(history::undo(&env.game, &env.instance, key).is_err());
    assert_eq!(fs::read(&old).unwrap(), corrupt);
    fs::write(&old, bytes).unwrap();
    let user = env.game.join("mods").join("user.jar");
    let custom = jar(json!({"id":"other","version":"1","depends":{"library":"*"}}));
    fs::write(&user, &custom).unwrap();
    assert_eq!(history::undo(&env.game, &env.instance, key), Err(BLOCKED));
    assert_eq!(fs::read(&user).unwrap(), custom);
    let archive = fs::read_dir(env.game.join(transaction::ARCHIVE_DIR))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::write(&archive, b"{}").unwrap();
    assert_eq!(env.history().skipped, 1);
    assert!(history::undo(&env.game, &env.instance, key).is_err());
    assert_eq!(env.state(), ["disabled", "enabled", "enabled"]);
    assert!(!recovery::pending(&env.game));
}
#[test]
fn failure_before_backup_and_locked_last_file_leave_no_partial_update() {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
    let env = Example::new();
    let index = fs::read(env.game.join(INDEX)).unwrap();
    let world = env.game.join("saves").join("broken");
    fs::create_dir_all(&world).unwrap();
    fs::write(world.join("level.dat_old"), b"kept").unwrap();
    assert!(env.update().is_err());
    assert_eq!(fs::read(world.join("level.dat_old")).unwrap(), b"kept");
    assert_eq!(fs::read(env.game.join(INDEX)).unwrap(), index);
    assert!(!recovery::pending(&env.game));
    fs::rename(world, env.root.join("broken")).unwrap();
    let stage = Stage::fetch(&env.game, &env.plan).unwrap();
    let last = stage.dir.join(&env.dependency.version);
    let _guard = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&last)
        .unwrap();
    assert_eq!(stage.publish(&env.game, &env.plan), Err(CONFLICT));
    assert_eq!(fs::read(env.game.join(INDEX)).unwrap(), index);
    assert!(env.history().entries.is_empty());
    assert!(!recovery::pending(&env.game));
    assert_eq!(state(&env.game, &env.old), "enabled");
    assert!(missing(&env.new.paths(&env.game).0));
    assert!(stage.dir.join(&env.new.version).exists() && last.exists());
}
#[test]
fn replacing_a_staged_file_never_deletes_its_replacement() {
    let env = Example::new();
    let stage = Stage::fetch(&env.game, &env.plan).unwrap();
    let path = stage.dir.join(&env.new.version);
    fs::rename(&path, env.root.join("moved")).unwrap();
    fs::write(&path, b"user data").unwrap();
    assert_eq!(stage.publish(&env.game, &env.plan), Err(CONFLICT));
    drop(stage);
    assert_eq!(fs::read(&path).unwrap(), b"user data");
    assert_eq!(state(&env.game, &env.old), "enabled");
    assert!(!recovery::pending(&env.game));
}
#[test]
fn interrupted_undo_requires_recovery_and_preserves_prior_history() {
    let env = Example::new();
    env.update().unwrap();
    let index = fs::read(env.game.join(INDEX)).unwrap();
    let before = vec![
        (env.new.version.clone(), "enabled".into()),
        (env.old.version.clone(), "disabled".into()),
    ];
    recovery::prepare(
        &env.game,
        &index,
        &index,
        before,
        Some(recovery::Snapshot {
            instance: env.instance.id.clone(),
            created: 1,
            rollback: true,
            after: vec!["disabled".into(), "enabled".into()],
            fingerprint: transaction::fingerprint([&env.new, &env.old].into_iter()).unwrap(),
        }),
    )
    .unwrap();
    let (on, off) = env.new.paths(&env.game);
    move_new(&on, &off).unwrap();
    assert_eq!(verify_enabled(&env.game), Err(recovery::INTERRUPTED));
    assert!(history::list(&env.game, &env.instance.id).is_err());
    assert!(recovery::rollback(&env.game, "another").is_err());
    recovery::rollback(&env.game, &env.instance.id).unwrap();
    assert_eq!(env.state(), ["disabled", "enabled", "enabled"]);
    assert_eq!(env.history().entries.len(), 1);
    assert_eq!(fs::read(env.game.join(INDEX)).unwrap(), index);
}
