# BiliMusic GPUI

A native, audio-only Rust/GPUI recreation of BiliMusic Desktop. This standalone source checkout is a local release-preparation candidate, not an official BiliMusic release.

## Build and check on macOS

Requirements: macOS, Apple Command Line Tools, and stable Rust with support for edition 2024. Cargo dependencies are locked. The first build needs access to the Cargo registry unless its packages are already cached.

```sh
cargo build --locked
cargo test --locked
cargo clippy --locked --all-targets
./bundle.sh
codesign --verify --strict "target/BiliMusic GPUI Local.app"
```

Use `--offline` with Cargo when dependencies are available locally. The bundle script produces an ad-hoc signed local app, not a notarized distribution. It uses no nested checkout, inherited product icon, or machine proxy. The bundle generates an original waveform badge, and the native menu-bar icon can reopen the current main or mini window. The default bundle ID is `local.bilimusic.gpui`; you can set `BM_BUNDLE_ID` and `BM_BUNDLE_DIR` when building an isolated review copy. An environment proxy can still be configured externally if needed.

For opt-in native QA on your own Mac (this opens a synthetic fixture window):

```sh
sh scripts/macos-preview-fixture.sh --fixture-view=mini-player
sh scripts/macos-preview-fixture.sh --fixture-view=lyrics
```

Fixtures use generated silent audio, synthetic names and a temporary data directory, without Bilibili sign-in. Ordinary startup uses the application’s local data directory. Startup autoplay defaults off; use `--no-launch-playback` to suppress it for a run.

## Build and check on Windows

Use stable Rust with its Windows MSVC toolchain, the Visual Studio C++ Build Tools, and a Windows SDK. From the project root:

```powershell
cargo build --locked
cargo build --release --locked
```

Both builds include the same Windows icon resource. Run `target\debug\bili-music.exe` to test the development version. See the [Windows verification checklist](docs/WINDOWS.md) for the titlebar, notification area, mini player, and desktop lyrics.

See [architecture](docs/ARCHITECTURE.md), [release checklist and limitations](docs/RELEASE.md), and [attribution and licensing](docs/ATTRIBUTION.md).
