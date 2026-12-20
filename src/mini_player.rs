use super::*;
use std::{
    ffi::{CString, c_char},
    hash::{DefaultHasher, Hash, Hasher},
};

#[derive(Default)]
pub(super) struct MiniState {
    queue: Option<u64>,
    artwork: Option<u64>,
    fixture: usize,
    fixture_zero_polls: u8,
    status_fixture: u8,
    status_info: Option<(String, bool, bool, bool)>,
    seek_preview: Option<(u64, f64)>,
}

fn text(value: &str) -> CString {
    CString::new(value.replace('\0', "")).expect("filtered terminal nul")
}

pub(super) fn register_main_window(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::AppKit(handle) = handle.as_raw()
    {
        unsafe { bm_mini_register_main(handle.ns_view.as_ptr()) };
    }
}
fn with_native_view(window: &Window, action: unsafe extern "C" fn(*mut std::ffi::c_void)) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::AppKit(handle) = handle.as_raw()
    {
        unsafe { action(handle.ns_view.as_ptr()) };
    }
}

pub(super) fn drag_main_titlebar(window: &Window) {
    with_native_view(window, bm_main_titlebar_drag);
}

pub(super) fn report_titlebar_fixture(window: &Window) {
    with_native_view(window, bm_main_titlebar_fixture);
}

pub(super) fn report_immersive_fixture_window(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::AppKit(handle) = handle.as_raw()
    {
        unsafe { bm_immersive_fixture_window(handle.ns_view.as_ptr()) };
    }
}
pub(super) fn check_system_icons_fixture() {
    assert_eq!(
        unsafe { bm_system_icons_fixture() },
        1,
        "system icons and menu mode checks"
    );
}
pub(super) fn reopen_main_window() {
    unsafe { bm_mini_reopen_main() };
}

impl Music {
    pub(super) fn take_menu_bar_commands(&mut self, cx: &mut Context<Self>) -> bool {
        loop {
            match unsafe { bm_music_status_take() } {
                0 => return false,
                1 if self.queue.len() > 1 => self.step(false),
                2 if !self.queue.is_empty() => self.toggle_play(),
                3 if self.queue.len() > 1 => self.step(true),
                4 => {
                    self.save();
                    if account::fixture_view().as_deref() == Some("menu-bar-playback") {
                        assert_eq!(self.mini_state.status_fixture, 5);
                        eprintln!("fixture menu bar: native_quit=true checkpoint_saved=true");
                    }
                    cx.quit();
                    return true;
                }
                _ => continue,
            }
            cx.notify();
        }
    }

    pub(super) fn update_menu_bar(&mut self) {
        let track = self.queue.get(self.index);
        let label = track.map_or_else(String::new, |track| {
            status_label(&track.title, &track.artist)
        });
        let state = (label, track.is_some(), self.queue.len() > 1, self.active());
        if self.mini_state.status_info.as_ref() != Some(&state) {
            let (label, ready, step, active) = &state;
            unsafe { bm_music_status_update(text(label).as_ptr(), *ready as i32, *step as i32, *active as i32) };
            self.mini_state.status_info = Some(state);
        }
        if account::fixture_view().as_deref() == Some("menu-bar-playback") {
            let stage = self.mini_state.status_fixture;
            if let Some((command, expected, playing)) = match stage {
                0 if !self.pending && !self.player.loaded() => Some((2, "离线验收曲目", false)),
                1 if self.player.loaded() && self.active() => Some((2, "离线验收曲目", true)),
                2 if self.player.loaded() && self.player.paused => Some((3, "离线验收曲目", false)),
                3 if self.player.loaded() && !self.pending && self.index == 1 =>
                    Some((1, "待移除离线曲目", self.active())),
                4 if self.player.loaded() && !self.pending && self.index == 0 =>
                    Some((4, "离线验收曲目", self.active())),
                _ => None,
            } {
                let expected = text(expected);
                assert_eq!(unsafe { bm_music_status_fixture_choose(command, expected.as_ptr(), playing as i32) },
                    1, "native menu item stage {stage}");
                self.mini_state.status_fixture += 1;
                eprintln!("fixture menu bar: action={command} stage={stage}");
            }
        }
    }

    pub(super) fn toggle_mini_player(&mut self, cx: &mut Context<Self>) {
        unsafe { bm_mini_toggle() };
        self.mini_state.queue = None;
        self.mini_state.artwork = None;
        self.update_mini_player(cx);
        cx.notify();
    }

    fn mini_seek(&mut self, ratio: f64) {
        if !(0.0..=1.0).contains(&ratio) {
            return;
        }
        if self.player.loaded() && self.player.duration > 0. {
            let seconds = self.player.duration * ratio;
            self.player.mini_seek_exact(seconds);
            self.mini_state.seek_preview = Some((self.play_id, seconds));
            self.player.seconds = seconds;
            self.resume = 0.;
            self.resume_hold = None;
            self.explicit_resume = false;
            self.player.release_start_hold();
            self.save();
        } else if let Some(track) = self.queue.get(self.index) {
            self.resume = track.seconds as f64 * ratio;
            self.explicit_resume = true;
        }
    }

    pub(super) fn update_mini_player(&mut self, cx: &mut Context<Self>) {
        if unsafe { bm_mini_visible() } == 0 {
            if account::fixture_view().as_deref() == Some("mini-player")
                && matches!(self.mini_state.fixture, 6 | 7 | 13)
            {
                self.poll_mini_fixture();
            }
            return;
        }

        let tuple = unsafe {
            (
                bm_mini_take_command(),
                bm_mini_take_queue(),
                bm_mini_take_seek(),
                bm_mini_take_volume(),
            )
        };
        let (command, queued, seek, volume) = tuple;
        match command {
            1 => self.step(false),
            2 => self.toggle_play(),
            4 => self.step(true),
            32 => self.floating_lyrics(cx),
            8 => {
                if let Some(t) = self.queue.get(self.index).cloned() {
                    self.like(t);
                }
            }
            _ => {}
        }
        if let Ok(i) = usize::try_from(queued)
            && i != self.index
        {
            self.play(i);
        }
        if (0.0..=1.0).contains(&volume) {
            self.player.volume(volume as f32);
            self.save();
        }
        if seek >= 0. {
            self.mini_seek(seek);
        }
        if command != 0 || queued >= 0 || seek >= 0. || volume >= 0. {
            cx.notify();
        }

        if self
            .mini_state
            .seek_preview
            .is_some_and(|(id, _)| id != self.play_id || !self.player.mini_seek_pending())
        {
            self.mini_state.seek_preview = None;
        }
        let now = self.mini_state.seek_preview.map_or_else(
            || self.player.seconds.max(self.resume),
            |(_, target)| target,
        );
        let track = self.queue.get(self.index);
        let (title, artist, lyric, cover_id, art, total, liked) = if let Some(t) = track {
            let lines = self.lyrics_source(t);
            let line = lyrics::active_cue(lines, (now * 1000.) as u64, self.lyric_offset(t))
                .map(|i| lines[i].text.as_str())
                .unwrap_or_default();
            let art = self.covers.get(&t.cover);
            (
                t.title.as_str(),
                t.artist.as_str(),
                line,
                art.map_or(0, |a| a.id()),
                art,
                t.seconds as f64,
                self.library.likes.iter().any(|f| f.same(t)),
            )
        } else {
            ("BiliMusic", "选择歌曲后播放", "", 0, None, 0., false)
        };
        let (title, artist, lyric) = (text(title), text(artist), text(lyric));
        let total = if self.player.duration > 0. {
            self.player.duration
        } else {
            total
        };
        let progress = (now / total.max(1.)).clamp(0., 1.);
        unsafe {
            bm_mini_state(
                title.as_ptr(),
                artist.as_ptr(),
                lyric.as_ptr(),
                i32::from(track.is_some()),
                i32::from(self.active()),
                i32::from(liked),
                i32::from(self.theme_index_for_mini()),
                i32::from(self.lyric_panel_open),
                progress,
                f64::from(self.player.volume),
            );
        }
        if self.mini_state.artwork != Some(cover_id) {
            let ar = art.map_or(&[][..], |v| v.bytes.as_slice());
            unsafe { bm_mini_art(ar.as_ptr(), ar.len()) };
            self.mini_state.artwork = Some(cover_id);
        }

        let mut h = DefaultHasher::new();
        self.index.hash(&mut h);
        for t in &self.queue {
            t.bv.hash(&mut h);
            t.cid.hash(&mut h);
            t.title.hash(&mut h);
            t.seconds.hash(&mut h);
        }
        let q = h.finish();
        if self.mini_state.queue != Some(q) {
            unsafe { bm_mini_queue_clear() };
            for (i, t) in self.queue.iter().enumerate() {
                let label = text(&t.title);
                let duration = text(&if t.seconds > 0 {
                    time(t.seconds)
                } else {
                    "—".into()
                });
                if let Ok(index) = i32::try_from(i) {
                    unsafe {
                        bm_mini_queue_item(
                            label.as_ptr(),
                            duration.as_ptr(),
                            index,
                            i32::from(i == self.index),
                        )
                    };
                }
            }
            unsafe { bm_mini_queue_finish() };
            self.mini_state.queue = Some(q);
        }
        if account::fixture_view().as_deref() == Some("mini-player") {
            self.poll_mini_fixture();
        }
    }

    fn poll_mini_fixture(&mut self) {
        let stage = self.mini_state.fixture;
        let ready = match stage {
            0 => self.player.loaded() && self.player.seconds > 0.35,
            1 => self.player.paused && self.index == 0,
            2 => self.index == 1 && self.player.loaded(),
            3 => self.index == 0 && self.player.loaded() && self.player.duration > 0.,
            4 => {
                self.player.seconds > 8.
                    && (self.player.volume - 0.27).abs() < 0.001
                    && self.queue.get(self.index).is_some_and(|track| {
                        self.library.likes.iter().any(|liked| liked.same(track))
                    })
            }
            5..=13 => self.index == 1 && self.player.loaded(),
            14 => {
                self.index == 1
                    && self.player.loaded()
                    && !self.player.paused
                    && self.player.seconds > 0.15
            }
            15 => {
                self.player.paused
                    && !self.player.mini_seek_pending()
                    && self.player.seconds <= 0.015
                    && self.resume == 0.
                    && (self.player.volume - 0.27).abs() < 0.001
            }
            _ => false,
        };
        if !ready {
            return;
        }
        if stage == 15 {
            self.mini_state.fixture_zero_polls += 1;
            if self.mini_state.fixture_zero_polls < 2 {
                return;
            }
        }
        if stage == 7
            && let (Some(first), Some(current)) = (self.queue.first(), self.queue.get(self.index))
            && let Some(lines) = self.library.lyrics.get(&first.media_key()).cloned()
        {
            self.library.lyrics.insert(current.media_key(), lines);
        }
        let before = (
            self.index,
            self.play_id,
            self.player.seconds,
            self.player.paused,
        );
        assert_eq!(
            unsafe { bm_mini_fixture_probe(stage as i32) },
            1,
            "native mini stage {stage}"
        );
        if stage >= 5 {
            assert_eq!(
                before,
                (
                    self.index,
                    self.play_id,
                    self.player.seconds,
                    self.player.paused
                )
            );
        }
        self.mini_state.fixture += 1;
        if stage == 15 {
            eprintln!(
                "fixture mini player: pinned=true same_audio=true pause=true next=true previous=true seek=true volume=true liked=true close=true expanded=true queue_select=true collapsed=true main_hidden=true main_restored=true x_hidden=true activation_recovered=true floating_button=true cover_inline_only=true desktop_close_synced=true real_min_max_drag=true actual_paused_zero_seek=true zero_confirmed_polls=2 master_unchanged=true"
            );
        }
    }
}

fn status_label(title: &str, artist: &str) -> String {
    let combined = if artist.trim().is_empty() {
        title.to_owned()
    } else {
        format!("{title} · {artist}")
    };
    let line = combined.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = line.chars().filter(|&c| c != '\0');
    let mut width = 0;
    let mut label = String::new();
    for c in chars.by_ref() {
        let cell = if c.is_ascii() { 1 } else { 2 };
        if width + cell > 36 {
            label.push('…');
            break;
        }
        label.push(c);
        width += cell;
    }
    label
}

#[cfg(test)]
mod status_tests {
    use super::status_label;
    #[test]
    fn menu_bar_labels_are_single_line_and_bounded() {
        assert_eq!(status_label("歌\n曲", "歌手"), "歌 曲 · 歌手");
        assert_eq!(status_label(&"歌".repeat(24), ""), format!("{}…", "歌".repeat(18)));
        assert_eq!(status_label("Title", ""), "Title");
    }
}

unsafe extern "C" {
    fn bm_music_status_update(label: *const c_char, enabled: i32, step: i32, active: i32);
    fn bm_music_status_take() -> i32;
    fn bm_music_status_fixture_choose(command: i32, title: *const c_char, active: i32) -> i32;
    fn bm_mini_toggle();
    fn bm_mini_register_main(view: *mut std::ffi::c_void);
    fn bm_main_titlebar_drag(view: *mut std::ffi::c_void);
    fn bm_main_titlebar_fixture(view: *mut std::ffi::c_void);
    fn bm_mini_reopen_main();
    fn bm_system_icons_fixture() -> i32;
    fn bm_immersive_fixture_window(view: *mut std::ffi::c_void);
    fn bm_mini_visible() -> i32;
    fn bm_mini_take_command() -> u32;
    fn bm_mini_take_queue() -> i32;
    fn bm_mini_take_seek() -> f64;
    fn bm_mini_take_volume() -> f64;
    fn bm_mini_queue_clear();
    fn bm_mini_queue_item(title: *const c_char, duration: *const c_char, index: i32, current: i32);
    fn bm_mini_queue_finish();
    fn bm_mini_state(
        title: *const c_char,
        artist: *const c_char,
        lyric: *const c_char,
        ready: i32,
        active: i32,
        favorite: i32,
        light: i32,
        floating_lyrics: i32,
        progress: f64,
        loudness: f64,
    );
    fn bm_mini_art(bytes: *const u8, length: usize);
    fn bm_mini_fixture_probe(stage: i32) -> i32;
}
