fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let tap = out.join("tap.o");
        let overlay = out.join("overlay.o");
        let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
            "aarch64" => "arm64",
            _ => "x86_64",
        };
        for (source, object) in [("src/audio/tap.m", &tap), ("src/overlay/macos.m", &overlay)] {
            println!("cargo:rerun-if-changed={source}");
            assert!(std::process::Command::new("xcrun")
                .args([
                    "clang",
                    "-arch",
                    arch,
                    "-mmacosx-version-min=13.0",
                    "-fobjc-arc",
                    "-c",
                    source,
                    "-o"
                ])
                .arg(object)
                .status()
                .unwrap()
                .success());
        }
        assert!(std::process::Command::new("ar")
            .arg("rcs")
            .arg(out.join("libtap.a"))
            .arg(tap)
            .arg(overlay)
            .status()
            .unwrap()
            .success());
        println!("cargo:rustc-link-search=native={}", out.display());
        println!("cargo:rustc-link-lib=static=tap");
        println!("cargo:rustc-link-lib=framework=CoreAudio");
        println!("cargo:rustc-link-lib=framework=Foundation");
        println!("cargo:rustc-link-lib=framework=AppKit");
        println!("cargo:rustc-link-lib=framework=QuartzCore");
    }
    tauri_build::build();
}
