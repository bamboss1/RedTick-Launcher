//! Opt-in integration tests. The only network reads are public Modrinth metadata
//! and CDN bytes. Never launch Java or extract an executable from a download.
use super::*;

const TARGET: &str = "0000000000000010";
const OTHER: &str = "0000000000000020";
const DYNAMIC: &str = "LQ3K71Q1";
const OLD: &str = "pC2JjFw1";
const NEW: &str = "Sv2umZQf";
const API_ID: &str = "P7dR8mSH";

struct Fixture {
    root: PathBuf,
    game: PathBuf,
    other: PathBuf,
    target: profiles::Instance,
}
impl Fixture {
    fn new() -> Self {
        let root = scratch();
        crate::worlds::real_dir(&root).unwrap();
        let instance = |id: &str| {
            json!({
                "id":id,"version":"26.2","name":id,"loader":"fabric201","mode":"light","color":0
            })
        };
        let data = json!({"active":TARGET, "entries":[instance(TARGET),instance(OTHER)]});
        // Match installation order. Reading a catalogue may no longer
        // provision missing games or silently replace a moved instance.
        for id in [TARGET, OTHER] {
            fs::create_dir_all(root.join("instances").join(id).join("game")).unwrap();
        }
        fs::write(root.join("profiles.json"), data.to_string()).unwrap();
        let target = profiles::selected(&root, TARGET).unwrap();
        let other = profiles::directory(&root, &profiles::selected(&root, OTHER).unwrap()).unwrap();
        let game = profiles::directory(&root, &target).unwrap();
        fs::write(other.join("sentinel"), b"untouched").unwrap();
        Self {
            root,
            game,
            other,
            target,
        }
    }
    fn plan(&self, selection: &[(&str, &str)]) -> Plan {
        let picks = selection
            .iter()
            .map(|(project, version)| Pick {
                project: (*project).into(),
                version: (*version).into(),
                optional: vec![],
            })
            .collect();
        register(preview(&self.game, &self.target, picks).unwrap()).unwrap()
    }
    fn switch_active(&self) {
        let path = self.root.join("profiles.json");
        let mut data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        data["active"] = json!(OTHER);
        fs::write(&path, data.to_string()).unwrap();
    }
    fn assert_other_untouched(&self) {
        assert_eq!(fs::read_dir(&self.other).unwrap().count(), 1);
        assert_eq!(fs::read(self.other.join("sentinel")).unwrap(), b"untouched");
    }
    fn install(&self, plan: &Plan) {
        assert_eq!(plan.id, TARGET);
        assert_eq!(install_at(&self.root, OTHER, &plan.ticket), Err(EXPIRED));
        install_at(&self.root, TARGET, &plan.ticket).unwrap();
        let progress = resource_progress(plan.ticket.clone()).unwrap();
        assert_eq!(progress.phase, "complete");
        assert_eq!(progress.done, plan.changes.len());
        assert_eq!(progress.done, progress.total);
        assert_eq!(progress.bytes, plan.size);
        for change in &plan.changes {
            let item = &change.item;
            let path = item.paths(&self.game).0;
            let data = fs::read(&path).unwrap();
            assert_eq!(data.len() as u64, item.size);
            assert_eq!(hex(&Sha512::digest(&data)), item.hash);
            assert_eq!(state(&self.game, item), "enabled");
            println!(
                "verified {} {} ({}) -> {} / {} bytes / SHA-512 OK",
                item.title,
                item.number,
                item.version,
                item.kind.folder(),
                item.size
            );
        }
        verify_enabled(&self.game).unwrap();
        self.assert_other_untouched();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        // Only delete this random scratch child, including when a network test fails.
        if self.root.parent() == Some(std::env::temp_dir().as_path()) && regular(&self.root, true) {
            fs::remove_dir_all(&self.root).expect("remove disposable test fixture");
        }
    }
}

#[test]
#[ignore = "Downloads public mods into two isolated test profiles, never executes them"]
fn shared_dependency_update_cancel_and_rollback() {
    let env = Fixture::new();
    let initial = env.plan(&[(DYNAMIC, OLD), ("NNAgCjsB", "Ninn8CgH")]);
    assert_eq!(initial.changes.len(), 3);
    assert_eq!(
        initial
            .changes
            .iter()
            .filter(|c| c.role == "必需依赖" && c.item.project == API_ID)
            .count(),
        1
    );
    assert_eq!(
        initial
            .changes
            .iter()
            .filter(|c| c
                .item
                .deps
                .iter()
                .any(|d| d.required() && d.project_id.as_deref() == Some(API_ID)))
            .count(),
        2
    );
    env.switch_active();
    env.install(&initial);
    let api = initial
        .changes
        .iter()
        .find(|c| c.item.project == API_ID)
        .unwrap();
    assert!(toggle(&env.game, &api.item.version, false, true).is_err());
    let old = &initial.changes[0].item;
    assert_eq!(old.version, OLD);
    let (on, off) = old.paths(&env.game);
    let original = fs::read(&on).unwrap();
    let index = env.game.join(INDEX);
    let original_index = fs::read(&index).unwrap();
    let update = env.plan(&[(DYNAMIC, NEW)]);
    assert_eq!(update.changes.len(), 1);
    assert_eq!(update.changes[0].before.as_ref(), Some(&old.number));
    let (new_on, new_off) = update.changes[0].item.paths(&env.game);

    // Cancel deterministically after the real transfer, before the first commit.
    {
        task(&update.ticket, |t| {
            t.running = true;
            Ok(())
        })
        .unwrap();
        let stage = Stage::fetch(&env.game, &update).unwrap();
        assert_eq!(
            resource_progress(update.ticket.clone()).unwrap().bytes,
            update.size
        );
        resource_cancel(update.ticket.clone()).unwrap();
        let _guard = profiles::lease(&env.game).unwrap();
        assert_eq!(stage.publish(&env.game, &update), Err(STOP));
        assert_eq!(fs::read(&on).unwrap(), original);
        assert_eq!(fs::read(&index).unwrap(), original_index);
        assert!(!new_on.exists() && !off.exists());
        task(&update.ticket, |t| {
            t.running = false;
            Ok(())
        })
        .unwrap();
    }
    // Simulate an unrelated file appearing at the destination. Publication must
    // undo the move of the old version and restore the original index byte-for-byte.
    fs::write(&new_on, b"do not replace").unwrap();
    assert_eq!(install_at(&env.root, TARGET, &update.ticket), Err(CONFLICT));
    assert_eq!(
        resource_progress(update.ticket.clone()).unwrap().bytes,
        update.size
    );
    assert_eq!(fs::read(&new_on).unwrap(), b"do not replace");
    assert_eq!(fs::read(&on).unwrap(), original);
    assert_eq!(fs::read(&index).unwrap(), original_index);
    assert!(!off.exists());
    fs::remove_file(&new_on).unwrap();
    env.install(&update);
    assert!(!on.exists());
    assert_eq!(fs::read(&off).unwrap(), original);
    let restore = env.plan(&[(DYNAMIC, OLD)]);
    assert_eq!(restore.size, 0);
    env.install(&restore);
    assert_eq!(fs::read(&on).unwrap(), original);
    assert!(!new_on.exists() && new_off.exists());
    println!("shared dependency merged, inactive target fixed, cancellation and both rollback paths verified");
}

#[test]
#[ignore = "Downloads public resource and shader packs to a disposable profile"]
fn resourcepack_shader_and_integrity() {
    let env = Fixture::new();
    let plan = env.plan(&[("50dA9Sha", "xfE3qfr5"), ("HVnmMxH1", "fokAwHpM")]);
    assert_eq!(plan.changes.len(), 2);
    assert_eq!(plan.changes[0].item.kind, Kind::Resourcepack);
    assert_eq!(plan.changes[1].item.kind, Kind::Shader);
    env.switch_active();
    let mut wrong = plan.clone();
    wrong.ticket = nonce().unwrap();
    wrong.changes[0].item.hash = "0".repeat(128);
    register(wrong.clone()).unwrap();
    let error = install_at(&env.root, TARGET, &wrong.ticket).unwrap_err();
    assert!(error.contains("SHA-512"), "unexpected failure: {error}");
    let rejected = resource_progress(wrong.ticket).unwrap();
    assert_eq!(rejected.bytes, wrong.changes[0].item.size);
    assert_eq!(rejected.phase, "failed");
    assert!(!env.game.join(INDEX).exists());
    assert!(!env.game.join("resourcepacks").exists() && !env.game.join("shaderpacks").exists());
    env.install(&plan);
    for (item, folder) in plan.changes.iter().zip(["resourcepacks", "shaderpacks"]) {
        assert!(item
            .item
            .paths(&env.game)
            .0
            .starts_with(env.game.join(folder)));
    }
    assert!(!env.game.join("options.txt").exists());
    println!("SHA-512 mismatch rejected before commit, both pack folders verified, no game settings created");
}
