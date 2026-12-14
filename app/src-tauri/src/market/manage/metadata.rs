//! Read declared metadata directly from JARs. No extraction, execution or network.
use super::*;
use crate::profiles::Loader;
use crate::worlds::map_zip::bounded_archive;
use std::io::{Cursor, Seek};
use zip::ZipArchive;

const MAX_META: usize = 256 * 1024;
const NESTED: usize = 4 * 1024 * 1024;
#[derive(Default, Clone, Serialize)]
pub(super) struct Metadata {
    pub id: String,
    pub name: String,
    pub number: String,
    pub loader: &'static str,
    pub icon: Option<String>,
    pub server: bool,
    pub incomplete: bool,
    pub relations: Vec<Relation>,
    #[serde(skip)]
    pub provides: Vec<(String, String)>,
}
#[derive(Clone, Serialize)]
pub(super) struct Relation {
    pub id: String,
    pub kind: &'static str,
    pub range: String,
    pub status: &'static str,
    pub provider: Option<String>,
}
impl Metadata {
    pub fn relation(&mut self, id: &str, kind: &'static str, range: &str) {
        if self.relations.len() >= 192
            || !identifier(id)
            || range.len() > 200
            || range.chars().any(char::is_control)
        {
            self.incomplete = true;
            return;
        }
        self.relations.push(Relation {
            id: id.into(),
            kind,
            range: range.into(),
            status: "unknown",
            provider: None,
        });
    }
    fn include(&mut self, id: &str, number: &str, kind: &'static str) {
        if identifier(id) && self.provides.len() < 128 {
            self.provides.push((id.into(), number.into()));
            self.relation(id, kind, number);
        } else {
            self.incomplete = true
        }
    }
}
pub(super) fn loader_name(loader: Loader) -> &'static str {
    match loader {
        Loader::Vanilla => "原版",
        Loader::Forge => "Forge",
        Loader::NeoForge => "NeoForge",
        _ => "Fabric",
    }
}
fn clean(raw: &str) -> String {
    raw.chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(96)
        .collect()
}
fn identifier(id: &str) -> bool {
    (1..=96).contains(&id.len())
        && id
            .bytes()
            .all(|x| x.is_ascii_alphanumeric() || b"_-.".contains(&x))
}
fn blob<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str, max: usize) -> Option<Vec<u8>> {
    if name.is_empty()
        || name.len() > 256
        || name.contains(['\\', ':', '\0'])
        || name.split('/').any(|s| matches!(s, "" | "." | ".."))
    {
        return None;
    }
    let file = zip.by_name(name).ok()?;
    let n = file.size();
    if n == 0 || n > max as u64 || file.compressed_size() > max as u64 + 65536 {
        return None;
    }
    let mut data = Vec::with_capacity(n as usize);
    file.take(n + 1).read_to_end(&mut data).ok()?;
    (data.len() == n as usize).then_some(data)
}
// Only return newly encoded, downsampled pixels. No original metadata, scripts or animation.
fn icon(bytes: &[u8]) -> Option<String> {
    use base64::prelude::{Engine as _, BASE64_STANDARD};
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_limits(png::Limits {
        bytes: 2 * 1024 * 1024,
    });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    if info.animation_control.is_some() || info.width > 512 || info.height > 512 {
        return None;
    }
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    reader.finish().ok()?;
    let (w, h) = (frame.width, frame.height);
    let long = w.max(h).max(64);
    let (tw, th) = ((w * 64 / long).max(1), (h * 64 / long).max(1));
    let stride = frame.color_type.samples();
    let mut small = Vec::with_capacity((tw * th) as usize * stride);
    for y in 0..th {
        for x in 0..tw {
            let i = ((y * h / th) * w + x * w / tw) as usize * stride;
            small.extend_from_slice(pixels.get(i..i + stride)?);
        }
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, tw, th);
    encoder.set_color(frame.color_type);
    encoder.set_depth(frame.bit_depth);
    encoder.write_header().ok()?.write_image_data(&small).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        BASE64_STANDARD.encode(out)
    ))
}
fn fabric(data: &Value, meta: &mut Metadata) -> Option<String> {
    meta.loader = "Fabric";
    meta.id = data["id"].as_str()?.into();
    meta.server = data["environment"] == "server";
    meta.name = clean(data["name"].as_str().unwrap_or(&meta.id));
    meta.number = clean(data["version"].as_str().unwrap_or_default());
    for (field, kind) in [
        ("depends", "required"),
        ("recommends", "optional"),
        ("suggests", "optional"),
        ("breaks", "incompatible"),
        ("conflicts", "warning"),
    ] {
        if let Some(items) = data[field].as_object() {
            for (id, rule) in items {
                let range = match rule {
                    Value::Array(a) if !a.is_empty() && a.iter().all(|v| v.is_string()) => a
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(" || "),
                    Value::String(s) => s.clone(),
                    _ => {
                        meta.incomplete = true;
                        continue;
                    }
                };
                meta.relation(id, kind, &range)
            }
        }
    }
    let version = meta.number.clone();
    for alias in data["provides"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        meta.include(alias, &version, "alias");
    }
    let image = &data["icon"];
    let path = image.as_str().or_else(|| {
        image
            .as_object()?
            .iter()
            .filter_map(|(n, v)| Some((n.parse::<u32>().ok()?.abs_diff(64), v.as_str()?)))
            .min()
            .map(|v| v.1)
    });
    Some(path.unwrap_or_default().to_owned())
}
fn forge(data: &Value, meta: &mut Metadata, manifest: &str) -> Option<String> {
    let list = data["mods"].as_array()?;
    let first = list.first()?;
    let version = |v: &Value| match v["version"].as_str() {
        Some(s) if !s.contains('$') => clean(s),
        _ => clean(
            manifest
                .lines()
                .find_map(|s| s.strip_prefix("Implementation-Version: "))
                .unwrap_or_default(),
        ),
    };
    meta.id = first["modId"].as_str()?.into();
    meta.name = clean(first["displayName"].as_str().unwrap_or(&meta.id));
    meta.number = version(first);
    if list.len() > 128 {
        return None;
    }
    for (i, m) in list.iter().enumerate() {
        let id = m["modId"].as_str()?;
        if i != 0 {
            meta.include(id, &version(m), "embedded")
        }
        for d in data["dependencies"][id].as_array().into_iter().flatten() {
            if meta.relations.len() >= 192 {
                meta.incomplete = true;
                break;
            }
            if d["side"] == "SERVER" {
                continue;
            }
            let kind = match d["type"].as_str() {
                Some("incompatible") => "incompatible",
                Some("discouraged") => "warning",
                Some("optional") => "optional",
                _ if d["mandatory"] == false => "optional",
                _ => "required",
            };
            meta.relation(
                d["modId"].as_str().unwrap_or_default(),
                kind,
                d["versionRange"].as_str().unwrap_or("*"),
            );
        }
    }
    Some(first["logoFile"].as_str().unwrap_or_default().to_owned())
}
fn identify<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    loader: Loader,
) -> Option<(Metadata, String, Value)> {
    if zip.has_duplicate_names() || zip.len() > 65536 {
        return None;
    }
    let mut meta = Metadata::default();
    let forge = "META-INF/mods.toml";
    let neo = "META-INF/neoforge.mods.toml";
    let fabric = "fabric.mod.json";
    let order = match loader {
        Loader::NeoForge => [neo, forge, fabric],
        Loader::Forge => [forge, neo, fabric],
        _ => [fabric, neo, forge],
    };
    let path = order
        .into_iter()
        .find(|n| zip.index_for_name(n).is_some())?;
    let raw = blob(zip, path, MAX_META)?;
    let mut jars = Value::Null;
    let image = if path == "fabric.mod.json" {
        let mut v: Value = serde_json::from_slice(&raw).ok()?;
        jars = v.as_object_mut()?.remove("jars").unwrap_or_default();
        self::fabric(&v, &mut meta)?
    } else {
        meta.loader = if path == neo { "NeoForge" } else { "Forge" };
        let data: Value = toml::from_str(std::str::from_utf8(&raw).ok()?).ok()?;
        let manifest = blob(zip, "META-INF/MANIFEST.MF", 65536).unwrap_or_default();
        if let Some(raw) = blob(zip, "META-INF/jarjar/metadata.json", MAX_META) {
            if let Ok(mut v) = serde_json::from_slice::<Value>(&raw) {
                if v.is_object() {
                    jars = v["jars"].take()
                }
            }
        }
        self::forge(&data, &mut meta, &String::from_utf8_lossy(&manifest))?
    };
    if !identifier(&meta.id) {
        return None;
    }
    Some((meta, image, jars))
}
pub(super) struct Budget {
    nested: usize,
    images: usize,
}
impl Budget {
    pub fn new(images: bool) -> Self {
        Self {
            nested: 96 * 1024 * 1024,
            images: if images { 4 * 1024 * 1024 } else { 0 },
        }
    }
}
pub(super) fn parse<R: Read + Seek>(
    reader: R,
    loader: Loader,
    budget: &mut Budget,
) -> Option<Metadata> {
    let mut zip = bounded_archive(reader, 65536).ok()?;
    let (mut meta, image, jars) = identify(&mut zip, loader)?;
    if budget.images > 0 && image.to_ascii_lowercase().ends_with(".png") {
        meta.icon = blob(&mut zip, &image, MAX_META).and_then(|b| icon(&b));
        budget.images = budget
            .images
            .saturating_sub(meta.icon.as_ref().map_or(0, String::len));
    }
    let mut remaining = (16 * 1024 * 1024).min(budget.nested);
    let mut seen = HashSet::new();
    for jar in jars.as_array().into_iter().flatten() {
        let Some(path) = jar["file"].as_str().or_else(|| jar["path"].as_str()) else {
            meta.incomplete = true;
            continue;
        };
        if !seen.insert(path) {
            continue;
        }
        if seen.len() > 96 || remaining == 0 {
            meta.incomplete = true;
            break;
        }
        let Some(bytes) = blob(&mut zip, path, NESTED.min(remaining)) else {
            meta.incomplete = true;
            continue;
        };
        budget.nested -= bytes.len();
        remaining -= bytes.len();
        if let Some((nested, _, _)) = bounded_archive(Cursor::new(bytes), 65536)
            .ok()
            .and_then(|mut z| identify(&mut z, loader))
        {
            if !nested.server {
                meta.include(&nested.id, &nested.number, "embedded")
            }
        } else {
            // Jar-in-jar may be an ordinary Java library with no mod metadata.
            meta.incomplete = true;
        }
    }
    Some(meta)
}
