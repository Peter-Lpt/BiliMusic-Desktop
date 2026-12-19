fn main() {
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
