fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=windows-app.rc");
        println!("cargo:rerun-if-changed=assets/bilimusic.ico");
        println!("cargo:rerun-if-changed=assets/windows-app.manifest");
        println!("cargo:rerun-if-env-changed=BILIMUSIC_WINDOWS_ZIG");
        if let Some(zig) = std::env::var_os("BILIMUSIC_WINDOWS_ZIG") {
            // Cross builds can use Zig's RC; its COFF linker also accepts a
            // compiled .res directly. Native builds use the Windows SDK.
            let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap())
                .join("bilimusic-win.res");
            let status = std::process::Command::new(zig)
                .args(["rc", "/fo"])
                .arg(&out)
                .arg("windows-app.rc")
                .status()
                .expect("start Zig Windows resource compiler");
            assert!(status.success(), "compile the Windows icon resource");
            println!("cargo:rustc-link-arg-bin=bili-music={}", out.display());
        } else {
            embed_resource::compile_for("windows-app.rc", ["bili-music"], embed_resource::NONE)
                .manifest_required()
                .expect("compile the Windows Explorer and notification-area icon resource");
        }
        return;
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    cc::Build::new()
        .file("src/player.m")
        .file("src/mini_player.m")
        .file("src/menu_bar.m")
        .file("src/floating_lyrics.m")
        .file("src/lyric_blur.m")
        .flag("-fobjc-arc")
        .compile("player");
    for framework in [
        "AVFoundation",
        "Foundation",
        "CoreMedia",
        "CoreImage",
        "MediaPlayer",
        "AppKit",
        "QuartzCore",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
    println!("cargo:rerun-if-changed=src/player.m");
    println!("cargo:rerun-if-changed=src/mini_player.m");
    println!("cargo:rerun-if-changed=src/menu_bar.m");
    println!("cargo:rerun-if-changed=src/floating_lyrics.m");
    println!("cargo:rerun-if-changed=src/lyric_blur.m");
}
