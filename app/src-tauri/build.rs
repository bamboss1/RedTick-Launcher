fn main() {
    println!("cargo:rerun-if-changed=src/RedTickBootstrap.java");
    println!("cargo:rerun-if-env-changed=REDTICK_JAVAC");
    let compiler = std::env::var_os("REDTICK_JAVAC")
        .unwrap_or_else(|| "../../.tools/redtick-jdk/jdk-25.0.5.1+2/bin/javac.exe".into());
    let out = std::env::var_os("OUT_DIR").unwrap();
    let result = std::process::Command::new(compiler)
        .env_remove("JDK_JAVAC_OPTIONS")
        .env_remove("_JAVA_OPTIONS")
        .env_remove("JAVA_TOOL_OPTIONS")
        .env_remove("JDK_JAVA_OPTIONS")
        .env_remove("CLASSPATH")
        .args([
            "-J-XX:-UsePerfData",
            "-g:none",
            "--release",
            "8",
            "-proc:none",
            "-encoding",
            "UTF-8",
            "-d",
        ])
        .arg(&out)
        .arg("src/RedTickBootstrap.java")
        .status()
        .expect(
            "Use the RedTick development JDK 25 or set REDTICK_JAVAC to an independent javac.exe",
        );
    assert!(
        result.success(),
        "RedTick Java bootstrap compilation failed"
    );
    tauri_build::build()
}
