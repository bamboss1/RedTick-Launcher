use super::*;
use serde_json::json;

fn sample() -> Value {
    let sha1 = "a".repeat(40);
    json!({
      "latest":{"release":"未来 1","snapshot":"未来 1"},
      "versions":[{"id":"未来 1","type":"unrecognized","releaseTime":"2030-01-01","sha1":sha1,
        "url":format!("https://piston-meta.mojang.com/v1/packages/{sha1}/next.json"),
        "installable":true}]
    })
}

#[test]
fn new_upstream_types_never_grant_install_or_expose_urls() {
    let mut sample = sample();
    let parse = |value: &Value| parse_index(&serde_json::to_vec(value).unwrap());
    let parsed = parse(&sample).unwrap();
    let row = &parsed.versions[0];
    assert!(!row.installable);
    assert_eq!(row.kind, "unrecognized");
    assert!(serde_json::to_value(row).unwrap().get("url").is_none());
    assert!(lookup(&parsed, &row.id, &"b".repeat(40)).is_err());
    sample["versions"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"future"}));
    assert!(parse(&sample).is_err());
    let duplicate = sample["versions"][0].clone();
    sample["versions"][1] = duplicate;
    assert!(parse(&sample).is_err());
}

#[test]
fn descriptor_must_match_feed_and_content() {
    let mut record: Record = serde_json::from_value(sample()["versions"][0].clone()).unwrap();
    let hash = "1".repeat(40);
    let data=serde_json::to_vec(&json!({
        "id":record.id,"type":record.kind,
        "downloads":{"client":{"sha1":hash,"size":18,"url":format!("https://piston-data.mojang.com/v1/objects/{hash}/client.jar")}}
    })).unwrap();
    assert!(descriptor(&record, &data).is_err());
    use sha1::{Digest, Sha1};
    record.sha1 = crate::lab::hex(&Sha1::digest(&data));
    let detail = descriptor(&record, &data).unwrap();
    assert_eq!(detail.client, Some(18));
    assert!(detail.reachable.is_none());
    assert!(serde_json::to_value(&detail)
        .unwrap()
        .get("client_url")
        .is_none());
    assert!(!detail.installable);
    record.id = "other".to_owned();
    assert!(descriptor(&record, &data).is_err());
    let path = format!("https://piston-meta.mojang.com/v1/packages/{hash}/");
    assert!(package_url(&(path.clone() + "old%20pre.json"), &hash));
    for target in [
        "../v.json",
        "%2e%2e%2fother.json",
        "%252fother.json",
        "x%5cy.json",
        "v.json?x.json",
        "v.json#v.json",
        "https://other/v.json",
    ] {
        assert!(!package_url(&(path.clone() + target), &hash))
    }
    assert!(!package_url(
        &path.replace("mojang.com", "mojang.com.invalid"),
        &hash
    ))
}

#[test]
fn repeated_reads_and_invalid_requests_are_bounded() {
    let cache = Cache::new();
    assert_eq!(*cache.read(false, || Ok(5)).unwrap(), 5);
    assert_eq!(*cache.read(true, || panic!("ignored cooldown")).unwrap(), 5);
    assert!(loaders::Source::Fabric.query("../other", None).is_err());
    assert!(loaders::Source::Quilt
        .query("1.20.1", Some("0.20.1"))
        .is_err());
    assert!(runtimes::Source::Mojang.packages(0).is_err());
}

#[test]
#[ignore = "Only reads official Mojang metadata. No asset, client or Java execution."]
fn live_official_versions() {
    let manifest = index(false).unwrap();
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for row in &manifest.versions {
        *counts.entry(&row.kind).or_default() += 1;
        assert!(package_url(&row.url, &row.sha1), "{}", row.id);
    }
    let unique = manifest
        .versions
        .iter()
        .map(|v| &v.sha1)
        .collect::<HashSet<_>>();
    println!(
        "Mojang rows={} unique={} counts={counts:?} matches={}",
        manifest.versions.len(),
        unique.len(),
        manifest.versions.iter().filter(|v| v.installable).count()
    );
    for key in [
        &manifest.latest.release[..],
        &manifest.latest.snapshot[..],
        "1.20.1",
        "1.12.2",
        "1.7.10",
        "b1.7.3",
        "c0.30_01c",
        "3D Shareware v1.34",
    ] {
        let item = manifest.versions.iter().find(|r| r.id == key).unwrap();
        let detail = inspect(item, true).unwrap();
        println!(
            "{} size={:?} pinned={} HEAD={:?}",
            item.id, detail.client, detail.installable, detail.reachable
        );
        assert_eq!(detail.reachable, Some(true), "{}", item.id);
        if item.installable {
            assert!(detail.installable)
        }
    }
}

#[test]
#[ignore = "Reads only supplemental index and two component descriptors."]
fn live_prism_catalogue() {
    let list = prism::catalogue().unwrap();
    let value = serde_json::to_value(&*list).unwrap();
    let rows = value["versions"].as_array().unwrap();
    println!("Prism extra={} matched={}", rows.len(), value["matched"]);
    for kind in ["experiment", "old_snapshot"] {
        let row = rows.iter().find(|r| r["type"] == kind).unwrap();
        let result = prism::component(
            &list,
            row["version"].as_str().unwrap(),
            row["sha256"].as_str().unwrap(),
        )
        .unwrap();
        let summary = serde_json::to_value(result).unwrap();
        println!("{} {}", row["version"], summary);
        assert!(summary["sha1"].is_string());
    }
}

#[test]
#[ignore = "Reads public Maven and loader metadata without executing anything."]
fn live_loader_providers() {
    use loaders::Source::*;
    let mut errors = vec![];
    for (name, src, game) in [
        ("fabric", Fabric, "1.20.1"),
        ("quilt", Quilt, "1.20.1"),
        ("forge", Forge, "1.20.1"),
        ("neo", Neoforge, "1.21.1"),
        ("neo-old", Neoforge, "1.20.1"),
        ("legacy", LegacyFabric, "1.8.9"),
        ("ornithe", Ornithe, "1.7.10"),
    ] {
        match src.query(game, None) {
            Ok(v) if !v.versions.is_empty() => {
                println!("{name} {game} builds={}", v.versions.len())
            }
            Ok(_) => errors.push((name, "empty")),
            Err(message) => errors.push((name, message)),
        }
    }
    let profile = Fabric.query("1.20.1", Some("0.20.1")).unwrap();
    assert!(profile.profile_libraries.is_some_and(|count| count > 0));
    assert!(errors.is_empty(), "unavailable: {errors:?}");
}

#[test]
#[ignore = "Reads public Java version feeds. Does not download or install JREs."]
fn live_runtime_providers() {
    use runtimes::Source::*;
    let mut errors = vec![];
    for (name, src) in [
        ("mojang", Mojang),
        ("adoptium", Temurin),
        ("zulu", Zulu),
        ("foojay", Foojay),
        ("liberica", Liberica),
    ] {
        match src.packages(17) {
            Ok(v) if !v.is_empty() => println!("{name} matches={}", v.len()),
            _ => errors.push(name),
        }
    }
    assert!(errors.is_empty(), "unavailable: {errors:?}");
}
