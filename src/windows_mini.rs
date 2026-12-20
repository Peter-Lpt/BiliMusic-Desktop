use super::*;
use desktop::{icon, small, strong, tool};

#[path = "windows_mini_window.rs"]
mod native;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Pane {
    #[default]
    Closed,
    Queue,
    Volume,
}
impl Pane {
    fn height(self) -> usize {
        match self {
            Self::Closed => 72,
            Self::Queue => 304,
            Self::Volume => 108,
        }
    }
}

#[derive(Default)]
pub(super) struct MiniMode {
    main: Option<native::MainPlacement>,
    changing: bool,
    pane: Pane,
    inline_lyrics: bool,
}
impl MiniMode {
    pub(super) fn visible(&self) -> bool {
        self.main.is_some()
    }
}

impl Music {
    pub(super) fn toggle_windows_mini(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.windows_mini.changing {
            return;
        }
        let Some(hwnd) = native::handle(w) else {
            self.notice = "无法切换迷你播放器窗口".into();
            cx.notify();
            return;
        };
        let prior = self.windows_mini.main;
        self.windows_mini.changing = true;
        self.drag = None;
        self.menu = None;
        self.drawer = false;
        // Win32 emits WM_SIZE synchronously: defer native calls until the
        // current GPUI action/window borrow has finished.
        cx.spawn(async move |entity, cx| {
            let changed = match prior {
                None => native::enter(hwnd).map(Some),
                Some(main) => native::restore(hwnd, main).map(|()| None),
            };
            let _ = entity.update(cx, |app, cx| {
                app.windows_mini.changing = false;
                match changed {
                    Ok(main) => {
                        app.windows_mini.main = main;
                        app.windows_mini.pane = Pane::Closed;
                    }
                    Err(_) => app.notice = "无法切换迷你播放器窗口".into(),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn hide_windows_mini(&self, w: &Window, cx: &mut Context<Self>) {
        if self.windows_mini.visible()
            && let Some(hwnd) = native::handle(w)
        {
            cx.spawn(async move |_, _| native::hide(hwnd)).detach();
        }
    }

    pub(super) fn windows_mini_view_active(&mut self, w: &Window, cx: &mut Context<Self>) -> bool {
        let Some(main) = self.windows_mini.main else {
            return false;
        };
        let Some(hwnd) = native::handle(w) else {
            return false;
        };
        if native::compact(hwnd) {
            return true;
        }
        if !self.windows_mini.changing {
            self.windows_mini.changing = true;
            cx.spawn(async move |entity, cx| {
                let repaired = native::repair(hwnd).is_ok();
                if !repaired {
                    let _ = native::restore(hwnd, main);
                }
                let _ = entity.update(cx, |app, cx| {
                    app.windows_mini.changing = false;
                    if !repaired {
                        app.windows_mini.main = None;
                        app.notice = "系统未能保持迷你窗口尺寸，已恢复主窗口".into();
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        false
    }

    fn set_mini_pane(&mut self, requested: Pane, w: &Window, cx: &mut Context<Self>) {
        if self.windows_mini.changing || !self.windows_mini.visible() {
            return;
        }
        let Some(hwnd) = native::handle(w) else {
            return;
        };
        let pane = if requested == self.windows_mini.pane {
            Pane::Closed
        } else {
            requested
        };
        self.windows_mini.changing = true;
        self.drag = None;
        cx.spawn(async move |entity, cx| {
            let applied = native::resize(hwnd, pane.height()).is_ok();
            let _ = entity.update(cx, |app, cx| {
                app.windows_mini.changing = false;
                if applied {
                    app.windows_mini.pane = pane;
                } else {
                    app.notice = "无法调整迷你播放器窗口".into();
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn windows_mini_view(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let track = self.queue.get(self.index).cloned();
        let ready = track.is_some();
        let position = self.player.seconds.max(self.resume);
        let (title, subtitle, cover, seconds) = track
            .as_ref()
            .map(|t| {
                let lines = self.lyrics_source(t);
                let cue = if self.windows_mini.inline_lyrics {
                    lyrics::active_cue(lines, (position * 1000.) as u64, self.lyric_offset(t))
                        .map(|i| lines[i].text.as_str())
                        .filter(|line| !line.is_empty())
                } else {
                    None
                };
                (
                    t.title.clone(),
                    cue.unwrap_or(&t.artist).to_owned(),
                    t.cover.as_str(),
                    t.seconds,
                )
            })
            .unwrap_or(("BiliMusic".into(), "选择歌曲后播放".into(), "", 0));
        let liked = track
            .as_ref()
            .is_some_and(|t| self.library.likes.iter().any(|x| x.same(t)));
        let playing = self.active();
        let art = self.cover(cover, 42.);
        let duration = if self.player.duration > 0. {
            self.player.duration
        } else {
            seconds as f64
        };
        let ratio = (position / duration.max(1.)).clamp(0., 1.) as f32;
        let pane = self.windows_mini.pane;
        let button = |id, name, hint, color, width| {
            tool(id, name, color)
                .w(px(width))
                .h(px(28.))
                .rounded_md()
                .tooltip(move |_, cx| cx.new(|_| playback_detail::Tip(hint)).into())
        };
        let left = |id, name, tip, top| {
            row()
                .id(id)
                .absolute()
                .left(px(6.))
                .top(px(top))
                .w(px(14.))
                .h(px(20.))
                .justify_center()
                .cursor_pointer()
                .rounded_sm()
                .hover(|s| s.bg(rgba(0x899db824)))
                .child(icon(name, 11., p.muted))
                .tooltip(move |_, cx| cx.new(|_| playback_detail::Tip(tip)).into())
        };
        let strip = div()
            .relative()
            .w_full()
            .h(px(72.))
            .flex_none()
            .child(
                left("win-mini-hide", "x", "隐藏迷你播放器", 13.)
                    .on_click(cx.listener(|m, _, w, cx| m.hide_windows_mini(w, cx))),
            )
            .child(
                left("win-mini-restore", "maximize-2", "恢复完整窗口", 33.)
                    .on_click(cx.listener(|m, _, w, cx| m.toggle_windows_mini(w, cx))),
            )
            .child(
                div()
                    .id("win-mini-cover")
                    .absolute()
                    .left(px(27.))
                    .top(px(13.))
                    .child(art)
                    .when(ready, |d| {
                        d.cursor_pointer()
                            .tooltip(|_, cx| cx.new(|_| playback_detail::Tip("小窗内歌词")).into())
                            .on_click(cx.listener(|m, _, _, cx| {
                                m.windows_mini.inline_lyrics = !m.windows_mini.inline_lyrics;
                                cx.notify();
                            }))
                    }),
            )
            .child(
                div()
                    .absolute()
                    .left(px(76.))
                    .top(px(10.))
                    .w(px(205.))
                    .child(strong(title).text_size(px(13.)).line_height(px(17.)))
                    .child(small(subtitle, p.muted).truncate().line_height(px(15.))),
            )
            .child(
                row()
                    .absolute()
                    .left(px(282.))
                    .top(px(13.))
                    .gap(px(0.))
                    .child(
                        button(
                            "win-mini-favorite",
                            if liked { "heart-fill" } else { "heart" },
                            if liked { "取消喜欢" } else { "喜欢" },
                            if liked { p.accent } else { p.muted },
                            24.,
                        )
                        .on_click(cx.listener(|m, _, _, cx| {
                            if let Some(t) = m.queue.get(m.index).cloned() {
                                m.like(t);
                                cx.notify();
                            }
                        })),
                    )
                    .child(
                        button("win-mini-prev", "skip-back", "上一首", p.muted, 24.).on_click(
                            cx.listener(|m, _, _, cx| {
                                m.step(false);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        button(
                            "win-mini-play",
                            if playing { "pause" } else { "play-fill" },
                            if playing { "暂停" } else { "播放" },
                            p.ink,
                            30.,
                        )
                        .on_click(cx.listener(|m, _, _, cx| {
                            if !m.queue.is_empty() {
                                m.toggle_play();
                                cx.notify();
                            }
                        })),
                    )
                    .child(
                        button("win-mini-next", "skip-forward", "下一首", p.muted, 24.).on_click(
                            cx.listener(|m, _, _, cx| {
                                m.step(true);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        button(
                            "win-mini-queue",
                            "list-ordered",
                            "播放队列",
                            if pane == Pane::Queue { p.cyan } else { p.muted },
                            24.,
                        )
                        .on_click(cx.listener(|m, _, w, cx| m.set_mini_pane(Pane::Queue, w, cx))),
                    )
                    .child(
                        button(
                            "win-mini-float",
                            "captions",
                            "桌面悬浮歌词",
                            if self.lyric_panel_open {
                                p.cyan
                            } else {
                                p.muted
                            },
                            24.,
                        )
                        .on_click(cx.listener(|m, _, _, cx| m.floating_lyrics(cx))),
                    )
                    .child(
                        button(
                            "win-mini-volume",
                            if self.player.volume <= 0. {
                                "volume-x"
                            } else {
                                "volume-2"
                            },
                            "音量",
                            if pane == Pane::Volume {
                                p.cyan
                            } else {
                                p.muted
                            },
                            30.,
                        )
                        .on_click(cx.listener(|m, _, w, cx| m.set_mini_pane(Pane::Volume, w, cx))),
                    ),
            )
            .child(
                row()
                    .absolute()
                    .left(px(75.))
                    .top(px(49.))
                    .w(px(390.))
                    .when(ready, |d| {
                        d.child(self.slider_style(false, ratio, true, cx))
                    })
                    .when(!ready, |d| {
                        d.h_4()
                            .child(div().w_full().h(px(2.)).rounded_full().bg(rgb(p.line)))
                    }),
            );
        col()
            .size_full()
            .overflow_hidden()
            .bg(rgb(p.panel))
            .text_color(rgb(p.ink))
            .key_context("Desktop")
            .track_focus(&self.focus)
            .on_action(cx.listener(|m, _: &Escape, w, cx| {
                if m.windows_mini.pane != Pane::Closed {
                    m.set_mini_pane(Pane::Closed, w, cx);
                } else {
                    m.toggle_windows_mini(w, cx);
                }
            }))
            .on_action(cx.listener(|m, _: &MediaToggle, _, cx| {
                if !m.queue.is_empty() {
                    m.toggle_play();
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|m, _: &NextTrack, _, cx| {
                m.step(true);
                cx.notify();
            }))
            .on_action(cx.listener(|m, _: &PrevTrack, _, cx| {
                m.step(false);
                cx.notify();
            }))
            .child(strip)
            .when(pane == Pane::Volume, |d| {
                d.child(
                    row()
                        .h(px(32.))
                        .justify_end()
                        .px_4()
                        .gap_2()
                        .child(small("音量", p.muted))
                        .child(row().w(px(118.)).child(self.slider_style(
                            true,
                            self.player.volume,
                            true,
                            cx,
                        )))
                        .child(
                            small(format!("{:.0}%", self.player.volume * 100.), p.muted).w(px(35.)),
                        ),
                )
            })
            .when(pane == Pane::Queue, |d| {
                d.child(
                    col()
                        .flex_1()
                        .min_h_0()
                        .mx_3()
                        .mb_2()
                        .border_t_1()
                        .border_color(rgb(p.line))
                        .child(
                            row()
                                .h(px(34.))
                                .px_2()
                                .justify_between()
                                .child(strong("播放队列").text_size(px(12.)))
                                .child(small(format!("{} 首", self.queue.len()), p.muted)),
                        )
                        .child(
                            col()
                                .id("win-mini-queue-scroll")
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .when(self.queue.is_empty(), |d| {
                                    d.child(small("播放队列为空", p.muted).px_2())
                                })
                                .children(self.queue.iter().enumerate().map(|(i, t)| {
                                    let current = i == self.index;
                                    row()
                                        .id(("win-mini-queue-row", i))
                                        .h(px(38.))
                                        .flex_none()
                                        .px_2()
                                        .gap_2()
                                        .rounded_md()
                                        .cursor_pointer()
                                        .when(current, |d| d.bg(rgba(0x35b9c623)))
                                        .hover(|s| s.bg(rgba(0x899db824)))
                                        .child(
                                            small(
                                                format!("{}", i + 1),
                                                if current { p.cyan } else { p.muted },
                                            )
                                            .w(px(25.)),
                                        )
                                        .child(
                                            small(
                                                t.title.clone(),
                                                if current { p.cyan } else { p.ink },
                                            )
                                            .flex_1()
                                            .min_w_0()
                                            .truncate(),
                                        )
                                        .child(
                                            small(time(t.seconds), p.muted).w(px(44.)).text_right(),
                                        )
                                        .on_click(cx.listener(move |m, _, _, cx| {
                                            if i != m.index {
                                                m.play(i);
                                                cx.notify();
                                            }
                                        }))
                                })),
                        ),
                )
            })
    }
}
