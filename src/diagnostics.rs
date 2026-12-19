use super::*;
use desktop::{small, strong};
use serde::Serialize;

// Deliberate allowlist: this report never accepts dynamic errors, media metadata,
// credentials, paths, device details, time, or identifiers from the application.
#[derive(Serialize)]
struct Snapshot {
    schema_version: u8,
    version: &'static str,
    audio_engine: &'static str,
    playback: &'static str,
    download: &'static str,
    lyrics: &'static str,
    floating_lyrics: bool,
}
impl Snapshot {
    fn new() -> Self {
        Self {
            schema_version: 1,
            version: env!("CARGO_PKG_VERSION"),
            audio_engine: if cfg!(target_os = "macos") {
                "AVPlayer"
            } else {
                "native"
            },
            playback: "未播放",
            download: "空闲",
            lyrics: "无可用歌词",
            floating_lyrics: false,
        }
    }
    fn report(&self) -> String {
        serde_json::to_string_pretty(self).expect("static diagnostic snapshot")
    }
}

impl Music {
    fn diagnostic_snapshot(&self) -> Snapshot {
        let mut s = Snapshot::new();
        s.playback = if self.pending {
            "正在准备音源"
        } else if self.diagnostic_engine == -1 || !self.error.is_empty() {
            "播放异常"
        } else if !self.player.loaded() {
            "未播放"
        } else if self.player.paused {
            "暂停"
        } else {
            match self.diagnostic_engine {
                1 => "正在播放",
                2 => "播放结束",
                _ => "等待媒体",
            }
        };
        s.download = if self.downloading.is_some() {
            "传输中"
        } else if !self.download_queue.is_empty() {
            "等待下载"
        } else if !self.library.suspended_downloads.is_empty() {
            "有已暂停下载"
        } else if !self.failed_downloads.is_empty() {
            "有下载失败"
        } else {
            "空闲"
        };
        s.lyrics = if let Some(track) = self.queue.get(self.index)
            && !self.lyrics_online
            && self
                .library
                .lyrics
                .get(&track.media_key())
                .is_some_and(|lines| !lines.is_empty())
        {
            "本地歌词可用"
        } else if self.captions && !self.lines.is_empty() {
            "B 站字幕可用"
        } else {
            "无可用歌词"
        };
        s.floating_lyrics = self.lyric_panel_open;
        s
    }

    pub(super) fn diagnostic_report(&self) -> String {
        self.diagnostic_snapshot().report()
    }

    pub(super) fn diagnostic_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.diagnostic_open {
            return None;
        }
        let p = self.palette();
        let s = self.diagnostic_snapshot();
        let entries = [
            ("版本", s.version),
            ("音频引擎", s.audio_engine),
            ("播放", s.playback),
            ("下载", s.download),
            ("歌词", s.lyrics),
            (
                "悬浮歌词",
                if s.floating_lyrics {
                    "开启"
                } else {
                    "关闭"
                },
            ),
        ];
        let body = col()
            .gap_3()
            .child(small(
                "仅显示此刻状态。不记录曲名、路径、账号或设备标识。",
                p.muted,
            ))
            .children(entries.into_iter().map(|(name, value)| {
                row()
                    .gap_3()
                    .child(small(name, p.muted).flex_1())
                    .child(strong(value))
            }))
            .child(
                row()
                    .gap_2()
                    .child(
                        button("copy-diagnostic-snapshot", "复制诊断")
                            .bg(rgb(p.raised))
                            .on_click(cx.listener(|m, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    m.diagnostic_report(),
                                ));
                                m.diagnostic_copied = true;
                                cx.notify();
                            })),
                    )
                    .when(self.diagnostic_copied, |d| d.child(small("已复制", p.cyan))),
            );
        Some(self.dialog("诊断记录 · 当前状态", body, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::Snapshot;
    #[test]
    fn diagnostic_json_has_only_redacted_schema_fields() {
        let snapshot: serde_json::Value = serde_json::from_str(&Snapshot::new().report()).unwrap();
        let mut keys: Vec<_> = snapshot
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "audio_engine",
                "download",
                "floating_lyrics",
                "lyrics",
                "playback",
                "schema_version",
                "version"
            ]
        );
        assert_eq!(snapshot["playback"], "未播放");
    }
}
