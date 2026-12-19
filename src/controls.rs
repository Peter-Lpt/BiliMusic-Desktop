use super::desktop::{icon, small, strong};
use super::*;
use account::Update;

pub fn reverse_preserving_index<T>(items: &mut [T], index: usize) -> usize {
    let last = items.len().saturating_sub(1);
    items.reverse();
    last - index.min(last)
}

pub fn moved_index(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if index == to {
        from
    } else {
        index
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FolderMode {
    Copy,
    Link,
    Refresh,
    AutoRefresh,
}

impl Music {
    pub fn open_account(&mut self) {
        self.go(5);
        self.adding = None;
        self.folder_id += 1;
        self.account.selected = None;
        self.account.tracks.clear();
        if self.account.name.is_empty() && self.account.qr.is_none() {
            self.login(false)
        }
    }
    pub fn login(&mut self, restore: bool) {
        if !restore {
            self.launch_after_account = false;
        }
        if account::fixture_view().is_some() {
            return;
        }
        if let Some(job) = self.account.job.take() {
            job.abort()
        }
        self.account.generation += 1;
        self.account.qr = None;
        self.account.message = if restore {
            "正在检查登录状态…"
        } else {
            "正在生成二维码…"
        }
        .into();
        let (id, tx) = (self.account.generation, self.tx.clone());
        self.account.job = Some(self.runtime.spawn(async move {
            if let Err(e) = account::login(id, tx.clone(), restore).await {
                let _ = tx.send(Event::Account(id, Update::Message(e)));
            }
        }));
    }
    fn folders(&mut self) {
        if account::fixture_view().is_some() {
            return;
        }
        if self.folder_import.is_some() || self.account.message == "读取收藏夹…" {
            return;
        }
        self.account.message = "读取收藏夹…".into();
        self.account.generation += 1;
        let (id, tx, api) = (self.account.generation, self.tx.clone(), self.api.clone());
        self.runtime.spawn(async move {
            let r = api.favorite_folders().await.map_err(|e| e.to_string());
            let _ = tx.send(Event::Account(id, Update::Folders(r)));
        });
    }
    fn logout(&mut self) {
        self.launch_after_account = false;
        if account::fixture_view().is_some() {
            return;
        }
        if let Some(import) = self.folder_import.take() {
            import.abort();
        }
        if let Some(job) = self.account.job.take() {
            job.abort()
        }
        self.folder_id += 1;
        if !self.account.name.is_empty() {
            if !account::ephemeral_login()
                && let Err(e) = account::forget()
            {
                self.notice = e;
                return;
            }
            self.api = Arc::new(BilibiliProvider::new().unwrap());
            self.play_id += 1;
            self.list_id += 1;
            self.clear_discovery_results();
            self.pending = false;
            self.record_playback_checkpoint();
            self.checkpoint_track = None;
            self.resume_hold = None;
            self.player.stop();
            self.resume = 0.;
            self.explicit_resume = false;
            self.queue.clear();
            self.index = 0;
            self.save();
        }
        self.account = account::Account {
            generation: self.account.generation + 1,
            ..Default::default()
        };
    }
    pub fn update_account(&mut self, u: Update) {
        match u {
            Update::Code(img) => {
                #[cfg(debug_assertions)]
                eprintln!("Login QR ready");
                self.account.qr = Some(img);
                self.account.message = "请使用哔哩哔哩客户端扫码".into()
            }
            Update::Message(msg) => {
                if std::mem::take(&mut self.show_account_on_start) && self.tab == 5 {
                    self.login(false);
                    return;
                }
                if !msg.starts_with("已扫码") {
                    self.account.qr = None
                }
                self.account.message = msg;
                self.maybe_start_on_launch();
            }
            Update::SignedIn(api, name, uid, cookie) => {
                if std::mem::take(&mut self.show_account_on_start) {
                    eprintln!("BiliMusic account session restored");
                }
                if let Some(cookie) = cookie
                    && let Err(e) = account::remember(&cookie)
                {
                    self.notice = e
                }
                self.api = api;
                self.account.qr = None;
                self.account.name = name;
                self.account.uid = uid;
                self.maybe_start_on_launch();
                self.folders()
            }
            Update::Folders(result) => match result {
                Ok(f) => {
                    self.account.message = if f.is_empty() {
                        "暂无收藏夹".into()
                    } else {
                        String::new()
                    };
                    self.account
                        .import_selection
                        .retain(|id| f.iter().any(|folder| &folder.id == id));
                    self.account.folders = f
                }
                Err(e) => self.account.message = e,
            },
        }
    }
    pub(super) fn import_favorite_folder(&mut self, id: i64, title: String) {
        self.import_favorite_folders(vec![(id, title)], FolderMode::Copy);
    }

    pub(super) fn maybe_refresh_linked_folder(&mut self) {
        let target = if self.tab == 6 {
            self.library
                .linked_favorites
                .get(&self.playlist)
                .filter(|link| {
                    self.account.uid == Some(link.account) && !self.account.name.is_empty()
                })
                .map(|link| {
                    (
                        link.account,
                        link.folder,
                        link.last_sync,
                        link.source_title.clone(),
                    )
                })
        } else {
            None
        };
        let busy = self.folder_import.is_some() || self.account.message == "读取收藏夹…";
        if self.linked_refresh.should_start(
            target
                .as_ref()
                .map(|(uid, folder, last, _)| (*uid, *folder, *last)),
            busy,
            account::wall_seconds(),
        ) && let Some((_, folder, _, title)) = target
        {
            self.import_favorite_folders(vec![(folder, title)], FolderMode::AutoRefresh);
        }
    }

    fn import_favorite_folders(&mut self, folders: Vec<(i64, String)>, mode: FolderMode) {
        if self.folder_import.is_some()
            || folders.is_empty()
            || (mode != FolderMode::Copy && self.account.uid.is_none())
            || self.account.name.is_empty()
            || self.account.message == "读取收藏夹…"
        {
            return;
        }
        if mode != FolderMode::AutoRefresh {
            self.notice.clear();
        }
        self.account.import_progress = Some(account::ImportProgress::new(
            folders.len(),
            mode != FolderMode::Copy,
        ));
        let (tx, api, generation) = (self.tx.clone(), self.api.clone(), self.account.generation);
        let fixture = matches!(
            account::fixture_view().as_deref(),
            Some("favorites" | "linked-auto")
        );
        let priority = if mode == FolderMode::AutoRefresh {
            bili_music::bili::RequestPriority::Background
        } else {
            bili_music::bili::RequestPriority::Foreground
        };
        self.folder_import = Some(self.runtime.spawn(async move {
            for (id, title) in folders {
                let result = if fixture {
                    account::fixture_import(id)
                } else {
                    account::collect_folder(|page| {
                        account::page_with_priority(&api, id, page, priority)
                    })
                    .await
                };
                if tx
                    .send(Event::FolderImport(generation, id, title, mode, result))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }
    pub(super) fn folder(&mut self, id: i64, page: u32) {
        self.folder_id += 1;
        self.account.selected = Some(id);
        self.account.page = page;
        self.account.tracks.clear();
        self.account.more = false;
        self.status = "正在加载…".into();
        if account::fixture_view().is_some() {
            self.status = "验收示例 · 不联网".into();
            return;
        }
        let (version, tx, api) = (self.folder_id, self.tx.clone(), self.api.clone());
        self.runtime.spawn(async move {
            let _ = tx.send(Event::Folder(version, account::page(&api, id, page).await));
        });
    }
    pub fn account_panel(&self, w: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let a = &self.account;
        let p = self.palette();
        let title = if a.name.is_empty() {
            "B 站扫码登录"
        } else {
            "B 站收藏夹"
        };
        let mut body = col()
            .id("account")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .px(px(26.))
            .pb(px(26.))
            .gap_1();
        let footer = if a.name.is_empty() {
            body = body.child(
                col()
                    .items_center()
                    .gap_3()
                    .py_4()
                    .when_some(a.qr.clone(), |d, code| d.child(img(code).size(px(208.))))
                    .child(small(
                        if account::fixture_view().is_some() && a.message.is_empty() {
                            "这个样例窗口不能登录账号。".to_owned()
                        } else if a.message.is_empty() {
                            "用哔哩哔哩 App 扫码，登录由你在手机上确认。".to_owned()
                        } else {
                            a.message.clone()
                        },
                        p.muted,
                    )),
            );
            row().justify_end().child(
                button(
                    "login",
                    if a.qr.is_some() {
                        "刷新二维码"
                    } else {
                        "扫码登录"
                    },
                )
                .bg(rgb(p.raised))
                .text_color(rgb(p.cyan))
                .on_click(cx.listener(|m, _, _, cx| {
                    m.login(false);
                    cx.notify();
                })),
            )
        } else {
            let can_select = self.folder_import.is_none() && a.message != "读取收藏夹…";
            let all_selected = a.all_selected();
            body = body
                .when_some(a.import_progress.as_ref(), |d, progress| {
                    d.child(
                        col()
                            .gap_2()
                            .px(px(14.))
                            .py_3()
                            .mt_2()
                            .rounded_xl()
                            .border_1()
                            .border_color(rgb(p.line))
                            .bg(rgb(p.raised))
                            .child(small(progress.label(), p.cyan))
                            .children(
                                progress
                                    .failures
                                    .iter()
                                    .map(|failure| small(failure.clone(), p.muted)),
                            ),
                    )
                })
                .when(!self.notice.is_empty(), |d| {
                    d.child(
                        small(self.notice.clone(), p.cyan)
                            .px(px(14.))
                            .py_3()
                            .mt_2()
                            .rounded_xl()
                            .border_1()
                            .border_color(rgb(p.line))
                            .bg(rgb(p.raised)),
                    )
                })
                .child(
                    row()
                        .justify_between()
                        .mx_1()
                        .mb(px(10.))
                        .mt_2()
                        .child(small("选择收藏夹", p.muted).text_size(px(12.)).flex_1())
                        .when(!a.folders.is_empty(), |d| {
                            d.child(
                                button(
                                    "favorite-select-all",
                                    if all_selected {
                                        "取消全选"
                                    } else {
                                        "全选"
                                    },
                                )
                                .h_7()
                                .bg(rgb(p.raised))
                                .text_color(rgb(if can_select { p.cyan } else { p.muted }))
                                .on_click(cx.listener(
                                    move |m, _, _, cx| {
                                        if can_select {
                                            m.account.toggle_all_folders();
                                            cx.notify();
                                        }
                                    },
                                )),
                            )
                        })
                        .child(
                            button("refresh", "刷新")
                                .h_7()
                                .bg(rgb(p.raised))
                                .text_color(rgb(p.cyan))
                                .on_click(cx.listener(|m, _, _, cx| {
                                    m.folders();
                                    cx.notify();
                                })),
                        ),
                )
                .when(!a.message.is_empty(), |d| {
                    d.child(small(a.message.clone(), p.muted))
                });
            for (i, f) in a.folders.iter().enumerate() {
                let id = f.id;
                let chosen = a.import_selection.contains(&id);
                let menu = context_menu::Target::Folder {
                    id,
                    name: f.title.clone(),
                };
                let right = menu.clone();
                body = body.child(
                    row()
                        .id(("favorite-folder-row", i))
                        .rounded_xl()
                        .when(chosen, |d| d.bg(rgb(p.raised)))
                        .hover(|d| d.bg(rgba(0x7892a518)))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |m, e: &MouseDownEvent, w, cx| {
                                m.show_context_menu(right.clone(), e.position, w, cx)
                            }),
                        )
                        .child(
                            row()
                                .id(("folder", i))
                                .flex_1()
                                .min_w_0()
                                .px(px(10.))
                                .py_3()
                                .cursor_pointer()
                                .child(
                                    row()
                                        .flex_none()
                                        .justify_center()
                                        .size(px(40.))
                                        .rounded(px(10.))
                                        .bg(rgb(p.raised))
                                        .child(icon("folder-heart", 21., p.cyan)),
                                )
                                .child(
                                    col()
                                        .flex_1()
                                        .min_w_0()
                                        .gap(px(5.))
                                        .child(
                                            strong(f.title.clone())
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(14.)),
                                        )
                                        .child(small(format!("{} 个视频", f.media_count), p.muted)),
                                )
                                .child(
                                    row()
                                        .flex_none()
                                        .justify_center()
                                        .size(px(20.))
                                        .rounded_full()
                                        .border_1()
                                        .border_color(rgb(if chosen { p.cyan } else { p.line }))
                                        .when(chosen, |d| {
                                            d.text_color(rgb(p.cyan)).text_size(px(12.)).child("✓")
                                        }),
                                )
                                .on_click(cx.listener(move |m, _, _, cx| {
                                    if can_select {
                                        if !m.account.import_selection.remove(&id) {
                                            m.account.import_selection.insert(id);
                                        }
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            button(("favorite-folder-menu", i), "…")
                                .mr_2()
                                .text_color(rgb(p.muted))
                                .on_click(cx.listener(move |m, e: &ClickEvent, w, cx| {
                                    m.show_context_menu(menu.clone(), e.position(), w, cx)
                                })),
                        ),
                );
            }
            let selected = a.selected_folders();
            let browse_id = (selected.len() == 1).then(|| selected[0].0);
            let can_import = can_select && !selected.is_empty();
            row()
                .child(
                    small(
                        if selected.is_empty() {
                            format!("{} · 复制为本地歌单", a.name)
                        } else {
                            format!("已选 {} 个收藏夹", selected.len())
                        },
                        p.muted,
                    )
                    .flex_1(),
                )
                .when_some(browse_id, |d, id| {
                    d.child(
                        button("favorite-browse", "浏览")
                            .bg(rgb(p.raised))
                            .on_click(cx.listener(move |m, _, _, cx| {
                                m.folder(id, 1);
                                cx.notify();
                            })),
                    )
                })
                .child({
                    let selected = selected.clone();
                    button("favorite-link", "关联收藏夹")
                        .bg(rgb(p.raised))
                        .text_color(rgb(if can_import && a.uid.is_some() {
                            p.cyan
                        } else {
                            p.muted
                        }))
                        .on_click(cx.listener(move |m, _, _, cx| {
                            if can_import && m.account.uid.is_some() {
                                m.import_favorite_folders(selected.clone(), FolderMode::Link);
                                cx.notify();
                            }
                        }))
                })
                .child(
                    button(
                        "favorite-import",
                        if self.folder_import.is_some() {
                            "正在导入…"
                        } else {
                            "导入歌单"
                        },
                    )
                    .h_10()
                    .rounded(px(10.))
                    .bg(rgb(if can_import { p.cyan } else { p.raised }))
                    .text_color(rgb(if can_import {
                        if p.panel == 0xffffff {
                            0xffffff
                        } else {
                            0x07141a
                        }
                    } else {
                        p.muted
                    }))
                    .on_click(cx.listener(move |m, _, _, cx| {
                        if can_import {
                            m.import_favorite_folders(selected.clone(), FolderMode::Copy);
                            cx.notify();
                        }
                    })),
                )
                .child(
                    button("logout", "退出登录").on_click(cx.listener(|m, _, _, cx| {
                        m.logout();
                        cx.notify();
                    })),
                )
        };
        col()
            .absolute()
            .inset_0()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("favorite-dialog-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(rgba(0x02080e88))
                    .on_click(cx.listener(|m, _, _, cx| {
                        m.back();
                        cx.notify();
                    })),
            )
            .child(
                col()
                    .occlude()
                    .w(px(
                        (f32::from(w.viewport_size().width) - 48.).clamp(280., 600.)
                    ))
                    .h(px((f32::from(w.viewport_size().height) * 0.9)
                        .min(if a.name.is_empty() { 390. } else { 672. })))
                    .overflow_hidden()
                    .rounded(px(22.))
                    .border_1()
                    .border_color(rgb(p.line))
                    .bg(rgb(p.panel))
                    .shadow_lg()
                    .child(
                        row()
                            .px_6()
                            .pt(px(18.))
                            .pb(px(14.))
                            .flex_none()
                            .child(
                                button("favorite-dialog-back", "‹")
                                    .w_9()
                                    .px_0()
                                    .rounded_full()
                                    .text_size(px(23.))
                                    .on_click(cx.listener(|m, _, _, cx| {
                                        m.back();
                                        cx.notify();
                                    })),
                            )
                            .child(strong(title).flex_1().text_size(px(19.)))
                            .child(
                                button("favorite-dialog-close", "×")
                                    .w_9()
                                    .px_0()
                                    .rounded_full()
                                    .text_size(px(19.))
                                    .on_click(cx.listener(|m, _, _, cx| {
                                        m.back();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(body)
                    .child(
                        footer
                            .flex_none()
                            .px(px(26.))
                            .py_4()
                            .border_t_1()
                            .border_color(rgb(p.line)),
                    ),
            )
    }
    pub fn select_playlist(&mut self, key: String) {
        if let Some(t) = self.adding.take() {
            let tracks = self.library.playlists.entry(key.clone()).or_default();
            if !tracks.iter().any(|x| x.same(&t)) {
                tracks.push(t);
                self.notice = format!("已加入「{key}」")
            } else {
                self.notice = "歌单中已有此曲目".into()
            }
            self.save()
        } else {
            self.playlist = key;
        }
    }
    pub fn create_playlist(&mut self, cx: &mut Context<Self>) {
        let key = self.name.read(cx).content.trim().to_string();
        if key.is_empty() || key.chars().count() > 40 {
            self.notice = "请输入 1 至 40 个字符的歌单名".into();
            return;
        }
        if self.library.playlists.contains_key(&key) {
            self.notice = "已存在同名歌单".into();
            return;
        }
        self.library.playlists.insert(key.clone(), vec![]);
        self.select_playlist(key);
        self.name = input::field(cx, "输入新歌单名称");
        self.save();
    }
    pub fn playlists(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut panel = col().id("playlists").overflow_y_scroll().flex_1().gap_2();
        if let Some(t) = &self.adding {
            panel = panel.child(
                row()
                    .child(label(format!("加入歌单  ·  {}", t.title)).flex_1())
                    .child(
                        button("cancel-add", "取消").on_click(cx.listener(|m, _, _, cx| {
                            m.adding = None;
                            cx.notify()
                        })),
                    ),
            )
        }
        panel = panel.child(
            row()
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .border_1()
                        .border_color(rgb(self.palette().raised))
                        .rounded_md()
                        .px_2()
                        .child(self.name.clone()),
                )
                .child(
                    button("create", "新建歌单")
                        .bg(rgb(self.palette().raised))
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.create_playlist(cx);
                            cx.notify()
                        })),
                ),
        );
        for (i, (name, items)) in self.library.playlists.iter().enumerate() {
            let k = name.clone();
            panel = panel.child(
                button(
                    ("playlist", i),
                    format!("{}   ·   {} 首", name, items.len()),
                )
                .justify_start()
                .on_click(cx.listener(move |m, _, _, cx| {
                    m.select_playlist(k.clone());
                    cx.notify()
                })),
            )
        }
        panel
    }
    pub fn move_row(&mut self, from: usize, to: usize) {
        if self.tab == 3 {
            self.move_queue_row(from, to);
            return;
        } else if self.tab == 6 {
            let Some(list) = self.library.playlists.get_mut(&self.playlist) else {
                return;
            };
            if from >= list.len() || to >= list.len() {
                return;
            }
            list.swap(from, to);
        } else {
            return;
        }
        self.save();
    }
    pub(super) fn confirm_playlist_removal(&mut self) {
        let Some(key) = self.playlist_remove.take() else {
            return;
        };
        if self.library.playlists.remove(&key).is_some() {
            self.library.linked_favorites.remove(&key);
            self.pages
                .retain(|(tab, name)| !(*tab == 6 && *name == key));
            if self.playlist == key {
                self.playlist.clear();
            }
            self.notice = format!("已删除「{key}」；收藏和下载均已保留");
            self.save();
        }
    }
    pub fn finish_playlist_rename(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(field) = &self.playlist_rename else {
            return false;
        };
        let name = field.read(cx).content.clone();
        match self.library.rename_playlist(&self.playlist, name.as_ref()) {
            Ok(name) => {
                for (tab, key) in &mut self.pages {
                    if *tab == 6 && *key == self.playlist {
                        key.clone_from(&name);
                    }
                }
                self.playlist = name;
                self.playlist_rename = None;
                self.playlist_rename_error.clear();
                self.save();
                true
            }
            Err(message) => {
                self.playlist_rename_error = message.into();
                false
            }
        }
    }
    pub fn remove_row(&mut self, i: usize) {
        if self.tab == 3 {
            self.remove_queue(i);
            return;
        } else if let Some(list) = self.library.playlists.get_mut(&self.playlist) {
            list.remove(i);
        }
        self.save()
    }
    pub fn move_queue_row(&mut self, from: usize, to: usize) {
        if from >= self.queue.len() || to >= self.queue.len() {
            return;
        }
        self.queue.swap(from, to);
        self.index = moved_index(self.index, from, to);
        self.save();
    }
    pub fn reverse_queue(&mut self) {
        if self.queue.len() > 1 {
            self.index = reverse_preserving_index(&mut self.queue, self.index);
            self.save();
        }
    }
    pub fn clear_upcoming(&mut self) {
        self.clear_queue_prompt = false;
        let keep = (self.pending || self.player.loaded())
            .then(|| self.queue.get(self.index).cloned())
            .flatten();
        self.queue.clear();
        self.index = 0;
        self.stop_after_current = keep.is_some();
        if let Some(track) = keep {
            self.queue.push(track);
        } else {
            self.play_id += 1;
            self.pending = false;
            self.record_playback_checkpoint();
            self.checkpoint_track = None;
            self.resume_hold = None;
            self.player.stop();
            self.resume = 0.;
            self.explicit_resume = false;
        }
        self.save();
    }
    pub fn remove_queue(&mut self, i: usize) {
        if i >= self.queue.len() {
            return;
        }
        let current = self.index == i;
        self.queue.remove(i);
        if i < self.index {
            self.index -= 1
        }
        if current {
            self.stop_after_current = false;
            let active = self.pending || self.player.loaded() && !self.player.paused;
            self.play_id += 1;
            self.pending = false;
            self.record_playback_checkpoint();
            self.checkpoint_track = None;
            self.resume_hold = None;
            self.player.stop();
            self.resume = 0.;
            self.explicit_resume = false;
            self.index = self.index.min(self.queue.len().saturating_sub(1));
            if active {
                self.play(self.index)
            }
        }
        self.save()
    }
    pub fn download(&mut self, t: Track) {
        self.enqueue_downloads(std::iter::once(t));
    }
    pub(super) fn choose_download_directory(&mut self, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择新下载的保存目录".into()),
        });
        cx.spawn(async move |weak, cx| {
            let outcome = picker.await;
            let _ = weak.update(cx, |model, cx| {
                match outcome {
                    Ok(Ok(Some(paths))) => {
                        let Some(path) = paths.into_iter().next() else {
                            return;
                        };
                        match path
                            .canonicalize()
                            .and_then(|p| music::check_download_directory(&p).map(|()| p))
                        {
                            Ok(path) => {
                                model.library.download_directory = Some(path);
                                model.notice = "已设置新下载目录；已有文件和断点不移动".into();
                                model.save();
                            }
                            Err(e) => model.notice = format!("下载目录无法写入：{e}"),
                        }
                    }
                    Ok(Err(e)) => model.notice = format!("无法打开目录选择：{e}"),
                    _ => return,
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn enqueue_downloads(&mut self, tracks: impl IntoIterator<Item = Track>) {
        let mut added = 0;
        for track in tracks {
            if self.download_queue.len() >= 200 {
                break;
            }
            if self.discarding_downloads.contains(&track.media_key())
                || self
                    .downloading
                    .as_ref()
                    .is_some_and(|(t, _, _)| t.same(&track))
                || self.download_queue.iter().any(|t| t.same(&track))
                || (track.cid > 0
                    && self.library.downloads.iter().any(|t| t.same(&track))
                    && self.library.audio_path(&track).is_file())
            {
                continue;
            }
            self.failed_downloads.retain(|(t, _)| !t.same(&track));
            self.download_queue.push_back(track);
            added += 1;
        }
        self.notice = if added == 0 {
            "没有可加入的曲目".into()
        } else {
            format!("已加入下载队列 · {added} 首")
        };
        self.start_next_download();
    }
    pub fn start_next_download(&mut self) {
        if self.downloading.is_some() {
            return;
        }
        let Some(t) = self.download_queue.pop_front() else {
            return;
        };
        self.downloading = Some((t.clone(), 0, None));
        let (sender, cancel) = tokio::sync::watch::channel(resumable::DownloadSignal::Run);
        self.download_cancel = Some(sender);
        let (tx, api, q) = (
            self.tx.clone(),
            self.api.clone(),
            music::QUALITY[self.library.quality],
        );
        let directory = self
            .library
            .download_locations
            .get(&t.media_key())
            .cloned()
            .or_else(|| {
                self.library
                    .suspended_downloads
                    .iter()
                    .any(|track| track.same(&t))
                    .then(music::default_audio_directory)
            })
            .or_else(|| self.library.download_directory.clone())
            .unwrap_or_else(music::default_audio_directory);
        let locations = self.library.download_locations.clone();
        self.runtime.spawn(async move {
            let progress = tx.clone();
            let resolved = tx.clone();
            let mut last_update = std::time::Instant::now();
            let mut first = true;
            let result = music::download(
                &api,
                t,
                q,
                cancel,
                (directory.clone(), locations),
                move |track, directory| {
                    let _ = resolved.send(Event::DownloadResolved(track, directory));
                },
                move |bytes, total| {
                    if first
                        || Some(bytes) == total
                        || last_update.elapsed() >= Duration::from_millis(160)
                    {
                        first = false;
                        last_update = std::time::Instant::now();
                        let _ = progress.send(Event::DownloadProgress(bytes, total));
                    }
                },
            )
            .await;
            let _ = tx.send(Event::Download(result, directory));
        });
    }
    pub fn discard_download(&mut self, track: Track) {
        if self
            .downloading
            .as_ref()
            .is_some_and(|(active, _, _)| active.same(&track))
            || self.download_queue.iter().any(|queued| queued.same(&track))
            || !self.discarding_downloads.insert(track.media_key())
        {
            return;
        }
        let tx = self.tx.clone();
        let path = self.library.audio_path(&track);
        self.runtime.spawn(async move {
            let result = if path
                .parent()
                .is_some_and(|p| p != music::default_audio_directory() && !p.is_dir())
            {
                Err(resumable::TransferError::Failed(
                    "下载目录不可用；断点保留".into(),
                ))
            } else {
                resumable::discard_partial(&path).await
            };
            let _ = tx.send(Event::DownloadDiscard(track, result));
        });
    }
    pub fn remove_offline_audio(&mut self, track: &Track) {
        if self.queue.get(self.index).is_some_and(|t| t.same(track))
            && (self.player.loaded() || self.pending)
        {
            self.notice = "请先切换曲目，再移除这首离线音乐".into();
            return;
        }
        let path = self.library.audio_path(track);
        if path
            .parent()
            .is_some_and(|p| p != music::default_audio_directory() && !p.is_dir())
        {
            self.notice = "下载目录不可用；文件记录保留".into();
            return;
        }
        if let Err(err) = std::fs::remove_file(path)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            self.notice = format!("移除离线音频失败：{err}");
            return;
        }
        self.library.download_locations.remove(&track.media_key());
        self.library.downloads.retain(|t| !t.same(track));
        self.notice = "已移除离线文件；歌单与收藏不受影响".into();
        self.save();
    }
    pub fn toolbar(&self, body: Div, cx: &mut Context<Self>) -> Div {
        if self.tab == 6 && !self.playlist.is_empty() {
            let menu = context_menu::Target::Playlist(self.playlist.clone());
            return body.child(
                row()
                    .child(
                        button("back", "‹ 所有歌单").on_click(cx.listener(|m, _, _, cx| {
                            m.playlist.clear();
                            cx.notify();
                        })),
                    )
                    .child(label(self.playlist.clone()).flex_1())
                    .when_some(
                        self.library.linked_favorites.get(&self.playlist),
                        |d, link| {
                            let can_sync = self.account.uid == Some(link.account);
                            let busy = self.folder_import.is_some();
                            let folder = link.folder;
                            let title = link.source_title.clone();
                            d.child(small(
                                if can_sync {
                                    "关联 B 站收藏夹"
                                } else {
                                    "登录原账号以同步"
                                },
                                self.palette().muted,
                            ))
                            .child(
                                button("linked-refresh", if busy { "正在处理…" } else { "同步" })
                                    .on_click(cx.listener(move |m, _, _, cx| {
                                        if can_sync && !busy {
                                            m.import_favorite_folders(
                                                vec![(folder, title.clone())],
                                                FolderMode::Refresh,
                                            );
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(
                                button("linked-unlink", "解除关联并保留歌曲").on_click(
                                    cx.listener(move |m, _, _, cx| {
                                        if !busy
                                            && m.library
                                                .linked_favorites
                                                .remove(&m.playlist)
                                                .is_some()
                                        {
                                            m.notice =
                                                "已解除关联；现有歌曲保留，B 站不受影响".into();
                                            m.save();
                                            cx.notify();
                                        }
                                    }),
                                ),
                            )
                        },
                    )
                    .child(
                        button("playlist-menu-detail", "…")
                            .bg(rgb(self.palette().raised))
                            .on_click(cx.listener(move |m, e: &ClickEvent, w, cx| {
                                m.show_context_menu(menu.clone(), e.position(), w, cx)
                            })),
                    ),
            );
        }
        let folder = if self.tab == 5 {
            self.account.selected
        } else {
            None
        };
        if folder.is_none() && (self.tab != 0 || self.page == 1 && !self.more) {
            return body;
        }
        let (page, more) = if folder.is_some() {
            (self.account.page, self.account.more)
        } else {
            (self.page, self.more)
        };
        let mut tools = row();
        if let Some(id) = folder {
            let title = self
                .account
                .folders
                .iter()
                .find(|f| f.id == id)
                .map(|f| f.title.clone())
                .unwrap_or_default();
            tools = tools
                .child(
                    button("folders", "‹ 收藏夹").on_click(cx.listener(|m, _, _, cx| {
                        m.account.selected = None;
                        m.account.tracks.clear();
                        m.folder_id += 1;
                        cx.notify()
                    })),
                )
                .child(label(title.clone()).flex_1())
                .child(
                    button("favorite-folder-detail-menu", "…")
                        .bg(rgb(self.palette().raised))
                        .on_click(cx.listener(move |m, e: &ClickEvent, w, cx| {
                            let menu = context_menu::Target::Folder {
                                id,
                                name: title.clone(),
                            };
                            m.show_context_menu(menu, e.position(), w, cx);
                        })),
                )
        }
        for (target, caption) in [(page.saturating_sub(1), "上一页"), (page + 1, "下一页")] {
            if target == 0 || target > page && !more {
                continue;
            }
            tools = tools.child(
                button(caption, caption)
                    .bg(rgb(self.palette().raised))
                    .on_click(cx.listener(move |m, _, _, cx| {
                        if let Some(id) = folder {
                            m.folder(id, target)
                        } else {
                            m.page = target;
                            m.load_page(m.query.clone(), false)
                        }
                        cx.notify()
                    })),
            )
        }
        body.child(tools.child(label(format!("第 {page} 页"))))
    }
}

pub const SPEED: [f32; 6] = [1., 1.25, 1.5, 1.75, 2., 0.75];
pub(super) const QUALITY_NAMES: [&str; 4] = ["自动", "流畅", "标准", "高品质"];
pub(super) const MINUTES: [u64; 5] = [0, 15, 30, 45, 60];
impl Music {
    pub(super) fn caption_request_matches(&self, play: u64, revision: u64) -> bool {
        self.play_id == play && self.caption_revision == revision
    }

    pub fn load_captions(&mut self) {
        if !self.captions {
            return;
        }
        if !self.player.loaded() {
            self.caption_msg = "先播放曲目，确认具体分 P 后显示字幕版本".into();
            return;
        }
        let Some(t) = self.queue.get(self.index).cloned() else {
            return;
        };
        let (tx, api, id) = (self.tx.clone(), self.api.clone(), self.play_id);
        self.caption_revision += 1;
        let revision = self.caption_revision;
        self.caption_choices.clear();
        self.caption_selected = None;
        self.caption_msg = "正在读取字幕版本…".into();
        self.caption_ui = lyrics::CaptionUi::Loading;
        self.runtime.spawn(async move {
            use bili_music::bili::RequestPriority::Foreground;
            let result = api
                .subtitles(&t.bv, t.cid, Foreground)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::CaptionChoices(id, revision, result));
        });
    }

    pub(super) fn select_caption_version(&mut self, index: usize, explicit: bool) {
        let Some(choice) = self.caption_choices.get(index).cloned() else {
            return;
        };
        let Some(t) = self.queue.get(self.index).cloned() else {
            return;
        };
        if !self.player.loaded() {
            return;
        }
        let (tx, api, id) = (self.tx.clone(), self.api.clone(), self.play_id);
        self.caption_revision += 1;
        let revision = self.caption_revision;
        self.caption_ui = lyrics::CaptionUi::Loading;
        self.caption_msg = format!(
            "正在读取字幕：{}…",
            if choice.label.is_empty() {
                &choice.language
            } else {
                &choice.label
            }
        );
        self.runtime.spawn(async move {
            use bili_music::bili::RequestPriority::Foreground;
            let result = api
                .subtitle_version_lines(&t.bv, t.cid, index, &choice, Foreground)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::Captions(id, revision, index, explicit, result));
        });
    }
    pub(super) fn set_resume_step(&mut self, step: usize) {
        if self.library.resume_threshold.step() == step {
            return;
        }
        self.library.resume_threshold = music::ResumeThreshold::from_step(step);
        if !self.explicit_resume && !self.pending && !self.player.loaded() {
            self.resume = self.queue.get(self.index).map_or(0., |t| {
                self.library
                    .resume_threshold
                    .position(self.library.saved_position(t), t.seconds as f64)
            });
        }
        self.save();
    }

    pub(super) fn set_playback_quality(&mut self, index: usize) {
        if index >= QUALITY_NAMES.len() || self.library.quality == index {
            return;
        }
        self.library.quality = index;
        if self.pending || self.player.loaded() {
            let paused = self.player.paused;
            let pos = self.player.seconds.max(self.resume);
            if (self.pending || self.resume_hold.is_some()) && !self.explicit_resume {
                self.play(self.index);
            } else {
                self.play_at(self.index, pos);
            }
            self.player.paused = paused;
        }
        self.notice = format!("在线音质已切换为{}", QUALITY_NAMES[index]);
        self.save();
    }

    pub(super) fn set_playback_speed(&mut self, index: usize) {
        if let Some(speed) = SPEED.get(index) {
            self.library.speed = index;
            self.player.speed(*speed);
            self.notice = format!("播放倍速 {speed}×");
            self.save();
        }
    }

    pub(super) fn set_sleep_option(&mut self, index: usize) {
        if let Some(minutes) = MINUTES.get(index) {
            self.sleep = index;
            self.deadline = (*minutes > 0)
                .then(|| std::time::Instant::now() + Duration::from_secs(*minutes * 60));
            self.notice = if *minutes == 0 {
                "已关闭睡眠定时".into()
            } else {
                format!("将在 {minutes} 分钟后暂停")
            };
        }
    }

    pub fn options(&self, cx: &mut Context<Self>) -> Div {
        col()
            .gap_1()
            .child(
                button("speed", format!("倍速  ·  {}×", SPEED[self.library.speed])).on_click(
                    cx.listener(|m, _, _, cx| {
                        m.set_playback_speed((m.library.speed + 1) % SPEED.len());
                        cx.notify()
                    }),
                ),
            )
            .child(
                button(
                    "captions",
                    if self.captions {
                        "字幕  ·  开"
                    } else {
                        "字幕  ·  关"
                    },
                )
                .on_click(cx.listener(|m, _, _, cx| {
                    m.captions = !m.captions;
                    m.load_captions();
                    cx.notify()
                })),
            )
            .child(
                button(
                    "sleep",
                    if self.sleep == 0 {
                        "定时关闭".into()
                    } else {
                        format!("定时  ·  {} 分钟", MINUTES[self.sleep])
                    },
                )
                .on_click(cx.listener(|m, _, _, cx| {
                    m.set_sleep_option((m.sleep + 1) % MINUTES.len());
                    cx.notify()
                })),
            )
    }
}
