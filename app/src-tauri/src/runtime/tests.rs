use super::*;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

fn fixture() -> PathBuf {
    fixture_with("独立 (テスト) ")
}

#[test]
#[ignore = "Requires official Temurin 17 and 21 ZIPs in a new isolated test seed"]
fn pinned_loader_zip_import() {
    assert!(std::env::var_os("REDTICK_TEST_SEED").is_some());
    let tools = crate::test_tools();
    let root = tools.join("redtick-lab");
    for major in [17, 21] {
        let source = tools.join(format!("temurin{major}.zip"));
        let p = pin(major).unwrap();
        assert_eq!(check(&tools, p, true, Some(&source)), Ok("ready"));
        let java = resolve(&root, major, None).unwrap();
        assert!(java.starts_with(&tools));
        println!("Java {major} release tree and selected path OK");
    }
}

fn fixture_with(prefix: &str) -> PathBuf {
    let mut id = [0u8; 8];
    getrandom::fill(&mut id).unwrap();
    let root = std::env::temp_dir().join(format!("rt-java-{prefix}{}", crate::lab::hex(&id)));
    fs::create_dir(&root).unwrap();
    root
}

#[test]
fn legacy_path_depends_on_active_encoding() {
    let path = Path::new(r"D:\下载\Launcher (独立游戏)");
    assert!(!verify::encodable(path, 1252));
    assert!(verify::encodable(path, 936));
    assert!(verify::encodable(path, 65001));
    assert!(!legacy_path(path, 65001));
    assert!(legacy_path(path, 936));
    assert!(legacy_path(Path::new(r"C:\Example\RedTick"), 65001));
    assert!(verify::encodable(Path::new(r"D:\RTL\Java8"), 1252));
    assert!(compatible_path(path, 17).is_ok());
}

#[test]
fn release_locations_are_bound_to_the_repository_and_exact_archive() {
    for pin in PINS {
        let route = format!("/github-production-release-asset/{}/abcd1234-1234-1234-1234-123412341234?rscd=attachment%3B+filename%3D{}",pin.repository,pin.archive);
        let location = format!("https://release-assets.githubusercontent.com{route}");
        assert_eq!(install::release_path(&location, &pin), Ok(route.as_str()));
        for invalid in [
            location.replace("https:", "http:"),
            location.replace("com/", "com.evil/"),
            location.replace("com/", "com@evil/"),
            location.replace(&pin.repository.to_string(), "123"),
            location.replace(pin.archive, "other.zip"),
            location.replace("abcd1234", "..%2f../"),
            format!("{location}&rscd=another"),
            format!("{location}#extra"),
            format!("{location}\r\n"),
            format!("{location}&{}", "x".repeat(8192)),
        ] {
            assert_eq!(install::release_path(&invalid, &pin), Err(install::BAD));
        }
    }
}

#[test]
fn reject_bad_zip_keep_existing() {
    let root = fixture();
    let dir = root.join("redtick-jre");
    let archive = root.join("untrusted.zip");
    fs::write(&archive, b"not a zip").unwrap();
    let pin = pin(25).unwrap();
    assert_eq!(check(&root, pin, true, Some(&archive)), Err(install::BAD));
    assert_eq!(check(&root, pin, false, None), Ok("missing"));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("marker"), b"keep").unwrap();
    assert_eq!(check(&root, pin, true, None), Ok("changed"));
    assert_eq!(fs::read(dir.join("marker")).unwrap(), b"keep");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn pins_and_explicit_java_are_strict() {
    let tools = fixture();
    let root = tools.join(".minecraft");
    assert!(validate_choice(None).is_ok());
    assert!(validate_choice(Some(11)).is_err());
    assert!(resolve(&root, 16, None).is_err());
    for major in [8, 17, 21, 25] {
        let pin = pin(major).unwrap();
        assert!(pin.url().starts_with(&format!(
            "https://github.com/adoptium/temurin{major}-binaries/releases/download/"
        )));
        for hash in [pin.tree, pin.sha256] {
            assert_eq!(hash.len(), 64);
            assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
        }
        assert!(validate_choice(Some(major)).is_ok());
        assert_eq!(resolve(&root, major, None), Err(missing(major)));
        for other in [8, 17, 21, 25] {
            if other != major {
                assert_eq!(resolve(&root, major, Some(other)), Err(mismatch(major)));
            }
        }
    }
    fs::remove_dir_all(tools).unwrap();
}

#[test]
fn wrong_architecture_and_replaced_executables_never_pass() {
    let tools = fixture();
    let game = tools.join(".minecraft");
    let dir = tools.join("redtick-jre-21");
    fs::create_dir_all(dir.join("bin")).unwrap();
    fs::create_dir(dir.join("lib")).unwrap();
    fs::write(dir.join("bin/java.exe"), b"never execute").unwrap();
    fs::write(dir.join("lib/modules"), b"fake").unwrap();
    for (arch, version, visible) in [
        ("aarch64", "21.0.13.1", false),
        ("x86_64", "17.0.21.1", false),
        ("x86_64", "21.0.13.1", true),
    ] {
        fs::write(
            dir.join("release"),
            format!("JAVA_VERSION=\"{version}\"\r\nOS_NAME=\"Windows\"\r\nOS_ARCH=\"{arch}\"\r\n"),
        )
        .unwrap();
        assert_eq!(present(&game, 21), visible);
        assert_eq!(resolve(&game, 21, None), Err(CHANGED));
    }
    fs::hard_link(dir.join("bin/java.exe"), tools.join("extra-link")).unwrap();
    assert!(!present(&game, 21));
    fs::remove_dir_all(tools).unwrap();
}

#[test]
#[ignore = "Needs the independently downloaded, pinned Temurin archive"]
fn install_from_cache() {
    let tools = fixture();
    let src = crate::test_tools().join("temurin25.zip");
    fs::copy(src, tools.join("temurin25.zip")).unwrap();
    let pin = pin(25).unwrap();
    assert_eq!(check(&tools, pin, true, None), Ok("ready"));
    assert_eq!(check(&tools, pin, false, None), Ok("ready"));
    fs::remove_dir_all(tools).unwrap();
}

#[test]
#[ignore = "Downloads one pinned Adoptium Windows x64 JRE into a new disposable folder"]
fn download_official_runtime() {
    let tools = fixture();
    let p = pin(17).unwrap();
    assert_eq!(check(&tools, p, true, None), Ok("ready"));
    assert!(verify_major(&p.target(&tools), 17).is_ok());
    assert_eq!(fs::read_dir(&tools).unwrap().count(), 1);
    fs::remove_dir_all(tools).unwrap();
}

#[test]
#[ignore = "Four pinned Temurin ZIPs in an isolated REDTICK_TEST_SEED"]
fn all_runtimes() {
    assert!(std::env::var_os("REDTICK_TEST_SEED").is_some());
    let src = crate::test_tools();
    let tools = fixture_with("");
    let root = tools.join(".minecraft");
    fs::create_dir(&root).unwrap();
    for p in PINS {
        let zip = src.join(format!("temurin{}.zip", p.major));
        assert_eq!(check(&tools, &p, true, Some(&zip)), Ok("ready"));
        assert!(present(&root, p.major));
    }
    for p in PINS {
        let java = resolve(&root, p.major, Some(p.major)).unwrap();
        let out = Command::new(&java)
            .arg("-version")
            .current_dir(&tools)
            .env_clear()
            .env("SystemRoot", std::env::var_os("SystemRoot").unwrap())
            .env("TEMP", &tools)
            .env("TMP", &tools)
            .env("USERPROFILE", &tools)
            .stdin(Stdio::null())
            .creation_flags(0x08000000)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stderr);
        println!(
            "Java {} launch status {} / {}",
            p.major,
            out.status,
            text.lines().next().unwrap_or_default()
        );
        assert!(out.status.success() && text.contains(p.release) && text.contains("64-Bit"));
        assert_eq!(resolve(&root, p.major, None), Ok(java));
        let modified = p.target(&tools).join("release");
        let mut bytes = fs::read(&modified).unwrap();
        bytes[0] ^= 1;
        fs::write(&modified, &bytes).unwrap();
        assert_eq!(resolve(&root, p.major, None), Err(CHANGED));
        assert_eq!(ensure(&root, p.major), Err(CHANGED));
        assert_eq!(fs::read(&modified).unwrap(), bytes);
    }
    fs::remove_dir_all(tools).unwrap();
}
