//! Local, on-demand inspection, separate from the lightweight catalogue used by search.
use super::metadata::{loader_name, parse, Budget, Metadata};
use super::*;
use crate::{
    profiles::{Instance, Loader},
    worlds,
};

const COUNT: usize = 1024;
const TOO_MANY: &str = "模组超出单次检查范围，请在目录中核对。未改动任何文件。";
#[derive(Serialize, Clone, PartialEq, Eq, Hash)]
struct Issue {
    code: &'static str,
    detail: String,
}
#[derive(Serialize, Clone)]
pub(super) struct Row {
    pub key: String,
    pub file: String,
    pub size: u64,
    pub source: &'static str,
    pub state: &'static str,
    pub project: String,
    pub release: String,
    #[serde(flatten)]
    pub meta: Metadata,
    issues: Vec<Issue>,
    #[serde(skip)]
    pub path: PathBuf,
    #[serde(skip)]
    pub hash: Option<String>,
}
impl Row {
    fn issue(&mut self, code: &'static str, detail: String) {
        if self.issues.len() < 48
            && !self
                .issues
                .iter()
                .any(|i| i.code == code && i.detail == detail)
        {
            self.issues.push(Issue { code, detail })
        }
    }
    pub fn enabled(&self) -> bool {
        self.state == "enabled"
    }
    pub fn managed(&self) -> bool {
        matches!(self.source, "local" | "modrinth")
    }
}
#[derive(Serialize)]
pub struct Report {
    pub(super) rows: Vec<Row>,
    pub(super) skipped: usize,
}
fn short_name(path: &Path) -> Check<String> {
    let name = path.file_name().and_then(|v| v.to_str()).ok_or(UNSAFE)?;
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if name.contains(['\\', '/', ':'])
        || name.chars().any(char::is_control)
        || matches!(
            stem.as_str(),
            "NUL" | "CON" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
        )
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")))
    {
        return Err(UNSAFE);
    }
    Ok(name.to_owned())
}
pub(super) fn key(id: &str, path: &Path) -> Check<String> {
    let stat = fs::symlink_metadata(path).map_err(|_| CHANGED)?;
    let mtime = stat
        .modified()
        .map_err(|_| CHANGED)?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let raw = serde_json::to_vec(&(id, short_name(path)?, stat.len(), mtime)).map_err(|_| DATA)?;
    Ok(hex(&Sha512::digest(raw)[..24]))
}
fn make_row(
    id: &str,
    on: PathBuf,
    state: &'static str,
    source: &'static str,
    item: Option<&Item>,
) -> Check<Row> {
    let path = match state {
        "disabled" => on.with_extension("jar.disabled"),
        "removed" => on.with_extension("jar.removed"),
        _ => on,
    };
    let file = short_name(&path)?;
    let key = if state == "conflict" {
        format!("invalid:{file}")
    } else {
        key(id, &path)?
    };
    let size = if let Some(item) = item {
        item.size
    } else {
        fs::symlink_metadata(&path).map_err(|_| CHANGED)?.len()
    };
    let mut meta = Metadata {
        name: file.clone(),
        ..Metadata::default()
    };
    if let Some(item) = item {
        meta.name = item.title.chars().take(96).collect();
        meta.number = item.number.chars().take(96).collect();
    }
    Ok(Row {
        key,
        file,
        size,
        source,
        state,
        meta,
        path,
        project: item.map(|i| i.project.clone()).unwrap_or_default(),
        release: item.map(|i| i.version.clone()).unwrap_or_default(),
        hash: item.map(|i| i.hash.clone()),
        issues: vec![],
    })
}
fn indexed(game: &Path, id: &str, list: &[Entry]) -> Check<(Vec<Row>, HashSet<String>)> {
    let mut rows = Vec::new();
    let mut known = HashSet::new();
    for e in list.iter().filter(|e| e.item.kind == Kind::Mod) {
        let on = e.item.paths(game).0;
        known.insert(short_name(&on)?.to_ascii_lowercase());
        let source = if valid(&e.item.project) {
            "modrinth"
        } else {
            "local"
        };
        rows.push(make_row(id, on, e.state, source, Some(&e.item))?);
    }
    let dir = game.join("mods");
    if regular(&dir, true) {
        for pin in pins()? {
            let on = dir.join(format!("redtick-{}.jar", pin.slug));
            let off = on.with_extension("jar.disabled");
            known.insert(short_name(&on)?.to_ascii_lowercase());
            if missing(&on) && missing(&off) {
                continue;
            }
            let state = if missing(&off)
                && single_file(&on)
                && assets::cached(&on, &pin.sha512, Some(pin.size))
            {
                "enabled"
            } else if missing(&on)
                && single_file(&off)
                && assets::cached(&off, &pin.sha512, Some(pin.size))
            {
                "disabled"
            } else {
                "conflict"
            };
            let item = Item {
                project: pin.id.clone(),
                version: pin.version()?.into(),
                title: pin.slug,
                number: String::new(),
                size: pin.size,
                hash: pin.sha512,
                kind: Kind::Mod,
                deps: vec![],
            };
            rows.push(make_row(id, on, state, "curated", Some(&item))?);
        }
    }
    Ok((rows, known))
}
pub(super) fn scan(game: &Path, v: &Instance, images: bool) -> Check<Report> {
    let list = entries(game)?;
    let dir = game.join("mods");
    if !missing(&dir) {
        worlds::real_dir(&dir)?;
    }
    let (mut rows, known) = indexed(game, &v.id, &list)?;
    let mut skipped = 0;
    if regular(&dir, true) {
        for (i, file) in fs::read_dir(&dir).map_err(|_| DISK)?.enumerate() {
            if i >= 4096 {
                return Err(TOO_MANY);
            }
            let path = file.map_err(|_| DISK)?.path();
            let Ok(name) = short_name(&path) else {
                skipped += 1;
                continue;
            };
            let lower = name.to_ascii_lowercase();
            let enabled_name = lower.strip_suffix(".disabled").unwrap_or(&lower);
            if !enabled_name.ends_with(".jar") || known.contains(enabled_name) {
                continue;
            }
            if !single_file(&path) {
                skipped += 1;
                continue;
            }
            let status = if enabled_name == lower {
                "enabled"
            } else {
                "disabled"
            };
            // Keep the actual name and case. Names are never taken from the renderer.
            let mut row = make_row(&v.id, path, "enabled", "external", None)?;
            row.state = status;
            rows.push(row);
        }
    }
    if rows.len() > COUNT {
        return Err(TOO_MANY);
    }
    rows.sort_unstable_by(|a, b| a.file.cmp(&b.file));
    let mut budget = Budget::new(images);
    let mut declarations = 0usize;
    for row in &mut rows {
        if row.state == "conflict" || row.size > LIMIT {
            continue;
        }
        if let Some(mut meta) = worlds::source(&row.path)
            .ok()
            .and_then(|f| parse(f, v.loader, &mut budget))
        {
            if meta.name.is_empty() {
                meta.name = row.meta.name.clone()
            }
            if meta.number.is_empty() {
                meta.number = row.meta.number.clone()
            }
            declarations += meta.relations.len();
            if declarations > 32768 {
                return Err(TOO_MANY);
            }
            row.meta = meta;
        }
    }
    analyse(&mut rows, v);
    Ok(Report { rows, skipped })
}
struct Provider {
    key: Option<String>,
    version: String,
    primary: bool,
}
type Providers = HashMap<String, Vec<Provider>>;
fn providers(rows: &[Row], v: &Instance) -> Providers {
    let mut all = Providers::new();
    let mut add = |id: &str, version: &str, row: Option<&Row>, primary: bool| {
        if !id.is_empty() {
            all.entry(id.to_owned()).or_default().push(Provider {
                key: row.map(|r| r.key.clone()),
                version: version.into(),
                primary,
            });
        }
    };
    add("minecraft", &v.version, None, false);
    if let Some(java) = v
        .java
        .or_else(|| crate::versions::required(&v.version).ok())
    {
        add("java", &java.to_string(), None, false)
    }
    match v.loader {
        Loader::Vanilla => (),
        Loader::Forge => add("forge", "47.4.28", None, false),
        Loader::NeoForge => add("neoforge", "21.1.268", None, false),
        loader => add(
            "fabricloader",
            loader.version().unwrap_or_default(),
            None,
            false,
        ),
    }
    for row in rows
        .iter()
        .filter(|r| r.enabled() && !r.meta.server && r.meta.loader == loader_name(v.loader))
    {
        add(&row.meta.id, &row.meta.number, Some(row), true);
        for (id, num) in &row.meta.provides {
            add(id, num, Some(row), false)
        }
    }
    all
}
pub(super) fn analyse(rows: &mut [Row], v: &Instance) {
    let index = providers(rows, v);
    for row in rows {
        row.issues.clear();
        if row.state == "conflict" {
            row.issue("file", "文件缺失或同名状态冲突".into());
            continue;
        }
        if row.meta.id.is_empty() {
            row.issue("file", "未能识别模组元数据".into());
            continue;
        }
        if row.meta.incomplete {
            row.issue("partial", "部分内嵌文件或声明未能核对".into())
        }
        if row.meta.loader != loader_name(v.loader) || row.meta.server {
            row.issue(
                "loader",
                if row.meta.server {
                    "仅供服务器使用".into()
                } else {
                    format!("需要 {} 加载器", row.meta.loader)
                },
            )
        }
        if row.enabled()
            && index.get(&row.meta.id).is_some_and(|providers| {
                providers
                    .iter()
                    .any(|p| p.primary && p.key.as_ref() != Some(&row.key))
            })
        {
            row.issue("duplicate", format!("与已启用的 {} 重复", row.meta.id));
        }
        let mut issues = Vec::new();
        for rel in &mut row.meta.relations {
            if matches!(rel.kind, "embedded" | "alias") {
                rel.status = "provided";
                continue;
            }
            let sources = index.get(&rel.id);
            let satisfied = sources.and_then(|a| {
                a.iter()
                    .find(|p| constraints::matches(&p.version, &rel.range) == Some(true))
            });
            let unknown = sources.is_some_and(|a| {
                a.iter()
                    .any(|p| constraints::matches(&p.version, &rel.range).is_none())
            });
            rel.provider = satisfied
                .or_else(|| sources?.first())
                .and_then(|s| s.key.clone());
            let conflict = matches!(rel.kind, "incompatible" | "warning");
            rel.status = match (satisfied.is_some(), conflict, unknown, sources.is_some()) {
                (true, true, _, _) => "conflict",
                (true, false, _, _) => "ok",
                (_, _, true, _) => "unknown",
                (_, true, _, _) => "clear",
                (_, _, _, true) => "version",
                _ => "missing",
            };
            let label = format!("{} {}", rel.id, rel.range);
            match (rel.kind, rel.status) {
                ("required", "missing") => issues.push(("missing", format!("缺少前置 {label}"))),
                ("required", "version") => {
                    issues.push(("version", format!("版本不符，需要 {label}")))
                }
                ("incompatible", "conflict") => {
                    issues.push(("incompatible", format!("与 {label} 不兼容")))
                }
                ("warning", "conflict") => issues.push(("warning", format!("可能与 {label} 冲突"))),
                _ => (),
            }
        }
        for (code, detail) in issues {
            row.issue(code, detail)
        }
    }
}
pub(super) fn problems(rows: &[Row]) -> HashSet<(String, &'static str, String)> {
    rows.iter()
        .filter(|r| r.enabled())
        .flat_map(|r| {
            r.issues
                .iter()
                .filter(|i| !matches!(i.code, "partial" | "warning" | "file"))
                .map(move |i| (r.key.clone(), i.code, i.detail.clone()))
        })
        .collect()
}

// The network plan is based on publisher project IDs. After download, also
// check the files' declared IDs against unmanaged JARs before the first move.
pub(super) fn validate_stage(game: &Path, v: &Instance, plan: &Plan, stage: &Stage) -> Check<()> {
    if !plan.changes.iter().any(|c| c.item.kind == Kind::Mod) {
        return Ok(());
    }
    let mut rows = scan(game, v, false)?.rows;
    let previous = problems(&rows);
    let mut budget = Budget::new(false);
    for change in plan.changes.iter().filter(|c| c.item.kind == Kind::Mod) {
        let item = &change.item;
        let (target, _) = item.paths(game);
        if !missing(&target) {
            return Err(CONFLICT);
        }
        let source = match &change.source {
            Source::Existing(p) => p.clone(),
            _ => stage.dir.join(&item.version),
        };
        let file = local_file(&source)?;
        let meta = parse(file, v.loader, &mut budget).ok_or(ARCHIVE)?;
        rows.retain(|r| r.project != item.project);
        let mut row = make_row(&v.id, source, "enabled", "modrinth", Some(item))?;
        row.meta = meta;
        rows.push(row);
    }
    if rows.len() > COUNT {
        return Err(TOO_MANY);
    }
    analyse(&mut rows, v);
    for (key, code, _) in problems(&rows).difference(&previous) {
        match *code {
            "duplicate" => {
                return Err("存在相同 Mod ID 的已启用文件。请在资源管理中核对，未替换原文件。")
            }
            "loader" | "incompatible" | "version" => {
                return Err("新文件声明的加载器、版本或依赖与此实例冲突。未替换原文件。")
            }
            // Can't infer the publisher from a local JAR's dependency ID.
            // Offer guidance after import, but never silently break an existing dependent.
            "missing"
                if rows.iter().any(|r| {
                    r.key == *key && !plan.changes.iter().any(|c| c.item.project == r.project)
                }) =>
            {
                return Err(BLOCKED)
            }
            _ => (),
        }
    }
    Ok(())
}
