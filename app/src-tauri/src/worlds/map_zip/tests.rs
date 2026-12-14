use super::*;
use zip::write::SimpleFileOptions;
fn fixture() -> (PathBuf, PathBuf, PathBuf) {
    let mut id = [0; 8];
    getrandom::fill(&mut id).unwrap();
    let base = std::env::temp_dir().join(format!("map-test-{}", hex(&id)));
    fs::create_dir(&base).unwrap();
    let game = base.join("test/game");
    fs::create_dir_all(&game).unwrap();
    let file = base.join("示例地图.zip");
    (base, game, file)
}
fn level() -> Vec<u8> {
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gzip.write_all(b"\x0a\0\0\x0a\0\x04Data\x08\0\x09LevelName\0\x04Demo\x0a\0\x07Version\x08\0\x04Name\0\x0426.2\0\0\0").unwrap();
    gzip.finish().unwrap()
}
fn archive(path: &Path, files: &[(&str, &[u8])]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let mode = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, body) in files {
        zip.start_file(*name, mode).unwrap();
        zip.write_all(body).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn archive_limits_are_checked_before_building_an_index() {
    use std::io::Cursor;
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for name in ["a", "b"] {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"content").unwrap();
    }
    let bytes = writer.finish().unwrap().into_inner();
    let size = bytes.len() as u64;
    assert_eq!(
        index_count(&mut Cursor::new(&bytes), size, 1, true),
        Err(LARGE)
    );
    assert_eq!(bounded_archive(Cursor::new(&bytes), 2).unwrap().len(), 2);
    let mut commented = bytes.clone();
    commented[bytes.len() - 2..].copy_from_slice(&3u16.to_le_bytes());
    commented.extend_from_slice(b"zip");
    assert_eq!(bounded_archive(Cursor::new(commented), 2).unwrap().len(), 2);

    let end = bytes.len() - 22;
    let mut malformed = bytes.clone();
    malformed[end + 8..end + 12].fill(0xff);
    assert_eq!(
        index_count(&mut Cursor::new(&malformed), size, 65536, true),
        Err(LARGE)
    );
    malformed[end + 12..end + 16].fill(0xff);
    assert!(bounded_archive(Cursor::new(malformed), 65536).is_err());

    // Single-volume ZIP64 with legacy EOCD sentinels remains readable for
    // community metadata. Map and data-pack import still reject ZIP64.
    let mut with64 = bytes[..end].to_vec();
    let mut trailer = [0u8; 76];
    trailer[..4].copy_from_slice(b"PK\x06\x06");
    trailer[4..12].copy_from_slice(&44u64.to_le_bytes());
    trailer[12..16].copy_from_slice(&[45, 0, 45, 0]);
    trailer[24..32].copy_from_slice(&2u64.to_le_bytes());
    trailer[32..40].copy_from_slice(&2u64.to_le_bytes());
    trailer[40..44].copy_from_slice(&bytes[end + 12..end + 16]);
    trailer[48..52].copy_from_slice(&bytes[end + 16..end + 20]);
    trailer[56..60].copy_from_slice(b"PK\x06\x07");
    trailer[64..72].copy_from_slice(&(end as u64).to_le_bytes());
    trailer[72..76].copy_from_slice(&1u32.to_le_bytes());
    with64.extend_from_slice(&trailer);
    with64.extend_from_slice(&bytes[end..]);
    with64[end + 76 + 8..end + 76 + 20].fill(0xff);
    assert!(directory_count(&mut Cursor::new(&with64), with64.len() as u64).is_err());
    assert_eq!(bounded_archive(Cursor::new(&with64), 2).unwrap().len(), 2);
    assert!(bounded_archive(Cursor::new(&with64), 1).is_err());
    let mut conflicting = with64[..end + 76].to_vec();
    conflicting.extend_from_slice(&bytes[end..]);
    let span = u32::from_le_bytes(bytes[end + 12..end + 16].try_into().unwrap()) + 76;
    conflicting[end + 88..end + 92].copy_from_slice(&span.to_le_bytes());
    assert!(index_count(
        &mut Cursor::new(&conflicting),
        conflicting.len() as u64,
        2,
        true
    )
    .is_err());
    with64[end + 64..end + 72].fill(0xff);
    assert!(bounded_archive(Cursor::new(&with64), 2).is_err());
}
#[test]
fn import_nested_map_without_overwriting_or_copying_session_lock() {
    let (base, game, file) = fixture();
    archive(
        &file,
        &[
            ("Example/level.dat", &level()),
            ("Example/region/test.mca", b"chunk"),
            ("Example/datapacks/test/pack.mcmeta", b"{}"),
            ("Example/session.lock", b"lock"),
        ],
    );
    let bytes = fs::read(&file).unwrap();
    let (plan, preview) = plan(&game, "a".into(), file.clone()).unwrap();
    assert_eq!(preview.info.name, "Demo");
    assert!(preview.packs && preview.files == 3);
    extract(&game, &plan).unwrap();
    let dir = game.join("saves").join(&preview.target);
    assert_eq!(fs::read(dir.join("region/test.mca")).unwrap(), b"chunk");
    assert!(!dir.join("session.lock").exists());
    fs::write(dir.join("region/test.mca"), b"keep").unwrap();
    assert!(extract(&game, &plan).is_err());
    assert_eq!(fs::read(dir.join("region/test.mca")).unwrap(), b"keep");
    assert_eq!(fs::read(file).unwrap(), bytes);
    fs::remove_dir_all(base).unwrap();
}
#[test]
fn invalid_paths_aliases_sensitive_data_bombs_and_changes_are_blocked() {
    let (base, game, path) = fixture();
    for name in [
        "../escape.dat",
        "/region/a.mca",
        "region\\foo.mca",
        "C:/region/a.mca",
        "region/AUX.mca",
        "region/file~1.mca",
        "data/accounts.dat",
        "mods/game.jar",
        "other/level.dat",
        "region/a.mca:alt",
        "region/../a.dat",
    ] {
        archive(&path, &[("level.dat", &level()), (name, b"x")]);
        assert!(parse(&path, &game).is_err(), "unexpected {name}");
    }
    archive(
        &path,
        &[
            ("level.dat", &level()),
            ("region/A.mca", b"a"),
            ("region/a.mca", b"b"),
        ],
    );
    assert!(parse(&path, &game).is_err());
    archive(
        &path,
        &[
            ("level.dat", &level()),
            ("region/a.mca", &vec![0; 2 * 1024 * 1024]),
        ],
    );
    assert!(parse(&path, &game).is_err());
    archive(&path, &[("level.dat", &level())]);
    let (choice, _) = plan(&game, "id".into(), path.clone()).unwrap();
    archive(
        &path,
        &[("level.dat", &level()), ("region/new.mca", b"new")],
    );
    assert_eq!(extract(&game, &choice), Err(CHANGED));
    assert!(!game.join("saves").exists());
    fs::hard_link(&path, base.join("second.zip")).unwrap();
    assert!(parse(&path, &game).is_err());
    fs::remove_dir_all(base).unwrap()
}
