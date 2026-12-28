fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let object = out.join("tap.o");
        let focus = out.join("agent_focus.o");
        let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
            "aarch64" => "arm64",
            _ => "x86_64",
        };
        println!("cargo:rerun-if-changed=src/audio/tap.m");
        assert!(std::process::Command::new("xcrun")
            .args([
                "clang",
                "-arch",
                arch,
                "-mmacosx-version-min=13.0",
                "-fobjc-arc",
                "-c",
                "src/audio/tap.m",
                "-o"
            ])
            .arg(&object)
            .status()
            .unwrap()
            .success());
        println!("cargo:rerun-if-changed=src/computer_use/focus.m");
        assert!(std::process::Command::new("xcrun")
            .args([
                "clang",
                "-arch",
                arch,
                "-mmacosx-version-min=13.0",
                "-fobjc-arc",
                "-c",
                "src/computer_use/focus.m",
                "-o"
            ])
            .arg(&focus)
            .status()
            .unwrap()
            .success());
        assert!(std::process::Command::new("ar")
            .arg("rcs")
            .arg(out.join("libtap.a"))
            .arg(object)
            .arg(focus)
            .status()
            .unwrap()
            .success());
        println!("cargo:rustc-link-search=native={}", out.display());
        println!("cargo:rustc-link-lib=static=tap");
        println!("cargo:rustc-link-lib=framework=CoreAudio");
        println!("cargo:rustc-link-lib=framework=Foundation");
    }
    tauri_build::build();
}
