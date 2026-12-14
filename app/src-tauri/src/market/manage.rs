//! Plan exact changes before applying them. Tickets bind a plan to one instance,
//! an inventory snapshot and server-resolved URLs. The renderer never supplies paths.
use super::*;
use crate::worlds::single_file;
use serde_json::Value;
use std::{
    fs::File,
    sync::Mutex,
    time::{Duration, Instant},
};
mod batch;
mod constraints;
mod hashes;
mod history;
mod metadata;
mod report;
pub(super) mod transaction;

const CHANGED: &str = "实例文件已变化，请刷新后重新确认。";
const BLOCKED: &str = "必需依赖或已知冲突无法解决，请检查版本和已安装项目。";
const PIN: &str = "需要替换优化模组中的固定版本，请先在该列表中停用旧版。";
const MISSING: &str = "该项目或必需依赖没有适合当前实例的客户端正式版。";
const DUP: &str = "已有同一份文件或多个项目要求不同版本，未作更改。";
const LIMITS: &str = "一次最多处理 32 个项目、512 MiB，请减少选择后重试。";
const EXPIRED: &str = "安装预览已过期，请重新选择。";
const BUSY: &str = "该任务仍在运行。";
const STOP: &str = "已取消安装，未提交更改。";
const UNSAFE: &str = "请选择本机常规文件，不能从链接或网络位置导入。";
const ARCHIVE: &str = "文件类型或加载器不匹配，请检查模组的客户端支持、光影或资源包的压缩结构。";

pub(super) fn removed_path(off: &Path) -> PathBuf {
    off.with_extension("removed")
}
pub(super) fn commit_single(
    game: &Path,
    item: &Item,
    temp: &Path,
    target: PathBuf,
    old: &[u8],
    next: &[u8],
) -> Check<()> {
    transaction::apply(
        game,
        old,
        next,
        &[transaction::ChangeFile {
            item,
            source: temp.to_owned(),
            target,
            before: "new",
            after: "enabled",
        }],
        None,
    )
}
fn nonce() -> Check<String> {
    let mut n = [0u8; 16];
    getrandom::fill(&mut n).map_err(|_| DISK)?;
    Ok(hex(&n))
}
#[derive(Deserialize)]
pub struct Pick {
    project: String,
    version: String,
    #[serde(default)]
    optional: Vec<String>,
}
#[derive(Clone)]
enum Source {
    Remote(String),
    Local(PathBuf),
    Existing(PathBuf),
}
#[derive(Clone, Serialize)]
struct Change {
    item: Item,
    role: &'static str,
    action: &'static str,
    before: Option<String>,
    file: String,
    before_file: Option<String>,
    #[serde(skip)]
    source: Source,
}
#[derive(Clone, Serialize)]
pub struct Plan {
    ticket: String,
    id: String,
    changes: Vec<Change>,
    size: u64,
    #[serde(skip)]
    snapshot: String,
}
#[derive(Clone, Default, Serialize)]
pub struct Progress {
    phase: &'static str,
    done: usize,
    total: usize,
    bytes: u64,
}
struct Task {
    created: Instant,
    plan: Plan,
    progress: Progress,
    cancel: bool,
    running: bool,
}
static TASKS: Mutex<Vec<Task>> = Mutex::new(Vec::new());
fn jobs() -> std::sync::MutexGuard<'static, Vec<Task>> {
    TASKS.lock().unwrap_or_else(|e| e.into_inner())
}
pub(crate) fn publishing() -> bool {
    batch::busy()
        || jobs()
            .iter()
            .any(|t| t.running && t.progress.phase == "installing")
}
fn register(plan: Plan) -> Check<Plan> {
    let mut list = jobs();
    list.retain(|t| t.running || t.created.elapsed() < Duration::from_secs(900));
    if list.len() >= 16 {
        let i = list.iter().position(|t| !t.running).ok_or(BUSY)?;
        list.remove(i);
    }
    list.push(Task {
        created: Instant::now(),
        plan: plan.clone(),
        progress: Progress::default(),
        cancel: false,
        running: false,
    });
    Ok(plan)
}
fn task<T>(ticket: &str, f: impl FnOnce(&mut Task) -> Check<T>) -> Check<T> {
    let mut list = jobs();
    let t = list
        .iter_mut()
        .find(|v| v.plan.ticket == ticket)
        .ok_or(EXPIRED)?;
    f(t)
}
fn progress(ticket: &str, f: impl FnOnce(&mut Progress)) -> Check<()> {
    task(ticket, |t| {
        if t.cancel {
            return Err(STOP);
        }
        f(&mut t.progress);
        Ok(())
    })
}
#[tauri::command]
pub fn resource_progress(ticket: String) -> Check<Progress> {
    task(&ticket, |t| Ok(t.progress.clone()))
}
#[tauri::command]
pub fn resource_cancel(ticket: String) -> Check<()> {
    task(&ticket, |t| {
        if !t.running || t.progress.phase == "installing" {
            return Err("文件正在提交或任务已结束。");
        }
        t.cancel = true;
        Ok(())
    })
}

struct Inventory {
    list: Vec<Entry>,
    active: HashMap<String, String>,
}
impl Inventory {
    fn load(game: &Path) -> Check<Self> {
        let list = entries(game)?;
        let active = active(game, &list)?;
        Ok(Self { list, active })
    }
    // A previous queued install may have added unrelated files. Bind approval to
    // affected projects and dependencies, then re-check the entire dependency graph.
    fn snapshot(&self, changes: &[Change]) -> Check<String> {
        let mut affected = HashSet::new();
        for c in changes {
            affected.insert(c.item.project.as_str());
            affected.extend(c.item.deps.iter().filter_map(|d| d.project_id.as_deref()));
        }
        let entries = self
            .list
            .iter()
            .filter(|e| affected.contains(e.item.project.as_str()))
            .collect::<Vec<_>>();
        let sorted = self
            .active
            .iter()
            .filter(|(k, _)| affected.contains(k.as_str()))
            .collect::<std::collections::BTreeMap<_, _>>();
        let raw = serde_json::to_vec(&(entries, sorted)).map_err(|_| DATA)?;
        Ok(hex(&Sha512::digest(raw)))
    }
    fn validate(&self, changes: &[Change]) -> Check<()> {
        let mut final_ids = self.active.clone();
        if changes.is_empty() {
            return Err("所选版本已安装。");
        }
        let mut enabled = HashSet::new();
        if self
            .list
            .iter()
            .any(|e| e.state == "enabled" && !enabled.insert(&e.item.project))
        {
            return Err(DUPLICATE);
        }
        for c in changes {
            let item = &c.item;
            if !item.valid()
                || self
                    .list
                    .iter()
                    .any(|e| e.state == "conflict" && e.item.project == item.project)
            {
                return Err(CONFLICT);
            }
            if self.list.iter().any(|e| {
                e.item.hash == item.hash && e.item.version != item.version && e.state != "removed"
            }) {
                return Err(DUP);
            }
            if let Some(current) = self.active.get(&item.project) {
                if !self
                    .list
                    .iter()
                    .any(|e| e.item.version == *current && e.state == "enabled")
                {
                    return Err(PIN);
                }
            }
            final_ids.insert(item.project.clone(), item.version.clone());
        }
        let active = self
            .list
            .iter()
            .filter(|e| {
                e.state == "enabled" && final_ids.get(&e.item.project) == Some(&e.item.version)
            })
            .map(|e| &e.item);
        for item in active.chain(changes.iter().map(|c| &c.item)) {
            for dep in &item.deps {
                let id = dep.project_id.as_deref().ok_or(DATA)?;
                let has = final_ids
                    .get(id)
                    .is_some_and(|v| valid(v) && dep.matches(id, v));
                if dep.required() != has {
                    return Err(BLOCKED);
                }
            }
        }
        Ok(())
    }
    fn prepare(
        &self,
        game: &Path,
        mut item: Item,
        role: &'static str,
        mut source: Source,
    ) -> Check<Change> {
        let previous = self
            .list
            .iter()
            .find(|e| e.state == "enabled" && e.item.project == item.project);
        let before = previous.map(|e| e.item.number.clone());
        let filename = |item: &Item| {
            item.paths(game)
                .0
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_owned)
                .ok_or(DATA)
        };
        let file = filename(&item)?;
        let before_file = previous.map(|e| filename(&e.item)).transpose()?;
        let mut action = if before.is_some() { "替换" } else { "安装" };
        if let Some(e) = self
            .list
            .iter()
            .find(|e| e.item.version.eq_ignore_ascii_case(&item.version))
        {
            if e.item.project != item.project
                || e.item.hash != item.hash
                || e.item.size != item.size
                || e.item.version != item.version
                || e.item.kind != item.kind
            {
                return Err(DUP);
            }
            let off = item.paths(game).1;
            let path = match e.state {
                "disabled" => off,
                "removed" => removed_path(&off),
                "enabled" => return Err(DUP),
                _ => return Err(CONFLICT),
            };
            // A publisher can rename a release. History must describe the
            // actual item in this catalogue, including its approved metadata.
            if e.item.deps != item.deps {
                return Err(CHANGED);
            }
            item = e.item.clone();
            source = Source::Existing(path);
            if before.is_none() {
                action = if item.kind == Kind::Mod {
                    "启用"
                } else {
                    "恢复"
                };
            }
        }
        Ok(Change {
            item,
            role,
            action,
            before,
            file,
            before_file,
            source,
        })
    }
    fn finish(self, id: String, changes: Vec<Change>) -> Check<Plan> {
        self.validate(&changes)?;
        let size = changes
            .iter()
            .filter(|c| !matches!(c.source, Source::Existing(_)))
            .map(|c| c.item.size)
            .sum();
        if size > 512 * 1024 * 1024 {
            return Err(LIMITS);
        }
        let snapshot = self.snapshot(&changes)?;
        Ok(Plan {
            ticket: nonce()?,
            id,
            changes,
            size,
            snapshot,
        })
    }
}

#[derive(Clone, PartialEq)]
struct Requirement {
    project: String,
    version: Option<String>,
    role: &'static str,
}

fn require(needs: &mut Vec<Requirement>, new: Requirement) -> Check<()> {
    if !valid(&new.project) || !new.version.as_deref().is_none_or(valid) {
        return Err(DATA);
    }
    if let Some(prior) = needs.iter_mut().find(|r| r.project == new.project) {
        if let Some(pin) = new.version {
            if prior.version.as_ref().is_some_and(|v| *v != pin) {
                return Err(DUP);
            }
            prior.version = Some(pin);
        }
        if prior.role == "可选依赖" && new.role == "必需依赖" {
            prior.role = new.role;
        }
    } else {
        if needs.len() >= 32 {
            return Err(LIMITS);
        }
        needs.push(new);
    }
    Ok(())
}

// Expand only reachable projects. A later branch can pin a previously
// unconstrained dependency. Rebuild its outgoing edges before preparing any
// files so the discarded default version cannot pull in unrelated projects.
fn resolve(
    game: &Path,
    id: String,
    inv: Inventory,
    roots: Vec<Requirement>,
    mut lookup: impl FnMut(&str, Option<&str>) -> Check<Candidate>,
) -> Check<Plan> {
    let mut cache = HashMap::new();
    let mut needs = roots.clone();
    for _ in 0..64 {
        let mut next = roots.clone();
        let mut chosen = Vec::new();
        let mut cursor = 0;
        while let Some(node) = next.get(cursor) {
            cursor += 1;
            // Defer new projects by one pass to merge sibling constraints.
            let Some(req) = needs.iter().find(|r| r.project == node.project) else {
                continue;
            };
            let deps = if let Some(existing) = inv
                .active
                .get(&req.project)
                .filter(|id| valid(id) && req.version.as_ref().is_none_or(|pin| pin == *id))
            {
                // An installed dependency can itself be missing a prerequisite.
                let Some(e) = inv
                    .list
                    .iter()
                    .find(|e| e.item.project == req.project && e.item.version == *existing)
                else {
                    continue;
                };
                &e.item.deps
            } else {
                let key = (req.project.clone(), req.version.clone());
                let capped = cache.len() >= 64;
                let c = match cache.entry(key.clone()) {
                    std::collections::hash_map::Entry::Occupied(hit) => hit.into_mut(),
                    std::collections::hash_map::Entry::Vacant(_) if capped => return Err(LIMITS),
                    std::collections::hash_map::Entry::Vacant(slot) => {
                        slot.insert(lookup(&req.project, req.version.as_deref())?)
                    }
                };
                chosen.push((key, req.role));
                &c.item.deps
            };
            for dep in deps.iter().filter(|d| d.required()) {
                require(
                    &mut next,
                    Requirement {
                        project: dep.project_id.clone().ok_or(MISSING)?,
                        version: dep.version_id.clone(),
                        role: "必需依赖",
                    },
                )?;
            }
        }
        if needs == next {
            let mut changes = Vec::new();
            for (key, role) in chosen {
                let c = cache.remove(&key).ok_or(MISSING)?;
                changes.push(inv.prepare(game, c.item, role, Source::Remote(c.url))?);
            }
            return inv.finish(id, changes);
        }
        needs = next;
    }
    Err(DUP)
}

fn preview(game: &Path, v: &profiles::Instance, picks: Vec<Pick>) -> Check<Plan> {
    if picks.is_empty() || picks.len() > 16 {
        return Err(LIMITS);
    }
    let inv = Inventory::load(game)?;
    let http = assets::http();
    let mut roots = Vec::new();
    for p in &picks {
        if p.optional.len() > 16 || !p.optional.iter().all(|id| valid(id)) {
            return Err(DATA);
        }
        require(
            &mut roots,
            Requirement {
                project: p.project.clone(),
                version: Some(p.version.clone()),
                role: "已选",
            },
        )?;
    }
    for p in picks.into_iter().filter(|p| !p.optional.is_empty()) {
        let r: Release = api(&http, &format!("version/{}", p.version), &[])?;
        if r.id != p.version || r.project_id != p.project || r.status != "listed" {
            return Err(DATA);
        }
        for project in p.optional {
            let dep = r
                .dependencies
                .iter()
                .find(|d| {
                    d.dependency_type == "optional" && d.project_id.as_ref() == Some(&project)
                })
                .ok_or(DATA)?;
            require(
                &mut roots,
                Requirement {
                    project,
                    version: dep.version_id.clone(),
                    role: "可选依赖",
                },
            )?;
        }
    }
    resolve(game, v.id.clone(), inv, roots, |project, wanted| {
        let c = candidates_for(&http, &v.version, project, v.loader)?
            .into_iter()
            .find(|c| wanted.is_none_or(|id| c.item.version == id))
            .ok_or(MISSING)?;
        if !c.item.kind.supports(v.loader) {
            return Err(FABRIC);
        }
        Ok(c)
    })
}
#[tauri::command]
pub async fn resource_plan(id: String, picks: Vec<Pick>) -> Result<Plan, String> {
    background(move || {
        let root = assets::lab_root()?;
        let v = profiles::selected(&root, &id)?;
        let game = profiles::directory(&root, &v)?;
        register(preview(&game, &v, picks)?)
    })
    .await
}

fn local_file(path: &Path) -> Check<File> {
    crate::worlds::real_dir(path.parent().ok_or(UNSAFE)?).map_err(|_| UNSAFE)?;
    crate::worlds::source(path).map_err(|_| UNSAFE)
}
fn digest_file(file: &mut File, size: u64) -> Check<String> {
    if !(1..=LIMIT).contains(&size) || file.metadata().map_err(|_| UNSAFE)?.len() != size {
        return Err(ARCHIVE);
    }
    let mut hash = Sha512::new();
    let mut buf = [0u8; 32768];
    let mut count = 0;
    loop {
        let n = file.read(&mut buf).map_err(|_| UNSAFE)?;
        if n == 0 {
            break;
        }
        count += n as u64;
        if count > size {
            return Err(UNSAFE);
        }
        hash.update(&buf[..n]);
    }
    if count != size {
        return Err(CHANGED);
    }
    Ok(hex(&hash.finalize()))
}
fn local_item(path: &Path, kind: Kind, game: &str, loader: profiles::Loader) -> Check<Item> {
    let name = path.file_name().and_then(|s| s.to_str()).ok_or(ARCHIVE)?;
    if !name.to_ascii_lowercase().ends_with(kind.ext()) || name.contains(':') {
        return Err(ARCHIVE);
    }
    let mut file = local_file(path)?;
    let size = file.metadata().map_err(|_| UNSAFE)?.len();
    let hash = digest_file(&mut file, size)?;
    std::io::Seek::rewind(&mut file).map_err(|_| UNSAFE)?;
    let mut number = "版本未知".to_string();
    let mut title = name.to_owned();
    match kind {
        Kind::Mod => {
            let meta =
                metadata::parse(file, loader, &mut metadata::Budget::new(false)).ok_or(ARCHIVE)?;
            if meta.server || meta.loader != metadata::loader_name(loader) {
                return Err(ARCHIVE);
            }
            if meta.relations.iter().any(|d| {
                d.id == "minecraft"
                    && d.kind == "required"
                    && constraints::matches(game, &d.range) == Some(false)
            }) {
                return Err("该文件声明的 Minecraft 版本与所选实例不符。");
            }
            if !meta.name.is_empty() {
                title = meta.name
            }
            if !meta.number.is_empty() {
                number = meta.number
            }
        }
        Kind::Resourcepack | Kind::Shader => {
            let mut zip =
                crate::worlds::map_zip::bounded_archive(file, 65536).map_err(|_| ARCHIVE)?;
            if kind == Kind::Resourcepack && zip.by_name("pack.mcmeta").is_err() {
                return Err(ARCHIVE);
            }
            if kind == Kind::Shader
                && !zip.file_names_raw().any(|name| {
                    name.starts_with(b"shaders/")
                        && (name.ends_with(b".vsh") || name.ends_with(b".fsh"))
                })
            {
                return Err(ARCHIVE);
            }
        }
    }
    let project = format!("local-{}", &hash[..16]);
    Ok(Item {
        project: project.clone(),
        version: project,
        kind,
        title,
        number,
        size,
        hash,
        deps: vec![],
    })
}
#[tauri::command]
pub async fn resource_local(id: String, kind: Kind) -> Result<Option<Plan>, String> {
    background(move || {
        let root = assets::lab_root()?;
        let v = profiles::selected(&root, &id)?;
        if !kind.supports(v.loader) {
            return Err(FABRIC);
        }
        let Some(file) = rfd::FileDialog::new()
            .add_filter("Minecraft", &[kind.ext().trim_start_matches('.')])
            .pick_file()
        else {
            return Ok(None);
        };
        let item = local_item(&file, kind, &v.version, v.loader)?;
        let game = profiles::directory(&root, &v)?;
        let inv = Inventory::load(&game)?;
        if kind == Kind::Mod {
            for p in pins()? {
                let on = game.join("mods").join(format!("redtick-{}.jar", p.slug));
                if p.sha512 == item.hash
                    && regular(&game.join("mods"), true)
                    && (!missing(&on) || !missing(&on.with_extension("jar.disabled")))
                {
                    return Err(DUP);
                }
            }
        }
        let change = inv.prepare(&game, item, "本地文件", Source::Local(file))?;
        register(inv.finish(id, vec![change])?).map(Some)
    })
    .await
}

#[tauri::command]
pub async fn mod_report(id: String) -> Result<report::Report, String> {
    background(move || {
        let root = assets::lab_root()?;
        let v = profiles::selected(&root, &id)?;
        let game = profiles::directory(&root, &v)?;
        report::scan(&game, &v, true)
    })
    .await
}
#[tauri::command]
pub async fn mod_hashes(id: String, keys: Vec<String>) -> Result<Value, String> {
    background(move || hashes::lookup(id, keys)).await
}
#[tauri::command]
pub async fn mod_batch(id: String, keys: Vec<String>, action: String) -> Result<(), String> {
    background(move || {
        let root = assets::lab_root()?;
        let game = profiles::directory(&root, &profiles::selected(&root, &id)?)?;
        let _lease = profiles::lease(&game)?;
        batch::apply(&game, &profiles::selected(&root, &id)?, &keys, &action)
    })
    .await
}

#[tauri::command]
pub async fn resource_history(id: String) -> Result<history::History, String> {
    background(move || {
        let root = assets::lab_root()?;
        let game = profiles::directory(&root, &profiles::selected(&root, &id)?)?;
        let _lease = profiles::lease(&game)?;
        history::list(&game, &id)
    })
    .await
}
#[tauri::command]
pub async fn resource_rollback(id: String, key: String) -> Result<(), String> {
    background(move || {
        let root = assets::lab_root()?;
        let game = profiles::directory(&root, &profiles::selected(&root, &id)?)?;
        let _lease = profiles::lease(&game)?;
        let result = history::undo(&game, &profiles::selected(&root, &id)?, &key);
        crate::journal::event(if result.is_ok() {
            "INFO RESOURCE_ROLLBACK_DONE"
        } else {
            "ERROR RESOURCE_ROLLBACK"
        });
        result
    })
    .await
}
#[tauri::command]
pub async fn resource_inventory(id: String) -> Result<Value, String> {
    background(move||{
        let root=assets::lab_root()?;
        let v=profiles::selected(&root,&id)?;
        let game=profiles::directory(&root,&v)?;
        let inv=Inventory::load(&game)?;
        let mut curated=Vec::new();
        let mut external=Vec::new();
        let mut seen=HashSet::new();
        for e in &inv.list {
            let (on,off)=e.item.paths(&game);
            seen.extend([on,off]);
        }
        let mods=game.join("mods");
        if regular(&mods,true){
            for pin in pins()?{
                let on=mods.join(format!("redtick-{}.jar",pin.slug));
                let off=on.with_extension("jar.disabled");
                if missing(&on)&&missing(&off){continue}
                let state=if missing(&off)&&single_file(&on)&&assets::cached(&on,&pin.sha512,Some(pin.size)){"enabled"}
                    else if missing(&on)&&single_file(&off)&&assets::cached(&off,&pin.sha512,Some(pin.size)){"disabled"}else{"conflict"};
                curated.push(json!({"slug":pin.slug,"project":pin.id,"version":pin.version()?,"size":pin.size,"state":state}));
                seen.extend([on,off]);
            }
        }
        for kind in [Kind::Mod,Kind::Resourcepack,Kind::Shader]{
            let dir=game.join(kind.folder());
            if missing(&dir){continue}
            if !regular(&dir,true){return Err(DISK)}
            for f in fs::read_dir(dir).map_err(|_|DISK)?.take(4096){
                let path=f.map_err(|_|DISK)?.path();
                if seen.contains(&path)||!single_file(&path){continue}
                let Some(name)=path.file_name().and_then(|n|n.to_str())else{continue};
                if name.to_ascii_lowercase().trim_end_matches(".disabled").ends_with(kind.ext()){
                    external.push(json!({"name":name,"kind":kind,"size":path.metadata().map(|m|m.len()).unwrap_or_default()}));
                }
            }
        }
        Ok(json!({"entries":inv.list,"active":inv.active,"curated":curated,"external":external}))
    }).await
}
#[tauri::command]
pub async fn resource_remove(id: String, version: String, restore: bool) -> Result<(), String> {
    background(move || {
        let root = assets::lab_root()?;
        let game = profiles::directory(&root, &profiles::selected(&root, &id)?)?;
        let _lease = profiles::lease(&game)?;
        profiles::selected(&root, &id)?;
        let list = entries(&game)?;
        let e = list
            .iter()
            .find(|e| e.item.version == version)
            .ok_or(DATA)?;
        let (on, off) = e.item.paths(&game);
        let removed = removed_path(&off);
        let (from, to) = match (e.state, restore) {
            ("removed", true) => (removed, if e.item.kind == Kind::Mod { off } else { on }),
            ("enabled", false) => {
                reverse(&list, &e.item.project, &version, false)?;
                (on, removed)
            }
            ("disabled", false) => (off, removed),
            _ => return Err(CONFLICT),
        };
        if restore && e.item.kind != Kind::Mod {
            check_enable(&game, &list, &e.item)?
        }
        if !single_file(&from) || !assets::cached(&from, &e.item.hash, Some(e.item.size)) {
            return Err(CONFLICT);
        }
        move_new(&from, &to)
    })
    .await
}

// All transfers are streamed to temporary files. No current resource changes until
// every planned file has passed SHA-512, and the same profile is locked again.
struct Stage {
    dir: PathBuf,
    files: Vec<(PathBuf, transaction::Identity)>,
}
impl Drop for Stage {
    fn drop(&mut self) {
        if !regular(&self.dir, true) {
            return;
        }
        for (f, id) in &self.files {
            if local_file(f)
                .and_then(|file| transaction::identity(&file))
                .as_ref()
                == Ok(id)
            {
                let _ = fs::remove_file(f);
            }
        }
        let _ = fs::remove_dir(&self.dir);
    }
}
struct Sink<'a> {
    file: File,
    ticket: &'a str,
}
impl Write for Sink<'_> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let n = self.file.write(b)?;
        progress(self.ticket, |p| p.bytes += n as u64).map_err(std::io::Error::other)?;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}
impl Stage {
    fn fetch(game: &Path, plan: &Plan) -> Check<Self> {
        transfer::space(game, plan.size)?;
        let mut completed = 0;
        let dir = game
            .parent()
            .ok_or(DISK)?
            .join(format!("resource-{}", nonce()?));
        fs::create_dir(&dir).map_err(|_| DISK)?;
        let mut stage = Self { dir, files: vec![] };
        let http = assets::http();
        for c in &plan.changes {
            let ticket = &plan.ticket;
            progress(ticket, |p| p.phase = "running")?;
            if let Source::Existing(path) = &c.source {
                if !single_file(path) || !assets::cached(path, &c.item.hash, Some(c.item.size)) {
                    return Err(CONFLICT);
                }
            } else {
                let out = stage.dir.join(&c.item.version);
                if !regular(&stage.dir, true) {
                    return Err(DISK);
                }
                let file = File::create_new(&out).map_err(|_| DISK)?;
                stage.files.push((out, transaction::identity(&file)?));
                let mut sink = Sink { file, ticket };
                let result = match &c.source {
                    Source::Local(path) => verified_copy(local_file(path)?, &mut sink, &c.item),
                    Source::Remote(url) => {
                        transfer::file(&http, url, &c.item, None, &mut sink.file, |offset| {
                            progress(ticket, |p| p.bytes = completed + offset)
                        })
                    }
                    Source::Existing(_) => return Err(DATA),
                };
                progress(ticket, |p| p.phase = "verifying")?;
                result?;
                if matches!(c.source, Source::Local(_)) {
                    sink.file.sync_all().map_err(|_| DISK)?;
                }
                completed += c.item.size;
            }
            progress(ticket, |p| p.done += 1)?;
        }
        Ok(stage)
    }
    fn publish(&self, game: &Path, plan: &Plan) -> Check<()> {
        let old = recovery::catalog(game)?;
        let inv = Inventory::load(game)?;
        if inv.snapshot(&plan.changes)? != plan.snapshot {
            return Err(CHANGED);
        }
        inv.validate(&plan.changes)?;
        verify_enabled(game)?;
        let mut updated = inv.list.iter().map(|e| &e.item).collect::<Vec<_>>();
        let mut moves = vec![];
        for c in &plan.changes {
            let item = &c.item;
            assets::folder(game, item.kind.folder())?;
            if let Some(e) = inv
                .list
                .iter()
                .find(|e| e.state == "enabled" && e.item.project == item.project)
            {
                let (source, target) = e.item.paths(game);
                moves.push(transaction::ChangeFile {
                    item: &e.item,
                    source,
                    target,
                    before: "enabled",
                    after: "disabled",
                });
            }
            let was = inv
                .list
                .iter()
                .find(|e| e.item.version == item.version)
                .map_or("new", |e| e.state);
            let (on, off) = item.paths(game);
            let src = match &c.source {
                Source::Existing(path) => path.clone(),
                _ => {
                    if !missing(&off) || !missing(&removed_path(&off)) || !regular(&self.dir, true)
                    {
                        return Err(CONFLICT);
                    }
                    updated.push(item);
                    self.dir.join(&item.version)
                }
            };
            moves.push(transaction::ChangeFile {
                item,
                source: src,
                target: on,
                before: was,
                after: "enabled",
            });
        }
        let data = serde_json::to_vec_pretty(&updated).map_err(|_| BAD_INDEX)?;
        if data.len() > 1024 * 1024 {
            return Err(BAD_INDEX);
        }
        progress(&plan.ticket, |p| p.phase = "installing")?;
        let update = moves.iter().any(|m| m.before == "enabled");
        transaction::apply(
            game,
            old.as_bytes(),
            &data,
            &moves,
            update.then_some((&plan.id, false)),
        )
    }
}

fn execute(root: &Path, plan: &Plan) -> Check<()> {
    let current = profiles::selected(root, &plan.id)?;
    let game = profiles::directory(root, &current)?;
    {
        let _lease = profiles::lease(&game)?;
        let inv = Inventory::load(&game)?;
        if inv.snapshot(&plan.changes)? != plan.snapshot {
            return Err(CHANGED);
        }
        inv.validate(&plan.changes)?;
    }
    let stage = Stage::fetch(&game, plan)?;
    let _lease = profiles::lease(&game)?;
    let next = profiles::selected(root, &plan.id)?;
    if current.version != next.version || current.loader != next.loader {
        return Err(CHANGED);
    }
    report::validate_stage(&game, &next, plan, &stage)?;
    stage.publish(&game, plan)
}
#[tauri::command]
pub async fn resource_install(id: String, ticket: String) -> Result<(), String> {
    background(move || {
        crate::journal::event("INFO RESOURCE_INSTALL_START");
        let result = install_at(&assets::lab_root()?, &id, &ticket);
        crate::journal::event(if result.is_ok() {
            "INFO RESOURCE_INSTALL_DONE"
        } else {
            "ERROR RESOURCE_INSTALL"
        });
        result
    })
    .await
}

// The IPC always supplies RedTick's own root. Tests inject a disposable root
// here so they can exercise ticket validation, both locks and real transfers.
fn install_at(root: &Path, id: &str, ticket: &str) -> Check<()> {
    let plan = task(ticket, |t| {
        if t.plan.id != id || t.created.elapsed() > Duration::from_secs(900) {
            return Err(EXPIRED);
        }
        if t.running {
            return Err(BUSY);
        }
        t.running = true;
        t.cancel = false;
        t.progress = Progress {
            phase: "running",
            done: 0,
            total: t.plan.changes.len(),
            bytes: 0,
        };
        Ok(t.plan.clone())
    })?;
    let result = execute(root, &plan);
    task(ticket, |t| {
        t.running = false;
        t.progress.phase = match result {
            Ok(_) => "complete",
            Err(STOP) => "cancelled",
            Err(_) => "failed",
        };
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    mod live;
    mod local;
    mod resolution;
    mod updates;
    fn scratch() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("resource-{}", nonce().unwrap()));
        fs::create_dir(&dir).unwrap();
        dir
    }
    fn simulated(id: &str, hash: &str) -> Item {
        Item {
            project: id.to_owned(),
            version: id.to_owned(),
            title: id.to_owned(),
            number: "1".into(),
            kind: Kind::Mod,
            hash: hash.into(),
            size: 3,
            deps: vec![],
        }
    }
    #[test]
    fn interrupted_publish_blocks_launch_and_rolls_back_verified_items() {
        let root = scratch();
        let game = assets::folder(&root, "game").unwrap();
        assets::folder(&game, "mods").unwrap();
        let a = simulated("Test1234", &hex(&Sha512::digest(b"abc")));
        let b = simulated("Test2234", &hex(&Sha512::digest(b"xyz")));
        let old = serde_json::to_vec(&[&a]).unwrap();
        let next = serde_json::to_vec(&[&a, &b]).unwrap();
        recovery::begin(
            &game,
            &old,
            &next,
            vec![
                (a.version.clone(), "enabled".into()),
                (b.version.clone(), "new".into()),
            ],
        )
        .unwrap();
        fs::write(game.join(INDEX), &next).unwrap();
        let (on, off) = a.paths(&game);
        fs::write(&off, b"abc").unwrap();
        let changed = b.paths(&game).0;
        fs::write(&changed, b"BAD").unwrap();
        assert_eq!(verify_enabled(&game), Err(recovery::INTERRUPTED));
        assert!(recovery::rollback(&game, "one").is_err());
        assert!(off.exists());
        fs::write(&changed, b"xyz").unwrap();
        recovery::rollback(&game, "one").unwrap();
        assert_eq!(fs::read(on).unwrap(), b"abc");
        assert!(!changed.exists());
        assert_eq!(fs::read(game.join(INDEX)).unwrap(), old);
        assert!(verify_enabled(&game).is_ok());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn two_upgrades_rollback_together_when_the_last_file_is_occupied() {
        let root = scratch();
        let game = assets::folder(&root, "game").unwrap();
        assets::folder(&game, "mods").unwrap();
        let inv = Inventory::load(&game).unwrap();
        let make = |inv: &Inventory, project: &str, release: &str, bytes: &[u8]| {
            let mut item = simulated(project, &hex(&Sha512::digest(bytes)));
            item.version = release.to_owned();
            item.number = release.to_owned();
            let path = root.join(release);
            fs::write(&path, bytes).unwrap();
            inv.prepare(&game, item, "test", Source::Local(path))
                .unwrap()
        };
        let initial_items = vec![
            make(&inv, "Project1", "Old00001", b"abc"),
            make(&inv, "Project2", "Old00002", b"def"),
        ];
        let initial = register(inv.finish("one".into(), initial_items).unwrap()).unwrap();
        Stage::fetch(&game, &initial)
            .unwrap()
            .publish(&game, &initial)
            .unwrap();
        let index = fs::read(game.join(INDEX)).unwrap();
        let inv = Inventory::load(&game).unwrap();
        let updates = vec![
            make(&inv, "Project1", "New00001", b"ABC"),
            make(&inv, "Project2", "New00002", b"DEF"),
        ];
        let next = register(inv.finish("one".into(), updates).unwrap()).unwrap();
        for (old, new) in initial.changes.iter().zip(&next.changes) {
            assert_eq!(new.before_file.as_ref(), Some(&old.file));
        }
        let stage = Stage::fetch(&game, &next).unwrap();
        let last = next.changes[1].item.paths(&game).0;
        fs::write(&last, b"occupied").unwrap();
        assert!(stage.publish(&game, &next).is_err());
        assert_eq!(fs::read(&last).unwrap(), b"occupied");
        assert_eq!(fs::read(game.join(INDEX)).unwrap(), index);
        assert!(!next.changes[0].item.paths(&game).0.exists());
        for old in &initial.changes {
            assert_eq!(state(&game, &old.item), "enabled");
            assert!(assets::cached(
                &old.item.paths(&game).0,
                &old.item.hash,
                Some(3)
            ));
        }
        fs::remove_file(last).unwrap();
        drop(stage);
        let retry = Stage::fetch(&game, &next).unwrap();
        retry.publish(&game, &next).unwrap();
        for (old, new) in initial.changes.iter().zip(&next.changes) {
            assert_eq!(state(&game, &old.item), "disabled");
            assert_eq!(state(&game, &new.item), "enabled");
        }
        drop(retry);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn staged_dependency_rollback_and_restore() {
        let root = scratch();
        let game = assets::folder(&root, "game").unwrap();
        let src = root.join("fixture");
        fs::write(&src, b"abc").unwrap();
        let a = simulated("Test1234", &hex(&Sha512::digest(b"abc")));
        let mut b = simulated("Test2234", &hex(&Sha512::digest(b"xyz")));
        b.deps.push(Dependency {
            project_id: Some(a.project.clone()),
            version_id: None,
            dependency_type: "required".into(),
        });
        let inv = Inventory::load(&game).unwrap();
        let src_b = root.join("fixture2");
        fs::write(&src_b, b"xyz").unwrap();
        let change_b = inv
            .prepare(&game, b.clone(), "test", Source::Local(src_b))
            .unwrap();
        assert!(inv.validate(std::slice::from_ref(&change_b)).is_err());
        let change_a = inv
            .prepare(&game, a.clone(), "test", Source::Local(src.clone()))
            .unwrap();
        let other = inv
            .prepare(
                &game,
                simulated("New12345", &hex(&Sha512::digest(b"new"))),
                "test",
                Source::Local(src.clone()),
            )
            .unwrap();
        let unrelated = inv.snapshot(std::slice::from_ref(&other)).unwrap();
        let plan = register(inv.finish("one".into(), vec![change_a, change_b]).unwrap()).unwrap();
        assert!(task(&plan.ticket, |t| {
            t.cancel = true;
            Ok(())
        })
        .is_ok());
        assert!(Stage::fetch(&game, &plan).is_err());
        task(&plan.ticket, |t| {
            t.cancel = false;
            Ok(())
        })
        .unwrap();
        let stage = Stage::fetch(&game, &plan).unwrap();
        let mods = assets::folder(&game, "mods").unwrap();
        let guard = b.paths(&game).0;
        fs::write(&guard, b"original").unwrap();
        assert!(stage.publish(&game, &plan).is_err());
        assert_eq!(fs::read(&guard).unwrap(), b"original");
        assert!(!a.paths(&game).0.exists());
        assert!(entries(&game).unwrap().is_empty());
        fs::remove_file(guard).unwrap();
        stage.publish(&game, &plan).unwrap();
        let fresh = Inventory::load(&game).unwrap();
        assert_eq!(unrelated, fresh.snapshot(&[other]).unwrap());
        assert_ne!(plan.snapshot, fresh.snapshot(&plan.changes).unwrap());
        verify_enabled(&game).unwrap();
        assert!(toggle(&game, &a.version, false, true).is_err());
        toggle(&game, &b.version, false, true).unwrap();
        let off = b.paths(&game).1;
        let gone = removed_path(&off);
        move_new(&off, &gone).unwrap();
        assert!(gone.starts_with(mods));
        assert_eq!(state(&game, &b), "removed");
        move_new(&gone, &off).unwrap();
        assert_eq!(state(&game, &b), "disabled");
        assert_eq!(fs::read(src).unwrap(), b"abc");
        drop(stage);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn local_jar_guards_and_identity() {
        let dir = scratch();
        let file = dir.join("example.jar");
        let mut z = zip::ZipWriter::new(File::create_new(&file).unwrap());
        z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(br#"{"id":"sample","version":"1","depends":{"minecraft":"26.2"}}"#)
            .unwrap();
        drop(z.finish().unwrap());
        let loader = profiles::Loader::Fabric201;
        let item = local_item(&file, Kind::Mod, "26.2", loader).unwrap();
        assert!(item.valid());
        assert!(item.project.starts_with("local-"));
        assert!(local_item(&file, Kind::Resourcepack, "26.2", loader).is_err());
        assert!(local_item(&file, Kind::Mod, "26.3", loader).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
