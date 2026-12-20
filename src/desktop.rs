use super::*;

const HOME: usize = 8;
const SETTINGS: usize = 9;
pub(super) const DETAIL: usize = 10;
const CORAL: u32 = 0xff755c;
const AQUA: u32 = 0x50d7e6;

#[derive(Clone, Copy)]
pub struct Palette {
    bg: u32,
    side: u32,
    pub(super) panel: u32,
    pub raised: u32,
    pub(super) line: u32,
    pub(super) ink: u32,
    pub(super) muted: u32,
    pub cyan: u32,
    pub(super) accent: u32,
    hero: u32,
}
fn gradient(a: u32, b: u32) -> Background {
    linear_gradient(
        118.,
        linear_color_stop(rgb(a), 0.),
        linear_color_stop(rgb(b), 1.),
    )
}
pub(super) fn icon(name: &'static str, side: f32, color: u32) -> Svg {
    svg()
        .path(name)
        .size(px(side))
        .flex_none()
        .text_color(rgb(color))
}
pub(super) fn tool(id: impl Into<ElementId>, name: &'static str, color: u32) -> Stateful<Div> {
    row()
        .id(id)
        .justify_center()
        .cursor_pointer()
        .size(px(32.))
        .flex_none()
        .rounded_lg()
        .hover(|s| s.bg(rgba(0x899db824)))
        .child(icon(name, 17., color))
}
pub(super) fn strong(text: impl Into<SharedString>) -> Div {
    div()
        .truncate()
        .font_weight(FontWeight::BOLD)
        .child(text.into())
}
pub(super) fn small(text: impl Into<SharedString>, color: u32) -> Div {
    label(text).text_size(px(11.)).text_color(rgb(color))
}
fn song_divider<E: Styled>(element: E, visible: bool, color: u32) -> E {
    if visible {
        element.border_t_1().border_color(rgb(color))
    } else {
        element
    }
}

fn eyebrow(text: &str, color: u32) -> Div {
    strong(
        text.chars()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join(" "),
    )
    .text_size(px(10.))
    .text_color(rgb(color))
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LyricsPanel {
    Sources,
    Timing,
    Sleep,
    Speed,
    Quality,
}

impl Music {
    pub(super) fn visual_fixture_frame(w: &Window, view: &'static str) {
        if account::fixture_view().as_deref() == Some(view) {
            static DRAWN: std::sync::Once = std::sync::Once::new();
            DRAWN.call_once(|| {
                w.on_next_frame(move |w, _| {
                    eprintln!(
                        "fixture GPUI frame: {view} {}x{}",
                        f32::from(w.viewport_size().width),
                        f32::from(w.viewport_size().height)
                    );
                });
            });
        }
    }
    pub(super) fn fixture_settings(&mut self) {
        self.go(SETTINGS);
        self.settings_expanded = [true; 8];
    }
    pub(super) fn fixture_list_divider(&mut self, cx: &mut Context<Self>) {
        let initial = self.library.list_dividers;
        self.go(3);
        let check = |m: &mut Self, cx: &mut Context<Self>, expected| {
            let mut header = m.header(true);
            let mut track = m.track_row(0, true, cx);
            assert_eq!(header.style().border_widths.top.is_some(), expected);
            assert_eq!(track.style().border_widths.top.is_some(), expected);
        };
        check(self, cx, initial);
        if std::env::var_os("BM_FIXTURE_TOGGLE_DIVIDER").is_some() {
            self.set_list_divider(!initial, cx);
            check(self, cx, !initial);
        }
        eprintln!(
            "fixture list divider: initial={} header={} track={}",
            initial, self.library.list_dividers, self.library.list_dividers
        );
    }

    fn set_list_divider(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.library.list_dividers != visible {
            self.library.list_dividers = visible;
            self.save();
            cx.notify();
        }
    }
    pub(super) fn fixture_lyrics(&mut self, cx: &mut Context<Self>) {
        self.go(DETAIL);
        self.play(self.index);
        self.floating_lyrics(cx);
    }
    #[cfg(target_os = "macos")]
    pub(super) fn fixture_floating_entry(&mut self, cx: &mut Context<Self>) {
        self.captions = true; // loading subtitles must not insert a strip above the browse dock.
        self.set_floating_lyrics(self.library.floating_lyrics_enabled, cx);
        assert!(self.lyric_panel_open, "persisted overlay did not restore");
        assert!(
            self.verify_floating_colors_fixture(),
            "custom foreground colors not applied"
        );
        if std::env::var_os("BM_TEST_FLOAT_COLORS").is_some() {
            self.set_floating_colors(
                lyrics::FloatColors {
                    sung: 0x123abc,
                    unsung: 0xdef456,
                },
                cx,
            );
            assert!(
                self.verify_floating_colors_fixture(),
                "live custom colors not applied"
            );
            eprintln!("fixture custom floating colors applied");
        }
        assert!(
            lyrics::verify_floating_surface_fixture(),
            "floating lyrics are not fully transparent when idle"
        );
        self.go(DETAIL);
        assert!(
            self.lyric_panel_open,
            "opening the song view must not hide the overlay"
        );
        self.back();
        assert!(
            self.lyric_panel_open,
            "closing the song view must not hide the overlay"
        );
        if std::env::var_os("BM_FIXTURE_CLOSE_FLOAT").is_some() {
            self.floating_lyrics(cx);
            assert!(
                !self.lyric_panel_open,
                "overlay toggle did not close its native window"
            );
        }
        eprintln!(
            "fixture floating dock: browse=true song=true persisted={}",
            self.library.floating_lyrics_enabled
        );
    }
    #[cfg(target_os = "macos")]
    pub(super) fn theme_index_for_mini(&self) -> bool {
        self.light()
    }
    fn light(&self) -> bool {
        self.library.is_light(self.system_light)
    }
    fn theme_index(&self) -> usize {
        if self.library.follow_system_theme {
            2
        } else {
            usize::from(self.library.light)
        }
    }
    fn set_theme(&mut self, index: usize) {
        self.library.follow_system_theme = index == 2;
        if index != 2 {
            self.library.light = index == 1;
        }
        self.save();
    }
    pub fn palette(&self) -> Palette {
        if self.light() {
            Palette {
                bg: 0xf7f9fb,
                side: 0xf0f4f7,
                panel: 0xffffff,
                raised: 0xe3ecf1,
                line: 0xd8e3e9,
                ink: 0x152938,
                muted: 0x576e7d,
                cyan: 0x007987,
                accent: 0xc7442a,
                hero: 0xd9ebf3,
            }
        } else {
            Palette {
                bg: 0x09151e,
                side: 0x071019,
                panel: 0x10212d,
                raised: 0x172e3c,
                line: 0x213442,
                ink: 0xe8f0f6,
                muted: 0x91a4b3,
                cyan: AQUA,
                accent: CORAL,
                hero: 0x162e3e,
            }
        }
    }
    pub fn go(&mut self, tab: usize) {
        if self.tab != tab {
            self.clear_library_view_tools();
        }
        self.diagnostic_open = false;
        self.diagnostic_copied = false;
        self.shortcut_recording = None;
        self.shortcut_feedback.clear();
        self.chapters.open = false;
        self.player_comments = None;
        self.player_creator = None;
        self.player_metadata = None;
        if self.tab != tab || tab == 6 && !self.playlist.is_empty() {
            self.pages.push((self.tab, self.playlist.clone()));
            if self.pages.len() > 64 {
                self.pages.remove(0);
            }
        }
        self.menu = None;
        self.song_intro = None;
        self.close_lyrics_panel();
        self.playlist_rename = None;
        self.playlist_rename_error.clear();
        self.lyric_edit = None;
        self.playlist_remove = None;
        self.remove_download = None;
        self.detail_download = None;
        self.adding = None;
        self.drawer = false;
        self.clear_queue_prompt = false;
        self.tab = tab;
        if tab == 6 {
            self.playlist.clear()
        }
    }
    pub(super) fn back(&mut self) {
        if std::mem::take(&mut self.diagnostic_open) {
            self.diagnostic_copied = false;
            return;
        }
        if self.close_player_replies() {
            return;
        }
        if std::mem::take(&mut self.chapters.open) {
            return;
        }
        if self.player_metadata.take().is_some()
            || self.player_comments.take().is_some()
            || self.player_creator.take().is_some()
        {
            return;
        }
        if self.detail_download.take().is_some() {
            return;
        }
        if self.export_form.is_some() {
            if !self.export_busy {
                self.export_form = None;
            }
            return;
        }
        if self.song_intro.take().is_some() {
            return;
        }
        if self.lyric_edit.take().is_some() {
            self.notice.clear();
            return;
        }
        if self.lyrics_panel.take().is_some() {
            self.lyric_source_note.clear();
            return;
        }
        if std::mem::take(&mut self.clear_queue_prompt) {
            return;
        }
        if self.playlist_remove.take().is_some() {
            return;
        }
        if self.remove_download.take().is_some() {
            return;
        }
        if self.playlist_rename.take().is_some() {
            self.notice.clear();
            return;
        }
        if self.menu.take().is_some() || self.adding.take().is_some() {
            return;
        }
        if self.drawer {
            self.drawer = false;
            return;
        }
        if self.tab == 5 && self.account.selected.take().is_some() {
            self.folder_id += 1;
            self.account.tracks.clear();
            return;
        }
        let (tab, key) = self.pages.pop().unwrap_or((HOME, String::new()));
        self.clear_library_view_tools();
        self.tab = tab;
        self.playlist = key;
        if !self.library.playlists.contains_key(&self.playlist) {
            self.playlist.clear()
        }
    }
    pub(super) fn active(&self) -> bool {
        (self.pending || self.player.loaded()) && !self.player.paused
    }
    pub(super) fn toggle_play(&mut self) {
        if self.queue.is_empty() {
            self.queue = self.list().to_vec();
            self.play(0)
        } else if !self.pending && !self.player.loaded() {
            if self.explicit_resume {
                self.play_at(self.index, self.resume);
            } else {
                self.play(self.index);
            }
        } else {
            self.player.toggle_with_hold(self.resume_hold.is_some());
            self.save()
        }
    }
    fn find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.go(0);
        w.focus(&self.input.focus_handle(cx));
    }
    fn rail(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let mut d = col()
            .items_center()
            .flex_none()
            .w(px(68.))
            .pt(px(22.))
            .gap_2()
            .bg(rgb(p.side))
            .border_r_1()
            .border_color(rgb(p.line))
            .child(
                row()
                    .id("brand")
                    .size(px(42.))
                    .mb(px(30.))
                    .justify_center()
                    .rounded_xl()
                    .bg(rgba(0xff71531d))
                    .cursor_pointer()
                    .child(icon("waves", 23., p.accent))
                    .on_click(cx.listener(|m, _, _, cx| {
                        m.go(HOME);
                        cx.notify()
                    })),
            );
        for (id, name) in [
            (HOME, "house"),
            (0, "compass"),
            (1, "library"),
            (5, "list-music"),
            (SETTINGS, "user-round"),
        ] {
            let selected = self.tab == id || id == 1 && matches!(self.tab, 2 | 6 | 7);
            let caption = match id {
                HOME => "此刻",
                0 => "搜索",
                1 => "音乐库",
                5 => "收藏库",
                _ => "我的",
            };
            d = d.child(
                col()
                    .id(("nav", id))
                    .size(px(48.))
                    .items_center()
                    .justify_center()
                    .gap_0p5()
                    .cursor_pointer()
                    .rounded_xl()
                    .when(selected, |d| {
                        d.bg(rgba((p.cyan << 8) | 29))
                            .border_l_2()
                            .border_color(rgb(p.cyan))
                    })
                    .hover(|s| s.bg(rgba(0x899db824)))
                    .child(icon(name, 18., if selected { p.cyan } else { p.muted }))
                    .child(
                        small(caption, if selected { p.cyan } else { p.muted }).text_size(px(10.)),
                    )
                    .on_click(cx.listener(move |m, _, w, cx| {
                        if id == 0 {
                            m.find(w, cx)
                        } else if id == 5 {
                            m.open_account();
                        } else {
                            m.go(id)
                        }
                        cx.notify()
                    })),
            );
        }
        d
    }
    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let mut d = col()
            .id("sidebar")
            .w(px(210.))
            .flex_none()
            .bg(rgb(p.side))
            .border_r_1()
            .border_color(rgb(p.line))
            .px_5()
            .pt_8()
            .pb_5()
            .overflow_y_scroll()
            .child(eyebrow("BILIMUSIC", p.muted))
            .child(strong("把声音留在身边").text_size(px(18.)).mt_2().mb_7())
            .child(
                row()
                    .justify_between()
                    .child(
                        strong("我的歌单")
                            .text_color(rgb(p.muted))
                            .text_size(px(12.)),
                    )
                    .child(tool("new-list", "plus", p.muted).on_click(cx.listener(
                        |m, _, w, cx| {
                            m.go(6);
                            w.focus(&m.name.focus_handle(cx));
                            cx.notify()
                        },
                    ))),
            )
            .child(
                row().mb_3().mt_1().child(
                    row()
                        .id("folders")
                        .h_8()
                        .gap_2()
                        .px_2()
                        .rounded_lg()
                        .border_1()
                        .border_color(rgb(p.line))
                        .cursor_pointer()
                        .hover(|d| d.bg(rgb(p.raised)))
                        .child(icon("download", 13., p.muted))
                        .child(small("导入 B 站收藏夹", p.muted))
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.open_account();
                            cx.notify()
                        })),
                ),
            );
        let lists = std::iter::once(("我喜欢".to_string(), self.library.likes.len())).chain(
            self.library
                .playlists
                .iter()
                .map(|(k, v)| (k.clone(), v.len())),
        );
        for (i, (name, n)) in lists.enumerate() {
            let selected = if i == 0 {
                self.tab == 1
            } else {
                self.tab == 6 && self.playlist == name
            };
            let tint = [0x434c80, 0x147b80, 0x96544a, 0x5e498b][i.saturating_sub(1) % 4];
            let menu = context_menu::Target::Playlist(name.clone());
            let right = menu.clone();
            d = d.child(
                row()
                    .id(("side-list", i))
                    .flex_none()
                    .cursor_pointer()
                    .h(px(54.))
                    .rounded_lg()
                    .px_2()
                    .gap_2()
                    .when(selected, |s| s.bg(rgb(p.raised)))
                    .hover(|s| s.bg(rgba(0x879cb11c)))
                    .child(
                        row()
                            .size(px(34.))
                            .flex_none()
                            .rounded_lg()
                            .justify_center()
                            .bg(gradient(tint, 0x4e405e))
                            .when(i == 0, |s| s.bg(rgba(0xff755c21)))
                            .child(icon(
                                if i == 0 { "heart-fill" } else { "book-marked" },
                                16.,
                                if i == 0 { p.accent } else { 0xd4edff },
                            )),
                    )
                    .child(
                        col()
                            .min_w_0()
                            .flex_1()
                            .gap_1()
                            .child(strong(name.clone()).text_size(px(13.)))
                            .child(small(
                                if i == 0 {
                                    format!("{n} 首 · 默认歌单")
                                } else {
                                    format!("{n} 首")
                                },
                                p.muted,
                            )),
                    )
                    .when(i != 0, |d| {
                        d.child(
                            tool(("sidebar-playlist-menu", i), "ellipsis", p.muted).on_click(
                                cx.listener(move |m, e: &ClickEvent, w, cx| {
                                    cx.stop_propagation();
                                    m.show_context_menu(menu.clone(), e.position(), w, cx);
                                }),
                            ),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |m, e: &MouseDownEvent, w, cx| {
                                m.show_context_menu(right.clone(), e.position, w, cx);
                            }),
                        )
                    })
                    .on_click(cx.listener(move |m, _, _, cx| {
                        if i == 0 {
                            m.go(1)
                        } else {
                            m.go(6);
                            m.playlist = name.clone()
                        }
                        cx.notify()
                    })),
            );
        }
        d.child(div().flex_1().min_h_4()).child(
            row()
                .gap_2()
                .child(icon("sparkles", 15., p.muted))
                .child(small(
                    concat!("独立音乐空间 · ", env!("CARGO_PKG_VERSION")),
                    p.muted,
                )),
        )
    }
    fn top(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let guest = self.account.name.is_empty();
        row()
            .h(px(74.))
            .flex_none()
            .gap_4()
            .child(
                tool("back-nav", "arrow-left", p.muted).on_click(cx.listener(|m, _, _, cx| {
                    if m.tab == 0 && !m.query.is_empty() {
                        m.clear_discovery(cx);
                    } else {
                        m.back();
                        cx.notify();
                    }
                })),
            )
            .child(
                row()
                    .h(px(40.))
                    .w(px(520.))
                    .flex_shrink()
                    .min_w_0()
                    .gap_1()
                    .px_2()
                    .rounded_xl()
                    .border_1()
                    .border_color(rgb(p.line))
                    .bg(rgb(p.panel))
                    .child(tool("search", "search", p.muted).on_click(cx.listener(
                        |m, _, w, cx| {
                            if m.input.read(cx).content.is_empty() {
                                m.find(w, cx)
                            } else {
                                m.search(cx)
                            }
                            cx.notify()
                        },
                    )))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .overflow_hidden()
                            .child(self.input.clone()),
                    )
                    .when(!self.input.read(cx).content.is_empty(), |field| {
                        field.child(tool("clear-search", "x", p.muted).on_click(cx.listener(
                            |m, _, w, cx| {
                                m.clear_discovery(cx);
                                w.focus(&m.input.focus_handle(cx));
                            },
                        )))
                    }),
            )
            .child(div().flex_grow())
            .child(
                tool("theme", if self.light() { "moon" } else { "sun" }, p.muted).on_click(
                    cx.listener(|m, _, _, cx| {
                        m.set_theme(usize::from(!m.light()));
                        cx.notify()
                    }),
                ),
            )
            .child(
                row()
                    .id("login-top")
                    .cursor_pointer()
                    .flex_none()
                    .gap_2()
                    .max_w(px(140.))
                    .hover(|s| s.text_color(rgb(p.cyan)))
                    .child(
                        row()
                            .size(px(34.))
                            .flex_none()
                            .rounded_full()
                            .justify_center()
                            .bg(gradient(0x507394, 0x263c55))
                            .child(icon("user-round", 17., 0xffffff)),
                    )
                    .child(
                        strong(if guest {
                            "扫码登录".into()
                        } else {
                            self.account.name.clone()
                        })
                        .text_size(px(12.)),
                    )
                    .on_click(cx.listener(|m, _, _, cx| {
                        m.open_account();
                        cx.notify()
                    })),
            )
    }
}
// Original artwork treats images wider than 1.2 as wide covers. Keep
// the artwork's aspect within the layout slot instead of center-cropping.
fn home_cover_geometry(viewport: f32, aspect: Option<f32>) -> (f32, f32, bool) {
    let narrow = viewport <= 960.;
    let wide = aspect.is_some_and(|r| r.is_finite() && r > 1.2);
    let width = if wide {
        if narrow {
            ((viewport - 132.) * 0.35).clamp(104., 184.)
        } else {
            (viewport * 0.24).clamp(172., 255.)
        }
    } else if viewport <= 640. {
        84.
    } else if viewport <= 1000. {
        120.
    } else {
        150.
    };
    (width, if wide { width * 9. / 16. } else { width }, wide)
}

#[cfg(test)]
mod home_layout_tests {
    use super::home_cover_geometry;
    #[test]
    fn home_cover_follows_original_aspect_and_breakpoint_rules() {
        assert_eq!(home_cover_geometry(1280., Some(1.)), (150., 150., false));
        assert_eq!(home_cover_geometry(1280., Some(1.2)), (150., 150., false));
        assert_eq!(
            home_cover_geometry(1280., Some(16. / 9.)),
            (255., 143.4375, true)
        );
        assert_eq!(home_cover_geometry(850., Some(2.)), (184., 103.5, true));
        assert_eq!(home_cover_geometry(850., Some(0.7)), (120., 120., false));
        assert_eq!(home_cover_geometry(600., None), (84., 84., false));
    }
}

impl Music {
    fn home(&mut self, viewport: f32, compact: bool, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let current = self.queue.get(self.index).cloned();
        let active = self.active();
        let cover = current.as_ref().map_or("", |t| t.cover.as_str());
        self.prepare_immersive_art(cover);
        let natural = self.detail_covers.get(cover).and_then(Option::as_ref);
        let aspect = natural
            .map(|a| a.ratio)
            .or_else(|| self.cover_ratios.get(cover).copied());
        let art_image = natural
            .map(|a| a.image.clone())
            .or_else(|| self.covers.get(cover).cloned());
        let wash = natural
            .and_then(|a| a.wash.clone())
            .or_else(|| self.cover_washes.get(cover).cloned());
        let (art_width, art_height, wide_art) = home_cover_geometry(viewport, aspect);
        let stacked_action = wide_art && viewport <= 960.;
        let summary = col()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(eyebrow(
                if current.is_some() {
                    "NOW PLAYING"
                } else {
                    "YOUR MUSIC SPACE"
                },
                p.accent,
            ))
            .child(
                strong(
                    current
                        .as_ref()
                        .map_or_else(|| "你的音乐，从这里开始".to_owned(), |t| t.title.clone()),
                )
                .text_size(px(if compact {
                    25.
                } else {
                    (viewport * 0.03).clamp(25., 39.)
                }))
                .whitespace_normal()
                .line_clamp(2),
            )
            .child(
                label(current.as_ref().map_or_else(
                    || "搜索 B 站音乐，收藏喜欢的分 P，整理自己的歌单。".to_owned(),
                    |t| t.artist.clone(),
                ))
                .text_color(rgb(p.muted))
                .text_size(px(13.)),
            );
        let action = row().child(
            row()
                .id("main-play")
                .px_5()
                .h(px(if compact { 38. } else { 44. }))
                .rounded_lg()
                .gap_2()
                .cursor_pointer()
                .bg(rgb(CORAL))
                .text_color(rgb(0x07141a))
                .hover(|d| d.bg(rgb(0xff927f)))
                .child(icon(
                    if active { "pause-fill" } else { "play-fill" },
                    16.,
                    0x07141a,
                ))
                .child(
                    strong(if active {
                        "暂停播放"
                    } else if current.is_some() || !self.library.recent.is_empty() {
                        "继续聆听"
                    } else {
                        "开始探索"
                    })
                    .text_size(px(if compact { 13. } else { 16. })),
                )
                .on_click(cx.listener(|m, _, w, cx| {
                    if m.queue.is_empty() && m.library.recent.is_empty() {
                        m.find(w, cx)
                    } else if m.queue.is_empty() {
                        m.play_from_view(0);
                    } else {
                        m.toggle_play()
                    }
                    cx.notify();
                })),
        );
        let art = || {
            div()
                .id("art")
                .flex_none()
                .w(px(art_width))
                .h(px(art_height))
                .rounded(px(if compact { 12. } else { 15. }))
                .overflow_hidden()
                .border_1()
                .border_color(rgb(p.line))
                .bg(rgb(p.raised))
                .shadow_lg()
                .cursor_pointer()
                .child(art_image.clone().map_or_else(
                    || {
                        img(self.illustration.clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                    },
                    |image| img(image).size_full().object_fit(ObjectFit::Contain),
                ))
                .when(
                    account::fixture_view().as_deref() == Some("home-art"),
                    |d| {
                        d.child(
                            canvas(
                                move |bounds, _, _| {
                                    assert!((f32::from(bounds.size.width) - art_width).abs() <= 3.);
                                    assert!(
                                        (f32::from(bounds.size.height) - art_height).abs() <= 3.
                                    );
                                    static FIRST: std::sync::Once = std::sync::Once::new();
                                    FIRST.call_once(|| eprintln!(
                                        "fixture home artwork {:.1}x{:.1}, landscape={wide_art}",
                                        art_width, art_height
                                    ));
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        )
                    },
                )
                .on_click(cx.listener(|m, _, _, cx| {
                    m.go(DETAIL);
                    cx.notify();
                }))
        };
        let group = if stacked_action {
            col()
                .w_full()
                .gap_3()
                .child(row().gap_3().child(summary).child(art()))
                .child(action)
        } else {
            row()
                .w_full()
                .gap_6()
                .child(
                    col()
                        .min_w_0()
                        .flex_1()
                        .gap_3()
                        .child(summary)
                        .child(action),
                )
                .when(current.is_some(), |d| d.child(art()))
        };
        let hero = col()
            .relative()
            .flex_none()
            .justify_center()
            .min_h(px(if compact { 184. } else { 250. }))
            .px(px(if compact { 22. } else { 38. }))
            .py_4()
            .rounded(px(18.))
            .overflow_hidden()
            .border_1()
            .border_color(rgb(p.line))
            .bg(gradient(p.hero, p.panel))
            .when_some(wash, |d, wash| {
                d.child(
                    div()
                        .absolute()
                        .right_0()
                        .top_0()
                        .bottom_0()
                        .w(relative(0.60))
                        .child(
                            img(wash)
                                .size_full()
                                .object_fit(ObjectFit::Cover)
                                .opacity(if self.light() { 0.15 } else { 0.24 }),
                        ),
                )
            })
            .child(group);
        let mut cards = row().flex_none();
        for (i, (name, desc, symbol, color)) in [
            ("探索音乐", "寻找下一首歌", "sparkles", p.accent),
            ("此刻放松", "搜索舒缓旋律", "waves", p.cyan),
            ("我的音乐", "回到你的收藏", "list-music", 0x439cef),
        ]
        .into_iter()
        .enumerate()
        {
            cards = cards.child(
                row()
                    .id(("quick", i))
                    .h(px(66.))
                    .flex_1()
                    .min_w_0()
                    .px_3()
                    .gap_2()
                    .bg(rgb(p.panel))
                    .rounded_xl()
                    .border_1()
                    .border_color(rgb(p.line))
                    .hover(|s| s.bg(rgb(p.raised)))
                    .cursor_pointer()
                    .child(
                        row()
                            .size(px(38.))
                            .flex_none()
                            .rounded_lg()
                            .justify_center()
                            .bg(rgba((color << 8) | 29))
                            .child(icon(symbol, 18., color)),
                    )
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(strong(name))
                            .child(small(desc, p.muted)),
                    )
                    .child(icon("chevron-right", 17., p.muted))
                    .on_click(cx.listener(move |m, _, w, cx| {
                        match i {
                            0 => m.find(w, cx),
                            1 => m.submit_discovery("放松 纯音乐", cx),
                            _ => m.go(1),
                        }
                        cx.notify()
                    })),
            );
        }
        col().gap_3().flex_none().child(hero).child(cards).child(
            row()
                .mt_4()
                .justify_between()
                .items_end()
                .child(
                    col()
                        .gap_1()
                        .child(eyebrow("RECENTLY PLAYED", p.muted))
                        .child(strong("最近听过的声音").text_size(px(19.))),
                )
                .child(
                    row()
                        .id("all-recent")
                        .cursor_pointer()
                        .gap_1()
                        .child(small("查看全部", p.muted))
                        .child(icon("chevron-right", 15., p.muted))
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.go(2);
                            cx.notify()
                        })),
                ),
        )
    }
    fn header(&self, wide: bool) -> Div {
        let p = self.palette();
        song_divider(row(), self.library.list_dividers, p.line)
            .h_8()
            .flex_none()
            .w_full()
            .px_2()
            .gap_2()
            .child(small("#", p.muted).w(px(26.)))
            .child(small("歌曲", p.muted).flex_1())
            .child(small("歌手 / UP 主", p.muted).w(relative(0.20)))
            .when(wide, |d| d.child(small("来源", p.muted).w(relative(0.16))))
            .child(small("时长", p.muted).w(px(60.)).text_right())
            .child(div().w(px(72.)))
    }
    fn search_card_row(&mut self, i: usize, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let track = self.results[i].clone();
        let menu = context_menu::Target::song(0, i, track.clone());
        let for_parts = track.clone();
        row()
            .w_full()
            .h(px(86.))
            .gap_3()
            .px_3()
            .border_b_1()
            .border_color(rgb(p.line))
            .hover(|d| d.bg(rgb(p.raised)))
            .child(
                div()
                    .id(("search-play", i))
                    .cursor_pointer()
                    .child(self.cover_frame(&track.cover, 112., 63., ObjectFit::Contain))
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.play_from_view(i);
                        cx.notify();
                    })),
            )
            .child(
                col()
                    .min_w_0()
                    .flex_1()
                    .gap_2()
                    .child(
                        strong(track.title)
                            .whitespace_normal()
                            .line_clamp(2)
                            .text_size(px(14.)),
                    )
                    .child(row().child(small(track.artist, p.muted)).child(small(
                        if track.seconds > 0 {
                            time(track.seconds)
                        } else {
                            String::new()
                        },
                        p.muted,
                    ))),
            )
            .child(
                tool(("search-parts", i), "list-video", p.muted)
                    .tooltip(|_, cx| cx.new(|_| playback_detail::Tip("查看分 P")).into())
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.lookup(for_parts.bv.clone(), true);
                        cx.notify();
                    })),
            )
            .child(
                tool(("search-menu", i), "ellipsis", p.muted).on_click(cx.listener(
                    move |m, e: &ClickEvent, w, cx| {
                        m.show_context_menu(menu.clone(), e.position(), w, cx);
                    },
                )),
            )
    }

    fn library_pick(&self, key: String, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.palette();
        let selected = self.library_selected.contains(&key);
        button(
            SharedString::from(format!("library-check-{key}")),
            if selected { "✓" } else { "□" },
        )
        .w(px(34.))
        .px_0()
        .text_color(rgb(if selected { p.cyan } else { p.muted }))
        .on_click(cx.listener(move |m, _, _, cx| {
            if !m.library_selected.remove(&key) {
                m.library_selected.insert(key.clone());
            }
            cx.notify();
        }))
    }

    fn offline_track_card(&mut self, i: usize, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let track = self.list()[i].clone();
        let key = track.media_key();
        let size = std::fs::metadata(self.library.audio_path(&track))
            .ok()
            .filter(|info| info.is_file())
            .map(|info| info.len());
        let status = size.map_or("文件已丢失 · 可重新下载".into(), |n| {
            format!("已下载 · M4A · {:.1} MB", n as f64 / 1_048_576.)
        });
        let menu = context_menu::Target::song(7, i, track.clone());
        let picker = self.library_selecting;
        let selected = self.library_selected.contains(&key);
        row().w_full().h(px(68.)).pb_2().child(
            row()
                .w_full()
                .h(px(60.))
                .gap_3()
                .px_3()
                .rounded(px(12.))
                .border_1()
                .border_color(rgb(p.line))
                .bg(rgb(if selected { p.raised } else { p.panel }))
                .when(picker, |d| d.child(self.library_pick(key, cx)))
                .child(
                    row()
                        .size(px(34.))
                        .rounded_lg()
                        .justify_center()
                        .bg(rgb(p.raised))
                        .child(icon(
                            if size.is_some() { "check" } else { "download" },
                            16.,
                            if size.is_some() { p.cyan } else { p.accent },
                        )),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(strong(track.title).text_size(px(13.)))
                        .child(small(status, p.muted)),
                )
                .when(!picker && size.is_some(), |d| {
                    d.child(
                        tool(("offline-play", i), "play", p.muted).on_click(cx.listener(
                            move |m, _, _, cx| {
                                m.play_from_view(i);
                                cx.notify();
                            },
                        )),
                    )
                })
                .when(!picker, |d| {
                    d.child(
                        tool(("offline-menu", i), "ellipsis", p.muted).on_click(cx.listener(
                            move |m, e: &ClickEvent, w, cx| {
                                m.show_context_menu(menu.clone(), e.position(), w, cx);
                            },
                        )),
                    )
                }),
        )
    }

    fn track_row(&mut self, i: usize, wide: bool, cx: &mut Context<Self>) -> Div {
        if self.tab == 0 {
            return self.search_card_row(i, cx);
        }
        if self.tab == 7 {
            return self.offline_track_card(i, cx);
        }
        let p = self.palette();
        let t = self.list()[i].clone();
        let playing = self
            .queue
            .get(self.index)
            .is_some_and(|x| x.same(&t) || (t.cid == 0 && x.bv == t.bv))
            && (self.tab != 3 || i == self.index);
        let muted = if playing { p.accent } else { p.muted };
        let item = t.clone();
        let title = t.title.clone();
        let missing = self.tab == 7 && !self.library.audio_path(&t).is_file();
        let menu_target = context_menu::Target::song(self.tab, i, t.clone());
        let row_menu = menu_target.clone();
        let cover = if self.tab == HOME {
            let wide = self
                .cover_ratios
                .get(&t.cover)
                .is_some_and(|&ratio| ratio > 1.2);
            row()
                .flex_none()
                .w(px(48.))
                .h(px(36.))
                .justify_center()
                .child(self.cover_frame(
                    &t.cover,
                    if wide { 48. } else { 36. },
                    if wide { 27. } else { 36. },
                    ObjectFit::Contain,
                ))
        } else {
            self.cover(&t.cover, 34.)
        };
        song_divider(row(), self.library.list_dividers, p.line)
            .w_full()
            .h(px(52.))
            .px_2()
            .gap_2()
            .when(playing, |d| {
                d.bg(gradient(
                    if self.light() { 0xffe8df } else { 0x211e22 },
                    p.panel,
                ))
            })
            .hover(|s| s.bg(rgba(0x8098b219)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |m, e: &MouseDownEvent, w, cx| {
                    m.show_context_menu(row_menu.clone(), e.position, w, cx);
                }),
            )
            .when(self.library_selecting && matches!(self.tab, 1 | 2), |d| {
                d.child(self.library_pick(t.media_key(), cx))
            })
            .child(
                row()
                    .id(("song", i))
                    .min_w_0()
                    .flex_1()
                    .gap_2()
                    .cursor_pointer()
                    .when(!self.library_selecting || !matches!(self.tab, 1 | 2), |d| {
                        d.child(small((i + 1).to_string(), muted).w(px(26.)).text_center())
                    })
                    .child(cover)
                    .child(strong(title).flex_1().min_w_0().text_size(px(13.)))
                    .when(missing, |d| d.child(small("文件已丢失", p.accent)))
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.play_from_view(i);
                        cx.notify()
                    })),
            )
            .child(
                label(t.artist.clone())
                    .text_color(rgb(muted))
                    .w(relative(0.20)),
            )
            .when(wide, |d| {
                d.child(label(t.bv.clone()).text_color(rgb(muted)).w(relative(0.16)))
            })
            .child(
                label(if t.seconds == 0 {
                    "—".into()
                } else {
                    time(t.seconds)
                })
                .text_color(rgb(muted))
                .text_right()
                .w(px(60.)),
            )
            .child(
                row()
                    .w(px(72.))
                    .flex_none()
                    .gap_2()
                    .child(
                        tool(("add", i), "folder-plus", p.muted).on_click(cx.listener(
                            move |m, _, _, cx| {
                                m.adding = Some(vec![item.clone()]);
                                cx.notify()
                            },
                        )),
                    )
                    .child(tool(("more", i), "ellipsis", p.muted).on_click(cx.listener(
                        move |m, e: &ClickEvent, w, cx| {
                            m.show_context_menu(menu_target.clone(), e.position(), w, cx);
                        },
                    ))),
            )
    }
}
impl Music {
    pub(super) fn slider(&self, volume: bool, ratio: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        self.slider_style(volume, ratio, false, cx)
    }
    pub(super) fn slider_style(
        &self,
        volume: bool,
        ratio: f32,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let measure = bounds.clone();
        let set = move |m: &mut Music, x: Pixels, save: bool, cx: &mut Context<Self>| {
            let b = bounds.get();
            if b.size.width <= px(0.) {
                return;
            }
            let f = ((x - b.left()) / b.size.width).clamp(0., 1.);
            if volume {
                m.player.volume(f);
                if save {
                    m.save()
                }
            } else if m.player.loaded() && m.player.duration > 0. {
                m.player.seek(f as f64);
                m.player.seconds = m.player.duration * f as f64;
                m.resume = 0.;
                m.resume_hold = None;
                m.explicit_resume = false;
                m.player.release_start_hold();
                if save {
                    m.save();
                }
            } else if let Some(t) = m.queue.get(m.index) {
                m.resume = t.seconds as f64 * f as f64;
                m.explicit_resume = true;
            }
            cx.notify()
        };
        let drag = set.clone();
        let up = set.clone();
        let p = self.palette();
        row()
            .id(if volume { "volume" } else { "timeline" })
            .relative()
            .cursor_pointer()
            .h_4()
            .flex_1()
            .min_w_0()
            .child(
                canvas(move |b, _, _| measure.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0()
                    .size_full(),
            )
            .child(
                div()
                    .w_full()
                    .h(px(if compact { 2. } else { 3. }))
                    .rounded_full()
                    .bg(rgb(if self.light() { 0xc9d8df } else { 0x324854 }))
                    .child(
                        div()
                            .relative()
                            .w(relative(ratio))
                            .h_full()
                            .bg(rgb(p.cyan))
                            .rounded_full()
                            .when(!compact || ratio > 0., |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .right(px(if compact { -2.5 } else { -5. }))
                                        .top(px(if compact { -1.5 } else { -3.5 }))
                                        .rounded_full()
                                        .size(px(if compact { 5. } else { 10. }))
                                        .bg(rgb(p.cyan)),
                                )
                            }),
                    ),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |m, e: &MouseDownEvent, _, cx| {
                    m.drag = Some(volume);
                    set(m, e.position.x, false, cx)
                }),
            )
            .on_mouse_move(cx.listener(move |m, e: &MouseMoveEvent, _, cx| {
                if m.drag == Some(volume) && e.dragging() {
                    drag(m, e.position.x, false, cx)
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |m, e: &MouseUpEvent, _, cx| {
                    if m.drag == Some(volume) {
                        m.drag = None;
                        up(m, e.position.x, true, cx)
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(move |m, _, _, _cx| {
                    if m.drag == Some(volume) {
                        m.drag = None;
                        if volume {
                            m.save()
                        }
                    }
                }),
            )
    }
    fn bar(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let t = self.queue.get(self.index).cloned();
        let playing = self.active();
        let liked = t
            .as_ref()
            .is_some_and(|track| self.library.likes.iter().any(|x| x.same(track)));
        let cover = self.cover(t.as_ref().map_or("", |x| &x.cover), 44.);
        let elapsed = self.player.seconds.max(self.resume);
        let total = if self.player.duration > 0. {
            self.player.duration
        } else {
            t.as_ref().map_or(0., |x| x.seconds as f64)
        };
        let mode = self.library.mode;
        let left = row()
            .flex_1()
            .min_w_0()
            .child(
                row()
                    .id("now")
                    .cursor_pointer()
                    .min_w_0()
                    .flex_1()
                    .child(cover)
                    .child(
                        col()
                            .min_w_0()
                            .flex_1()
                            .gap_1()
                            .child(strong(
                                t.as_ref()
                                    .map_or_else(|| "尚未播放".into(), |x| x.title.clone()),
                            ))
                            .child(small(
                                if self.pending {
                                    "正在解析音源…".into()
                                } else {
                                    t.as_ref()
                                        .map_or_else(|| "选择一首音乐".into(), |x| x.artist.clone())
                                },
                                p.muted,
                            )),
                    )
                    .on_click(cx.listener(|m, _, _, cx| {
                        if m.tab == DETAIL {
                            m.back()
                        } else if !m.queue.is_empty() {
                            m.go(DETAIL)
                        } else {
                            m.go(0)
                        }
                        cx.notify()
                    })),
            )
            .child(
                tool(
                    "like-now",
                    if liked { "heart-fill" } else { "heart" },
                    if liked { p.accent } else { p.muted },
                )
                .on_click(cx.listener(|m, _, _, cx| {
                    if let Some(t) = m.queue.get(m.index).cloned() {
                        m.like(t)
                    }
                    cx.notify()
                })),
            );
        let immersive = self.tab == DETAIL;
        let left = if immersive {
            row()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(
                    row()
                        .id("dock-collapse")
                        .flex_none()
                        .gap_1()
                        .h(px(32.))
                        .px_3()
                        .rounded_full()
                        .bg(rgba(if self.light() { 0x91a3b630 } else { 0x091721a6 }))
                        .cursor_pointer()
                        .hover(|d| d.bg(rgba(0x91a3b64c)))
                        .child(icon("chevron-down", 15., p.ink))
                        .child(small("收起歌词", p.ink).font_weight(FontWeight::SEMIBOLD))
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.close_now_playing();
                            cx.notify();
                        })),
                )
                .child(
                    tool(
                        "dock-heart",
                        if liked { "heart-fill" } else { "heart" },
                        if liked { p.accent } else { p.ink },
                    )
                    .rounded_full()
                    .bg(rgba(if self.light() { 0x91a3b630 } else { 0x091721a6 }))
                    .on_click(cx.listener(|m, _, _, cx| {
                        if let Some(track) = m.queue.get(m.index).cloned() {
                            m.like(track);
                        }
                        cx.notify();
                    })),
                )
        } else {
            left
        };
        let middle = col()
            .w(relative(0.43))
            .max_w(px(610.))
            .gap_1()
            .child(
                row()
                    .justify_center()
                    .gap_3()
                    .child(
                        tool("playback-mode", playback_detail::mode_icon(mode), p.ink)
                            .tooltip(move |_, cx| {
                                cx.new(|_| playback_detail::Tip(playback_detail::mode_label(mode)))
                                    .into()
                            })
                            .on_click(cx.listener(|m, _, _, cx| {
                                m.library.mode = playback_detail::next_mode(m.library.mode);
                                m.save();
                                cx.notify();
                            })),
                    )
                    .child(tool("prev", "skip-back-fill", p.ink).on_click(cx.listener(
                        |m, _, _, cx| {
                            m.step(false);
                            cx.notify()
                        },
                    )))
                    .child(
                        row()
                            .id("play")
                            .size(px(40.))
                            .cursor_pointer()
                            .justify_center()
                            .rounded_full()
                            .bg(rgb(AQUA))
                            .hover(|d| d.bg(rgb(0x7ce6ed)))
                            .child(icon(
                                if playing { "pause-fill" } else { "play-fill" },
                                16.,
                                0x061a25,
                            ))
                            .on_click(cx.listener(|m, _, w, cx| {
                                if m.queue.is_empty() && m.list().is_empty() {
                                    m.find(w, cx)
                                } else {
                                    m.toggle_play()
                                }
                                cx.notify()
                            })),
                    )
                    .child(
                        tool("next", "skip-forward-fill", p.ink).on_click(cx.listener(
                            |m, _, _, cx| {
                                m.step(true);
                                cx.notify()
                            },
                        )),
                    )
                    .child(
                        tool(
                            "queue",
                            "list-music",
                            if self.drawer { p.cyan } else { p.ink },
                        )
                        .tooltip(|_, cx| cx.new(|_| playback_detail::Tip("播放队列")).into())
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.player_comments = None;
                            m.drawer = !m.drawer;
                            if !m.drawer {
                                m.clear_queue_prompt = false;
                            }
                            cx.notify();
                        })),
                    ),
            )
            .child(
                row()
                    .gap_2()
                    .child(small(time(elapsed as u64), p.muted).text_size(px(10.)))
                    .child(self.slider(false, (elapsed / total.max(1.)).clamp(0., 1.) as f32, cx))
                    .child(small(time(total as u64), p.muted).text_size(px(10.))),
            );
        let right = row()
            .flex_1()
            .justify_end()
            .gap_1()
            .when(cfg!(any(target_os = "macos", windows)), |d| {
                d.child(self.float_lyric_buttons(!immersive, cx))
            })
            .when(immersive, |d| {
                d.when(
                    t.as_ref().is_some_and(playback_detail::is_bili_track),
                    |d| {
                        d.child(
                            tool(
                                "dock-comments",
                                "message-circle",
                                if self.player_comments.is_some() {
                                    p.cyan
                                } else {
                                    p.muted
                                },
                            )
                            .tooltip(|_, cx| cx.new(|_| playback_detail::Tip("评论")).into())
                            .on_click(cx.listener(|m, _, _, cx| {
                                m.toggle_player_comments();
                                cx.notify();
                            })),
                        )
                        .child(
                            tool(
                                "dock-captions",
                                "caption-character",
                                if self.captions && self.lyrics_online {
                                    p.cyan
                                } else {
                                    p.muted
                                },
                            )
                            .tooltip(|_, cx| {
                                cx.new(|_| playback_detail::Tip("切换 B 站字幕")).into()
                            })
                            .on_click(cx.listener(|m, _, _, cx| {
                                m.toggle_player_subtitles();
                                cx.notify();
                            })),
                        )
                    },
                )
            })
            .child(
                tool(
                    "volume-icon",
                    if self.player.volume == 0. {
                        "volume-x"
                    } else {
                        "volume-2"
                    },
                    p.muted,
                )
                .tooltip(|_, cx| cx.new(|_| playback_detail::Tip("静音 / 恢复音量")).into())
                .on_click(cx.listener(|m, _, _, cx| {
                    if m.player.volume > 0. {
                        m.old_volume = m.player.volume;
                        m.player.volume(0.)
                    } else {
                        m.player.volume(m.old_volume.max(0.05))
                    }
                    m.save();
                    cx.notify()
                })),
            )
            .child(
                row()
                    .w(px(78.))
                    .child(self.slider(true, self.player.volume, cx)),
            );
        row()
            .flex_none()
            .w_full()
            .h(px(80.))
            .px_5()
            .gap_4()
            .when(!immersive, |d| {
                d.bg(rgb(if self.light() { p.panel } else { 0x091721 }))
                    .border_t_1()
                    .border_color(rgb(p.line))
            })
            .child(left)
            .child(middle)
            .child(right)
    }
    fn queue_panel(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        col()
            .absolute()
            .inset_0()
            .child(
                div()
                    .id("hide-queue")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(rgba(0x00000044))
                    .on_click(cx.listener(|m, _, _, cx| {
                        m.drawer = false;
                        m.clear_queue_prompt = false;
                        cx.notify()
                    })),
            )
            .child(
                col()
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(px(360.))
                    .p_4()
                    .gap_3()
                    .bg(rgb(p.panel))
                    .border_l_1()
                    .border_color(rgb(p.line))
                    .occlude()
                    .child(
                        row()
                            .child(
                                strong(format!("播放队列  ·  {}", self.queue.len()))
                                    .flex_1()
                                    .text_size(px(17.)),
                            )
                            .child(
                                button("manage", "管理").on_click(cx.listener(|m, _, _, cx| {
                                    m.go(3);
                                    cx.notify()
                                })),
                            )
                            .child(tool("close-queue", "x", p.muted).on_click(cx.listener(
                                |m, _, _, cx| {
                                    m.drawer = false;
                                    m.clear_queue_prompt = false;
                                    cx.notify()
                                },
                            ))),
                    )
                    .when(!self.queue.is_empty() && !self.stop_after_current, |d| {
                        d.child(
                            row()
                                .when(self.queue.len() > 1, |d| {
                                    d.child(button("queue-reverse", "倒序").on_click(cx.listener(
                                        |m, _, _, cx| {
                                            m.reverse_queue();
                                            cx.notify();
                                        },
                                    )))
                                })
                                .child(button("queue-clear", "清空待播").on_click(cx.listener(
                                    |m, _, _, cx| {
                                        m.clear_queue_prompt = true;
                                        cx.notify();
                                    },
                                ))),
                        )
                    })
                    .when(self.stop_after_current, |d| {
                        d.child(small("当前歌曲播完后停止", p.muted))
                    })
                    .when(self.queue.is_empty(), |d| {
                        d.child(label("播放一首歌即可建立队列"))
                    })
                    .when(!self.queue.is_empty(), |d| {
                        d.child(
                            uniform_list(
                                "queue-list",
                                self.queue.len(),
                                cx.processor(|m, r: std::ops::Range<usize>, _, cx| {
                                    let p = m.palette();
                                    r.map(|i| {
                                        let t = m.queue[i].clone();
                                        let queue_menu = context_menu::Target::Queue {
                                            index: i,
                                            track: t.clone(),
                                        };
                                        let right_menu = queue_menu.clone();
                                        song_divider(
                                            row(),
                                            m.library.list_dividers && i > 0,
                                            p.line,
                                        )
                                        .w_full()
                                        .h(px(56.))
                                        .gap_2()
                                        .on_mouse_down(
                                            MouseButton::Right,
                                            cx.listener(move |m, e: &MouseDownEvent, w, cx| {
                                                m.show_context_menu(
                                                    right_menu.clone(),
                                                    e.position,
                                                    w,
                                                    cx,
                                                );
                                            }),
                                        )
                                        .child(
                                            row()
                                                .id(("q", i))
                                                .flex_1()
                                                .min_w_0()
                                                .cursor_pointer()
                                                .child(m.cover(&t.cover, 34.))
                                                .child(
                                                    col()
                                                        .min_w_0()
                                                        .flex_1()
                                                        .child(
                                                            strong(t.title)
                                                                .when(i == m.index, |d| {
                                                                    d.text_color(rgb(p.accent))
                                                                }),
                                                        )
                                                        .child(small(t.artist, p.muted)),
                                                )
                                                .on_click(cx.listener(move |m, _, _, cx| {
                                                    m.play(i);
                                                    cx.notify()
                                                })),
                                        )
                                        .child(
                                            tool(("queue-item-menu", i), "ellipsis", p.muted)
                                                .on_click(cx.listener(
                                                    move |m, e: &ClickEvent, w, cx| {
                                                        m.show_context_menu(
                                                            queue_menu.clone(),
                                                            e.position(),
                                                            w,
                                                            cx,
                                                        );
                                                    },
                                                )),
                                        )
                                        .child(
                                            tool(("remove", i), "x", p.muted).on_click(
                                                cx.listener(move |m, _, _, cx| {
                                                    m.remove_queue(i);
                                                    cx.notify()
                                                }),
                                            ),
                                        )
                                    })
                                    .collect()
                                }),
                            )
                            .flex_1(),
                        )
                    }),
            )
    }
}
impl Music {
    fn setting_section(&self, title: &'static str, children: impl IntoIterator<Item = Div>) -> Div {
        let p = self.palette();
        col()
            .gap(px(10.))
            .child(
                small(title, p.muted)
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .px_1(),
            )
            .child(
                col()
                    .rounded(px(18.))
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgb(p.line))
                    .bg(rgb(p.panel))
                    .children(children.into_iter().enumerate().map(|(i, child)| {
                        child.when(i > 0, |d| d.border_t_1().border_color(rgb(p.line)))
                    })),
            )
    }
    fn setting_row(
        &self,
        glyph: &'static str,
        title: &'static str,
        description: impl Into<SharedString>,
    ) -> Div {
        let p = self.palette();
        row()
            .w_full()
            .min_h(px(80.))
            .px_5()
            .py(px(18.))
            .gap(px(13.))
            .child(
                div().flex_none().w(px(42.)).child(
                    row()
                        .size(px(38.))
                        .justify_center()
                        .rounded_lg()
                        .bg(rgb(if self.light() { 0xe6f2f5 } else { p.line }))
                        .child(icon(
                            glyph,
                            18.,
                            if self.light() { 0x087d91 } else { p.muted },
                        )),
                ),
            )
            .child(
                col()
                    .min_w_0()
                    .flex_1()
                    .gap_1()
                    .child(strong(title))
                    .child(small(description, p.muted)),
            )
    }
    fn setting_choices(&self, choices: impl IntoIterator<Item = gpui::Stateful<Div>>) -> Div {
        let p = self.palette();
        row()
            .w_full()
            .min_w_0()
            .p_1()
            .gap_1()
            .rounded_xl()
            .border_1()
            .border_color(rgb(p.line))
            .bg(rgb(p.bg))
            .children(choices)
    }

    fn setting_choice(
        &self,
        id: impl Into<gpui::ElementId>,
        title: impl Into<SharedString>,
        selected: bool,
    ) -> gpui::Stateful<Div> {
        let p = self.palette();
        row()
            .id(id)
            .flex_1()
            .min_w_0()
            .h(px(34.))
            .justify_center()
            .px_2()
            .rounded_lg()
            .border_1()
            .border_color(rgba(0x00000000))
            .cursor_pointer()
            .hover(|d| d.bg(rgb(p.raised)))
            .when(selected, |d| d.bg(rgb(p.panel)).border_color(rgb(p.line)))
            .child(small(title, if selected { p.ink } else { p.muted }))
    }

    fn setting_disclosure(
        &self,
        id: usize,
        glyph: &'static str,
        title: &'static str,
        description: impl Into<SharedString>,
        details: Div,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = self.palette();
        let open = self.settings_expanded[id];
        col()
            .child(
                self.setting_row(glyph, title, description)
                    .id(("setting-disclosure", id))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgba(0x889db719)))
                    .child(icon(
                        if open { "chevron-up" } else { "chevron-down" },
                        16.,
                        p.muted,
                    ))
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.settings_expanded[id] = !m.settings_expanded[id];
                        if id == 3 {
                            m.shortcut_recording = None;
                        }
                        cx.notify();
                    })),
            )
            .when(open, |d| {
                d.child(
                    col()
                        .id(("setting-body", id))
                        .w_full()
                        .min_w_0()
                        .pl(px(75.))
                        .pr_5()
                        .pb_5()
                        .child(details),
                )
            })
    }
    #[cfg(target_os = "macos")]
    pub(super) fn apply_loudness(&mut self) {
        self.player.set_output_multiplier(
            self.track_attenuation
                .filter(|_| self.library.loudness_normalization),
        );
    }

    #[cfg(target_os = "macos")]
    fn loudness_settings(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let enabled = self.library.loudness_normalization;
        self.setting_disclosure(
            6,
            "audio-lines",
            "响度均衡",
            if enabled {
                "当前 标准（仅降低过响的音频）"
            } else {
                "当前 关闭"
            },
            col()
                .gap_2()
                .child(
                    self.setting_choices(
                        [("关闭", false), ("标准", true)]
                            .into_iter()
                            .enumerate()
                            .map(|(i, (label, value))| {
                                self.setting_choice(("loudness-mode", i), label, enabled == value)
                                    .on_click(cx.listener(move |m, _, _, cx| {
                                        if m.library.loudness_normalization != value {
                                            m.library.loudness_normalization = value;
                                            m.apply_loudness();
                                            m.save();
                                            cx.notify();
                                        }
                                    }))
                            }),
                    ),
                )
                .child(small(
                    "仅降低有 B 站响度数据的过响曲目，不提高音量，也不改变主音量。",
                    p.muted,
                )),
            cx,
        )
    }

    fn resume_settings(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let threshold = self.library.resume_threshold;
        let step = threshold.step();
        let enabled = self.library.play_on_launch;
        let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let measure = bounds.clone();
        let slider = row()
            .id("resume-threshold")
            .relative()
            .cursor_pointer()
            .h_6()
            .flex_1()
            .min_w_0()
            .child(
                canvas(move |b, _, _| measure.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0()
                    .size_full(),
            )
            .child(
                div()
                    .w_full()
                    .h(px(4.))
                    .rounded_full()
                    .bg(rgb(p.line))
                    .child(
                        div()
                            .relative()
                            .h_full()
                            .rounded_full()
                            .w(relative(step as f32 / music::RESUME_STEPS as f32))
                            .bg(rgb(p.cyan))
                            .child(
                                div()
                                    .absolute()
                                    .right(px(-5.))
                                    .top(px(-3.))
                                    .size(px(10.))
                                    .rounded_full()
                                    .bg(rgb(p.cyan)),
                            ),
                    ),
            )
            .on_click(cx.listener(move |m, event: &ClickEvent, _, cx| {
                let b = bounds.get();
                if b.size.width > px(0.) {
                    let ratio = ((event.position().x - b.left()) / b.size.width).clamp(0., 1.);
                    m.set_resume_step((ratio * music::RESUME_STEPS as f32).round() as usize);
                    cx.notify();
                }
            }));
        let step_button = |id, text, target, cx: &mut Context<Self>| {
            button(id, text)
                .w_7()
                .h_7()
                .px_0()
                .bg(rgb(p.raised))
                .on_click(cx.listener(move |m, _, _, cx| {
                    m.set_resume_step(target);
                    cx.notify();
                }))
        };
        col()
            .child(
                self.setting_row("play", "打开软件自动开始播放", "继续播放上次的歌曲")
                    .child(
                        row()
                            .id("settings-play-on-launch")
                            .cursor_pointer()
                            .w(px(44.))
                            .h(px(26.))
                            .px_1()
                            .justify_start()
                            .when(enabled, |d| d.justify_end())
                            .rounded_full()
                            .bg(rgb(if enabled { p.cyan } else { p.line }))
                            .child(div().size(px(18.)).rounded_full().bg(rgb(0xffffff)))
                            .on_click(cx.listener(|m, _, _, cx| {
                                m.library.play_on_launch = !m.library.play_on_launch;
                                m.save();
                                cx.notify();
                            })),
                    ),
            )
            .child(
                self.setting_disclosure(
                    5,
                    "history",
                    "断点续播",
                    threshold.description(),
                    col()
                        .gap_2()
                        .child(
                            row()
                                .justify_between()
                                .child(small("续播阈值", p.muted))
                                .child(small(threshold.label(), p.cyan)),
                        )
                        .child(
                            row()
                                .gap_2()
                                .child(step_button(
                                    "resume-step-minus",
                                    "−",
                                    step.saturating_sub(1),
                                    cx,
                                ))
                                .child(slider)
                                .child(step_button(
                                    "resume-step-plus",
                                    "+",
                                    (step + 1).min(music::RESUME_STEPS),
                                    cx,
                                )),
                        )
                        .child(
                            row()
                                .justify_between()
                                .child(small("关闭", p.muted))
                                .child(small("全部续播", p.muted)),
                        ),
                    cx,
                ),
            )
    }
    #[cfg(target_os = "macos")]
    fn floating_colors(&self, cx: &mut Context<Self>) -> Div {
        let palette = self.palette();
        let current = self.library.floating_colors.valid();
        let dot = |color| div().size(px(12.)).rounded_full().bg(rgb(color));
        col()
            .gap_2()
            .child(small("歌词配色", palette.muted))
            .child(
                row()
                    .gap_2()
                    .flex_wrap()
                    .children(lyrics::FLOAT_COLORS.iter().copied().enumerate().map(
                        |(i, (name, sung, unsung))| {
                            let colors = lyrics::FloatColors { sung, unsung };
                            button(("floating-color-preset", i), name)
                                .gap_1()
                                .border_1()
                                .border_color(rgb(if current == colors {
                                    palette.cyan
                                } else {
                                    palette.line
                                }))
                                .child(dot(sung))
                                .on_click(
                                    cx.listener(move |m, _, _, cx| {
                                        m.set_floating_colors(colors, cx)
                                    }),
                                )
                        },
                    ))
                    .child(
                        button("floating-color-custom", "自定义").on_click(cx.listener(
                            |m, _, _, cx| {
                                let colors = m.library.floating_colors.valid();
                                m.floating_color_error.clear();
                                m.floating_color_edit = Some((
                                    input::field_with_text(
                                        cx,
                                        "#RRGGBB",
                                        format!("#{:06X}", colors.sung),
                                    ),
                                    input::field_with_text(
                                        cx,
                                        "#RRGGBB",
                                        format!("#{:06X}", colors.unsung),
                                    ),
                                ));
                                cx.notify();
                            },
                        )),
                    ),
            )
            .child(
                row()
                    .gap_2()
                    .child(dot(current.sung))
                    .child(small("已唱", palette.muted))
                    .child(dot(current.unsung))
                    .child(small("未唱", palette.muted)),
            )
            .when_some(self.floating_color_edit.clone(), |d, (sung, unsung)| {
                d.child(
                    row()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            col()
                                .w(px(94.))
                                .gap_1()
                                .child(small("已唱", palette.muted))
                                .child(sung.clone()),
                        )
                        .child(
                            col()
                                .w(px(94.))
                                .gap_1()
                                .child(small("未唱", palette.muted))
                                .child(unsung.clone()),
                        )
                        .child(
                            button("apply-floating-colors", "应用")
                                .bg(rgb(palette.raised))
                                .on_click(cx.listener(move |m, _, _, cx| {
                                    let sung =
                                        lyrics::parse_float_color(sung.read(cx).content.as_ref());
                                    let unsung =
                                        lyrics::parse_float_color(unsung.read(cx).content.as_ref());
                                    if let (Some(sung), Some(unsung)) = (sung, unsung) {
                                        m.set_floating_colors(
                                            lyrics::FloatColors { sung, unsung },
                                            cx,
                                        );
                                    } else {
                                        m.floating_color_error =
                                            "请输入六位十六进制颜色，例如 #B4F3E9".into();
                                        cx.notify();
                                    }
                                })),
                        ),
                )
                .when(!self.floating_color_error.is_empty(), |d| {
                    d.child(small(self.floating_color_error.clone(), palette.accent))
                })
            })
    }
    fn settings_playback_controls(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        col()
            .gap_3()
            .child(small("播放速度", p.muted))
            .child(
                self.setting_choices(controls::SPEED.into_iter().enumerate().map(|(i, speed)| {
                    self.setting_choice(
                        ("settings-speed", i),
                        format!("{speed}×"),
                        self.library.speed == i,
                    )
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.set_playback_speed(i);
                        cx.notify();
                    }))
                })),
            )
            .child(small("定时暂停", p.muted))
            .child(
                self.setting_choices(controls::MINUTES.into_iter().enumerate().map(
                    |(i, minutes)| {
                        let text = if i == 0 {
                            "关闭".into()
                        } else {
                            format!("{minutes} 分钟")
                        };
                        self.setting_choice(("settings-timer", i), text, self.sleep == i)
                            .on_click(cx.listener(move |m, _, _, cx| {
                                m.set_sleep_option(i);
                                cx.notify();
                            }))
                    },
                )),
            )
            .child(small("B 站字幕", p.muted))
            .child(
                self.setting_choices(
                    [("关闭", false), ("开启", true)]
                        .into_iter()
                        .enumerate()
                        .map(|(i, (text, enabled))| {
                            self.setting_choice(
                                ("settings-captions", i),
                                text,
                                self.captions == enabled,
                            )
                            .on_click(cx.listener(
                                move |m, _, _, cx| {
                                    if m.captions != enabled {
                                        m.captions = enabled;
                                        m.load_captions();
                                        cx.notify();
                                    }
                                },
                            ))
                        }),
                ),
            )
    }

    fn settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let themes = ["深色", "浅色", "跟随系统"];
        let theme = self.theme_index();
        let theme_choices = col()
            .gap_2()
            .child(
                row()
                    .p_1()
                    .gap_1()
                    .rounded_xl()
                    .border_1()
                    .border_color(rgb(p.line))
                    .bg(rgb(p.bg))
                    .children(themes.into_iter().enumerate().map(|(i, title)| {
                        row()
                            .id(("setting-theme", i))
                            .flex_1()
                            .min_w_0()
                            .h(px(34.))
                            .justify_center()
                            .gap_2()
                            .rounded_md()
                            .border_1()
                            .border_color(rgba(0x00000000))
                            .cursor_pointer()
                            .hover(|d| d.bg(rgb(p.raised)))
                            .when(i == theme, |d| d.bg(rgb(p.panel)).border_color(rgb(p.line)))
                            .child(icon(
                                ["moon", "sun", "theme-system"][i],
                                14.,
                                if i == theme { p.cyan } else { p.muted },
                            ))
                            .child(small(title, if i == theme { p.ink } else { p.muted }))
                            .on_click(cx.listener(move |m, _, _, cx| {
                                m.set_theme(i);
                                cx.notify();
                            }))
                    })),
            )
            .child(small(
                [
                    "深色外观，夜间聆听更柔和",
                    "浅色外观，日间阅读更通透",
                    "自动跟随系统明暗外观切换",
                ][theme],
                p.muted,
            ));
        let divider = self.setting_disclosure(
            7,
            "list-ordered",
            "列表分割线",
            if self.library.list_dividers {
                "当前 显示"
            } else {
                "当前 隐藏"
            },
            col()
                .gap_2()
                .child(
                    self.setting_choices(
                        [("显示", true), ("隐藏", false)]
                            .into_iter()
                            .enumerate()
                            .map(|(i, (label, value))| {
                                self.setting_choice(
                                    ("list-divider", i),
                                    label,
                                    self.library.list_dividers == value,
                                )
                                .on_click(
                                    cx.listener(move |m, _, _, cx| m.set_list_divider(value, cx)),
                                )
                            }),
                    ),
                )
                .child(small(
                    "仅改变歌曲列表和播放队列的细线；卡片描边与播放栏顶边不受影响。",
                    p.muted,
                )),
            cx,
        );
        let quality_names = controls::QUALITY_NAMES;
        let quality_choices =
            self.setting_choices(controls::QUALITY_NAMES.into_iter().enumerate().map(
                |(i, title)| {
                    self.setting_choice(("quality", i), title, i == self.library.quality)
                        .on_click(cx.listener(move |m, _, _, cx| {
                            m.set_playback_quality(i);
                            cx.notify();
                        }))
                },
            ));
        let account = self
            .setting_row(
                "user-round",
                if self.account.name.is_empty() {
                    "登录 B 站账号"
                } else {
                    "B 站账号"
                },
                if self.account.name.is_empty() {
                    "扫码连接账号并浏览收藏夹".to_owned()
                } else {
                    format!("已登录 · {}", self.account.name)
                },
            )
            .id("setting-account")
            .cursor_pointer()
            .hover(|s| s.bg(rgb(p.raised)))
            .child(icon("chevron-right", 16., p.muted))
            .on_click(cx.listener(|m, _, _, cx| {
                m.open_account();
                cx.notify();
            }));
        let download = self
            .setting_row(
                "download",
                "离线音乐",
                format!("{} 首已下载曲目", self.library.downloads.len()),
            )
            .id("setting-offline")
            .cursor_pointer()
            .hover(|s| s.bg(rgb(p.raised)))
            .child(icon("chevron-right", 16., p.muted))
            .on_click(cx.listener(|m, _, _, cx| {
                m.go(7);
                cx.notify();
            }));
        let directory = self
            .library
            .download_directory
            .clone()
            .unwrap_or_else(music::default_audio_directory);
        let download_directory = self
            .setting_row("folder", "下载目录", directory.display().to_string())
            .child(
                button("settings-download-directory", "更改").on_click(cx.listener(
                    |m, _, _, cx| {
                        m.choose_download_directory(cx);
                    },
                )),
            )
            .when(self.library.download_directory.is_some(), |d| {
                d.child(
                    button("settings-download-directory-reset", "恢复默认").on_click(cx.listener(
                        |m, _, _, cx| {
                            m.library.download_directory = None;
                            m.notice = "新下载将保存到默认目录；原文件不移动".into();
                            m.save();
                            cx.notify();
                        },
                    )),
                )
            });
        let shortcuts = self.shortcut_settings(cx);
        #[allow(unused_mut)]
        let mut playback = vec![
            self.resume_settings(cx),
            self.setting_disclosure(
                1,
                "audio-lines",
                "在线音质",
                format!("当前 {}", quality_names[self.library.quality]),
                quality_choices,
                cx,
            ),
            self.setting_disclosure(
                2,
                "captions",
                "播放控制与字幕",
                "倍速、定时暂停和 B 站字幕",
                self.settings_playback_controls(cx),
                cx,
            ),
        ];
        #[cfg(target_os = "macos")]
        playback.insert(0, self.loudness_settings(cx));
        #[cfg(target_os = "macos")]
        playback.push(
            self.setting_disclosure(
                4,
                "captions",
                "悬浮歌词",
                if self.lyric_panel_open {
                    "已开启 · 在其他窗口上方显示歌词"
                } else {
                    "在其他窗口上方显示歌词"
                },
                col()
                    .gap_3()
                    .child(
                        row()
                            .child(
                                row()
                                    .id("settings-float-toggle")
                                    .w(px(44.))
                                    .h(px(26.))
                                    .px_1()
                                    .justify_start()
                                    .when(self.lyric_panel_open, |d| d.justify_end())
                                    .rounded_full()
                                    .bg(rgb(if self.lyric_panel_open {
                                        p.cyan
                                    } else {
                                        p.line
                                    }))
                                    .cursor_pointer()
                                    .child(div().size(px(18.)).rounded_full().bg(rgb(0xffffff)))
                                    .on_click(cx.listener(|m, _, _, cx| m.floating_lyrics(cx))),
                            )
                            .child(strong("开启悬浮歌词"))
                            .child(small(
                                if self.lyric_panel_open {
                                    "已开启"
                                } else {
                                    "已关闭"
                                },
                                p.muted,
                            )),
                    )
                    .child(self.floating_colors(cx))
                    .when(self.lyric_panel_open, |d| {
                        d.child(
                            row().child(
                                button(
                                    "settings-float-lock",
                                    if self.lyric_panel_locked {
                                        "解除鼠标穿透"
                                    } else {
                                        "锁定"
                                    },
                                )
                                .bg(rgb(p.raised))
                                .on_click(cx.listener(|m, _, _, cx| m.lock_lyric_panel(cx))),
                            ),
                        )
                    }),
                cx,
            ),
        );
        playback.push(self.setting_disclosure(
            3,
            "list-music",
            "自定义快捷键",
            "仅在主窗口内生效",
            shortcuts,
            cx,
        ));
        col()
            .id("settings")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .pb_5()
            .child(
                col()
                    .w_full()
                    .max_w(px(900.))
                    .mx_auto()
                    .gap(px(24.))
                    .child(self.setting_section("账号", [div().child(account)]))
                    .child(self.setting_section(
                        "外观",
                        [
                            self.setting_disclosure(
                                0,
                                "sun",
                                "主题",
                                format!("当前 {}", themes[theme]),
                                theme_choices,
                                cx,
                            ),
                            divider,
                        ],
                    ))
                    .child(self.setting_section("播放与歌词", playback))
                    .child(
                        self.setting_section(
                            "音乐资料",
                            [div().child(download), download_directory],
                        ),
                    )
                    .child(
                        self.setting_section(
                            "关于 BiliMusic",
                            [
                                self.setting_row(
                                    "waves",
                                    "BiliMusic GPUI",
                                    concat!("版本 ", env!("CARGO_PKG_VERSION")),
                                ),
                                self.setting_row(
                                    "audio-lines",
                                    "诊断记录",
                                    "查看当前播放、下载与歌词状态",
                                )
                                .child(
                                    button("open-diagnostics", "查看诊断").on_click(cx.listener(
                                        |m, _, _, cx| {
                                            m.diagnostic_open = true;
                                            m.diagnostic_copied = false;
                                            cx.notify();
                                        },
                                    )),
                                ),
                            ],
                        ),
                    ),
            )
    }
    fn library_view_tools(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let count = self.library_selected.len();
        row()
            .flex_none()
            .gap_2()
            .child(
                button(
                    "library-list-search",
                    if self.library_filter_open {
                        "收起搜索"
                    } else {
                        "搜索"
                    },
                )
                .on_click(cx.listener(|m, _, w, cx| {
                    m.library_filter_open = !m.library_filter_open;
                    m.library_filter
                        .update(cx, |field, cx| field.set_value("", cx));
                    m.library_query.clear();
                    m.library_selected.clear();
                    m.apply_library_filter();
                    if m.library_filter_open {
                        w.focus(&m.library_filter.focus_handle(cx));
                    }
                    cx.notify();
                })),
            )
            .when(self.library_filter_open, |d| {
                d.child(
                    div()
                        .w(px(190.))
                        .min_w_0()
                        .border_1()
                        .border_color(rgb(p.line))
                        .rounded_lg()
                        .px_2()
                        .child(self.library_filter.clone()),
                )
            })
            .when(matches!(self.tab, 1 | 2), |d| {
                d.child(
                    button(
                        "library-sort",
                        match self.library_sort {
                            1 => "排序：歌名",
                            2 => "排序：歌手",
                            _ => "排序：默认",
                        },
                    )
                    .on_click(cx.listener(|m, _, _, cx| {
                        m.library_sort = (m.library_sort + 1) % 3;
                        m.apply_library_filter();
                        cx.notify();
                    })),
                )
            })
            .child(
                button(
                    "library-multiselect",
                    if self.library_selecting {
                        "退出多选"
                    } else {
                        "多选"
                    },
                )
                .on_click(cx.listener(|m, _, _, cx| {
                    m.library_selecting = !m.library_selecting;
                    m.library_selected.clear();
                    cx.notify();
                })),
            )
            .when(self.library_selecting, |d| {
                d.child(small(format!("已选 {count} 首"), p.muted))
            })
            .when(self.library_selecting && count > 0, |d| {
                d.child(
                    button("library-selection-next", "下一首播放").on_click(cx.listener(
                        |m, _, _, cx| {
                            let tracks = m
                                .checked_library_tracks()
                                .into_iter()
                                .filter(|t| m.tab != 7 || m.library.audio_path(t).is_file())
                                .collect();
                            m.splice_queue(tracks, true);
                            cx.notify();
                        },
                    )),
                )
                .child(
                    button("library-selection-playlist", "加入歌单…").on_click(cx.listener(
                        |m, _, _, cx| {
                            let tracks = m.checked_library_tracks();
                            if !tracks.is_empty() {
                                m.adding = Some(tracks);
                                m.name = input::field(cx, "新歌单名称");
                                cx.notify();
                            }
                        },
                    )),
                )
                .child(
                    button(
                        "library-selection-file",
                        if self.tab == 7 {
                            "导出所选…"
                        } else {
                            "下载所选…"
                        },
                    )
                    .bg(rgb(p.raised))
                    .on_click(cx.listener(|m, _, _, cx| {
                        let tracks = m.checked_library_tracks();
                        if m.tab == 7 {
                            m.export_tracks(tracks, cx);
                        } else {
                            m.open_download_selection(tracks);
                            cx.notify();
                        }
                    })),
                )
            })
            .child(div().flex_1())
            .when(!self.library_selecting && !self.list().is_empty(), |d| {
                d.child(
                    button("library-play-visible", "播放全部")
                        .bg(rgb(p.raised))
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.play_all_from_view();
                            cx.notify();
                        })),
                )
            })
    }

    fn offline_modes(&self, cx: &mut Context<Self>) -> Div {
        use download_library::Mode::*;
        let p = self.palette();
        let mut tabs = row().flex_none().gap_2().children(
            [
                (All, "全部"),
                (Collections, "按合集"),
                (Playlists, "按歌单"),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (mode, label))| {
                button(("offline-mode", i), label)
                    .border_1()
                    .border_color(rgb(p.line))
                    .when(self.offline_mode == mode, |d| {
                        d.bg(rgb(p.raised)).text_color(rgb(p.cyan))
                    })
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.set_offline_mode(mode, None);
                        cx.notify();
                    }))
            }),
        );
        if let Some(key) = &self.offline_group {
            tabs = tabs
                .child(
                    button("offline-group-back", "‹ 返回分组").on_click(cx.listener(
                        |m, _, _, cx| {
                            m.set_offline_mode(m.offline_mode, None);
                            cx.notify();
                        },
                    )),
                )
                .child(
                    small(
                        self.offline_groups()
                            .into_iter()
                            .find(|g| &g.key == key)
                            .map(|g| g.name)
                            .unwrap_or_else(|| key.clone()),
                        p.muted,
                    )
                    .flex_1()
                    .min_w_0(),
                );
        } else {
            tabs = tabs.child(div().flex_1());
        }
        if !self.list().is_empty() {
            tabs = tabs.child(
                button(
                    "offline-export",
                    if self.export_busy {
                        "正在导出…"
                    } else {
                        "导出当前列表"
                    },
                )
                .bg(rgb(p.raised))
                .on_click(cx.listener(|m, _, _, cx| m.export_audio(cx))),
            );
        }
        tabs
    }
    fn offline_group_cards(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let groups = self.offline_groups();
        if groups.is_empty() {
            return col()
                .flex_1()
                .items_center()
                .justify_center()
                .child(small("下载歌曲后，这里会显示对应分组。", p.muted));
        }
        let list = col()
            .id("offline-groups")
            .min_h_0()
            .flex_1()
            .gap_2()
            .overflow_y_scroll()
            .children(groups.into_iter().enumerate().map(|(i, g)| {
                let key = g.key;
                row()
                    .id(("offline-group", i))
                    .h(px(63.))
                    .flex_none()
                    .rounded_lg()
                    .bg(rgb(p.panel))
                    .border_1()
                    .border_color(rgb(p.line))
                    .px_3()
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(p.raised)))
                    .child(icon("folders", 18., p.cyan))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(strong(g.name))
                            .child(small(g.description, p.muted)),
                    )
                    .child(small(format!("{} 首", g.tracks.len()), p.muted))
                    .child(icon("chevron-right", 15., p.muted))
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.set_offline_mode(m.offline_mode, Some(key.clone()));
                        cx.notify();
                    }))
            }));
        col().min_h_0().flex_1().child(list)
    }
    fn download_center(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let mut result = col().gap_2().flex_none();
        if self.downloading.is_some()
            || !self.download_queue.is_empty()
            || !self.failed_downloads.is_empty()
            || self.library.suspended_downloads.iter().any(|track| {
                !self
                    .downloading
                    .as_ref()
                    .is_some_and(|(active, _, _)| active.same(track))
                    && !self.download_queue.iter().any(|queued| queued.same(track))
            })
        {
            let mut jobs = col()
                .id("download-jobs")
                .overflow_y_scroll()
                .max_h(px(208.))
                .gap_2();
            if let Some((track, bytes, total)) = &self.downloading {
                let percent = total
                    .filter(|n| *n > 0)
                    .map(|n| (100. * *bytes as f64 / n as f64).clamp(0., 100.));
                let progress = percent.map_or_else(
                    || {
                        if *bytes == 0 {
                            "正在连接音源…".into()
                        } else {
                            format!("{:.1} MB", *bytes as f64 / 1_048_576.)
                        }
                    },
                    |v| {
                        if v >= 100. {
                            "正在校验文件…".into()
                        } else {
                            format!("{v:.0}%")
                        }
                    },
                );
                let signal = self
                    .download_cancel
                    .as_ref()
                    .map(|cancel| *cancel.borrow())
                    .unwrap_or(resumable::DownloadSignal::Run);
                jobs = jobs.child(
                    col()
                        .gap_2()
                        .child(
                            row()
                                .child(strong(track.title.clone()).flex_1())
                                .child(small(progress, p.cyan))
                                .when(signal == resumable::DownloadSignal::Run, |d| {
                                    d.child(button("download-pause", "暂停").on_click(cx.listener(
                                        |m, _, _, cx| {
                                            if let Some(cancel) = &m.download_cancel {
                                                let _ =
                                                    cancel.send(resumable::DownloadSignal::Pause);
                                            }
                                            cx.notify();
                                        },
                                    )))
                                })
                                .child(
                                    button(
                                        "download-stop",
                                        match signal {
                                            resumable::DownloadSignal::Pause => "正在暂停",
                                            resumable::DownloadSignal::Cancel => "正在取消",
                                            resumable::DownloadSignal::Run => "取消下载",
                                        },
                                    )
                                    .on_click(cx.listener(
                                        |m, _, _, cx| {
                                            if let Some(cancel) = &m.download_cancel {
                                                let running = *cancel.borrow()
                                                    == resumable::DownloadSignal::Run;
                                                if running {
                                                    let _ = cancel
                                                        .send(resumable::DownloadSignal::Cancel);
                                                }
                                            }
                                            cx.notify();
                                        },
                                    )),
                                ),
                        )
                        .when(
                            percent.is_none() && signal == resumable::DownloadSignal::Run,
                            |d| {
                                d.child(
                                    div()
                                        .id("download-progress-unknown")
                                        .w_full()
                                        .h(px(4.))
                                        .rounded_full()
                                        .overflow_hidden()
                                        .bg(rgb(p.raised))
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(0.25))
                                                .rounded_full()
                                                .bg(rgb(p.cyan))
                                                .with_animation(
                                                    "download-progress-sweep",
                                                    Animation::new(Duration::from_millis(1150))
                                                        .repeat()
                                                        .with_easing(ease_in_out),
                                                    |bar, delta| {
                                                        bar.ml(gpui::relative(delta * 0.75))
                                                    },
                                                ),
                                        ),
                                )
                            },
                        )
                        .when_some(percent, |d, v| {
                            d.child(
                                div()
                                    .w_full()
                                    .h(px(4.))
                                    .rounded_full()
                                    .bg(rgb(p.raised))
                                    .child(
                                        div()
                                            .h_full()
                                            .w(gpui::relative(v as f32 / 100.))
                                            .rounded_full()
                                            .bg(rgb(p.cyan)),
                                    ),
                            )
                        }),
                );
            }
            for (i, track) in self.download_queue.iter().enumerate() {
                let target = track.clone();
                jobs =
                    jobs.child(
                        row()
                            .child(label(track.title.clone()).flex_1())
                            .child(small("等待下载", p.muted))
                            .child(button(("download-dequeue", i), "移出队列").on_click(
                                cx.listener(move |m, _, _, cx| {
                                    m.download_queue.retain(|t| !t.same(&target));
                                    cx.notify();
                                }),
                            )),
                    );
            }
            for (i, track) in self.library.suspended_downloads.iter().enumerate() {
                if self
                    .downloading
                    .as_ref()
                    .is_some_and(|(active, _, _)| active.same(track))
                    || self.download_queue.iter().any(|queued| queued.same(track))
                {
                    continue;
                }
                let (resume, discard) = (track.clone(), track.clone());
                let described = resumable::partial_progress(&self.library.audio_path(track))
                    .map_or_else(
                        || "暂停或中断 · 需从头下载".into(),
                        |(current, total)| {
                            format!("已保留断点 · {:.0}%", current as f64 * 100. / total as f64)
                        },
                    );
                let busy = self.discarding_downloads.contains(&track.media_key());
                jobs = jobs.child(
                    row()
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .child(strong(track.title.clone()))
                                .child(small(described, p.muted)),
                        )
                        .child(
                            button(("resume-download", i), "继续下载")
                                .bg(rgb(p.raised))
                                .on_click(cx.listener(move |m, _, _, cx| {
                                    m.download(resume.clone());
                                    cx.notify();
                                })),
                        )
                        .child(
                            button(
                                ("discard-download", i),
                                if busy { "正在丢弃" } else { "丢弃断点" },
                            )
                            .on_click(cx.listener(
                                move |m, _, _, cx| {
                                    m.discard_download(discard.clone());
                                    cx.notify();
                                },
                            )),
                        ),
                );
            }
            for (i, (track, err)) in self.failed_downloads.iter().enumerate() {
                let target = track.clone();
                jobs = jobs.child(
                    row()
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .child(strong(track.title.clone()))
                                .child(small(err.clone(), p.accent)),
                        )
                        .child(
                            button(("download-retry", i), "重试")
                                .bg(rgb(p.raised))
                                .on_click(cx.listener(move |m, _, _, cx| {
                                    m.download(target.clone());
                                    cx.notify();
                                })),
                        ),
                );
            }
            result = result.child(
                col()
                    .gap_2()
                    .p_3()
                    .rounded_xl()
                    .border_1()
                    .border_color(rgb(p.line))
                    .bg(rgb(p.panel))
                    .child(strong("下载队列"))
                    .child(jobs),
            );
        }
        result
    }
    fn import_lyrics(&mut self, track: Track, cx: &mut Context<Self>) {
        if track.cid <= 0 {
            self.lyric_source_note = "请先播放一次，让应用确认具体分 P".into();
            cx.notify();
            return;
        }
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("导入当前歌曲的本地歌词".into()),
        });
        cx.spawn(async move |weak, cx| {
            let Ok(Ok(Some(paths))) = picker.await else {
                return;
            };
            let Some(path) = paths.first().cloned() else {
                return;
            };
            let result = cx
                .background_executor()
                .spawn(async move { music::read_lrc(&path) })
                .await;
            let _ = weak.update(cx, |m, cx| {
                let imported = match result {
                    Ok(lines) => {
                        m.library.lyrics.insert(track.media_key(), lines);
                        if m.queue
                            .get(m.index)
                            .is_some_and(|current| current.same(&track))
                        {
                            m.lyrics_online = false;
                        }
                        "本地歌词已导入".into()
                    }
                    Err(err) => err,
                };
                if m.lyrics_panel == Some(LyricsPanel::Sources)
                    && m.queue
                        .get(m.index)
                        .is_some_and(|current| current.same(&track))
                {
                    m.lyric_source_note = imported;
                }
                m.save();
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn float_lyric_buttons(&self, named: bool, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        row().flex_none().gap_1().child(
            row()
                .id("float-lyrics-toggle")
                .flex_none()
                .gap_1()
                .h(px(32.))
                .px_2()
                .rounded_lg()
                .cursor_pointer()
                .hover(|d| d.bg(rgba(0x899db824)))
                .child(icon(
                    "lyric-character",
                    17.,
                    if self.lyric_panel_open {
                        p.cyan
                    } else {
                        p.muted
                    },
                ))
                .when(named, |d| {
                    d.child(small(
                        "悬浮歌词",
                        if self.lyric_panel_open {
                            p.cyan
                        } else {
                            p.muted
                        },
                    ))
                })
                .tooltip(|_, cx| {
                    cx.new(|_| {
                        playback_detail::Tip(if cfg!(target_os = "macos") {
                            "桌面悬浮歌词 · ⌘⇧L"
                        } else {
                            "桌面悬浮歌词"
                        })
                    })
                    .into()
                })
                .on_click(cx.listener(|m, _, _, cx| m.floating_lyrics(cx))),
        )
    }
    pub(super) fn open_lyrics_panel(&mut self, panel: LyricsPanel) {
        self.close_lyrics_panel();
        self.lyrics_panel = Some(panel);
    }
    pub(super) fn close_lyrics_panel(&mut self) {
        self.lyrics_panel = None;
        self.lyric_edit = None;
        self.lyric_source_note.clear();
    }
    fn playback_choice_panel(&self, panel: LyricsPanel, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.palette();
        let (title, names, selected) = match panel {
            LyricsPanel::Sleep => (
                "睡眠定时",
                controls::MINUTES
                    .into_iter()
                    .map(|m| {
                        if m == 0 {
                            "关闭".to_owned()
                        } else {
                            format!("{m} 分钟")
                        }
                    })
                    .collect::<Vec<_>>(),
                self.sleep,
            ),
            LyricsPanel::Speed => (
                "播放倍速",
                controls::SPEED
                    .into_iter()
                    .map(|r| format!("{r}×"))
                    .collect::<Vec<_>>(),
                self.library.speed,
            ),
            LyricsPanel::Quality => (
                "在线音质",
                controls::QUALITY_NAMES
                    .into_iter()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
                self.library.quality,
            ),
            _ => return None,
        };
        let subtitle = match panel {
            LyricsPanel::Sleep if selected > 0 => {
                format!("当前设置：{} 分钟后暂停播放", controls::MINUTES[selected])
            }
            LyricsPanel::Sleep => "选择多久后暂停播放；不会退出应用。".into(),
            LyricsPanel::Speed => "播放速度立即生效。".into(),
            LyricsPanel::Quality => "在线曲目保持播放位置并切换音质；已下载的文件保持原样。".into(),
            _ => unreachable!(),
        };
        Some(self.dialog(
            title,
            col().gap_2().child(small(subtitle, p.muted)).children(
                names.into_iter().enumerate().map(|(i, label)| {
                    row()
                        .id(("lyrics-playback-choice", i))
                        .w_full()
                        .h(px(36.))
                        .px_3()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|d| d.bg(rgb(p.raised)))
                        .when(i == selected, |d| {
                            d.bg(rgb(p.raised)).text_color(rgb(p.cyan))
                        })
                        .child(div().flex_1().child(label))
                        .when(i == selected, |d| d.child(small("当前", p.cyan)))
                        .on_click(cx.listener(move |m, _, _, cx| {
                            match panel {
                                LyricsPanel::Sleep => m.set_sleep_option(i),
                                LyricsPanel::Speed => m.set_playback_speed(i),
                                LyricsPanel::Quality => m.set_playback_quality(i),
                                _ => return,
                            }
                            m.close_lyrics_panel();
                            cx.notify();
                        }))
                }),
            ),
            cx,
        ))
    }
    fn lyric_controls(&self, cx: &mut Context<Self>) -> Option<Div> {
        let panel = self.lyrics_panel?;
        if let Some(picker) = self.playback_choice_panel(panel, cx) {
            return Some(picker);
        }
        let t = self.queue.get(self.index)?;
        let p = self.palette();
        if panel == LyricsPanel::Timing {
            let offset = self.lyric_offset(t);
            let step = |id, label, delta, cx: &mut Context<Self>| {
                let track = t.clone();
                button(id, label)
                    .bg(rgb(p.raised))
                    .on_click(cx.listener(move |m, _, _, cx| {
                        if m.queue
                            .get(m.index)
                            .is_some_and(|x| x.media_key() == track.media_key())
                        {
                            m.tweak_lyrics(&track, delta);
                            cx.notify();
                        }
                    }))
            };
            return Some(
                col()
                    .absolute()
                    .top(px(74.))
                    .right(px(25.))
                    .w(px(325.))
                    .max_w(relative(0.9))
                    .occlude()
                    .gap_2()
                    .p_3()
                    .rounded_xl()
                    .shadow_lg()
                    .bg(rgb(p.panel))
                    .border_1()
                    .border_color(rgb(p.line))
                    .child(row().child(strong("调整歌词时间").flex_1()).child(
                        tool("timing-close", "x", p.muted).on_click(cx.listener(|m, _, _, cx| {
                            m.close_lyrics_panel();
                            cx.notify();
                        })),
                    ))
                    .child(
                        row()
                            .gap_1()
                            .child(step("timing-earlier", "提前 0.5 秒", Some(-500), cx))
                            .child(
                                strong(format!("{:+.1} 秒", offset as f64 / 1000.))
                                    .flex_1()
                                    .text_center(),
                            )
                            .child(step("timing-later", "延后 0.5 秒", Some(500), cx)),
                    )
                    .child(
                        row()
                            .gap_1()
                            .child(step("timing-fine-earlier", "提前 0.1 秒", Some(-100), cx))
                            .child(step("timing-reset", "重置", None, cx))
                            .child(step("timing-fine-later", "延后 0.1 秒", Some(100), cx)),
                    )
                    .child(small("边听边调，偏移只对当前歌曲生效。", p.muted)),
            );
        }
        if let Some(edit) = &self.lyric_edit {
            let field = |input: Entity<input::TextInput>| {
                div()
                    .min_w_0()
                    .w_full()
                    .border_1()
                    .border_color(rgb(p.line))
                    .rounded_md()
                    .bg(rgb(p.raised))
                    .px_2()
                    .py_1()
                    .child(input)
            };
            let form =
                col()
                    .gap_2()
                    .child(small(
                        "时间（分:秒.毫秒）与歌词；修改仅保存在本机。",
                        p.muted,
                    ))
                    .child(
                        row()
                            .child(div().w(px(110.)).child(field(edit.start.clone())))
                            .child(div().flex_1().min_w_0().child(field(edit.text.clone()))),
                    )
                    .when(!self.notice.is_empty(), |d| {
                        d.child(small(self.notice.clone(), p.accent))
                    })
                    .child(
                        row()
                            .gap_2()
                            .child(
                                button("lyric-edit-save", "保存")
                                    .bg(rgb(p.raised))
                                    .on_click(cx.listener(|m, _, w, cx| {
                                        if m.finish_lyric_edit(false, cx) {
                                            w.focus(&m.focus);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(button("lyric-edit-cancel", "返回歌词列表").on_click(
                                cx.listener(|m, _, w, cx| {
                                    m.lyric_edit = None;
                                    m.notice.clear();
                                    w.focus(&m.focus);
                                    cx.notify();
                                }),
                            ))
                            .when(edit.can_remove(), |d| {
                                d.child(
                                    button("lyric-edit-remove", "删除本行")
                                        .text_color(rgb(p.accent))
                                        .on_click(cx.listener(|m, _, w, cx| {
                                            if m.finish_lyric_edit(true, cx) {
                                                w.focus(&m.focus);
                                            }
                                            cx.notify();
                                        })),
                                )
                            }),
                    );
            return Some(self.dialog("编辑歌词", form, cx));
        }
        let p_track = t.clone();
        let add_track = t.clone();
        let imported = self
            .library
            .lyrics
            .get(&t.media_key())
            .is_some_and(|lines| !lines.is_empty());
        let mut lines = col()
            .id("lyrics-source-lines")
            .max_h(px(176.))
            .overflow_y_scroll()
            .gap_1();
        for (i, cue) in self.lyrics_source(t).iter().enumerate() {
            let track = t.clone();
            lines = lines.child(
                row()
                    .id(("lyrics-choose-line", i))
                    .h(px(32.))
                    .flex_none()
                    .gap_2()
                    .rounded_md()
                    .px_2()
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(p.raised)))
                    .child(small(format!("{:.1}s", cue.time_ms as f64 / 1000.), p.muted).w(px(51.)))
                    .child(small(cue.text.clone(), p.ink).flex_1().min_w_0().truncate())
                    .child(small("编辑", p.cyan))
                    .on_click(cx.listener(move |m, _, w, cx| {
                        m.begin_lyric_edit(&track, Some(i), w, cx);
                    })),
            );
        }
        let contents = col()
            .gap_3()
            .child(small(t.title.clone(), p.muted).truncate())
            .child(
                row()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        button("lyrics-import", "导入 LRC…")
                            .bg(rgb(p.raised))
                            .on_click(
                                cx.listener(move |m, _, _, cx| {
                                    m.import_lyrics(p_track.clone(), cx)
                                }),
                            ),
                    )
                    .child(
                        button(
                            "lyrics-online",
                            if self.caption_choices.is_empty() {
                                "读取 B 站字幕版本"
                            } else {
                                "刷新 B 站字幕版本"
                            },
                        )
                        .when(self.lyrics_online, |d| d.text_color(rgb(p.cyan)))
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.lyric_source_note.clear();
                            m.captions = true;
                            m.load_captions();
                            cx.notify();
                        })),
                    )
                    .when(imported, |d| {
                        d.child(
                            button("lyrics-local", "使用本地歌词")
                                .when(!self.lyrics_online, |d| d.text_color(rgb(p.cyan)))
                                .on_click(cx.listener(|m, _, _, cx| {
                                    m.lyric_source_note.clear();
                                    m.lyrics_online = false;
                                    m.caption_revision += 1;
                                    m.caption_msg.clear();
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .when(!self.lyric_source_note.is_empty(), |d| {
                d.child(small(self.lyric_source_note.clone(), p.cyan))
            })
            .when(!self.caption_msg.is_empty(), |d| {
                d.child(small(self.caption_msg.clone(), p.muted))
            })
            .when(!self.caption_choices.is_empty(), |d| {
                d.child(
                    col()
                        .id("lyric-subtitle-versions")
                        .max_h(px(120.))
                        .overflow_y_scroll()
                        .gap_1()
                        .children(self.caption_choices.iter().enumerate().map(|(i, version)| {
                            let text = if version.label.is_empty() {
                                &version.language
                            } else {
                                &version.label
                            };
                            row()
                                .id(("lyric-subtitle-version", i))
                                .flex_none()
                                .gap_2()
                                .rounded_md()
                                .px_2()
                                .py_1()
                                .cursor_pointer()
                                .hover(|d| d.bg(rgb(p.raised)))
                                .child(small(text.clone(), p.ink).flex_1())
                                .child(small(version.language.clone(), p.muted))
                                .child(small(
                                    if version.ai {
                                        "AI 字幕"
                                    } else {
                                        "非 AI 字幕"
                                    },
                                    p.cyan,
                                ))
                                .when(
                                    self.caption_selected == Some(i)
                                        && (self.lyrics_online || !imported),
                                    |d| d.child(small("当前", p.cyan)),
                                )
                                .on_click(cx.listener(move |m, _, _, cx| {
                                    m.select_caption_version(i, true);
                                    cx.notify();
                                }))
                        })),
                )
            })
            .child(div().border_t_1().border_color(rgb(p.line)))
            .child(row().child(strong("逐行编辑").flex_1()).child(
                button("lyric-add", "新增歌词").on_click(
                    cx.listener(move |m, _, w, cx| m.begin_lyric_edit(&add_track, None, w, cx)),
                ),
            ))
            .when(self.lyrics_source(t).is_empty(), |d| {
                d.child(small("当前没有可编辑的歌词。", p.muted))
            })
            .child(lines);
        Some(self.dialog("更换或编辑歌词", contents, cx))
    }
    pub(super) fn open_detail_download(&mut self, track: Track) {
        self.open_download_selection(vec![track]);
    }

    pub(super) fn open_download_selection(&mut self, tracks: Vec<Track>) {
        let capacity = 200usize.saturating_sub(self.download_queue.len());
        let tracks = download_library::select_download_jobs(tracks, capacity, |track| {
            self.can_queue_download(track)
                && !self
                    .library
                    .suspended_downloads
                    .iter()
                    .any(|t| t.same(track))
        });
        if tracks.is_empty() {
            self.go(7);
            self.set_offline_mode(download_library::Mode::All, None);
            self.notice = if capacity == 0 {
                "下载队列已满"
            } else {
                "没有新的曲目可加入下载；可在下载库继续暂停任务"
            }
            .into();
            return;
        }
        self.detail_download_quality = self.library.download_quality.min(music::QUALITY.len() - 1);
        self.detail_download = Some(tracks);
    }
    fn detail_download_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        let tracks = self.detail_download.as_ref()?;
        let start = tracks.clone();
        let summary = if tracks.len() == 1 {
            tracks[0].title.clone()
        } else {
            format!("已选 {} 首歌曲", tracks.len())
        };
        let p = self.palette();
        Some(
            self.dialog(
                "下载歌曲",
                col()
                    .gap_3()
                    .child(strong(summary))
                    .child(small("下载音质", p.muted))
                    .child(
                        self.setting_choices(
                            ["自动 · AAC", "流畅", "标准", "高品质"]
                                .into_iter()
                                .enumerate()
                                .map(|(i, label)| {
                                    self.setting_choice(
                                        ("detail-download-quality", i),
                                        label,
                                        self.detail_download_quality == i,
                                    )
                                    .on_click(cx.listener(
                                        move |m, _, _, cx| {
                                            m.detail_download_quality = i;
                                            cx.notify();
                                        },
                                    ))
                                }),
                        ),
                    )
                    .child(small(
                        "下载保留原始 AAC（.m4a），不改在线音质。要 MP3，可在下载页导出时转换。",
                        p.muted,
                    ))
                    .child(
                        row()
                            .gap_2()
                            .justify_end()
                            .child(
                                button("detail-download-cancel", "取消").on_click(cx.listener(
                                    |m, _, _, cx| {
                                        m.detail_download = None;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                button("detail-download-start", "开始下载")
                                    .bg(rgb(p.raised))
                                    .text_color(rgb(p.cyan))
                                    .on_click(cx.listener(move |m, _, _, cx| {
                                        m.library.download_quality = m.detail_download_quality;
                                        for track in &start {
                                            if m.can_queue_download(track) {
                                                m.library.download_selections.insert(
                                                    track.media_key(),
                                                    music::QUALITY[m.detail_download_quality],
                                                );
                                            }
                                        }
                                        m.save();
                                        m.go(7);
                                        m.set_offline_mode(download_library::Mode::All, None);
                                        m.enqueue_downloads(start.clone());
                                        cx.notify();
                                    })),
                            ),
                    ),
                cx,
            ),
        )
    }
    fn chapter_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        let chapters = self.visible_chapters();
        if !self.chapters.open || self.tab != DETAIL || chapters.is_empty() {
            return None;
        }
        let p = self.palette();
        let active =
            playback_detail::active_chapter(chapters, self.player.seconds.max(self.resume));
        let contents = col()
            .gap_2()
            .child(small("选择章节以跳到对应时间", p.muted))
            .child(
                col()
                    .id("chapter-list")
                    .max_h(px(270.))
                    .overflow_y_scroll()
                    .gap_1()
                    .children(chapters.iter().enumerate().map(|(index, chapter)| {
                        row()
                            .id(("chapter-jump", index))
                            .flex_none()
                            .min_h(px(36.))
                            .gap_3()
                            .px_2()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|d| d.bg(rgb(p.raised)))
                            .when(active == Some(index), |d| d.bg(rgb(p.raised)))
                            .child(small(time(chapter.start_ms / 1000), p.cyan).w(px(56.)))
                            .child(small(chapter.title.clone(), p.ink).flex_1())
                            .when(active == Some(index), |d| d.child(small("当前", p.cyan)))
                            .on_click(cx.listener(move |m, _, _, cx| {
                                m.jump_to_chapter(index);
                                cx.notify();
                            }))
                    })),
            );
        Some(self.dialog("章节", contents, cx))
    }

    fn detail(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        Self::visual_fixture_frame(w, "lyrics");
        Self::visual_fixture_frame(w, "immersive");
        let width = f32::from(w.viewport_size().width);
        let height = f32::from(w.viewport_size().height);
        let head = row()
            .w_full()
            .h(px(66.))
            .flex_none()
            .px(px(25.))
            .gap_2()
            .child(
                row().flex_1().min_w_0().child(
                    tool("close-lyrics-view", "chevron-down", p.ink)
                        .bg(rgba(if self.light() { 0x91a3b630 } else { 0xffffff12 }))
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.close_now_playing();
                            cx.notify();
                        })),
                ),
            )
            .child(small("正 在 播 放", p.muted).text_size(px(11.)).flex_none())
            .child(row().flex_1().min_w_0().justify_end().when(
                self.queue.get(self.index).is_some(),
                |d| {
                    let d = d.when(!self.visible_chapters().is_empty(), |d| {
                        d.child(
                            button("open-chapters", "章节")
                                .gap_1()
                                .child(icon("list-ordered", 15., p.cyan))
                                .on_click(cx.listener(|m, _, _, cx| {
                                    m.close_lyrics_panel();
                                    m.player_comments = None;
                                    m.menu = None;
                                    m.chapters.open = !m.chapters.open;
                                    cx.notify();
                                })),
                        )
                    });
                    let d = d.when(cfg!(any(target_os = "macos", windows)), |d| {
                        d.child(
                            tool("mini-player", "mini-player", p.muted)
                                .tooltip(|_, cx| {
                                    cx.new(|_| playback_detail::Tip("迷你播放器 · 置顶悬浮"))
                                        .into()
                                })
                                .on_click(cx.listener(|m, _, _w, cx| {
                                    #[cfg(target_os = "macos")]
                                    m.toggle_mini_player(cx);
                                    #[cfg(windows)]
                                    m.toggle_windows_mini(_w, cx);
                                })),
                        )
                    });
                    d.child(
                        tool("lyrics-tools", "ellipsis", p.ink).on_click(cx.listener(
                            |m, _, w, cx| {
                                if let Some(track) = m.queue.get(m.index).cloned() {
                                    m.player_comments = None;
                                    m.close_lyrics_panel();
                                    let anchor = point(w.viewport_size().width - px(39.), px(54.));
                                    m.show_context_menu(
                                        context_menu::Target::Lyrics(track),
                                        anchor,
                                        w,
                                        cx,
                                    );
                                }
                            },
                        )),
                    )
                },
            ));
        let Some(t) = self.queue.get(self.index).cloned() else {
            return col()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(head)
                .child(
                    col()
                        .flex_1()
                        .justify_center()
                        .items_center()
                        .gap_2()
                        .child(icon("audio-lines", 30., p.muted))
                        .child(strong("尚未播放"))
                        .child(small("从音乐列表选择一首歌，或打开播放队列。", p.muted)),
                );
        };
        let wide = width >= 850.;
        self.prepare_immersive_art(&t.cover);
        let art = self.detail_covers.get(&t.cover).and_then(Option::as_ref);
        let source_ratio = art.map_or(16. / 9., |art| art.ratio);
        let (art_width, art_height) =
            playback_detail::immersive_art_dimensions(width, height, source_ratio);
        let artwork = art.map_or_else(|| self.illustration.clone(), |art| art.image.clone());
        if account::fixture_view().as_deref() == Some("immersive") {
            static GEOMETRY: std::sync::Once = std::sync::Once::new();
            GEOMETRY.call_once(|| eprintln!("fixture immersive art: canvas={width:.0}x{height:.0} cover={art_width:.1}x{art_height:.1} source={source_ratio:.3} light={}", self.light()));
        }
        let media = div()
            .flex_none()
            .w(px(art_width))
            .h(px(art_height))
            .rounded(px(15.))
            .overflow_hidden()
            .shadow_lg()
            .bg(rgb(if self.light() { 0xdfebed } else { 0x12212b }))
            .child(
                img(artwork)
                    .size_full()
                    .rounded(px(15.))
                    .object_fit(ObjectFit::Contain),
            );
        let for_copy = t.clone();
        let for_creator = t.clone();
        let meta = col()
            .w(px((width * 0.342).clamp(240., 438.)))
            .min_h_0()
            .flex_none()
            .child(div().flex().justify_center().child(media))
            .child(
                col()
                    .pt(px(if height < 720. { 28. } else { 34. }))
                    .gap_2()
                    .child(
                        small("N O W   P L A Y I N G", p.muted)
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        row()
                            .min_w_0()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .line_clamp(2)
                                    .text_size(px((width * 0.022).clamp(22., 29.)))
                                    .line_height(relative(1.26))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.ink))
                                    .child(t.title.clone()),
                            )
                            .when(playback_detail::is_bili_track(&t), |d| {
                                d.child(
                                    tool("copy-current-track", "copy", p.muted)
                                        .flex_none()
                                        .tooltip(|_, cx| {
                                            cx.new(|_| playback_detail::Tip("复制视频链接")).into()
                                        })
                                        .on_click(cx.listener(move |m, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                format!(
                                                    "https://www.bilibili.com/video/{}",
                                                    for_copy.bv
                                                ),
                                            ));
                                            m.notice = "已复制视频链接".into();
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                    .when(!t.artist.is_empty(), |d| {
                        d.child(
                            row()
                                .id("player-creator")
                                .when(playback_detail::is_bili_track(&for_creator), |d| {
                                    d.cursor_pointer()
                                        .tooltip(|_, cx| {
                                            cx.new(|_| playback_detail::Tip("查看 UP 主")).into()
                                        })
                                        .on_click(cx.listener(move |m, _, _, cx| {
                                            m.open_player_creator(for_creator.clone());
                                            cx.notify();
                                        }))
                                })
                                .gap_1()
                                .child(
                                    small("UP", p.muted)
                                        .text_size(px(9.))
                                        .rounded_sm()
                                        .px_1()
                                        .border_1()
                                        .border_color(rgb(p.line)),
                                )
                                .child(
                                    small(t.artist.clone(), p.muted)
                                        .text_size(px(13.))
                                        .min_w_0()
                                        .truncate(),
                                ),
                        )
                    }),
            );
        let offset = self.lyric_offset(&t);
        let mut lyrics = col()
            .relative()
            .min_w_0()
            .min_h_0()
            .flex_1()
            .overflow_hidden();
        let lines = self.lyrics_source(&t);
        if !lines.is_empty() {
            let ms = (self.player.seconds.max(self.resume) * 1000.) as u64;
            let current = lyrics::active_cue(lines, ms, offset);
            let start = lyrics::nearest_cue(lines, ms, offset).saturating_sub(3);
            let size = (width * 0.023).clamp(19., 30.);
            let row_height = size * 1.42 + 21.;
            let focus_index = lyrics::nearest_cue(lines, ms, offset);
            let lead = ((height - 146.) * 0.39 - ((focus_index - start) as f32 + 0.5) * row_height)
                .max(10.);
            let reduce_motion = lyrics::reduce_motion();
            let active_ink = if self.light() { 0x075b70 } else { 0xb4f3e9 };
            let inset_left = if wide { width * 0.07 } else { width * 0.12 };
            let inset_right = if wide { width * 0.09 } else { width * 0.12 };
            let mut content = col()
                .w_full()
                .flex_none()
                .pt(px(lead))
                .pb_4()
                .pl(px(inset_left))
                .pr(px(inset_right));
            let visible_lines = lines[start..lines.len().min(start + 14)].to_vec();
            for (i, line) in (start..).zip(visible_lines) {
                let seconds = lyrics::cue_start(line.time_ms, offset) as f64 / 1000.;
                let active = current == Some(i);
                let visual = lyrics::line_focus(i, current);
                let font = size * visual.scale;
                let text_ink = if active { active_ink } else { p.ink };
                if account::fixture_view().as_deref() == Some("lyrics")
                    && let Some(current) = current
                {
                    static LOGGED: std::sync::atomic::AtomicU32 =
                        std::sync::atomic::AtomicU32::new(0);
                    let distance = i.abs_diff(current);
                    if distance < 5
                        && LOGGED.fetch_or(1 << distance, std::sync::atomic::Ordering::Relaxed)
                            & (1 << distance)
                            == 0
                    {
                        eprintln!(
                            "fixture lyric focus font: distance={distance} scale={:.3} points={font:.2}",
                            visual.scale
                        );
                    }
                }
                let text = div()
                    .relative()
                    .min_w_0()
                    .w_full()
                    .opacity(visual.opacity)
                    .text_size(px(font))
                    .child(
                        div()
                            .w_full()
                            .line_clamp(2)
                            .text_color(rgb(text_ink))
                            .line_height(relative(1.42))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(line.text.clone()),
                    );
                #[cfg(target_os = "macos")]
                let text =
                    {
                        let pane = width * if wide { 0.575 } else { 1. };
                        let visible = (pane - inset_left - inset_right - 30.).floor() as i32;
                        if let Some((blurred, mask_width, mask_height)) = self
                            .lyric_blur_cache
                            .image(&line.text, visible, font, text_ink, visual.blur, w)
                        {
                            div().relative().w_full().child(text.opacity(0.)).child(
                                img(blurred)
                                    .absolute()
                                    .left(px(-8.))
                                    .top(px(-6.))
                                    .w(px(mask_width))
                                    .h(px(mask_height))
                                    .opacity(visual.opacity),
                            )
                        } else {
                            text
                        }
                    };
                let text = if active && !reduce_motion {
                    text.with_animation(
                        ("lyric-line-enter", self.play_id as usize ^ i.rotate_left(9)),
                        Animation::new(Duration::from_millis(280))
                            .with_easing(|t| 1. - (1. - t).powi(3)),
                        move |d, t| {
                            d.opacity(0.68 + t * 0.32)
                                .text_size(px(font * (0.965 + t * 0.035)))
                        },
                    )
                    .into_any_element()
                } else {
                    text.into_any_element()
                };
                content = content.child(
                    row()
                        .w_full()
                        .min_h(px(row_height))
                        .flex_none()
                        .gap_1()
                        .rounded_xl()
                        .child(
                            col()
                                .id(("lyric", i))
                                .flex_1()
                                .min_w_0()
                                .cursor_pointer()
                                .rounded_xl()
                                .px(px(14.))
                                .py(px(9.))
                                .hover(|d| d.bg(rgba(0x7892a51a)))
                                .child(text)
                                .on_click(cx.listener(move |m, _, _, cx| {
                                    if m.player.duration > 0. {
                                        let seconds = seconds.min(m.player.duration);
                                        m.player.seek(seconds / m.player.duration);
                                        m.player.seconds = seconds;
                                        m.resume = 0.;
                                        m.resume_hold = None;
                                        m.explicit_resume = false;
                                        m.player.release_start_hold();
                                    } else if let Some(t) = m.queue.get(m.index) {
                                        m.resume = seconds.min(t.seconds as f64);
                                        m.explicit_resume = true;
                                    }
                                    m.save();
                                    cx.notify();
                                })),
                        ),
                );
            }
            // Absolute scroll region is sized by its visible pane, not the intrinsic
            // height of the lyric list. The clip applies before any line animation.
            let scroll = col()
                .id("lyric-neighborhood")
                .absolute()
                .inset_0()
                .overflow_x_hidden()
                .overflow_y_scroll();
            let scroll = if start > 0 && !reduce_motion {
                scroll.child(
                    content.with_animation(
                        ("lyric-focus-scroll", start),
                        Animation::new(Duration::from_millis(300))
                            .with_easing(|t| 1. - (1. - t).powi(3)),
                        move |d, t| d.pt(px(lead + row_height * (1. - t))),
                    ),
                )
            } else {
                scroll.child(content)
            };
            let clip = div()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_hidden();
            let clip = if account::fixture_view().as_deref() == Some("lyrics") {
                static LAYOUT_CHECK: std::sync::Once = std::sync::Once::new();
                clip.on_children_prepainted(|children, w, _| {
                    if let Some(child) = children.first() {
                        let mask = w.content_mask().bounds;
                        LAYOUT_CHECK.call_once(|| {
                            assert!(child.origin.y >= px(65.));
                            assert!(child.bottom() <= w.viewport_size().height - px(79.));
                            assert!(
                                mask.origin.y >= child.origin.y && mask.bottom() <= child.bottom()
                            );
                            eprintln!(
                                "fixture lyric viewport: top={} bottom={} client={} clipped=true",
                                f32::from(child.origin.y),
                                f32::from(child.bottom()),
                                f32::from(w.viewport_size().height)
                            );
                        });
                    }
                })
            } else {
                clip
            };
            lyrics = lyrics.child(clip.child(scroll));
        } else {
            let state = if self.captions {
                self.caption_ui
            } else {
                lyrics::CaptionUi::Idle
            };
            let (title, explanation) = state.empty_copy();
            lyrics = lyrics.child(
                col()
                    .pt(px(((height - 146.) * 0.32).max(28.)))
                    .pl(px(width * 0.07))
                    .pr(px(width * 0.10))
                    .gap_3()
                    .child(
                        div()
                            .text_color(rgb(p.ink))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(22.))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_color(rgb(p.muted))
                            .text_size(px(13.))
                            .child(explanation),
                    )
                    .child(
                        row().child(
                            button("empty-lyrics-sources", "歌词来源")
                                .text_color(rgb(p.cyan))
                                .border_1()
                                .border_color(rgb(p.line))
                                .on_click(cx.listener(|m, _, _, cx| {
                                    m.open_lyrics_panel(LyricsPanel::Sources);
                                    cx.notify();
                                })),
                        ),
                    ),
            );
        }
        col()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(head)
            .when(!self.notice.is_empty(), |d| {
                d.child(
                    row()
                        .px_5()
                        .pt_2()
                        .child(small(self.notice.clone(), p.ink).flex_1())
                        .child(
                            button("detail-dismiss-notice", "关闭").on_click(cx.listener(
                                |m, _, _, cx| {
                                    m.notice.clear();
                                    cx.notify();
                                },
                            )),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .gap_0()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when(wide, |d| {
                        d.child(
                            col()
                                .w(px(width * 0.425))
                                .h_full()
                                .flex_none()
                                .min_h_0()
                                .justify_center()
                                .items_center()
                                .overflow_hidden()
                                .child(meta),
                        )
                    })
                    .child(lyrics),
            )
    }
    fn content(&mut self, w: &Window, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        if self.tab == SETTINGS {
            Self::visual_fixture_frame(w, "settings");
        }
        if self.tab == 0 && !self.results.is_empty() {
            Self::visual_fixture_frame(w, "search-cards");
        }
        if self.tab == 7 && !self.list().is_empty() {
            Self::visual_fixture_frame(w, "offline-audit");
        }
        if self.tab == 5 && self.account.selected.is_none() {
            Self::visual_fixture_frame(w, "favorites");
        }
        let n = self.list().len();
        let wide = w.viewport_size().width > px(1050.);
        let mut body = col().min_w_0().flex_1().px_6().pb_4().child(self.top(cx));
        let mut stage = col().flex_1().min_h_0().gap_3();
        if self.tab == HOME && self.adding.is_none() {
            stage = stage.child(self.home(
                f32::from(w.viewport_size().width),
                !wide || w.viewport_size().height < px(745.),
                cx,
            ));
        } else if self.tab != SETTINGS
            && !matches!(self.tab, 1 | 2 | 7)
            && (self.tab != 5 || self.account.selected.is_some())
        {
            let title = if self.tab == 5 && self.account.name.is_empty() {
                "B 站扫码登录"
            } else if self.tab == SETTINGS {
                "设置"
            } else if self.tab == DETAIL {
                "正在播放"
            } else {
                TABS[self.tab]
            };
            let mut heading = row()
                .h_10()
                .flex_none()
                .child(strong(title).text_size(px(23.)))
                .child(
                    label(if self.tab == 0 {
                        self.query.clone()
                    } else if n > 0 {
                        format!("{n} 首")
                    } else {
                        String::new()
                    })
                    .flex_1()
                    .min_w_0(),
                );
            if n > 0 && self.adding.is_none() {
                if matches!(self.tab, 0..=2 | 4..=6) {
                    heading = heading.child(
                        button("batch-download", "下载全部")
                            .bg(rgb(p.raised))
                            .on_click(cx.listener(|m, _, _, cx| {
                                m.open_download_selection(m.list().to_vec());
                                cx.notify();
                            })),
                    );
                }
                heading = heading.child(
                    row()
                        .id("play-all")
                        .px_4()
                        .h_9()
                        .cursor_pointer()
                        .gap_2()
                        .rounded_lg()
                        .bg(rgb(CORAL))
                        .text_color(rgb(0x07141a))
                        .child(icon("play-fill", 14., 0x07141a))
                        .child(strong("播放全部"))
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.play_all_from_view();
                            cx.notify()
                        })),
                );
            }
            stage = stage.child(heading);
        }
        if matches!(self.tab, 1 | 2 | 7) && self.adding.is_none() {
            stage = stage.child(
                row()
                    .flex_none()
                    .gap_5()
                    .border_b_1()
                    .border_color(rgb(p.line))
                    .children(
                        [(1, "已收藏"), (2, "最近播放"), (7, "下载")]
                            .into_iter()
                            .map(|(i, name)| {
                                button(("lib-tab", i), name)
                                    .rounded(px(0.))
                                    .px_1()
                                    .h(px(41.))
                                    .text_color(rgb(if i == self.tab { p.ink } else { p.muted }))
                                    .when(i == self.tab, |d| {
                                        d.border_b_2().border_color(rgb(p.cyan))
                                    })
                                    .on_click(cx.listener(move |m, _, _, cx| {
                                        m.go(i);
                                        if i == 7 {
                                            m.set_offline_mode(download_library::Mode::All, None);
                                        }
                                        cx.notify();
                                    }))
                            }),
                    ),
            );
        }
        stage = self.toolbar(stage, cx);
        if matches!(self.tab, 1 | 2) {
            stage = stage.child(self.library_view_tools(cx));
        }
        if self.tab == 7 && self.adding.is_none() {
            stage = stage
                .child(self.offline_modes(cx))
                .when(
                    self.offline_mode == download_library::Mode::All
                        || self.offline_group.is_some(),
                    |d| d.child(self.library_view_tools(cx)),
                )
                .child(self.download_center(cx));
        }
        if self.tab == 6 && self.playlist.is_empty() {
            stage = stage.child(self.playlists(cx))
        } else if self.tab == 5 && self.account.selected.is_none() {
            // The folder picker is a modal layer, rather than an inline text list.
        } else if self.tab == SETTINGS {
            stage = stage.child(self.settings(cx))
        } else if self.tab == 7
            && self.offline_mode != download_library::Mode::All
            && self.offline_group.is_none()
        {
            stage = stage.child(self.offline_group_cards(cx))
        } else if n > 0 {
            let id = self.tab + 10 * (self.list_id + self.search_id + self.folder_id) as usize;
            let has_more_row = self.tab == 0 && self.more;
            stage = stage.child(
                col()
                    .min_h_0()
                    .flex_1()
                    .when(!matches!(self.tab, 0 | 7), |d| d.child(self.header(wide)))
                    .child(
                        uniform_list(
                            ("rows", id),
                            n + usize::from(has_more_row),
                            cx.processor(move |m, r: std::ops::Range<usize>, w, cx| {
                                if has_more_row
                                    && r.contains(&n)
                                    && !m.search_loading
                                    && m.search_status.is_empty()
                                {
                                    let expected = (m.search_id, m.page);
                                    cx.on_next_frame(w, move |m, _, cx| {
                                        if expected == (m.search_id, m.page)
                                            && m.search_status.is_empty()
                                        {
                                            m.load_more_search();
                                            cx.notify();
                                        }
                                    });
                                }
                                r.map(|i| {
                                    if i < n {
                                        m.track_row(i, wide, cx)
                                    } else {
                                        let p = m.palette();
                                        let text = if m.search_loading {
                                            "正在加载更多…"
                                        } else if m.search_status.is_empty() {
                                            "加载更多"
                                        } else {
                                            "重试加载"
                                        };
                                        row()
                                            .w_full()
                                            .h(px(52.))
                                            .child(
                                                small(
                                                    if m.search_status.is_empty()
                                                        || m.search_loading
                                                    {
                                                        format!("已加载 {} 页", m.page)
                                                    } else {
                                                        m.search_status.clone()
                                                    },
                                                    p.muted,
                                                )
                                                .flex_1(),
                                            )
                                            .child(button("search-load-more", text).on_click(
                                                cx.listener(|m, _, _, cx| {
                                                    m.load_more_search();
                                                    cx.notify();
                                                }),
                                            ))
                                    }
                                })
                                .collect()
                            }),
                        )
                        .flex_1(),
                    ),
            )
        } else {
            let msg = if matches!(self.tab, 1 | 2 | 7) && !self.library_query.is_empty() {
                "此列表没有匹配的歌曲"
            } else if self.tab == 0 && !self.search_status.is_empty() {
                self.search_status.as_str()
            } else if matches!(self.tab, 4 | 5) && !self.status.is_empty() {
                self.status.as_str()
            } else {
                [
                    "输入关键词、BV 号或 B 站链接",
                    "点击播放栏的爱心收藏歌曲",
                    "听过的音乐会出现在这里",
                    "还没有加入歌曲",
                    "暂无分 P",
                    "收藏夹为空",
                    "在歌曲旁点击文件夹图标加入歌单",
                    "在歌曲的「…」菜单中选择下载到本地",
                    "播放后，这里会显示最近听过的音乐",
                ][self.tab]
            };
            if self.tab == HOME {
                stage = stage.child(self.header(wide))
            }
            stage = stage.child(
                col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(icon("audio-lines", 26., p.muted))
                    .child(label(msg.to_owned()).text_color(rgb(p.muted)))
                    .when(self.tab == 0 && self.query.is_empty(), |d| {
                        d.child(
                            row().children(
                                ["纯音乐", "爵士乐", "古典钢琴", "游戏原声"]
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, q)| {
                                        button(("tag", i), q).bg(rgb(p.raised)).on_click(
                                            cx.listener(move |m, _, _, cx| {
                                                m.submit_discovery(q, cx);
                                                cx.notify()
                                            }),
                                        )
                                    }),
                            ),
                        )
                    }),
            );
        }
        body = body.child(stage);
        if !self.notice.is_empty() {
            body = body.child(row().child(label(self.notice.clone()).flex_1()).child(
                tool("dismiss", "x", p.muted).on_click(cx.listener(|m, _, _, cx| {
                    m.notice.clear();
                    cx.notify()
                })),
            ))
        }
        if !self.error.is_empty() {
            body = body.child(label(self.error.clone()).text_color(rgb(p.accent)))
        }
        body
    }
}
impl Render for Music {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(windows)]
        windows_shell::refresh(w, self.light());
        let p = self.palette();
        #[cfg(windows)]
        if self.windows_mini_view_active(w, cx) {
            return self.windows_mini_view(w, cx);
        }
        let mut main = div().relative().flex().flex_1().min_h_0().overflow_hidden();
        if self.tab == DETAIL {
            main = main.child(self.detail(w, cx));
        } else {
            main = main
                .child(self.rail(cx))
                .when(w.viewport_size().width >= px(980.), |d| {
                    d.child(self.sidebar(cx))
                })
                .child(self.content(w, cx));
        }
        if self.drawer {
            main = main.child(self.queue_panel(cx))
        }
        if self.tab == DETAIL && self.player_comments.is_some() {
            main = main.child(self.player_comments_overlay(cx));
        }
        let wash = (self.tab == DETAIL)
            .then(|| {
                self.queue
                    .get(self.index)
                    .and_then(|track| {
                        self.detail_covers
                            .get(&track.cover)
                            .and_then(Option::as_ref)
                            .and_then(|art| art.wash.as_ref())
                            .or_else(|| self.cover_washes.get(&track.cover))
                    })
                    .cloned()
            })
            .flatten();
        let mut root = col()
            .size_full()
            .relative()
            .bg(if self.tab == DETAIL {
                if self.light() {
                    gradient(p.hero, p.bg)
                } else {
                    gradient(0x2e3a45, 0x161e2b)
                }
            } else {
                rgb(p.bg).into()
            })
            .text_color(rgb(p.ink))
            .text_size(px(13.))
            .key_context("Desktop")
            .track_focus(&self.focus)
            .on_action(cx.listener(|m, _: &Submit, w, cx| {
                if m.library_filter_open && m.library_filter.focus_handle(cx).is_focused(w) {
                    return;
                }
                if m.tab == 5 && m.account.selected.is_none() {
                    return;
                }

                if m.export_form
                    .as_ref()
                    .is_some_and(|f| f.path.focus_handle(cx).is_focused(w))
                {
                    m.begin_export_copy(w, cx);
                    return;
                }
                if m.player_metadata.is_some() {
                    m.save_player_metadata(w, cx);
                    return;
                }
                if m.lyric_edit.as_ref().is_some_and(|edit| {
                    edit.start.focus_handle(cx).is_focused(w)
                        || edit.text.focus_handle(cx).is_focused(w)
                }) {
                    if m.finish_lyric_edit(false, cx) {
                        w.focus(&m.focus);
                    }
                    cx.notify();
                    return;
                }
                if m.playlist_rename
                    .as_ref()
                    .is_some_and(|field| field.focus_handle(cx).is_focused(w))
                {
                    if m.finish_playlist_rename(cx) {
                        w.focus(&m.focus);
                    }
                    cx.notify();
                    return;
                }
                if (m.adding.is_some() || m.tab == 6 && m.playlist.is_empty())
                    && m.name.focus_handle(cx).is_focused(w)
                {
                    m.create_playlist(cx)
                } else {
                    m.search(cx)
                }
                w.focus(&m.focus);
                cx.notify()
            }))
            .on_action(cx.listener(|m, _: &Find, w, cx| {
                m.find(w, cx);
                cx.notify()
            }))
            .on_action(cx.listener(|m, _: &Escape, w, cx| {
                m.back();
                w.focus(&m.focus);
                cx.notify()
            }))
            .on_action(cx.listener(|m, _: &ToggleFloatingLyrics, _, cx| m.floating_lyrics(cx)))
            .on_action(cx.listener(|m, _: &MediaToggle, _, cx| {
                m.toggle_play();
                cx.notify()
            }))
            .on_action(cx.listener(|m, _: &NextTrack, _, cx| {
                m.step(true);
                cx.notify()
            }))
            .on_action(cx.listener(|m, _: &PrevTrack, _, cx| {
                m.step(false);
                cx.notify()
            }))
            .on_action(cx.listener(|m, _: &MenuUp, _, cx| m.cycle_menu(false, cx)))
            .on_action(cx.listener(|m, _: &MenuDown, _, cx| m.cycle_menu(true, cx)))
            .on_action(cx.listener(|m, _: &MenuEnter, w, cx| m.submit_menu(w, cx)))
            .when_some(wash, |d, wash| {
                d.child(
                    div().absolute().inset_0().overflow_hidden().child(
                        img(wash)
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .opacity(if self.light() { 0.27 } else { 0.32 }),
                    ),
                )
            })
            .when(cfg!(target_os = "macos"), |d| {
                #[cfg(target_os = "macos")]
                let d = d.child(
                    div().h(px(30.)).flex_none().pl(px(78.)).child(
                        div()
                            .size_full()
                            .on_mouse_down(MouseButton::Left, |_, w, _| {
                                mini_player::drag_main_titlebar(w);
                            }),
                    ),
                );
                d
            })
            .child(main)
            .child(self.bar(cx));
        if self.tab == 5 && self.account.selected.is_none() {
            root = root.child(self.account_panel(w, cx));
        }
        if let Some(menu) = &self.menu {
            root = root.child(self.context_menu(menu, w, cx));
        }
        if let Some(dialog) = self.diagnostic_dialog(cx) {
            root = root.child(dialog);
        }
        if let Some(dialog) = self.lyric_controls(cx) {
            root = root.child(dialog);
        }
        if let Some(dialog) = self.player_creator_dialog(cx) {
            root = root.child(dialog);
        }
        if let Some(dialog) = self.player_metadata_dialog(cx) {
            root = root.child(dialog);
        }
        if let Some(dialog) = self.chapter_dialog(cx) {
            root = root.child(dialog);
        }
        if let Some(dialog) = self.detail_download_dialog(cx) {
            root = root.child(dialog);
        }
        if let Some(dialog) = self.library_dialog(cx) {
            root = root.child(dialog);
        }
        root
    }
}
