use super::*;
use bili_music::bili::SubtitleLine;

#[derive(Clone, Copy, Default)]
pub(super) enum CaptionUi {
    #[default]
    Idle,
    Loading,
    Unavailable,
    EmptyVersion,
    Error,
    Ready,
}
impl CaptionUi {
    pub(super) fn empty_copy(self) -> (&'static str, &'static str) {
        match self {
            Self::Loading => ("正在加载字幕", "正在读取当前分 P 的 B 站字幕。"),
            Self::Unavailable => (
                "没有可用的 B 站字幕",
                "当前分 P 未提供字幕，可导入本地 LRC。",
            ),
            Self::EmptyVersion => (
                "这个字幕版本没有内容",
                "可选择其他字幕版本，或导入本地 LRC。",
            ),
            Self::Error => ("字幕暂时无法加载", "可以重新读取字幕，或导入本地 LRC。"),
            Self::Idle | Self::Ready => ("暂无歌词", "可查看 B 站字幕版本，或导入本地 LRC。"),
        }
    }
}
pub const FLOAT_COLORS: [(&str, u32, u32); 4] = [
    ("薄荷", 0xb4f3e9, 0x91a6b5),
    ("晴蓝", 0x89d5ff, 0xd4e4ee),
    ("暖金", 0xffe29a, 0xe2ded1),
    ("樱粉", 0xffc2da, 0xddd5e5),
];

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct FloatColors {
    pub sung: u32,
    pub unsung: u32,
}
impl Default for FloatColors {
    fn default() -> Self {
        Self {
            sung: FLOAT_COLORS[0].1,
            unsung: FLOAT_COLORS[0].2,
        }
    }
}
impl FloatColors {
    pub fn valid(self) -> Self {
        let fallback = Self::default();
        Self {
            sung: if self.sung <= 0xffffff {
                self.sung
            } else {
                fallback.sung
            },
            unsung: if self.unsung <= 0xffffff {
                self.unsung
            } else {
                fallback.unsung
            },
        }
    }
}
#[cfg(target_os = "macos")]
pub fn parse_float_color(raw: &str) -> Option<u32> {
    let raw = raw.trim();
    let raw = raw.strip_prefix('#').unwrap_or(raw);
    (raw.len() == 6 && raw.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(raw, 16).ok())
        .flatten()
}

pub(super) struct Edit {
    key: String,
    line: Option<usize>,
    base: Vec<SubtitleLine>,
    pub(super) start: Entity<input::TextInput>,
    pub(super) text: Entity<input::TextInput>,
}

impl Edit {
    pub(super) fn can_remove(&self) -> bool {
        self.line.is_some()
    }
}

pub(super) fn timestamp(ms: u64) -> String {
    format!("{:02}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

pub(super) fn parse_timestamp(raw: &str) -> Option<u64> {
    let (minutes, rest) = raw.trim().split_once(':')?;
    let (seconds, fractional) = rest.split_once('.').unwrap_or((rest, ""));
    if minutes.is_empty() || seconds.is_empty() || !fractional.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let minutes = minutes.parse::<u64>().ok()?;
    let seconds = seconds.parse::<u64>().ok()?;
    if minutes > 1440 || seconds >= 60 || fractional.len() > 3 {
        return None;
    }
    let ms = fractional
        .bytes()
        .enumerate()
        .map(|(i, b)| u64::from(b - b'0') * [100, 10, 1][i])
        .sum::<u64>();
    Some(minutes * 60_000 + seconds * 1000 + ms)
}

pub(super) fn cue_start(ms: u64, offset: i64) -> u64 {
    ms.saturating_add_signed(offset)
}

fn clip_clock(ms: u64, offset: i64) -> Option<u64> {
    ms.checked_add_signed(offset.clamp(-30_000, 30_000).saturating_neg())
}

pub(super) fn active_cue(lines: &[SubtitleLine], ms: u64, offset: i64) -> Option<usize> {
    let adjusted = clip_clock(ms, offset)?;
    let i = lines
        .partition_point(|line| line.time_ms <= adjusted)
        .checked_sub(1)?;
    (adjusted < lines[i].end_time_ms).then_some(i)
}

pub(super) fn nearest_cue(lines: &[SubtitleLine], ms: u64, offset: i64) -> usize {
    clip_clock(ms, offset).map_or(0, |adjusted| {
        lines
            .partition_point(|line| line.time_ms <= adjusted)
            .saturating_sub(1)
    })
}

#[cfg(any(test, target_os = "macos", windows))]
pub(super) fn floating_cue_text(lines: &[SubtitleLine], ms: u64, offset: i64) -> (&str, &str) {
    let active = active_cue(lines, ms, offset);
    let upcoming = active.map(|i| i + 1).unwrap_or_else(|| {
        clip_clock(ms, offset).map_or(0, |t| lines.partition_point(|l| l.time_ms <= t))
    });
    (
        active.map_or("", |i| lines[i].text.as_str()),
        lines.get(upcoming).map_or("", |line| line.text.as_str()),
    )
}

#[cfg(target_os = "macos")]
pub(super) fn verify_floating_surface_fixture() -> bool {
    unsafe { bm_lyrics_panel_fixture_transparency() == 7 }
}

fn apply_edit(
    mut lines: Vec<SubtitleLine>,
    old: Option<usize>,
    new: Option<(u64, String)>,
) -> Vec<SubtitleLine> {
    if let Some(i) = old.filter(|i| *i < lines.len()) {
        lines.remove(i);
    }
    if let Some((time_ms, text)) = new {
        if let Some(existing) = lines.iter_mut().find(|line| line.time_ms == time_ms) {
            existing.text.push_str("  /  ");
            existing.text.push_str(&text);
        } else {
            lines.push(SubtitleLine {
                time_ms,
                end_time_ms: time_ms.saturating_add(5000),
                text,
            });
        }
    }
    lines.sort_by_key(|line| line.time_ms);
    for i in 0..lines.len() {
        let time = lines[i].time_ms;
        lines[i].end_time_ms = lines
            .get(i + 1)
            .map_or_else(|| time.saturating_add(5000), |next| next.time_ms);
    }
    lines
}

impl Music {
    pub(super) fn lyrics_source(&self, track: &Track) -> &[SubtitleLine] {
        if !self.lyrics_online
            && let Some(lines) = self.library.lyrics.get(&track.media_key())
        {
            return lines;
        }
        if self.captions { &self.lines } else { &[] }
    }
    pub(super) fn lyric_offset(&self, track: &Track) -> i64 {
        self.library
            .lyric_offsets
            .get(&track.media_key())
            .copied()
            .unwrap_or(0)
            .clamp(-30_000, 30_000)
    }
    pub(super) fn tweak_lyrics(&mut self, track: &Track, delta: Option<i64>) {
        if track.cid <= 0 {
            self.notice = "请先播放一次，让应用确认具体分 P".into();
            return;
        }
        let offset = delta.map_or(0, |d| {
            self.lyric_offset(track)
                .saturating_add(d)
                .clamp(-30_000, 30_000)
        });
        if offset == 0 {
            self.library.lyric_offsets.remove(&track.media_key());
        } else {
            self.library.lyric_offsets.insert(track.media_key(), offset);
        }
        self.save();
    }
    pub(super) fn begin_lyric_edit(
        &mut self,
        track: &Track,
        line: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if track.cid <= 0 {
            self.notice = "请先播放一次，让应用确认具体分 P".into();
            cx.notify();
            return;
        }
        let base = self.lyrics_source(track).to_vec();
        let item = line.and_then(|i| base.get(i));
        let start = item.map_or_else(
            || timestamp((self.player.seconds.max(self.resume) * 1000.) as u64),
            |item| timestamp(item.time_ms),
        );
        let start = input::field_with_text(cx, "时间，例如 01:15.500", start);
        let text = input::field_with_text(
            cx,
            "输入歌词",
            item.map(|l| l.text.clone()).unwrap_or_default(),
        );
        w.focus(&text.focus_handle(cx));
        self.lyric_edit = Some(Edit {
            key: track.media_key(),
            line,
            base,
            start,
            text,
        });
        self.notice.clear();
        cx.notify();
    }
    pub(super) fn finish_lyric_edit(&mut self, remove: bool, cx: &mut Context<Self>) -> bool {
        let Some(edit) = &self.lyric_edit else {
            return false;
        };
        if !self
            .queue
            .get(self.index)
            .is_some_and(|track| track.media_key() == edit.key)
        {
            self.lyric_edit = None;
            self.notice = "曲目已切换，未修改歌词".into();
            return true;
        }
        let value = if remove {
            None
        } else {
            let raw = edit.start.read(cx).content.as_ref();
            let Some(time) = parse_timestamp(raw) else {
                self.notice = "时间格式：分:秒.毫秒，例如 01:15.500".into();
                return false;
            };
            let text = edit.text.read(cx).content.trim().to_string();
            if text.is_empty() || text.chars().count() > 500 {
                self.notice = "歌词需要 1 到 500 个字符".into();
                return false;
            }
            Some((time, text))
        };
        let edit = self.lyric_edit.take().expect("open edit");
        self.library
            .lyrics
            .insert(edit.key, apply_edit(edit.base, edit.line, value));
        self.lyrics_online = false;
        self.notice = "本地歌词已保存".into();
        self.lyric_source_note = self.notice.clone();
        self.save();
        true
    }
    pub(super) fn floating_lyrics(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        {
            self.set_floating_lyrics(!visible(), cx);
        }
        #[cfg(windows)]
        self.set_floating_lyrics(!windows_lyrics::enabled(), cx);
        #[cfg(not(any(target_os = "macos", windows)))]
        let _ = cx;
    }
    #[cfg(target_os = "macos")]
    pub(super) fn set_floating_lyrics(&mut self, open: bool, cx: &mut Context<Self>) {
        unsafe { bm_lyrics_panel(i32::from(open)) };
        if open {
            self.apply_floating_colors();
        }
        self.lyric_panel_open = open;
        self.lyric_panel_locked = false;
        if open
            && self
                .queue
                .get(self.index)
                .is_some_and(|track| !self.library.lyrics.contains_key(&track.media_key()))
            && !self.captions
        {
            self.captions = true;
            self.load_captions();
        }
        if self.lyric_panel_open != self.library.floating_lyrics_enabled {
            self.library.floating_lyrics_enabled = self.lyric_panel_open;
            self.save();
        }
        self.update_lyric_panel(cx);
        cx.notify();
    }
    #[cfg(windows)]
    pub(super) fn set_floating_lyrics(&mut self, open: bool, cx: &mut Context<Self>) {
        if let Err(error) = windows_lyrics::enable(open) {
            self.notice = format!("无法开启悬浮歌词：{error}");
            cx.notify();
            return;
        }
        self.lyric_panel_open = open;
        if open
            && self
                .queue
                .get(self.index)
                .is_some_and(|track| !self.library.lyrics.contains_key(&track.media_key()))
            && !self.captions
        {
            self.captions = true;
            self.load_captions();
        }
        if self.library.floating_lyrics_enabled != open {
            self.library.floating_lyrics_enabled = open;
            self.save();
        }
        self.update_lyric_panel(cx);
        cx.notify();
    }

    #[cfg(target_os = "macos")]
    fn apply_floating_colors(&self) {
        let colors = self.library.floating_colors.valid();
        unsafe { bm_lyrics_panel_colors(colors.sung, colors.unsung) };
    }
    #[cfg(target_os = "macos")]
    pub(super) fn set_floating_colors(&mut self, colors: FloatColors, cx: &mut Context<Self>) {
        self.library.floating_colors = colors.valid();
        self.floating_color_edit = None;
        self.floating_color_error.clear();
        self.apply_floating_colors();
        self.save();
        cx.notify();
    }
    #[cfg(target_os = "macos")]
    pub(super) fn verify_floating_colors_fixture(&self) -> bool {
        let colors = self.library.floating_colors.valid();
        unsafe { bm_lyrics_panel_fixture_colors(colors.sung, colors.unsung) == 1 }
    }
    pub(super) fn lock_lyric_panel(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        if visible() {
            self.lyric_panel_locked = !self.lyric_panel_locked;
            unsafe { bm_lyrics_panel(if self.lyric_panel_locked { 2 } else { 3 }) };
            cx.notify();
        }
        #[cfg(not(target_os = "macos"))]
        let _ = cx;
    }
    pub(super) fn update_lyric_panel(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        {
            if let Some(previous) = &mut self.lyric_panel_diagnostics {
                let flags = unsafe { bm_lyrics_panel_flags() };
                if *previous != flags {
                    *previous = flags;
                    eprintln!(
                        "fixture native lyrics: visible={} floating={} nonactivating={} ignores_mouse={} not_key={} all_spaces={}",
                        flags & 1 != 0,
                        flags & 2 != 0,
                        flags & 4 != 0,
                        flags & 8 != 0,
                        flags & 16 != 0,
                        flags & 32 != 0
                    );
                }
            }
            if !visible() {
                if self.lyric_panel_open {
                    self.lyric_panel_open = false;
                    self.lyric_panel_locked = false;
                    self.library.floating_lyrics_enabled = false;
                    self.save();
                    cx.notify();
                }
                return;
            }
            let locked = unsafe { bm_lyrics_panel_locked() != 0 };
            if locked != self.lyric_panel_locked {
                self.lyric_panel_locked = locked;
                cx.notify();
            }
            let actions = unsafe { bm_lyrics_panel_take_actions() };
            if actions & 1 != 0 {
                self.step(false);
            }
            if actions & 4 != 0 {
                self.step(true);
            }
            if actions & 2 != 0 {
                self.toggle_play();
            }
            if actions != 0 {
                cx.notify();
            }
            unsafe { bm_lyrics_panel_playing(i32::from(self.active())) };
            let (current, next) = if let Some(track) = self.queue.get(self.index) {
                let lines = self.lyrics_source(track);
                let offset = self.lyric_offset(track);
                let ms = (self.player.seconds.max(self.resume) * 1000.) as u64;
                floating_cue_text(lines, ms, offset)
            } else {
                ("", "")
            };
            let current = std::ffi::CString::new(current.replace('\0', "")).expect("nul filtered");
            let next = std::ffi::CString::new(next.replace('\0', "")).expect("nul filtered");
            unsafe { bm_lyrics_panel_text(current.as_ptr(), next.as_ptr()) };
        }
        #[cfg(windows)]
        {
            let open = windows_lyrics::enabled();
            if self.lyric_panel_open != open {
                self.lyric_panel_open = open;
                if self.library.floating_lyrics_enabled != open {
                    self.library.floating_lyrics_enabled = open;
                    self.save();
                }
                cx.notify();
            }
            if !open {
                return;
            }
            let actions = windows_lyrics::take_actions();
            if actions & windows_lyrics::PREVIOUS != 0 {
                self.step(false);
            }
            if actions & windows_lyrics::NEXT != 0 {
                self.step(true);
            }
            if actions & windows_lyrics::PLAY_PAUSE != 0 {
                self.toggle_play();
            }
            if actions != 0 {
                cx.notify();
            }
            let (current, following) = self.queue.get(self.index).map_or(("", ""), |track| {
                let ms = (self.player.seconds.max(self.resume) * 1000.) as u64;
                floating_cue_text(self.lyrics_source(track), ms, self.lyric_offset(track))
            });
            let colors = self.library.floating_colors.valid();
            windows_lyrics::update(
                current,
                following,
                self.active(),
                colors.sung,
                colors.unsung,
            );
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        let _ = cx;
    }
}

pub(super) fn reduce_motion() -> bool {
    #[cfg(target_os = "macos")]
    {
        unsafe { bm_lyrics_reduce_motion() != 0 }
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[cfg(target_os = "macos")]
fn visible() -> bool {
    unsafe { bm_lyrics_panel_visible() != 0 }
}
#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn bm_lyrics_panel(action: i32);
    fn bm_lyrics_panel_colors(sung: u32, unsung: u32);
    fn bm_lyrics_panel_fixture_colors(sung: u32, unsung: u32) -> i32;
    fn bm_lyrics_panel_visible() -> i32;
    fn bm_lyrics_panel_locked() -> i32;
    fn bm_lyrics_panel_take_actions() -> u32;
    fn bm_lyrics_panel_playing(playing: i32);
    fn bm_lyrics_panel_flags() -> i32;
    fn bm_lyrics_panel_fixture_transparency() -> i32;
    fn bm_lyrics_reduce_motion() -> i32;
    fn bm_lyrics_panel_text(current: *const std::ffi::c_char, next: *const std::ffi::c_char);
}

#[cfg(test)]
mod tests {
    use super::{SubtitleLine, active_cue, apply_edit, cue_start, parse_timestamp, timestamp};
    #[test]
    fn lyric_clock_respects_signed_offset_and_gaps() {
        let lines = vec![
            SubtitleLine {
                time_ms: 0,
                end_time_ms: 100,
                text: "a".into(),
            },
            SubtitleLine {
                time_ms: 200,
                end_time_ms: 400,
                text: "b".into(),
            },
        ];
        assert_eq!(active_cue(&lines, 49, 50), None);
        assert_eq!(active_cue(&lines, 59, 50), Some(0));
        assert_eq!(active_cue(&lines, 160, 50), None);
        assert_eq!(active_cue(&lines, 150, -50), Some(1));
        assert_eq!(cue_start(500, -600), 0);
        assert_eq!(parse_timestamp(&timestamp(90_507)), Some(90_507));
        assert_eq!(parse_timestamp("1:61.500"), None);
    }
    #[test]
    fn edit_sorts_updates_boundaries_and_preserves_same_time_translation() {
        let lines = apply_edit(vec![], None, Some((1400, "a".into())));
        let lines = apply_edit(lines, None, Some((900, "b".into())));
        let lines = apply_edit(lines, None, Some((900, "c".into())));
        assert_eq!(lines[0].text, "b  /  c");
        assert_eq!(lines[0].end_time_ms, 1400);
        assert_eq!(apply_edit(lines, Some(0), None)[0].text, "a");
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct LineFocus {
    pub blur: f32,
    pub opacity: f32,
    pub scale: f32,
}

pub(super) fn line_focus(index: usize, active: Option<usize>) -> LineFocus {
    let Some(active) = active else {
        return LineFocus {
            blur: 0.,
            opacity: 0.88,
            scale: 1.,
        };
    };
    let distance = index.abs_diff(active);
    if distance == 0 {
        return LineFocus {
            blur: 0.,
            opacity: 1.,
            scale: 1.018,
        };
    }
    let blur = [0., 0.75, 1.65, 2.55, 3.45];
    let opacity = [1., 0.54, 0.37, 0.25, 0.17];
    let sizes = [1.018, 0.965, 0.92, 0.87, 0.83];
    let bucket = distance.min(4);
    LineFocus {
        blur: if distance <= 8 { blur[bucket] } else { 0. },
        opacity: opacity[bucket] * if index < active { 0.86 } else { 1. },
        scale: sizes[bucket],
    }
}

#[cfg(target_os = "macos")]
#[derive(Default)]
pub(super) struct BlurCache {
    entries: std::collections::VecDeque<(BlurKey, Option<Arc<RenderImage>>)>,
}

#[cfg(target_os = "macos")]
#[derive(PartialEq)]
struct BlurKey {
    text: String,
    width: i32,
    height: i32,
    scale: i32,
    size: i32,
    color: u32,
    blur: u32,
}

#[cfg(target_os = "macos")]
impl BlurCache {
    pub(super) fn image(
        &mut self,
        text: &str,
        width: i32,
        font: f32,
        color: u32,
        blur: f32,
        w: &mut Window,
    ) -> Option<(Arc<RenderImage>, f32, f32)> {
        if blur <= 0. || !(50..=1300).contains(&width) || text.len() > 1500 {
            return None;
        }
        let size = font.round() as i32;
        let height = (size as f32 * 1.42).ceil() as i32 + 12;
        let scale = if w.scale_factor() >= 1.5 { 2 } else { 1 };
        let key = BlurKey {
            text: text.into(),
            width,
            height,
            scale,
            size,
            color,
            blur: blur.to_bits(),
        };
        let entry = if let Some(index) = self.entries.iter().position(|item| item.0 == key) {
            self.entries.remove(index).expect("located cached lyric")
        } else {
            let image = raster_lyric(&key);
            if std::env::var_os("BM_ISOLATED_FIXTURE").is_some() {
                eprintln!(
                    "fixture focus strip: radius={blur:.2} rendered={}",
                    image.is_some()
                );
            }
            (key, image)
        };
        let result = entry
            .1
            .clone()
            .map(|image| (image, width as f32, height as f32));
        self.entries.push_back(entry);
        if self.entries.len() > 48
            && let Some((_, Some(old))) = self.entries.pop_front()
        {
            let _ = w.drop_image(old);
        }
        result
    }
}

#[cfg(target_os = "macos")]
fn raster_lyric(key: &BlurKey) -> Option<Arc<RenderImage>> {
    let text = std::ffi::CString::new(key.text.as_str()).ok()?;
    let width = key.width * key.scale;
    let height = key.height * key.scale;
    let mut mask = vec![0; (width * height) as usize];
    // AppKit rasterization and the image cache are called only on the UI thread.
    let drawn = unsafe {
        bm_lyric_blur_alpha(
            text.as_ptr(),
            width,
            height,
            key.scale,
            key.size,
            f32::from_bits(key.blur),
            mask.as_mut_ptr(),
        )
    };
    if drawn == 0 || !mask.iter().any(|alpha| *alpha != 0) {
        return None;
    }
    let [_, red, green, blue] = key.color.to_be_bytes();
    let bgra: Vec<_> = mask
        .into_iter()
        .flat_map(|alpha| [blue, green, red, alpha])
        .collect();
    let image = image::RgbaImage::from_raw(width as u32, height as u32, bgra)?;
    Some(Arc::new(RenderImage::new([image::Frame::new(image)])))
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn bm_lyric_blur_alpha(
        text: *const std::ffi::c_char,
        width: i32,
        height: i32,
        scale: i32,
        size: i32,
        blur: f32,
        output: *mut u8,
    ) -> i32;
}

#[cfg(test)]
mod focus_tests {
    #[cfg(target_os = "macos")]
    use super::bm_lyric_blur_alpha;
    use super::{LineFocus, SubtitleLine, floating_cue_text, line_focus};

    #[test]
    fn lyric_focus_retains_source_depth_curve() {
        assert_eq!(
            line_focus(10, Some(10)),
            LineFocus {
                blur: 0.,
                opacity: 1.,
                scale: 1.018,
            }
        );
        assert_eq!(
            line_focus(11, Some(10)),
            LineFocus {
                blur: 0.75,
                opacity: 0.54,
                scale: 0.965,
            }
        );
        assert!(line_focus(9, Some(10)).opacity < line_focus(11, Some(10)).opacity);
        assert_eq!(line_focus(12, Some(10)).blur, 1.65);
        assert_eq!(line_focus(15, Some(10)).blur, 3.45);
        assert_eq!(line_focus(19, Some(10)).blur, 0.);
        assert_eq!(
            line_focus(12, None),
            LineFocus {
                blur: 0.,
                opacity: 0.88,
                scale: 1.,
            }
        );
    }

    #[test]
    fn focus_size_decreases_outward_in_both_directions() {
        let sizes: Vec<_> = (0..=4)
            .map(|gap| line_focus(10 + gap, Some(10)).scale)
            .collect();
        assert!(sizes.windows(2).all(|window| window[0] > window[1]));
        assert!((1..=4).all(|gap| line_focus(10 - gap, Some(10)).scale == sizes[gap]));
    }

    #[test]
    fn floating_gaps_and_empty_sources_never_substitute_track_title() {
        let lines = [
            SubtitleLine {
                time_ms: 100,
                end_time_ms: 250,
                text: "第一句".into(),
            },
            SubtitleLine {
                time_ms: 500,
                end_time_ms: 650,
                text: "第二句".into(),
            },
        ];
        assert_eq!(floating_cue_text(&[], 0, 0), ("", ""));
        assert_eq!(floating_cue_text(&lines, 0, 0), ("", "第一句"));
        assert_eq!(floating_cue_text(&lines, 120, 0), ("第一句", "第二句"));
        assert_eq!(floating_cue_text(&lines, 300, 0), ("", "第二句"));
        assert_eq!(floating_cue_text(&lines, 750, 0), ("", ""));
        assert_eq!(floating_cue_text(&lines, 570, 100), ("", "第二句"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn native_blur_spreads_glyph_coverage() {
        fn mask(radius: f32) -> Vec<u8> {
            let line = std::ffi::CString::new("歌词 焦点").unwrap();
            let mut out = vec![0; 320 * 128];
            let result = unsafe {
                bm_lyric_blur_alpha(line.as_ptr(), 320, 128, 2, 26, radius, out.as_mut_ptr())
            };
            assert_eq!(result, 1);
            out
        }
        let sharp = mask(0.);
        let soft = mask(3.45);
        assert!(sharp.iter().any(|a| *a > 240));
        assert!(
            soft.iter().filter(|a| **a > 10).count() > sharp.iter().filter(|a| **a > 10).count()
        );
        assert!(soft.iter().max() < sharp.iter().max());
    }
}

#[cfg(all(test, target_os = "macos"))]
mod floating_color_tests {
    use super::{FloatColors, parse_float_color};
    #[test]
    fn floating_colors_validate_hex_and_preserve_valid_saved_components() {
        assert_eq!(parse_float_color(" #89D5FF "), Some(0x89d5ff));
        assert_eq!(parse_float_color("000000"), Some(0));
        for bad in ["xyzxyz", "fff", "#12345678", "+12345", "###FFF"] {
            assert_eq!(parse_float_color(bad), None);
        }
        let value: FloatColors = serde_json::from_str(r#"{"sung":16777216,"unsung":123}"#).unwrap();
        assert_eq!(value.valid().sung, 0xb4f3e9);
        assert_eq!(value.valid().unsung, 123);
    }
}
