# Architecture

- `src/main.rs`: GPUI application, shared state, async event loop and playback requests.
- `src/desktop.rs`, `src/controls.rs`, `src/context_menu.rs`: main window, settings, collection actions and menus.
- `src/player.rs` / `src/player.m`: one AVPlayer-backed engine. The AppKit mini and desktop lyric panels share that engine via the GPUI model; they are not second audio players.
- `src/provider/`, `src/domain/`: Bilibili metadata and narrow shared data policies.
- `src/music.rs`, `src/download_library.rs`, `src/resumable.rs`, `src/stream.rs`: local metadata, offline audio, resumable transfers and a loopback media relay.
- `src/lyrics.rs`, `src/playback_detail.rs`, `src/diagnostics.rs`: lyrics, track details and the redacted current-state report.

Bilibili QR sign-in is optional. The production Mac implementation uses Keychain for session credentials; portable source contains no credentials, queue, playback history or cached music. The diagnostic snapshot does not send data or include track/account IDs.
