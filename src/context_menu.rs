use super::*;
use crate::desktop::{icon, small, strong};

#[derive(Clone)]
pub(super) enum Target {
    Lyrics(Track),
    Track {
        tab: usize,
        index: usize,
        track: Track,
    },
    Queue {
        index: usize,
        track: Track,
    },
    Playlist(String),
    Folder {
        id: i64,
        name: String,
    },
}
impl Target {
    pub(super) fn song(tab: usize, index: usize, track: Track) -> Self {
        if tab == 3 {
            Self::Queue { index, track }
        } else {
            Self::Track { tab, index, track }
        }
    }
    fn title(&self) -> &str {
        match self {
            Self::Lyrics(track) | Self::Track { track, .. } | Self::Queue { track, .. } => {
                &track.title
            }
            Self::Playlist(name) | Self::Folder { name, .. } => name,
        }
    }
}
#[derive(Clone)]
pub(super) struct Menu {
    target: Target,
    anchor: Point<Pixels>,
    selection: Option<usize>,
}

pub(super) struct Intro {
    pub id: u64,
    title: String,
    pub body: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuAction {
    Open,
    Play,
    Next,
    Enqueue,
    Favorite,
    PickPlaylist,
    Parts,
    Description,
    Download,
    Export,
    Lyrics,
    LyricTiming,
    EditTrackText,
    SleepTimer,
    PlaybackSpeed,
    PlaybackQuality,
    RemoveOffline,
    Remove,
    Up,
    Down,
    Rename,
    Delete,
    Import,
}
struct Item {
    action: MenuAction,
    label: &'static str,
    icon: &'static str,
    enabled: bool,
    danger: bool,
    divider: bool,
}
impl Item {
    fn new(action: MenuAction, label: &'static str, icon: &'static str) -> Self {
        Self {
            action,
            label,
            icon,
            enabled: true,
            danger: false,
            divider: false,
        }
    }
    fn enabled(mut self, value: bool) -> Self {
        self.enabled = value;
        self
    }
    fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    fn divider(mut self) -> Self {
        self.divider = true;
        self
    }
}
impl Music {
    pub(super) fn show_context_menu(
        &mut self,
        target: Target,
        anchor: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        w.focus(&self.focus);
        self.menu = Some(Menu {
            target,
            anchor,
            selection: None,
        });
        cx.notify();
    }
    fn menu_items(&self, target: &Target) -> Vec<Item> {
        use MenuAction::*;
        let m = Item::new;
        match target {
            Target::Lyrics(track) => vec![
                m(SleepTimer, "定时暂停", "clock"),
                m(Download, "下载歌曲…", "download").divider(),
                m(EditTrackText, "编辑歌曲信息", "pencil"),
                m(PickPlaylist, "加入歌单…", "list-music"),
                m(Lyrics, "更换歌词", "captions"),
                m(LyricTiming, "调整歌词时间", "clock")
                    .enabled(!self.lyrics_online && !self.lyrics_source(track).is_empty()),
                m(Parts, "查看分 P", "list-video").enabled(track.bv.starts_with("BV")),
                m(PlaybackSpeed, "播放倍速", "clock").divider(),
                m(PlaybackQuality, "在线音质", "audio-lines"),
            ],
            Target::Queue { index, track } => {
                let liked = self.library.likes.iter().any(|t| t.same(track));
                vec![
                    m(Play, "播放", "play"),
                    m(PickPlaylist, "加入歌单…", "list-music"),
                    m(Up, "上移", "arrow-up-down").enabled(*index > 0),
                    m(Down, "下移", "chevron-down")
                        .enabled(index.saturating_add(1) < self.queue.len()),
                    m(Remove, "移出队列", "trash-2").danger(),
                    m(
                        Favorite,
                        if liked { "取消喜欢" } else { "喜欢" },
                        if liked { "heart-fill" } else { "heart" },
                    )
                    .divider(),
                    m(Next, "下一首播放", "list-end"),
                    m(Enqueue, "加入播放队列", "list-plus"),
                    m(Parts, "查看分 P / 分集", "list-video"),
                    m(Download, "下载歌曲", "download"),
                ]
            }
            Target::Playlist(name) => {
                let tracks = self.library.playlists.get(name);
                let some = tracks.is_some_and(|tracks| !tracks.is_empty());
                let mut items = Vec::new();
                if self.tab != 6 || self.playlist != *name {
                    items.push(m(Open, "打开歌单", "folders"));
                }
                items.extend([
                    m(Play, "播放全部", "play").enabled(some),
                    m(Next, "下一首播放", "list-end").enabled(some),
                    m(Download, "下载全部", "download").enabled(some),
                    m(Rename, "重命名歌单", "edit-3").divider(),
                    m(Delete, "删除歌单", "trash-2").danger(),
                ]);
                items
            }
            Target::Folder { id, .. } => {
                let opened = self.tab == 5 && self.account.selected == Some(*id);
                let mut items = Vec::new();
                if !opened {
                    items.push(m(Open, "打开收藏夹", "folders"));
                }
                items.extend([
                    m(Play, "播放本页全部", "play")
                        .enabled(opened && !self.account.tracks.is_empty()),
                    m(Next, "下一首播放本页", "list-end")
                        .enabled(opened && !self.account.tracks.is_empty()),
                    m(Import, "导入为本地歌单…", "folder-plus")
                        .enabled(self.folder_import.is_none())
                        .divider(),
                ]);
                items
            }
            Target::Track { tab, index, track } => {
                let offline = *tab == 7;
                let existing = offline && self.library.audio_path(track).is_file();
                let mut items = vec![];
                if offline {
                    items.push(m(RemoveOffline, "删除下载", "trash-2").danger());
                }
                if *tab != 6 {
                    items.push(m(Play, "播放", "play").enabled(!offline || existing));
                }
                if !track.bv.is_empty() && *tab != 4 {
                    items.push(m(Parts, "查看分 P / 分集", "list-video"));
                }
                items.push(m(Next, "下一首播放", "list-end").enabled(!offline || existing));
                if track.bv.starts_with("BV") {
                    items.push(m(Description, "查看简介", "list-music"));
                }
                items.push(m(PickPlaylist, "收藏到歌单…", "list-music"));
                if !offline || !existing {
                    items.push(m(
                        Download,
                        if offline {
                            "重新下载"
                        } else {
                            "下载歌曲"
                        },
                        "download",
                    ));
                }
                if offline {
                    items.push(m(EditTrackText, "编辑歌曲信息", "pencil"));
                }
                if existing {
                    items.push(m(Export, "导出歌曲…", "arrow-right"));
                }
                if self.queue.get(self.index).is_some_and(|t| t.same(track)) {
                    items.push(m(Lyrics, "更换或编辑歌词…", "captions"));
                }
                let liked = self.library.likes.iter().any(|t| t.same(track));
                items.push(
                    m(
                        Favorite,
                        if liked { "取消喜欢" } else { "喜欢" },
                        if liked { "heart-fill" } else { "heart" },
                    )
                    .divider(),
                );
                items.push(m(Enqueue, "加入播放队列", "list-plus").enabled(!offline || existing));
                if *tab == 6 {
                    items.push(m(Up, "上移", "arrow-up-down").enabled(*index > 0).divider());
                    items.push(
                        m(Down, "下移", "chevron-down")
                            .enabled(index.saturating_add(1) < self.list().len()),
                    );
                    items.push(m(Remove, "从此歌单移除", "trash-2").danger());
                }
                items
            }
        }
    }
    pub(super) fn splice_queue(&mut self, tracks: Vec<Track>, next: bool) {
        if tracks.is_empty() {
            return;
        }
        let at = if next {
            self.index.saturating_add(1).min(self.queue.len())
        } else {
            self.queue.len()
        };
        self.queue.splice(at..at, tracks);
        self.stop_after_current = false;
        self.notice = "已加入播放队列".into();
        self.save();
    }
    fn trigger_context(&mut self, menu: Menu, item: usize, w: &mut Window, cx: &mut Context<Self>) {
        use MenuAction::*;
        let Some(action) = self
            .menu_items(&menu.target)
            .get(item)
            .filter(|item| item.enabled)
            .map(|item| item.action)
        else {
            return;
        };
        self.menu = None;
        match menu.target {
            Target::Lyrics(track) => {
                if self.tab != desktop::DETAIL
                    || !self.queue.get(self.index).is_some_and(|t| t.same(&track))
                {
                    return;
                }
                match action {
                    Download => self.open_detail_download(track),
                    EditTrackText => self.begin_player_metadata(track, w, cx),
                    PickPlaylist => {
                        self.adding = Some(vec![track]);
                        self.name = input::field(cx, "新歌单名称");
                    }
                    Lyrics => self.open_lyrics_panel(desktop::LyricsPanel::Sources),
                    LyricTiming => self.open_lyrics_panel(desktop::LyricsPanel::Timing),
                    SleepTimer => self.open_lyrics_panel(desktop::LyricsPanel::Sleep),
                    PlaybackSpeed => self.open_lyrics_panel(desktop::LyricsPanel::Speed),
                    PlaybackQuality => self.open_lyrics_panel(desktop::LyricsPanel::Quality),
                    Parts => self.lookup(track.bv, true),
                    _ => {}
                }
            }
            Target::Queue { index, track } => {
                if self.queue.get(index).is_some_and(|t| t.same(&track)) {
                    match action {
                        Play => self.play(index),
                        PickPlaylist => {
                            self.adding = Some(vec![track]);
                            self.name = input::field(cx, "新歌单名称");
                        }
                        Remove => self.remove_queue(index),
                        Up => self.move_queue_row(index, index.saturating_sub(1)),
                        Down => self.move_queue_row(index, index.saturating_add(1)),
                        Favorite => self.like(track),
                        Next => self.splice_queue(vec![track], true),
                        Enqueue => self.splice_queue(vec![track], false),
                        Parts => self.lookup(track.bv, true),
                        Download => self.open_detail_download(track),
                        _ => {}
                    }
                }
            }
            Target::Track { tab, index, track } => {
                let same =
                    self.tab == tab && self.list().get(index).is_some_and(|t| t.same(&track));
                match action {
                    Play if same => self.play_from_view(index),
                    Next => self.splice_queue(vec![track], true),
                    Enqueue => self.splice_queue(vec![track], false),
                    Parts => self.lookup(track.bv, true),
                    Description => self.open_intro(track),
                    PickPlaylist => {
                        self.adding = Some(vec![track]);
                        self.name = input::field(cx, "新歌单名称");
                    }
                    Download => self.open_detail_download(track),
                    EditTrackText => self.begin_player_metadata(track, w, cx),
                    Export => self.export_tracks(vec![track], cx),
                    Lyrics => {
                        self.go(desktop::DETAIL);
                        self.open_lyrics_panel(desktop::LyricsPanel::Sources);
                    }
                    Favorite => self.like(track),
                    RemoveOffline if same => self.remove_download = Some(track),
                    Remove if same => self.remove_row(index),
                    Up if same => self.move_row(index, index.saturating_sub(1)),
                    Down if same => self.move_row(index, index.saturating_add(1)),
                    _ => {}
                }
            }
            Target::Playlist(name) => match action {
                Open => {
                    self.go(6);
                    self.playlist = name;
                }
                Play => {
                    if let Some(tracks) = self.library.playlists.get(&name) {
                        self.queue = tracks.clone();
                        self.play(0);
                    }
                }
                Next => {
                    if let Some(tracks) = self.library.playlists.get(&name).cloned() {
                        self.splice_queue(tracks, true);
                    }
                }
                Download => {
                    if let Some(tracks) = self.library.playlists.get(&name).cloned() {
                        self.open_download_selection(tracks);
                    }
                }
                Rename => {
                    self.go(6);
                    self.playlist = name.clone();
                    let field = input::field_with_text(cx, "歌单名称", name);
                    w.focus(&field.focus_handle(cx));
                    self.playlist_rename = Some(field);
                    self.playlist_rename_error.clear();
                }
                Delete => self.playlist_remove = Some(name),
                _ => {}
            },
            Target::Folder { id, name } => match action {
                Open => {
                    self.go(5);
                    self.folder(id, 1);
                }
                Play => {
                    self.queue = self.account.tracks.clone();
                    self.play(0);
                }
                Next => self.splice_queue(self.account.tracks.clone(), true),
                Import => self.import_favorite_folder(id, name),
                _ => {}
            },
        }
        cx.notify();
    }
    pub(super) fn cycle_menu(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.as_ref() else {
            return;
        };
        let enabled = self
            .menu_items(&menu.target)
            .iter()
            .enumerate()
            .filter_map(|(i, x)| x.enabled.then_some(i))
            .collect::<Vec<_>>();
        if enabled.is_empty() {
            return;
        }
        let current = menu
            .selection
            .and_then(|i| enabled.iter().position(|x| *x == i));
        let next = match current {
            Some(i) => (i + if forward { 1 } else { enabled.len() - 1 }) % enabled.len(),
            None => {
                if forward {
                    0
                } else {
                    enabled.len() - 1
                }
            }
        };
        if let Some(menu) = self.menu.as_mut() {
            menu.selection = Some(enabled[next]);
        }
        cx.notify();
    }
    pub(super) fn submit_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.menu.clone()
            && let Some(i) = menu.selection
        {
            self.trigger_context(menu, i, w, cx);
        }
    }
    pub(super) fn context_menu(&self, menu: &Menu, w: &Window, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let items = self.menu_items(&menu.target);
        let width = px(232.);
        let available = (w.viewport_size().height - px(18.)).max(px(85.));
        let height = px(39.
            + 36. * items.len() as f32
            + 7. * items.iter().filter(|i| i.divider).count() as f32)
        .min(available);
        let x = (menu.anchor.x - width + px(14.)).clamp(
            px(8.),
            (w.viewport_size().width - width - px(8.)).max(px(8.)),
        );
        let y = if menu.anchor.y + height + px(12.) > w.viewport_size().height {
            menu.anchor.y - height
        } else {
            menu.anchor.y + px(6.)
        };
        let y = y.clamp(
            px(8.),
            (w.viewport_size().height - height - px(8.)).max(px(8.)),
        );
        let mut entries = col()
            .id("context-items")
            .min_h_0()
            .overflow_y_scroll()
            .px_1()
            .pb_1();
        for (i, item) in items.iter().enumerate() {
            let menu = menu.clone();
            let color = if !item.enabled {
                p.muted
            } else if item.danger {
                p.accent
            } else {
                p.ink
            };
            if item.divider {
                entries = entries.child(div().h(px(1.)).my(px(3.)).mx_2().bg(rgb(p.line)));
            }
            let row = row()
                .id(("context-option", i))
                .h(px(36.))
                .flex_none()
                .px_3()
                .gap_3()
                .rounded_md()
                .text_color(rgb(color))
                .text_size(px(13.))
                .child(icon(item.icon, 15., color))
                .child(div().truncate().child(item.label));
            entries = entries.child(if item.enabled {
                row.cursor_pointer()
                    .when(menu.selection == Some(i), |d| d.bg(rgb(p.raised)))
                    .hover(|d| d.bg(rgb(p.raised)))
                    .on_click(
                        cx.listener(move |m, _, w, cx| m.trigger_context(menu.clone(), i, w, cx)),
                    )
            } else {
                row.opacity(0.46)
            });
        }
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .id("menu-bg")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_click(cx.listener(|m, _, _, cx| {
                        m.menu = None;
                        cx.notify();
                    })),
            )
            .child(
                col()
                    .absolute()
                    .left(x)
                    .top(y)
                    .w(width)
                    .max_h(height)
                    .rounded_xl()
                    .shadow_lg()
                    .bg(rgb(p.panel))
                    .border_1()
                    .border_color(rgb(p.line))
                    .occlude()
                    .child(
                        small(menu.target.title().to_owned(), p.muted)
                            .w_full()
                            .px_3()
                            .pt_2()
                            .pb_1(),
                    )
                    .child(entries),
            )
    }
    fn open_intro(&mut self, track: Track) {
        self.intro_generation = self.intro_generation.wrapping_add(1);
        let id = self.intro_generation;
        self.song_intro = Some(Intro {
            id,
            title: track.title,
            body: "正在读取简介…".into(),
        });
        let (tx, api) = (self.tx.clone(), self.api.clone());
        self.runtime.spawn(async move {
            let body = api
                .video_description(&track.bv)
                .await
                .map(|d| {
                    d.description
                        .unwrap_or_else(|| "此曲目没有公开简介。".into())
                })
                .unwrap_or_else(|e| format!("无法读取简介：{e}"));
            let _ = tx.send(Event::Intro(id, body));
        });
    }
    fn close_dialog(&mut self) {
        self.adding = None;
        self.detail_download = None;
        self.close_lyrics_panel();
        self.playlist_rename = None;
        self.playlist_rename_error.clear();
        self.playlist_remove = None;
        if !self.export_busy {
            self.export_form = None;
        }
        self.remove_download = None;
        self.clear_queue_prompt = false;
        self.song_intro = None;
    }
    pub(super) fn dialog(
        &self,
        title: impl Into<SharedString>,
        contents: Div,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = self.palette();
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("dialog-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x00000060))
                    .occlude()
                    .on_click(cx.listener(|m, _, _, cx| {
                        m.close_dialog();
                        cx.notify();
                    })),
            )
            .child(
                col()
                    .relative()
                    .w(px(430.))
                    .max_w(relative(0.9))
                    .p_5()
                    .gap_4()
                    .rounded_2xl()
                    .border_1()
                    .border_color(rgb(p.line))
                    .bg(rgb(p.panel))
                    .shadow_lg()
                    .occlude()
                    .child(
                        row()
                            .child(strong(title).flex_1().text_size(px(18.)))
                            .child(button("dialog-close", "关闭").on_click(cx.listener(
                                |m, _, _, cx| {
                                    m.close_dialog();
                                    cx.notify();
                                },
                            ))),
                    )
                    .child(contents),
            )
    }
    pub(super) fn library_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.palette();
        let cancel = |cx: &mut Context<Self>| {
            button("dialog-cancel", "取消").on_click(cx.listener(|m, _, _, cx| {
                m.close_dialog();
                cx.notify();
            }))
        };
        if let Some(selected) = self.adding.as_ref() {
            let summary = if selected.len() == 1 {
                selected[0].title.clone()
            } else {
                format!("已选 {} 首歌曲", selected.len())
            };
            let mut list = col()
                .id("add-dialog-songs")
                .max_h(px(220.))
                .overflow_y_scroll()
                .gap_1()
                .child(
                    button("add-dialog-favorite", "我喜欢")
                        .justify_start()
                        .bg(rgb(p.raised))
                        .on_click(cx.listener(|m, _, _, cx| {
                            if let Some(selected) = m.adding.take() {
                                let count = crate::music::append_unique_tracks(
                                    &mut m.library.likes,
                                    selected,
                                );
                                m.notice = format!("已加入「我喜欢」· {count} 首");
                                m.save();
                            }
                            cx.notify();
                        })),
                );
            for (i, name) in self.library.playlists.keys().cloned().enumerate() {
                list = list.child(
                    button(("choose-playlist", i), name.clone())
                        .justify_start()
                        .on_click(cx.listener(move |m, _, _, cx| {
                            m.select_playlist(name.clone());
                            cx.notify();
                        })),
                );
            }
            let body = col()
                .gap_3()
                .child(small(summary, p.muted))
                .child(list)
                .child(
                    row()
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .px_2()
                                .border_1()
                                .border_color(rgb(p.line))
                                .rounded_lg()
                                .child(self.name.clone()),
                        )
                        .child(
                            button("create-playlist-dialog", "新建歌单")
                                .bg(rgb(p.raised))
                                .on_click(cx.listener(|m, _, _, cx| {
                                    m.create_playlist(cx);
                                    cx.notify();
                                })),
                        ),
                )
                .when(!self.notice.is_empty(), |d| {
                    d.child(small(self.notice.clone(), p.accent))
                });
            return Some(self.dialog("收藏到歌单", body, cx));
        }
        if let Some(field) = self.playlist_rename.as_ref() {
            let body = col()
                .gap_3()
                .child(
                    div()
                        .w_full()
                        .px_2()
                        .border_1()
                        .border_color(rgb(p.line))
                        .rounded_lg()
                        .child(field.clone()),
                )
                .when(!self.playlist_rename_error.is_empty(), |d| {
                    d.child(small(self.playlist_rename_error.clone(), p.accent))
                })
                .child(
                    row().justify_end().child(cancel(cx)).child(
                        button("rename-save", "保存")
                            .bg(rgb(p.raised))
                            .on_click(cx.listener(|m, _, w, cx| {
                                if m.finish_playlist_rename(cx) {
                                    w.focus(&m.focus);
                                }
                                cx.notify();
                            })),
                    ),
                );
            return Some(self.dialog("重命名歌单", body, cx));
        }
        if let Some(key) = self.playlist_remove.as_ref() {
            let body = col()
                .gap_4()
                .child(div().child(format!("删除「{key}」？歌曲、播放记录及其他歌单会保留。")))
                .child(
                    row().justify_end().child(cancel(cx)).child(
                        button("playlist-remove-confirm", "删除歌单")
                            .bg(rgb(p.raised))
                            .text_color(rgb(p.accent))
                            .on_click(cx.listener(|m, _, _, cx| {
                                m.confirm_playlist_removal();
                                cx.notify();
                            })),
                    ),
                );
            return Some(self.dialog("删除歌单", body, cx));
        }
        if let Some(target) = self.remove_download.clone() {
            let body = col()
                .gap_4()
                .child(div().child(format!(
                    "删除「{}」的离线文件？收藏和歌单会保留。",
                    target.title
                )))
                .child(
                    row().justify_end().child(cancel(cx)).child(
                        button("offline-remove-confirm", "删除下载")
                            .bg(rgb(p.raised))
                            .text_color(rgb(p.accent))
                            .on_click(cx.listener(move |m, _, _, cx| {
                                m.remove_download = None;
                                m.remove_offline_audio(&target);
                                cx.notify();
                            })),
                    ),
                );
            return Some(self.dialog("删除下载", body, cx));
        }
        if self.clear_queue_prompt {
            let body = col()
                .gap_4()
                .child(div().child("清空当前播放队列？正在播放的歌曲会继续播放。"))
                .child(
                    row().justify_end().child(cancel(cx)).child(
                        button("queue-clear-confirm", "清空队列")
                            .bg(rgb(p.raised))
                            .text_color(rgb(p.accent))
                            .on_click(cx.listener(|m, _, _, cx| {
                                m.clear_upcoming();
                                cx.notify();
                            })),
                    ),
                );
            return Some(self.dialog("清空播放队列", body, cx));
        }
        if let Some(form) = self.export_form.as_ref() {
            let body = col()
                .gap_3()
                .child(small(
                    format!("{} 首。本目录已有的同名文件不会被覆盖。", form.tracks.len()),
                    p.muted,
                ))
                .child(small("导出格式", p.muted))
                .child(
                    row().gap_2().children(
                        [
                            (download_library::ExportFormat::Original, "原始 M4A"),
                            (download_library::ExportFormat::Mp3, "转成 MP3"),
                        ]
                        .into_iter()
                        .enumerate()
                        .map(|(i, (format, label))| {
                            let enabled =
                                !self.export_busy && (i == 0 || form.mp3_encoder.is_some());
                            button(("export-format", i), label)
                                .flex_1()
                                .when(form.format == format, |d| {
                                    d.bg(rgb(p.raised)).text_color(rgb(p.cyan))
                                })
                                .when(!enabled, |d| d.text_color(rgb(p.muted)))
                                .on_click(cx.listener(move |m, _, _, cx| {
                                    if !m.export_busy {
                                        if let Some(f) = m
                                            .export_form
                                            .as_mut()
                                            .filter(|f| i == 0 || f.mp3_encoder.is_some())
                                        {
                                            f.format = format;
                                            f.feedback.clear();
                                            cx.notify();
                                        }
                                    }
                                }))
                        }),
                    ),
                )
                .child(small(
                    if form.mp3_encoder.is_none() {
                        "M4A 是 AAC 音频。未找到 FFmpeg，暂不可导出 MP3。"
                    } else if form.format == download_library::ExportFormat::Mp3 {
                        "重新编码为 MP3，会有少量损失；原始文件不会改动。"
                    } else {
                        "直接复制原始 AAC 音频，不重新编码。"
                    },
                    p.muted,
                ))
                .child(
                    div()
                        .w_full()
                        .border_1()
                        .border_color(rgb(p.line))
                        .rounded_lg()
                        .px_2()
                        .child(form.path.clone()),
                )
                .when(!form.feedback.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(p.muted))
                            .child(form.feedback.clone()),
                    )
                })
                .child(
                    row()
                        .justify_end()
                        .gap_2()
                        .when(!self.export_busy, |d| {
                            d.child(cancel(cx)).child(
                                button("export-choose-path", "选择文件夹…")
                                    .on_click(cx.listener(|m, _, _, cx| m.choose_export_dir(cx))),
                            )
                        })
                        .child(
                            button(
                                "export-begin",
                                if self.export_busy {
                                    "正在导出…"
                                } else {
                                    "导出"
                                },
                            )
                            .bg(rgb(p.raised))
                            .on_click(cx.listener(|m, _, w, cx| m.begin_export_copy(w, cx))),
                        ),
                );
            return Some(self.dialog("导出离线音乐", body, cx));
        }
        if let Some(intro) = self.song_intro.as_ref() {
            let body = col()
                .gap_3()
                .child(strong(intro.title.clone()).text_size(px(15.)))
                .child(
                    div()
                        .id("intro-scroll")
                        .max_h(px(320.))
                        .overflow_y_scroll()
                        .child(intro.body.clone()),
                );
            return Some(self.dialog("歌曲简介", body, cx));
        }
        None
    }
}
