# Release checklist and limitations

This checkout is a local staging candidate. Do not publish it until licensing and redistribution rights in [ATTRIBUTION.md](ATTRIBUTION.md) are resolved. The bundle is ad-hoc signed only, uses the standalone waveform badge generated from Core Graphics vector geometry, and has not been notarized. Review compatibility, naming, privacy, dependencies, and distribution policy separately.

macOS is the tested target. There is no video UI. The native mini player, lyrics, and downloads use the same shared playback state. Linked Bilibili folders pull read-only (on opening stale links or from the Sync button); remote writes and cross-device synchronization are not promised. Lyrics versions and chapters appear only when a real source offers them. Diagnostics are a current-state snapshot, not a telemetry or event-history service. Some upstream features and styling are not implemented.

Offline Rust tests and synthetic fixtures exercise core behavior. Credentialed endpoints and actual network playback depend on current Bilibili authorization and availability; do not treat the offline checks as a service guarantee.
