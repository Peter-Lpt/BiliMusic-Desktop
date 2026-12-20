use super::*;
use bili_music::bili::{CommentItem, CommentPage, VideoChapter};

#[derive(Default)]
pub(super) struct ChapterDirectory {
    request: Option<(u64, String)>,
    pub(super) rows: Vec<VideoChapter>,
    pub(super) open: bool,
}

pub(super) fn active_chapter(rows: &[VideoChapter], seconds: f64) -> Option<usize> {
    let time = seconds * 1000.;
    if !time.is_finite() || time < 0. {
        return None;
    }
    let end = rows.partition_point(|row| row.start_ms as f64 <= time);
    end.checked_sub(1).filter(|i| time < rows[*i].end_ms as f64)
}

pub(super) fn chapter_position(start_ms: u64, duration: f64) -> Option<f64> {
    let target = start_ms as f64 / 1000.;
    (duration.is_finite() && duration > target).then_some(target)
}

impl Music {
    pub(super) fn load_current_chapters(&mut self) {
        if self.tab != desktop::DETAIL || !self.player.loaded() || self.pending {
            return;
        }
        let Some(track) = self
            .queue
            .get(self.index)
            .filter(|t| is_bili_track(t) && t.cid > 0)
        else {
            return;
        };
        let play = self.play_id;
        let key = track.media_key();
        if self
            .chapters
            .request
            .as_ref()
            .is_some_and(|(id, requested)| *id == play && *requested == key)
        {
            return;
        }
        self.chapters = ChapterDirectory {
            request: Some((play, key.clone())),
            ..Default::default()
        };
        if account::fixture_view().as_deref() == Some("chapters") {
            self.apply_current_chapters(
                play.wrapping_add(1),
                key.clone(),
                Ok(vec![VideoChapter {
                    start_ms: 1,
                    end_ms: 100,
                    title: "陈旧结果".into(),
                }]),
            );
            assert!(self.chapters.rows.is_empty());
            self.apply_current_chapters(
                play,
                key,
                Ok(vec![
                    VideoChapter {
                        start_ms: 0,
                        end_ms: 7234,
                        title: "开场".into(),
                    },
                    VideoChapter {
                        start_ms: 7234,
                        end_ms: 14000,
                        title: "正文测试".into(),
                    },
                ]),
            );
            return;
        }
        let (tx, api, bv, cid) = (
            self.tx.clone(),
            self.api.clone(),
            track.bv.clone(),
            track.cid,
        );
        self.runtime.spawn(async move {
            let result = api
                .video_chapters(&bv, cid)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::Chapters(play, key, result));
        });
    }

    pub(super) fn apply_current_chapters(
        &mut self,
        play: u64,
        key: String,
        result: Result<Vec<VideoChapter>, String>,
    ) {
        if self.play_id == play
            && self
                .queue
                .get(self.index)
                .is_some_and(|track| track.media_key() == key)
            && self
                .chapters
                .request
                .as_ref()
                .is_some_and(|(id, request)| *id == play && *request == key)
            && let Ok(rows) = result
        {
            self.chapters.rows = rows;
        }
    }

    pub(super) fn visible_chapters(&self) -> &[VideoChapter] {
        if !self.player.loaded()
            || !self.chapters.request.as_ref().is_some_and(|(id, key)| {
                *id == self.play_id
                    && self
                        .queue
                        .get(self.index)
                        .is_some_and(|t| t.media_key() == *key)
            })
        {
            return &[];
        }
        let count = if self.player.duration > 0. {
            self.chapters
                .rows
                .partition_point(|r| chapter_position(r.start_ms, self.player.duration).is_some())
        } else {
            self.chapters.rows.len()
        };
        &self.chapters.rows[..count]
    }

    pub(super) fn jump_to_chapter(&mut self, index: usize) {
        let Some(seconds) = self
            .visible_chapters()
            .get(index)
            .and_then(|chapter| chapter_position(chapter.start_ms, self.player.duration))
        else {
            self.notice = "音频尚未准备好，暂时无法跳转章节".into();
            return;
        };
        #[cfg(target_os = "macos")]
        self.player.seek_exact(seconds);
        #[cfg(not(target_os = "macos"))]
        self.player.seek(seconds / self.player.duration);
        self.player.seconds = seconds;
        self.resume = 0.;
        self.explicit_resume = false;
        if self.resume_hold.take().is_some() {
            self.player.release_start_hold();
        }
        self.save();
    }
}

pub(super) struct ImmersiveArt {
    pub(super) image: Arc<Image>,
    pub(super) ratio: f32,
    pub(super) wash: Option<Arc<Image>>,
}
impl ImmersiveArt {
    pub(super) fn decode(bytes: Vec<u8>) -> Option<Self> {
        let decoded = image::load_from_memory_with_format(&bytes, image::ImageFormat::WebP).ok()?;
        let ratio = decoded.width() as f32 / decoded.height().max(1) as f32;
        let wash = cover_wash(&bytes);
        Some(Self {
            image: Arc::new(Image::from_bytes(ImageFormat::Webp, bytes)),
            ratio,
            wash,
        })
    }
}
pub(super) fn immersive_art_dimensions(width: f32, height: f32, source_ratio: f32) -> (f32, f32) {
    let ratio = if source_ratio.is_finite() {
        source_ratio.clamp(0.70, 2.20)
    } else {
        16. / 9.
    };
    let max_height = ((height - 148.) * 0.54).clamp(125., 322.);
    let width = (width * 0.321).clamp(180., 410.).min(max_height * ratio);
    (width, width / ratio)
}
impl Music {
    pub(super) fn prepare_immersive_art(&mut self, url: &str) {
        if url.is_empty()
            || self.detail_covers.contains_key(url)
            || !self.detail_cover_loading.insert(url.into())
        {
            return;
        }
        let (tx, client, url) = (self.tx.clone(), self.client.clone(), url.to_owned());
        self.runtime.spawn(async move {
            use futures_util::StreamExt;
            let art = async {
                let source = if url.starts_with("//") {
                    format!("https:{url}")
                } else {
                    url.replace("http://", "https://")
                };
                let native = reqwest::Url::parse(&source).ok()?;
                if native.scheme() != "https" || !native.host_str()?.ends_with(".hdslb.com") {
                    return None;
                }
                let response = client
                    .get(format!("{source}@640w.webp"))
                    .header("Referer", "https://www.bilibili.com/")
                    .send()
                    .await
                    .ok()?
                    .error_for_status()
                    .ok()?;
                let mut stream = response.bytes_stream();
                let mut bytes = Vec::new();
                while let Some(chunk) = stream.next().await {
                    let chunk = chunk.ok()?;
                    if bytes.len().saturating_add(chunk.len()) > 8 * 1024 * 1024 {
                        return None;
                    }
                    bytes.extend_from_slice(&chunk);
                }
                tokio::task::spawn_blocking(move || ImmersiveArt::decode(bytes))
                    .await
                    .ok()?
            }
            .await;
            let _ = tx.send(Event::DetailArt(url, art));
        });
    }

    pub(super) fn fixture_immersive(&mut self) {
        self.library.light = std::env::var_os("BM_IMMERSIVE_LIGHT").is_some();
        let width = if account::fixture_view().as_deref() == Some("home-art")
            && std::env::var_os("BM_HOME_SQUARE").is_some()
        {
            360
        } else {
            640
        };
        let pixels = image::RgbaImage::from_fn(width, 360, |x, y| {
            let sky = y < 235;
            let wave = (f64::from(x) * 0.024).sin();
            let sun = (i64::from(x) - 397).pow(2) + (i64::from(y) - 121).pow(2) < 53_i64.pow(2);
            let hills = f64::from(y) > 210. + (f64::from(x) * 0.013).sin() * 22. + wave * 9.;
            if sun {
                image::Rgba([244, 188, 116, 255])
            } else if sky && !hills {
                image::Rgba([
                    65 + (y / 6) as u8,
                    93 + (y / 9) as u8,
                    145 + (y / 11) as u8,
                    255,
                ])
            } else if y < 252 {
                image::Rgba([32, 53, 71, 255])
            } else {
                image::Rgba([
                    35 + (y / 9) as u8,
                    69 + (y / 16) as u8,
                    89 + (y / 20) as u8,
                    255,
                ])
            }
        });
        let mut bytes = Vec::new();
        image::codecs::webp::WebPEncoder::new_lossless(&mut bytes)
            .encode(pixels.as_raw(), width, 360, image::ExtendedColorType::Rgba8)
            .unwrap();
        let key = "fixture-immersive-art".to_owned();
        self.detail_covers
            .insert(key.clone(), ImmersiveArt::decode(bytes));
        if let Some(track) = self.queue.get_mut(self.index) {
            track.cover = key;
            track.title = "暮色慢慢落下：远处的灯和回家的路（沉浸播放样式验收）".into();
            track.artist = "演示 UP 主".into();
            let key = track.media_key();
            if std::env::var_os("BM_IMMERSIVE_EMPTY").is_some() {
                self.library.lyrics.remove(&key);
                self.captions = true;
                self.caption_ui = lyrics::CaptionUi::Unavailable;
            } else {
                self.library.lyrics.insert(
                    key,
                    vec![
                        bili_music::bili::SubtitleLine {
                            time_ms: 0,
                            end_time_ms: 10_000,
                            text: "这一句来自本地歌词样例".into(),
                        },
                        bili_music::bili::SubtitleLine {
                            time_ms: 10_000,
                            end_time_ms: 20_000,
                            text: "下一句仍保留焦点衰减".into(),
                        },
                    ],
                );
            }
        }
        self.go(desktop::DETAIL);
    }
}

/// Keep the original's wash separate from the scrolling text and cache a
/// small, pre-blurred bitmap instead of blurring the viewport every frame.
pub(super) fn cover_wash(webp: &[u8]) -> Option<Arc<Image>> {
    let decoded = image::load_from_memory_with_format(webp, image::ImageFormat::WebP).ok()?;
    let sample = decoded
        .resize_to_fill(96, 96, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let blurred = image::imageops::blur(&sample, 8.);
    let pixels: Vec<_> = blurred
        .into_raw()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            let luma = 0.21 * p[0] as f32 + 0.72 * p[1] as f32 + 0.07 * p[2] as f32;
            let tint = |c: u8| (luma + (c as f32 - luma) * 1.25).clamp(0., 255.) as u8;
            [tint(p[0]), tint(p[1]), tint(p[2]), p[3]]
        })
        .collect();
    let mut encoded = Vec::new();
    let mut encoder = png::Encoder::new(&mut encoded, 96, 96);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .ok()?
        .write_image_data(&pixels)
        .ok()?;
    Some(Arc::new(Image::from_bytes(ImageFormat::Png, encoded)))
}

pub(super) fn is_bili_track(track: &Track) -> bool {
    track.bv.starts_with("BV")
        && (10..=16).contains(&track.bv.len())
        && track.bv.bytes().all(|c| c.is_ascii_alphanumeric())
}

// Keep the legacy on-disk integer values: 0 playlist repeat, 1 one, 2 shuffle.
// 3 adds sequential playback without wrapping at the end of the queue.
pub(super) fn next_mode(mode: usize) -> usize {
    match mode {
        3 => 0,
        0 => 1,
        1 => 2,
        _ => 3,
    }
}
pub(super) fn mode_icon(mode: usize) -> &'static str {
    match mode {
        0 => "repeat",
        1 => "repeat-1",
        2 => "shuffle",
        _ => "list-ordered",
    }
}
pub(super) fn mode_label(mode: usize) -> &'static str {
    match mode {
        0 => "列表循环",
        1 => "单曲循环",
        2 => "随机播放",
        _ => "顺序播放",
    }
}

pub(super) struct Tip(pub &'static str);
impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(0x263443))
            .text_color(rgb(0xf3f8fc))
            .rounded_md()
            .px_2()
            .py_1()
            .text_size(px(12.))
            .child(self.0)
    }
}

pub(super) struct Comments {
    id: u64,
    bv: String,
    aid: Option<i64>,
    thread: Option<ReplyThread>,
    next: i64,
    end: bool,
    loading: bool,
    total: i64,
    rows: Vec<CommentItem>,
    error: Option<String>,
}

struct ReplyThread {
    root: CommentItem,
    request: u64,
    next: u32,
    loading: bool,
    end: bool,
    rows: Vec<CommentItem>,
    total: i64,
    error: Option<String>,
}
impl ReplyThread {
    fn new(root: CommentItem) -> Self {
        Self {
            root,
            request: 0,
            next: 1,
            loading: false,
            end: false,
            rows: vec![],
            total: 0,
            error: None,
        }
    }
    fn accepts(&self, request: u64, root: i64) -> bool {
        self.loading && self.request == request && self.root.id == root
    }

    fn apply(&mut self, result: Result<CommentPage, String>) {
        self.loading = false;
        match result {
            Ok(page) => {
                let mut known: HashSet<_> = self.rows.iter().map(|item| item.id).collect();
                let room = 300_usize.saturating_sub(self.rows.len());
                self.rows.extend(
                    page.items
                        .into_iter()
                        .filter(|item| item.id > 0 && known.insert(item.id))
                        .take(room),
                );
                self.total = page.total;
                let next = u32::try_from(page.next)
                    .ok()
                    .filter(|next| *next > self.next);
                self.end = page.is_end || next.is_none() || self.rows.len() >= 300;
                if let Some(next) = next {
                    self.next = next;
                }
            }
            Err(err) => self.error = Some(err),
        }
    }
}

impl Music {
    pub(super) fn close_now_playing(&mut self) {
        self.player_comments = None;
        self.player_creator = None;
        self.close_lyrics_panel();
        self.menu = None;
        self.drawer = false;
        self.back();
    }

    pub(super) fn toggle_player_subtitles(&mut self) {
        if self.lyrics_online {
            self.lyrics_online = false;
            self.captions = false;
            self.caption_msg.clear();
        } else {
            self.lyrics_online = true;
            self.captions = true;
            self.caption_msg = "开始播放后读取 B 站字幕".into();
            self.load_captions();
        }
    }

    pub(super) fn toggle_player_comments(&mut self) {
        if self.player_comments.take().is_some() {
            return;
        }
        let Some(track) = self.queue.get(self.index).filter(|t| is_bili_track(t)) else {
            return;
        };
        self.drawer = false;
        self.menu = None;
        self.player_comments = Some(Comments {
            id: 0,
            bv: track.bv.clone(),
            aid: None,
            thread: None,
            next: 0,
            end: false,
            loading: false,
            total: 0,
            rows: Vec::new(),
            error: None,
        });
        self.load_player_comments();
    }

    fn load_player_comments(&mut self) {
        let Some(state) = self
            .player_comments
            .as_mut()
            .filter(|s| !s.loading && !s.end)
        else {
            return;
        };
        self.player_comments_id = self.player_comments_id.wrapping_add(1);
        state.id = self.player_comments_id;
        state.loading = true;
        state.error = None;
        let (api, tx) = (self.api.clone(), self.tx.clone());
        let (id, bv, next) = (state.id, state.bv.clone(), state.next);
        self.runtime.spawn(async move {
            let result = async {
                let meta = api.video_parts(&bv).await.map_err(|e| e.to_string())?;
                if meta.aid <= 0 {
                    return Err("该视频没有可用的评论编号".into());
                }
                api.comments(meta.aid, next)
                    .await
                    .map(|page| (meta.aid, page))
                    .map_err(|e| e.to_string())
            }
            .await;
            let _ = tx.send(Event::PlayerComments(id, result));
        });
    }

    pub(super) fn apply_player_comments(
        &mut self,
        id: u64,
        result: Result<(i64, CommentPage), String>,
    ) {
        let Some(state) = self.player_comments.as_mut().filter(|s| s.id == id) else {
            return;
        };
        state.loading = false;
        match result {
            Ok((aid, page)) => {
                state.aid = Some(aid);
                let mut known: HashSet<_> = state.rows.iter().map(|item| item.id).collect();
                state
                    .rows
                    .extend(page.items.into_iter().filter(|item| known.insert(item.id)));
                state.end = page.is_end || state.next == page.next || state.rows.len() >= 300;
                state.next = page.next;
                state.total = page.total;
            }
            Err(e) => state.error = Some(e),
        }
    }

    pub(super) fn close_player_replies(&mut self) -> bool {
        self.player_comments
            .as_mut()
            .and_then(|state| state.thread.take())
            .is_some()
    }

    fn open_player_replies(&mut self, root: i64) {
        let Some(state) = self
            .player_comments
            .as_mut()
            .filter(|state| state.aid.is_some())
        else {
            return;
        };
        let Some(entry) = state
            .rows
            .iter()
            .find(|entry| entry.id == root && entry.id > 0 && entry.reply_count > 0)
        else {
            return;
        };
        state.thread = Some(ReplyThread::new(entry.clone()));
        self.load_player_replies();
    }

    fn load_player_replies(&mut self) {
        let Some(state) = self.player_comments.as_mut() else {
            return;
        };
        let Some(aid) = state.aid else { return };
        let Some(thread) = state
            .thread
            .as_mut()
            .filter(|thread| !thread.end && !thread.loading)
        else {
            return;
        };
        self.player_comments_id = self.player_comments_id.wrapping_add(1);
        thread.request = self.player_comments_id;
        thread.loading = true;
        thread.error = None;
        let (play, id, root, page) = (self.play_id, thread.request, thread.root.id, thread.next);
        let (api, tx) = (self.api.clone(), self.tx.clone());
        self.runtime.spawn(async move {
            let result = api
                .comment_reply_page(aid, root, page)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::PlayerReplies(play, id, root, result));
        });
    }

    pub(super) fn apply_player_replies(
        &mut self,
        play: u64,
        id: u64,
        root: i64,
        result: Result<CommentPage, String>,
    ) {
        if play != self.play_id {
            return;
        }
        if let Some(thread) = self
            .player_comments
            .as_mut()
            .and_then(|state| state.thread.as_mut())
            .filter(|thread| thread.accepts(id, root))
        {
            thread.apply(result);
        }
    }

    pub(super) fn player_comments_overlay(&self, cx: &mut Context<Self>) -> Div {
        use desktop::{icon, small, strong, tool};
        let p = self.palette();
        let Some(state) = &self.player_comments else {
            return div();
        };
        let mut list = div()
            .id("player-comments-scroll")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .p_4()
            .flex()
            .flex_col()
            .gap_3();
        let thread = state.thread.as_ref();
        let loading = thread.map_or(state.loading, |t| t.loading);
        let error = thread.map_or(state.error.as_ref(), |t| t.error.as_ref());
        let end = thread.map_or(state.end, |t| t.end);
        let rows = thread.map_or(state.rows.as_slice(), |t| t.rows.as_slice());
        if let Some(thread) = thread {
            list = list.child(
                col()
                    .gap_2()
                    .p_3()
                    .border_b_1()
                    .border_color(rgb(p.line))
                    .child(small("原评论", p.muted))
                    .child(strong(thread.root.user_name.clone()))
                    .child(div().text_size(px(14.)).child(thread.root.message.clone())),
            );
        }
        for entry in rows {
            let root = entry.id;
            list = list.child(
                col()
                    .gap_2()
                    .rounded_lg()
                    .p_3()
                    .bg(rgb(p.raised))
                    .child(strong(entry.user_name.clone()).text_size(px(13.)))
                    .child(div().text_size(px(14.)).child(entry.message.clone()))
                    .child(
                        row()
                            .gap_2()
                            .child(small(format!("{} 点赞", entry.like_count), p.muted))
                            .when(thread.is_none(), |d| {
                                if entry.reply_count > 0 && root > 0 && state.aid.is_some() {
                                    d.child(
                                        button(
                                            ("player-comment-replies", root as usize),
                                            format!("查看 {} 条回复", entry.reply_count),
                                        )
                                        .h_7()
                                        .text_color(rgb(p.cyan))
                                        .on_click(
                                            cx.listener(move |m, _, _, cx| {
                                                m.open_player_replies(root);
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                } else {
                                    d.child(small("暂无可查看的回复", p.muted))
                                }
                            }),
                    ),
            );
        }
        if loading {
            list = list.child(small(
                if thread.is_some() {
                    "正在读取回复…"
                } else {
                    "正在读取评论…"
                },
                p.muted,
            ));
        }
        if let Some(error) = error {
            list = list.child(small(format!("加载失败：{error}"), p.accent));
        }
        if rows.is_empty() && !loading && error.is_none() {
            list = list.child(small(
                if thread.is_some() {
                    "暂无回复"
                } else {
                    "暂无评论"
                },
                p.muted,
            ));
        }
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .id("dismiss-player-comments")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(rgba(0x00000035))
                    .on_click(cx.listener(|m, _, _, cx| {
                        m.player_comments = None;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .absolute()
                    .right_5()
                    .bottom_2()
                    .w(px(385.))
                    .max_w(relative(0.95))
                    .h(relative(0.74))
                    .occlude()
                    .flex()
                    .flex_col()
                    .bg(rgb(p.panel))
                    .border_1()
                    .border_color(rgb(p.line))
                    .rounded_xl()
                    .shadow_lg()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_4()
                            .py_2()
                            .border_b_1()
                            .border_color(rgb(p.line))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .when(thread.is_some(), |d| {
                                        d.child(
                                            button("return-to-player-comments", "‹ 评论").on_click(
                                                cx.listener(|m, _, _, cx| {
                                                    m.close_player_replies();
                                                    cx.notify();
                                                }),
                                            ),
                                        )
                                    })
                                    .child(icon("message-circle", 17., p.muted))
                                    .child(strong(if let Some(thread) = thread {
                                        format!(
                                            "回复 · {}",
                                            thread.total.max(thread.root.reply_count)
                                        )
                                    } else if state.total > 0 {
                                        format!("评论 · {}", state.total)
                                    } else {
                                        "评论".into()
                                    })),
                            )
                            .child(tool("close-player-comments", "x", p.muted).on_click(
                                cx.listener(|m, _, _, cx| {
                                    m.player_comments = None;
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(list)
                    .when(!loading && !end, |d| {
                        d.child(
                            div()
                                .id("load-more-comments")
                                .flex_none()
                                .py_2()
                                .text_align(TextAlign::Center)
                                .cursor_pointer()
                                .text_color(rgb(p.cyan))
                                .child(if error.is_some() {
                                    "重试"
                                } else if thread.is_some() {
                                    "加载更多回复"
                                } else {
                                    "加载更多评论"
                                })
                                .on_click(cx.listener(|m, _, _, cx| {
                                    if m.player_comments
                                        .as_ref()
                                        .is_some_and(|state| state.thread.is_some())
                                    {
                                        m.load_player_replies();
                                    } else {
                                        m.load_player_comments();
                                    }
                                    cx.notify();
                                })),
                        )
                    }),
            )
    }
}

pub(super) struct MetadataEdit {
    track: Track,
    title: Entity<input::TextInput>,
    artist: Entity<input::TextInput>,
    feedback: String,
}

impl Music {
    pub(super) fn begin_player_metadata(
        &mut self,
        track: Track,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = input::field_with_text(cx, "歌曲名称", track.title.clone());
        let artist = input::field_with_text(cx, "艺术家", track.artist.clone());
        w.focus(&title.focus_handle(cx));
        self.player_metadata = Some(MetadataEdit {
            track,
            title,
            artist,
            feedback: String::new(),
        });
    }

    pub(super) fn save_player_metadata(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.player_metadata.as_mut() else {
            return;
        };
        let title = edit.title.read(cx).content.trim().to_owned();
        let artist = edit.artist.read(cx).content.trim().to_owned();
        if title.is_empty() || title.chars().count() > 300 || artist.chars().count() > 180 {
            edit.feedback = "请输入 1–300 字的歌曲名，艺术家不超过 180 字。".into();
            cx.notify();
            return;
        }
        let Some(edit) = self.player_metadata.take() else {
            return;
        };
        let text = music::TrackText { title, artist };
        for items in [
            &mut self.queue,
            &mut self.library.likes,
            &mut self.library.recent,
            &mut self.library.downloads,
            &mut self.library.suspended_downloads,
            &mut self.results,
            &mut self.parts,
        ] {
            for t in items.iter_mut().filter(|t| t.same(&edit.track)) {
                text.apply(t);
            }
        }
        for t in self
            .library
            .playlists
            .values_mut()
            .flatten()
            .filter(|t| t.same(&edit.track))
        {
            text.apply(t);
        }
        self.library.track_text.insert(edit.track.media_key(), text);
        self.notice = "歌曲信息已保存到本机".into();
        self.save();
        #[cfg(target_os = "macos")]
        if let Some(track) = self.queue.get(self.index) {
            now_playing(track);
        }
        w.focus(&self.focus);
        cx.notify();
    }

    pub(super) fn player_metadata_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        use desktop::{small, strong, tool};
        let edit = self.player_metadata.as_ref()?;
        let p = self.palette();
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(div().absolute().inset_0().occlude().bg(rgba(0x00000055)))
                .child(
                    div()
                        .relative()
                        .occlude()
                        .w(px(420.))
                        .max_w(relative(0.92))
                        .p_5()
                        .bg(rgb(p.panel))
                        .rounded_xl()
                        .border_1()
                        .border_color(rgb(p.line))
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(strong("编辑歌曲信息"))
                                .child(tool("close-player-metadata", "x", p.muted).on_click(
                                    cx.listener(|m, _, w, cx| {
                                        m.player_metadata = None;
                                        w.focus(&m.focus);
                                        cx.notify();
                                    }),
                                )),
                        )
                        .child(small("歌曲名称", p.muted))
                        .child(edit.title.clone())
                        .child(small("艺术家", p.muted))
                        .child(edit.artist.clone())
                        .when(!edit.feedback.is_empty(), |d| {
                            d.child(small(edit.feedback.clone(), p.accent))
                        })
                        .child(
                            div().flex().justify_end().child(
                                div()
                                    .id("save-player-metadata")
                                    .cursor_pointer()
                                    .px_4()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(rgb(p.raised))
                                    .text_color(rgb(p.cyan))
                                    .child("保存")
                                    .on_click(
                                        cx.listener(|m, _, w, cx| m.save_player_metadata(w, cx)),
                                    ),
                            ),
                        ),
                ),
        )
    }
}

pub(super) struct Creator {
    id: u64,
    track: Track,
    result: Option<Result<Vec<Track>, String>>,
}

fn creator_uploads(catalog: &serde_json::Value) -> Vec<Track> {
    let Some(items) = catalog
        .pointer("/data/list/vlist")
        .and_then(|v| v.as_array())
    else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|v| {
            let out = Track {
                bv: v["bvid"].as_str()?.into(),
                cid: 0,
                title: v["title"].as_str()?.into(),
                artist: v["author"].as_str().unwrap_or_default().into(),
                cover: v["pic"].as_str().unwrap_or_default().into(),
                seconds: 0,
                collection: None,
            };
            is_bili_track(&out).then_some(out)
        })
        .collect()
}

impl Music {
    pub(super) fn open_player_creator(&mut self, track: Track) {
        if !is_bili_track(&track) {
            return;
        }
        self.player_comments = None;
        self.drawer = false;
        self.player_comments_id = self.player_comments_id.wrapping_add(1);
        let id = self.player_comments_id;
        let bv = track.bv.clone();
        self.player_creator = Some(Creator {
            id,
            track,
            result: None,
        });
        let (api, tx) = (self.api.clone(), self.tx.clone());
        self.runtime.spawn(async move {
            let result = async {
                let meta = api.video_parts(&bv).await.map_err(|e| e.to_string())?;
                if meta.uploader_id <= 0 {
                    return Err("该曲目没有可用的 UP 主编号".into());
                }
                let catalog = api
                    .creator_catalog("videos", "", meta.uploader_id, 1, None)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(creator_uploads(&catalog))
            }
            .await;
            let _ = tx.send(Event::PlayerCreator(id, result));
        });
    }
    pub(super) fn apply_player_creator(&mut self, id: u64, result: Result<Vec<Track>, String>) {
        if let Some(c) = self.player_creator.as_mut().filter(|c| c.id == id) {
            c.result = Some(result);
        }
    }
    pub(super) fn player_creator_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        use desktop::{small, strong, tool};
        let creator = self.player_creator.as_ref()?;
        let p = self.palette();
        let mut body = div()
            .id("player-creator-scroll")
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .min_h_0()
            .flex_1()
            .overflow_y_scroll();
        match &creator.result {
            None => body = body.child(small("正在读取 UP 主投稿…", p.muted)),
            Some(Ok(tracks)) if tracks.is_empty() => {
                body = body.child(small("暂无可播放投稿", p.muted))
            }
            Some(Ok(tracks)) => {
                let queue = Arc::new(tracks.clone());
                for (i, track) in tracks.iter().enumerate() {
                    let queue = queue.clone();
                    body = body.child(
                        div()
                            .id(("creator-track", i))
                            .px_2()
                            .py_2()
                            .cursor_pointer()
                            .rounded_md()
                            .hover(|d| d.bg(rgb(p.raised)))
                            .child(track.title.clone())
                            .on_click(cx.listener(move |m, _, _, cx| {
                                m.player_creator = None;
                                m.queue = (*queue).clone();
                                m.play(i);
                                cx.notify();
                            })),
                    );
                }
            }
            Some(Err(error)) => {
                let retry = creator.track.clone();
                body = body
                    .child(small(format!("读取失败：{error}"), p.accent))
                    .child(
                        div()
                            .id("retry-player-creator")
                            .px_2()
                            .py_1()
                            .cursor_pointer()
                            .text_color(rgb(p.cyan))
                            .child("重试")
                            .on_click(cx.listener(move |m, _, _, cx| {
                                m.open_player_creator(retry.clone());
                                cx.notify();
                            })),
                    );
            }
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(div().absolute().inset_0().occlude().bg(rgba(0x00000055)))
                .child(
                    div()
                        .relative()
                        .occlude()
                        .w(px(525.))
                        .h(relative(0.72))
                        .flex()
                        .flex_col()
                        .bg(rgb(p.panel))
                        .rounded_xl()
                        .border_1()
                        .border_color(rgb(p.line))
                        .shadow_lg()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .px_4()
                                .py_2()
                                .border_b_1()
                                .border_color(rgb(p.line))
                                .child(strong(format!("{} · 最新投稿", creator.track.artist)))
                                .child(tool("close-player-creator", "x", p.muted).on_click(
                                    cx.listener(|m, _, _, cx| {
                                        m.player_creator = None;
                                        cx.notify();
                                    }),
                                )),
                        )
                        .child(body),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{creator_uploads, next_mode};

    #[test]
    fn original_cycle_preserves_old_saved_modes() {
        assert_eq!([3, 0, 1, 2].map(next_mode), [0, 1, 2, 3]);
    }

    #[test]
    fn creator_list_only_accepts_playable_bilibili_items() {
        let entries = serde_json::json!({"data":{"list":{"vlist":[
            {"bvid":"BV1BZbSzZEGT","title":"测试投稿","author":"作者"},
            {"bvid":"not-playable","title":"忽略"},
            {"bvid":"BV1BZbSzZEGT"}
        ]}}});
        let tracks = creator_uploads(&entries);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].artist, "作者");
    }
}

#[cfg(test)]
mod reply_thread_tests {
    use super::ReplyThread;
    use bili_music::bili::{CommentItem, CommentPage};

    fn item(id: i64) -> CommentItem {
        CommentItem {
            id,
            root_id: 0,
            id_text: id.to_string(),
            root_id_text: "0".into(),
            parent_id: 0,
            user_id: 0,
            user_name: "测试".into(),
            avatar_url: String::new(),
            message: "合成回复".into(),
            emotes: Default::default(),
            pictures: vec![],
            created_at: 0,
            like_count: 0,
            liked: false,
            reply_count: 0,
            replies: vec![],
        }
    }

    #[test]
    fn reply_pages_retry_dedupe_and_stop_at_provider_end() {
        let mut thread = ReplyThread::new(item(9_007_199_254_740_995));
        thread.request = 93;
        thread.loading = true;
        assert!(thread.accepts(93, 9_007_199_254_740_995));
        assert!(!thread.accepts(92, 9_007_199_254_740_995));
        assert!(!thread.accepts(93, 9_007_199_254_740_994));
        thread.apply(Err("synthetic".into()));
        assert_eq!(thread.next, 1);
        assert_eq!(thread.error.as_deref(), Some("synthetic"));
        assert!(!thread.accepts(93, thread.root.id));
        assert!(!thread.end);
        thread.apply(Ok(CommentPage {
            items: vec![item(21), item(21)],
            next: 2,
            is_end: false,
            total: 2,
        }));
        assert_eq!(thread.rows.len(), 1);
        assert_eq!(thread.next, 2);
        thread.apply(Ok(CommentPage {
            items: vec![item(21), item(22)],
            next: 3,
            is_end: true,
            total: 2,
        }));
        assert!(thread.end);
        assert_eq!(
            thread.rows.iter().map(|row| row.id).collect::<Vec<_>>(),
            vec![21, 22]
        );
    }

    #[test]
    fn empty_and_nonadvancing_reply_pages_end() {
        let mut thread = ReplyThread::new(item(7));
        thread.apply(Ok(CommentPage {
            items: vec![],
            next: 1,
            is_end: false,
            total: 0,
        }));
        assert!(thread.end && thread.rows.is_empty());
    }
}

#[cfg(test)]
mod immersive_layout_tests {
    use super::immersive_art_dimensions;
    #[test]
    fn landscape_frame_is_reference_sized_and_portrait_is_not_stretched() {
        let (w, h) = immersive_art_dimensions(1140., 666., 16. / 9.);
        assert!((w - 366.).abs() < 1.);
        assert!((h - 206.).abs() < 1.);
        let (w, h) = immersive_art_dimensions(1140., 666., 1.);
        assert_eq!(w, h);
        let (w, h) = immersive_art_dimensions(1280., 824., 0.8);
        assert!((w / h - 0.8).abs() < 0.001);
    }
}
