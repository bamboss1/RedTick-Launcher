use super::*;

fn string(data: &mut Vec<u8>, s: &str) {
    data.extend((s.len() as u16).to_be_bytes());
    data.extend(s.as_bytes());
}
fn tag(data: &mut Vec<u8>, kind: u8, key: &str) {
    data.push(kind);
    string(data, key)
}
fn integer(data: &mut Vec<u8>, key: &str, value: i32) {
    tag(data, 3, key);
    data.extend(value.to_be_bytes())
}
fn region(data: &mut Vec<u8>, name: &str, x: i32, width: i32, words: &[u64]) {
    tag(data, 10, name);
    for (name, values) in [("Position", [x, 0, 0]), ("Size", [width, 1, 1])] {
        tag(data, 10, name);
        for (key, v) in ["x", "y", "z"].into_iter().zip(values) {
            integer(data, key, v)
        }
        data.push(0);
    }
    tag(data, 9, "BlockStatePalette");
    data.push(10);
    data.extend(5_i32.to_be_bytes());
    for name in [
        "minecraft:air",
        "minecraft:redstone_wire",
        "minecraft:cave_air",
        "minecraft:stone",
        "minecraft:stone",
    ] {
        tag(data, 8, "Name");
        string(data, name);
        data.push(0);
    }
    tag(data, 12, "BlockStates");
    data.extend((words.len() as u32).to_be_bytes());
    for word in words {
        data.extend(word.to_be_bytes())
    }
    data.push(0);
}

fn sample(width: i32, words: &[u64], version: i32) -> Vec<u8> {
    let mut out = vec![10, 0, 0];
    tag(&mut out, 10, "Metadata");
    integer(&mut out, "TotalBlocks", 9999);
    out.push(0);
    tag(&mut out, 10, "Regions");
    region(&mut out, "区域", 3, width, words);
    region(&mut out, "B", 6, 1, &[1]);
    out.push(0);
    integer(&mut out, "Version", version);
    out.push(0);
    out
}
fn gzip(data: &[u8]) -> Vec<u8> {
    let mut writer = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    writer.write_all(data).unwrap();
    writer.finish().unwrap()
}

#[test]
fn reads_negative_sizes_multiregion_and_cross_word_palette_ignoring_metadata() {
    // Entry 21 starts at bit 63. Low bit in word 0 plus bit 1 of word 1 = index 3.
    let words = [(1u64 << 63) | 4 | (2 << 3) | (1 << 6), 1];
    let raw = sample(-22, &words, 7);
    let view = blocks::decode(&raw).unwrap();
    assert_eq!(view.size, Some([25, 1, 1]));
    assert_eq!(view.count, Some(4));
    assert_eq!(view.regions, 2);
    assert_eq!(
        view.blocks,
        vec![
            ("minecraft:redstone_wire".into(), 2),
            ("minecraft:stone".into(), 2)
        ]
    );
    let unknown = blocks::decode(&sample(1, &[1], 99)).unwrap();
    assert_eq!(unknown.count, None);
    assert!(unknown.blocks.is_empty());
}

#[test]
fn rejects_bad_indices_truncation_duplicate_fields_and_absurd_sizes() {
    for bytes in [
        sample(1, &[7], 7),
        sample(22, &[1], 7),
        sample(i32::MIN, &[1], 7),
        sample(0, &[1], 7),
        sample(1, &[1], 0),
    ] {
        assert!(blocks::decode(&bytes).is_err());
    }
    let mut raw = sample(1, &[1], 7);
    for end in 0..raw.len() {
        assert!(blocks::decode(&raw[..end]).is_err())
    }
    raw.pop();
    integer(&mut raw, "Version", 6);
    raw.push(0);
    assert!(blocks::decode(&raw).is_err());
}

#[test]
fn copies_detect_duplicates_and_verified_exports_are_independent() {
    let (root, _, game) = super::super::tests::fixture();
    let raw = gzip(&sample(-1, &[3], 6));
    let key = "投影.litematic";
    let dir = assets::folder(&game, "schematics").unwrap();
    let src = dir.join(key);
    fs::write(&src, &raw).unwrap();
    assert!(resolve(&game, r"..\投影.litematic").is_err());
    let detail = describe(&game, key).unwrap();
    assert_eq!(detail.count, Some(2));
    assert!(checked(&game, key, "wrong hash").is_err());
    let exported = PathBuf::from(export(&game, key, &detail.hash).unwrap());
    assert_eq!(fs::read(&exported).unwrap(), raw);
    assert!(exported.starts_with(game.parent().unwrap().join("exports")));
    let dest = root.join("second/game");
    fs::create_dir_all(&dest).unwrap();
    let (plan, _) = prepare(&dest, "test".into(), Action::Schematic, src.clone()).unwrap();
    execute(&dest, &plan).unwrap();
    let copy = dest.join("schematics").join(&plan.target);
    assert_eq!(fs::read(&copy).unwrap(), raw);
    assert!(matches!(
        prepare(&dest, "test".into(), Action::Schematic, exported.clone()),
        Err(REPEAT)
    ));
    fs::write(dir.join("重复.litematic"), &raw).unwrap();
    assert_eq!(
        describe(&game, key).unwrap().duplicates,
        vec!["重复.litematic"]
    );
    fs::write(&copy, b"changed").unwrap();
    assert_eq!(fs::read(&src).unwrap(), raw);
    assert_eq!(fs::read(&exported).unwrap(), raw);
    fs::remove_dir_all(root).unwrap()
}

#[test]
fn rejects_changed_or_unsafe_gzip_without_publishing() {
    let (root, _, game) = super::super::tests::fixture();
    let src = root.join("demo.litematic");
    let valid = gzip(&sample(1, &[1], 7));
    fs::write(&src, &valid).unwrap();
    let (plan, _) = prepare(&game, "test".into(), Action::Schematic, src.clone()).unwrap();
    fs::write(&src, gzip(&sample(1, &[3], 7))).unwrap();
    assert!(execute(&game, &plan).is_err());
    assert!(!game.join("schematics").join(plan.target).exists());
    let mut trailing = valid;
    trailing.push(1);
    fs::write(&src, &trailing).unwrap();
    assert!(read(&src).is_err());
    assert_eq!(fs::read(&src).unwrap(), trailing);
    File::options()
        .write(true)
        .open(&src)
        .unwrap()
        .set_len(CAP + 1)
        .unwrap();
    assert!(matches!(read(&src), Err(LARGE)));
    fs::remove_dir_all(root).unwrap()
}
