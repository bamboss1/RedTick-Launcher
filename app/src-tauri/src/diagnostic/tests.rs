use super::*;
use rules::{Action, Confidence};
use std::time::{Duration, UNIX_EPOCH};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let mut suffix = [0u8; 8];
        getrandom::fill(&mut suffix).unwrap();
        let dir = std::env::temp_dir().join(format!("rt-diagnosis-{}", crate::lab::hex(&suffix)));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn log(&self, bytes: &[u8]) -> PathBuf {
        let logs = assets::folder(&self.0, "logs").unwrap();
        let path = logs.join("latest.log");
        fs::write(&path, bytes).unwrap();
        path
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn known_signatures_distinguish_certainty_and_safe_next_steps() {
    for (sample, word, level, action) in [
        (
            "java.lang.UnsupportedClassVersionError",
            "字节码",
            Confidence::Confirmed,
            Action::Settings,
        ),
        (
            "Can't load IA 32-bit .dll on a AMD 64-bit platform",
            "本机库",
            Confidence::Possible,
            Action::Repair,
        ),
        (
            "java.lang.OutOfMemoryError: Java heap space",
            "内存",
            Confidence::Confirmed,
            Action::Settings,
        ),
        (
            "Missing mandatory dependencies",
            "前置",
            Confidence::Possible,
            Action::Mods,
        ),
        (
            "requires Minecraft 1.20",
            "版本",
            Confidence::Possible,
            Action::Mods,
        ),
        (
            "duplicate mods found",
            "冲突",
            Confidence::Possible,
            Action::Mods,
        ),
        (
            "MixinApplyError",
            "注入",
            Confidence::Possible,
            Action::Mods,
        ),
        (
            "java.util.zip.ZipException",
            "完整性",
            Confidence::Possible,
            Action::Repair,
        ),
        (
            "Unrecognized VM option 'x'",
            "参数",
            Confidence::Confirmed,
            Action::Settings,
        ),
        (
            "java.net.UnknownHostException",
            "网络",
            Confidence::Possible,
            Action::None,
        ),
        (
            "GLFW Error 65542",
            "图形",
            Confidence::Possible,
            Action::Settings,
        ),
        (
            "A fatal error has been detected by the Java Runtime Environment",
            "进程",
            Confidence::Possible,
            Action::Repair,
        ),
        (
            "AccessDeniedException",
            "受限",
            Confidence::Possible,
            Action::None,
        ),
        (
            "InvalidPathException",
            "路径",
            Confidence::Possible,
            Action::None,
        ),
        (
            "no space left on device",
            "磁盘",
            Confidence::Confirmed,
            Action::None,
        ),
    ] {
        let hints = analyze(sample);
        assert_eq!(hints.len(), 1, "{sample}");
        let hint = &hints[0];
        assert!(hint.title.contains(word));
        assert_eq!((hint.confidence, hint.action), (level, action));
        assert!(!hint.cause.is_empty() && !hint.detail.is_empty());
        assert!(sample.to_ascii_lowercase().contains(hint.evidence));
    }
    assert_eq!(analyze("OutOfMemoryError\nOutOfMemoryError").len(), 1);
}

#[test]
fn realms_and_chat_do_not_imply_a_launch_failure() {
    let text = "Could not authorize against Realms: Invalid session\n[Realms] ConnectException\n[CHAT] OutOfMemoryError";
    assert!(analyze(text).is_empty());
    assert_eq!(analyze(&format!("{text}\nInvalid session")).len(), 1);
    assert!(analyze("normal shutdown").is_empty());
    assert!(analyze("JVM Flags: 6 total\n-XX:+HeapDumpOnOutOfMemoryError").is_empty());
    let missing =
        analyze("Incompatible mods found!\nMod 'A' requires version 1.2 of 'B', which is missing!");
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].evidence, "which is missing!");
}

#[test]
fn only_whitelisted_findings_can_be_exported() {
    let dir = Temp::new();
    let line = r#"OutOfMemoryError --accessToken not-a-token Authorization: Bearer placeholder
password=demo-secret C:\Users\PrivateUser\worlds someone@example.invalid --username PrivateUser
[Server] 192.0.2.54:25565 --uuid 4567-abcd"#;
    dir.log(line.as_bytes());
    let report = inspect(&dir.0, None).unwrap();
    let result = preview("private-instance".into(), report).unwrap();
    assert!(approved("other", &result.key).is_err());
    assert!(approved("private-instance", "bad-key").is_err());
    dir.log(b"changed log content");
    let approved_copy = approved("private-instance", &result.key).unwrap();
    assert_eq!(approved_copy.hints, result.report.hints);
    let out = assets::folder(&dir.0, "reports").unwrap();
    write_report(&out, &approved_copy).unwrap();
    let file = fs::read_dir(&out).unwrap().next().unwrap().unwrap().path();
    let exported = fs::read_to_string(file).unwrap();
    assert!(!exported.contains(&result.key));
    for data in [serde_json::to_string(&result).unwrap(), exported] {
        for secret in [
            "not-a-token",
            "placeholder",
            "demo-secret",
            "PrivateUser",
            "@example",
            "192.0.",
            "4567-abcd",
            "private-instance",
            "Users",
            "changed log",
        ] {
            assert!(!data.contains(secret));
        }
        assert!(data.contains("outofmemoryerror"));
    }
}

#[test]
fn process_status_belongs_to_its_own_instance_and_attempt() {
    let dir = Temp::new();
    let path = dir.log(b"OutOfMemoryError");
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(10))
        .unwrap();
    let a = "aaaaaaaaaaa77777";
    let b = "bbbbbbbbbbb77777";
    remember(a, SystemTime::now(), Ok(-1));
    assert!(recent(b).is_none());
    let abnormal = inspect(&dir.0, recent(a)).unwrap();
    assert_eq!(abnormal.source, "暂无日志");
    assert_eq!(abnormal.exit_code, Some(-1));
    assert_eq!(abnormal.hints[0].confidence, Confidence::Unknown);
    remember(a, SystemTime::now(), Ok(0));
    assert!(inspect(&dir.0, recent(a)).unwrap().hints.is_empty());
    remember(
        b,
        SystemTime::now(),
        Err("此游戏版本需要 Java 21，后续文本不得出现在报告中"),
    );
    let prep = inspect(&dir.0, recent(b)).unwrap();
    assert_eq!(prep.source, "最近一次启动记录");
    assert_eq!(prep.hints[0].confidence, Confidence::Confirmed);
    assert!(!serde_json::to_string(&prep).unwrap().contains("后续文本"));
}

#[test]
fn only_bounded_single_file_logs_are_read() {
    let dir = Temp::new();
    assert!(inspect(&dir.0, None).unwrap().hints.is_empty());
    let mut huge = b"OutOfMemoryError".to_vec();
    huge.resize(BUDGET as usize + 64, b' ');
    huge.extend_from_slice(b"MixinApplyError");
    let log = dir.log(&huge);
    let summary = inspect(&dir.0, None).unwrap();
    assert!(summary.limited);
    assert_eq!(summary.hints.len(), 1);
    assert_eq!(summary.hints[0].evidence, "mixinapplyerror");
    fs::hard_link(log, dir.0.join("duplicate")).unwrap();
    assert!(inspect(&dir.0, None).is_err());
}

#[test]
fn matching_java_crash_takes_priority_over_exit_chatter() {
    let dir = Temp::new();
    fs::write(
        dir.0.join("hs_err_pid2048.log"),
        b"EXCEPTION_ACCESS_VIOLATION",
    )
    .unwrap();
    dir.log(b"stopping client");
    let report = inspect(
        &dir.0,
        Some(Attempt {
            started: UNIX_EPOCH,
            ended: SystemTime::now() + Duration::from_secs(1),
            outcome: Ok(2),
        }),
    )
    .unwrap();
    assert_eq!(report.source, "Java 崩溃报告");
    assert_eq!(report.hints[0].evidence, "exception_access_violation");
}
