//! Only Technic's own public Solder instance. No arbitrary hosts, private keys or mod URLs.
use super::*;
const BASE: &str = "https://solder.technicpack.net/api/modpack";

fn catalogue() -> Check<Value> {
    let list = get(Technic, BASE, &[("include", "full")])?;
    if !list["modpacks"].is_object() {
        return Err(BAD);
    }
    Ok(list)
}
fn versions(pack: &Value) -> Check<Vec<&str>> {
    Ok(pack["builds"]
        .as_array()
        .ok_or(BAD)?
        .iter()
        .rev()
        .filter_map(Value::as_str)
        .filter(|s| ident(s))
        .collect())
}
pub(super) fn search(q: &str, page: usize) -> Check<Value> {
    let feed = catalogue()?;
    let query = q.to_lowercase().replace(' ', "");
    let mut results = Vec::new();
    for (slug, pack) in feed["modpacks"].as_object().ok_or(BAD)? {
        let name = string(pack, "display_name");
        if !ident(slug) || pack["name"] != *slug || name.is_empty() || pack["private"] == true {
            continue;
        }
        if !slug.to_lowercase().contains(&query)
            && !name.to_lowercase().replace(' ', "").contains(&query)
        {
            continue;
        }
        let builds = versions(pack)?
            .into_iter()
            .map(|v| json!({"name":v,"id":v}))
            .collect::<Vec<_>>();
        let note = pack["recommended"]
            .as_str()
            .map(|v| format!("平台推荐  {}", short(v, 80)));
        results.push(json!({"id":slug,"title":name,"versions":builds,"note":note}));
    }
    Ok(
        json!({"rows":results.iter().skip(page*10).take(10).collect::<Vec<_>>(),"more":results.len()>(page+1)*10}),
    )
}
fn inspect(slug: &str, build: &str) -> Check<Value> {
    if !ident(slug) || !ident(build) {
        return Err(INVALID);
    }
    let feed = catalogue()?;
    let pack = &feed["modpacks"][slug];
    if pack["name"] != slug || pack["private"] == true || !versions(pack)?.contains(&build) {
        return Err(INVALID);
    }
    let data = get(Technic, &format!("{BASE}/{slug}/{build}"), &[])?;
    let game = data["minecraft"]
        .as_str()
        .filter(|id| ident(id))
        .ok_or(BAD)?;
    let files=data["mods"].as_array().filter(|a|a.len()<=5000).ok_or(BAD)?.iter().map(|m|{
        json!({"name":format!("{}  {}",string(m,"name"),string(m,"version")),"size":m["filesize"].as_u64()})
    }).collect::<Vec<_>>();
    Ok(json!({"game":game,"loader":string(&data,"forge"),"files":files,"skipped":0}))
}
#[tauri::command]
pub async fn solder_manifest(project: String, version: String) -> Check<Value> {
    tauri::async_runtime::spawn_blocking(move || inspect(&project, &version))
        .await
        .map_err(|_| NETWORK)?
}
#[test]
#[ignore = "Query public Technic Solder metadata only"]
fn live_solder() {
    let data = search("Tekkit", 0).unwrap();
    let rows = data["rows"].as_array().unwrap();
    let entry = rows.iter().find(|p| p["id"] == "tekkitmain").unwrap();
    let meta = inspect("tekkitmain", "1.2.9i").unwrap();
    assert_eq!(meta["game"], "1.6.4");
    assert!(!meta.to_string().contains("https://"));
    println!(
        "Technic {} hits, Tekkit {} versions, 1.2.9i files={}",
        rows.len(),
        entry["versions"].as_array().unwrap().len(),
        meta["files"].as_array().unwrap().len()
    );
}
