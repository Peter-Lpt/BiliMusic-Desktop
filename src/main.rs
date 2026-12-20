mod account;
mod context_menu;
mod controls;
mod download_library;
mod icons;
mod input;
mod lyrics;
#[cfg(target_os = "macos")]
mod mini_player;
mod music;
mod playback_detail;
#[cfg(target_os = "macos")]
mod player;
#[cfg(windows)]
#[path = "windows_player.rs"]
mod player;
mod resumable;
mod stream;
#[cfg(windows)]
mod windows_lyrics;
#[cfg(windows)]
mod windows_shell;
use bili_music::bili::BilibiliProvider;
use gpui::prelude::*;
use gpui::*;
use music::{Library, Track};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, mpsc},
    time::Duration,
};
use tokio::runtime::Handle;

const MUTE: u32 = 0x8194a4;
const BLUE: u32 = 0x0c9caa;
const PALE: u32 = 0x183541;
const TABS: [&str; 8] = [
    "发现音乐",
    "我的收藏",
    "最近播放",
    "播放队列",
    "分 P 列表",
    "B 站收藏夹",
    "本地歌单",
    "离线音乐",
];

enum Event {
    CaptionChoices(
        u64,
        u64,
        Result<Vec<bili_music::bili::SubtitleChoice>, String>,
    ),
    Chapters(
        u64,
        String,
        Result<Vec<bili_music::bili::VideoChapter>, String>,
    ),
    Captions(
        u64,
        u64,
        usize,
        bool,
        Result<Vec<bili_music::bili::SubtitleLine>, String>,
    ),
    Intro(u64, String),
    Parts(u64, Result<Vec<Track>, String>),
    SearchPage(u64, String, u32, Result<(Vec<Track>, bool), String>),
    Account(u64, account::Update),
    Folder(u64, Result<(Vec<Track>, bool), String>),
    FolderImport(
        u64,
        i64,
        String,
        controls::FolderMode,
        Result<Vec<Track>, String>,
    ),
    DownloadResolved(Track, std::path::PathBuf),
    DownloadProgress(u64, Option<u64>),
    Download(music::DownloadResult, std::path::PathBuf),
    DownloadDiscard(Track, Result<(), resumable::TransferError>),
    ExportComplete(u64, Result<download_library::ExportReport, String>),
    Audio(u64, Result<(Track, stream::Stream, Option<f32>), String>),
    Art(String, Option<playback_detail::ImmersiveArt>),
    DetailArt(String, Option<playback_detail::ImmersiveArt>),
    PlayerComments(u64, Result<(i64, bili_music::bili::CommentPage), String>),
    PlayerReplies(u64, u64, i64, Result<bili_music::bili::CommentPage, String>),
    PlayerCreator(u64, Result<Vec<Track>, String>),
}
struct Music {
    focus: FocusHandle,
    drag: Option<bool>,
    pages: Vec<(usize, String)>,
    menu: Option<context_menu::Menu>,
    song_intro: Option<context_menu::Intro>,
    intro_generation: u64,
    drawer: bool,
    detail_download: Option<Vec<Track>>,
    detail_download_quality: usize,
    player_comments: Option<playback_detail::Comments>,
    player_comments_id: u64,
    player_metadata: Option<playback_detail::MetadataEdit>,
    chapters: playback_detail::ChapterDirectory,
    player_creator: Option<playback_detail::Creator>,
    clear_queue_prompt: bool,
    stop_after_current: bool,
    system_light: bool,
    settings_expanded: [bool; 8],
    #[cfg(windows)]
    windows_mini: windows_mini::MiniMode,
    diagnostic_open: bool,
    diagnostic_copied: bool,
    diagnostic_engine: i32,
    shortcut_recording: Option<usize>,
    shortcut_feedback: String,
    #[cfg(target_os = "macos")]
    track_attenuation: Option<f32>,
    #[cfg(target_os = "macos")]
    floating_color_edit: Option<(Entity<input::TextInput>, Entity<input::TextInput>)>,
    #[cfg(target_os = "macos")]
    floating_color_error: String,
    old_volume: f32,
    illustration: Arc<Image>,
    captions: bool,
    lyrics_online: bool,
    lyrics_panel: Option<desktop::LyricsPanel>,
    lyric_source_note: String,
    lyric_edit: Option<lyrics::Edit>,
    lyric_panel_open: bool,
    #[cfg(target_os = "macos")]
    mini_state: mini_player::MiniState,
    lyric_panel_locked: bool,
    #[cfg(target_os = "macos")]
    lyric_blur_cache: lyrics::BlurCache,
    #[cfg(target_os = "macos")]
    lyric_panel_diagnostics: Option<i32>,
    lines: Vec<bili_music::bili::SubtitleLine>,
    caption_msg: String,
    caption_ui: lyrics::CaptionUi,
    caption_revision: u64,
    caption_choices: Vec<bili_music::bili::SubtitleChoice>,
    caption_selected: Option<usize>,
    sleep: usize,
    deadline: Option<std::time::Instant>,
    input: Entity<input::TextInput>,
    api: Arc<BilibiliProvider>,
    runtime: Handle,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    tab: usize,
    results: Vec<Track>,
    parts: Vec<Track>,
    queue: Vec<Track>,
    index: usize,
    library: Library,
    player: player::Player,
    pending: bool,
    list_id: u64,
    search_id: u64,
    search_status: String,
    search_loading: bool,
    play_id: u64,
    status: String,
    error: String,
    query: String,
    covers: HashMap<String, Arc<Image>>,
    cover_ratios: HashMap<String, f32>,
    detail_covers: HashMap<String, Option<playback_detail::ImmersiveArt>>,
    detail_cover_loading: HashSet<String>,
    cover_washes: HashMap<String, Arc<Image>>,
    loading: HashSet<String>,
    client: reqwest::Client,
    account: account::Account,
    show_account_on_start: bool,
    page: u32,
    more: bool,
    folder_id: u64,
    folder_import: Option<tokio::task::JoinHandle<()>>,
    linked_refresh: account::LinkedRefresh,
    playlist: String,
    adding: Option<Vec<Track>>,
    playlist_rename: Option<Entity<input::TextInput>>,
    playlist_rename_error: String,
    playlist_remove: Option<String>,
    name: Entity<input::TextInput>,
    notice: String,
    downloading: Option<(Track, u64, Option<u64>)>,
    download_cancel: Option<tokio::sync::watch::Sender<resumable::DownloadSignal>>,
    download_queue: std::collections::VecDeque<Track>,
    offline_mode: download_library::Mode,
    offline_group: Option<String>,
    offline_rows: Vec<Track>,
    library_filter: Entity<input::TextInput>,
    library_filter_open: bool,
    library_query: String,
    library_sort: u8,
    library_filtered: Vec<Track>,
    library_selecting: bool,
    library_selected: HashSet<String>,
    export_busy: bool,
    export_form: Option<download_library::ExportForm>,
    export_generation: u64,
    failed_downloads: Vec<(Track, String)>,
    discarding_downloads: HashSet<String>,
    remove_download: Option<Track>,
    resume: f64,
    explicit_resume: bool,
    resume_hold: Option<std::time::Instant>,
    checkpoint_track: Option<String>,
    launch_after_account: bool,
    last_saved: f64,
    retry: bool,
}
fn library_rows_for_view(rows: &[Track], query: &str, sort: u8) -> Vec<Track> {
    let mut output: Vec<_> = rows
        .iter()
        .filter(|track| {
            [&track.title, &track.artist, &track.bv]
                .into_iter()
                .any(|text| text.to_lowercase().contains(query))
        })
        .cloned()
        .collect();
    match sort {
        1 => output.sort_by_cached_key(|t| t.title.to_lowercase()),
        2 => output.sort_by_cached_key(|t| (t.artist.to_lowercase(), t.title.to_lowercase())),
        _ => {}
    }
    output
}

fn merge_search_results(
    query: &str,
    current: &mut Vec<Track>,
    rows: Vec<Track>,
) -> Result<usize, String> {
    // Keep the provider's fuzzy results by default. When prior results show a
    // strong exact Latin name match, an entire next page with no lexical
    // matches is likely an unrelated/fallback feed; keep the old page to retry.
    if query.len() >= 3
        && query.bytes().all(|b| b.is_ascii_alphanumeric())
        && query.bytes().any(|b| b.is_ascii_alphabetic())
        && current.len() >= 5
        && !rows.is_empty()
    {
        let needle = query.to_ascii_lowercase();
        let matches = |t: &Track| {
            t.title.to_ascii_lowercase().contains(&needle)
                || t.artist.to_ascii_lowercase().contains(&needle)
        };
        if current.iter().filter(|t| matches(t)).count() * 2 >= current.len()
            && rows.iter().all(|t| !matches(t))
        {
            return Err("这一页没有与当前关键词相关的结果，已保留之前的列表。".into());
        }
    }
    let mut ids: HashSet<String> = current.iter().map(|t| t.bv.clone()).collect();
    let start = current.len();
    current.extend(rows.into_iter().filter(|t| ids.insert(t.bv.clone())));
    Ok(current.len() - start)
}

impl Music {
    fn list(&self) -> &[Track] {
        if matches!(self.tab, 1 | 2 | 7)
            && (!self.library_query.is_empty() || self.library_sort != 0)
        {
            return &self.library_filtered;
        }
        self.unfiltered_list()
    }

    fn unfiltered_list(&self) -> &[Track] {
        match self.tab {
            0 => &self.results,
            1 => &self.library.likes,
            2 => &self.library.recent,
            3 => &self.queue,
            4 => &self.parts,
            5 => &self.account.tracks,
            6 => self
                .library
                .playlists
                .get(&self.playlist)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            7 if self.offline_mode == download_library::Mode::All => &self.library.downloads,
            7 => &self.offline_rows,
            8 => &self.library.recent,
            _ => &[],
        }
    }
    fn lookup(&mut self, q: String, parts: bool) {
        if q.trim().is_empty() {
            return;
        }
        if parts {
            self.go(4);
            self.list_id += 1;
            self.parts.clear();
            self.status = "正在加载…".into();
            let (id, tx, api) = (self.list_id, self.tx.clone(), self.api.clone());
            self.runtime.spawn(async move {
                let result = music::parts(&api, &q).await;
                let _ = tx.send(Event::Parts(id, result));
            });
        } else {
            self.go(0);
            self.search_id += 1;
            self.query = q.trim().to_owned();
            self.results.clear();
            self.page = 0;
            self.more = false;
            self.search_loading = false;
            self.request_search_page(1);
        }
    }
    fn request_search_page(&mut self, page: u32) {
        if self.search_loading || self.query.is_empty() || page != self.page + 1 {
            return;
        }
        self.search_loading = true;
        self.search_status = "正在加载…".into();
        let (id, q, tx, api) = (
            self.search_id,
            self.query.clone(),
            self.tx.clone(),
            self.api.clone(),
        );
        let fixture = matches!(
            account::fixture_view().as_deref(),
            Some("discover" | "search-cards")
        );
        let fixture_row = fixture.then(|| self.queue.first().cloned()).flatten();
        self.runtime.spawn(async move {
            let result = if fixture {
                let slow = q == "爵士乐";
                tokio::time::sleep(Duration::from_millis(if slow { 6000 } else { 100 })).await;
                if slow {
                    Err("验收：过期搜索错误".into())
                } else {
                    let rows = fixture_row
                        .into_iter()
                        .map(|mut row| {
                            row.bv = format!("{}-{page}", row.bv);
                            row.title = format!("验收「{q}」第 {page} 页");
                            row
                        })
                        .collect();
                    Ok((rows, page == 1))
                }
            } else {
                music::search(&api, &q, page).await
            };
            let _ = tx.send(Event::SearchPage(id, q, page, result));
        });
    }
    fn load_more_search(&mut self) {
        if self.tab == 0 && self.more && !self.search_loading {
            self.request_search_page(self.page + 1);
        }
    }
    fn clear_discovery_results(&mut self) {
        if !self.query.is_empty() || !self.results.is_empty() || !self.search_status.is_empty() {
            self.search_id += 1;
            self.query.clear();
            self.results.clear();
            self.search_status.clear();
            self.search_loading = false;
            self.more = false;
            self.page = 0;
        }
    }
    fn clear_discovery(&mut self, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.set_value("", cx));
        self.clear_discovery_results();
        cx.notify();
    }
    fn submit_discovery(&mut self, q: &str, cx: &mut Context<Self>) {
        let q = q.trim();
        if q.is_empty() {
            self.clear_discovery(cx);
            return;
        }
        self.input.update(cx, |input, cx| input.set_value(q, cx));
        self.lookup(q.to_string(), false);
    }
    fn search(&mut self, cx: &mut Context<Self>) {
        self.adding = None;
        let draft = self.input.read(cx).content.clone();
        self.submit_discovery(draft.as_ref(), cx);
    }
    fn apply_library_filter(&mut self) {
        self.library_filtered = if matches!(self.tab, 1 | 2 | 7)
            && (!self.library_query.is_empty() || self.library_sort != 0)
        {
            library_rows_for_view(
                self.unfiltered_list(),
                &self.library_query,
                self.library_sort,
            )
        } else {
            vec![]
        };
    }

    fn clear_library_view_tools(&mut self) {
        self.library_filter_open = false;
        self.library_query.clear();
        self.library_sort = 0;
        self.library_filtered.clear();
        self.library_selecting = false;
        self.library_selected.clear();
    }

    fn checked_library_tracks(&self) -> Vec<Track> {
        self.list()
            .iter()
            .filter(|t| self.library_selected.contains(&t.media_key()))
            .cloned()
            .collect()
    }

    fn save(&mut self) {
        if self.offline_group.is_some() {
            self.refresh_offline_group();
        }
        self.apply_library_filter();
        self.record_playback_checkpoint();
        self.library.queue.clone_from(&self.queue);
        self.library.index = self.index;
        self.library.volume = Some(self.player.volume);
        self.library.position = if self.resume > 0. {
            self.resume
        } else {
            self.player.seconds
        };
        self.last_saved = self.library.position;
        if let Err(e) = self.library.save() {
            self.notice = format!("音乐库保存失败 {e}")
        }
    }
    fn like(&mut self, t: Track) {
        let likes = &mut self.library.likes;
        if let Some(i) = likes.iter().position(|x| x.same(&t)) {
            likes.remove(i);
        } else {
            likes.insert(0, t);
        }
        self.save();
    }
    fn record_playback_checkpoint(&mut self) {
        if let Some(key) = &self.checkpoint_track
            && self.player.started
            && self.resume_hold.is_none()
        {
            self.library
                .checkpoint(key.clone(), self.player.seconds, self.player.duration);
        }
    }

    fn maybe_start_on_launch(&mut self) {
        if std::mem::take(&mut self.launch_after_account)
            && self.library.play_on_launch
            && self.play_id == 0
            && !self.pending
            && !self.player.loaded()
            && self.queue.get(self.index).is_some()
        {
            self.play(self.index);
        }
    }

    fn play_at(&mut self, i: usize, position: f64) {
        self.play(i);
        if self.pending {
            self.resume = position;
            self.explicit_resume = true;
        }
    }

    fn play(&mut self, i: usize) {
        let Some(t) = self.queue.get(i).cloned() else {
            return;
        };
        self.record_playback_checkpoint();
        self.checkpoint_track = None;
        self.resume_hold = None;
        self.explicit_resume = false;
        self.index = i;
        self.player_comments = None;
        self.player_metadata = None;
        self.chapters = Default::default();
        self.stop_after_current = false;
        self.resume = if self.library.resume_threshold.enabled() {
            self.library.saved_position(&t)
        } else {
            0.
        };
        self.retry = false;
        self.play_id += 1;
        self.player.stop();
        self.lines.clear();
        self.caption_choices.clear();
        self.caption_selected = None;
        self.lyrics_online = false;
        self.lyric_edit = None;
        self.lyrics_panel = None;
        self.lyric_source_note.clear();
        self.menu = None;
        self.caption_msg.clear();
        self.caption_ui = Default::default();
        self.pending = true;
        self.error.clear();
        let quality = music::QUALITY[self.library.quality];
        let (id, tx, api) = (self.play_id, self.tx.clone(), self.api.clone());
        let locations = self.library.download_locations.clone();
        self.runtime.spawn(async move {
            let _ = tx.send(Event::Audio(
                id,
                music::resolve(&api, t, quality, &locations).await,
            ));
        });
    }
    fn play_from_view(&mut self, index: usize) {
        match self.tab {
            3 => self.play(index),
            7 => {
                let Some(selected) = self.list().get(index).cloned() else {
                    return;
                };
                if !self.library.audio_path(&selected).is_file() {
                    self.notice = "离线文件已丢失，请从曲目菜单重新下载".into();
                    return;
                }
                let queue: Vec<_> = self
                    .list()
                    .iter()
                    .filter(|t| self.library.audio_path(t).is_file())
                    .cloned()
                    .collect();
                let Some(i) = queue.iter().position(|t| t.same(&selected)) else {
                    return;
                };
                self.queue = queue;
                self.play(i);
            }
            _ => {
                self.queue = self.list().to_vec();
                self.play(index);
            }
        }
    }
    fn play_all_from_view(&mut self) {
        if self.tab != 7 {
            self.queue = self.list().to_vec();
            self.play(0);
            return;
        }
        let queue: Vec<_> = self
            .list()
            .iter()
            .filter(|t| self.library.audio_path(t).is_file())
            .cloned()
            .collect();
        if queue.is_empty() {
            self.notice = "没有可播放的本地文件，请先重新下载".into();
            return;
        }
        self.queue = queue;
        self.play(0);
    }
    fn step(&mut self, next: bool) {
        let n = self.queue.len();
        if n > 0 {
            self.play(music::next(self.index, n, next, self.library.mode == 2))
        }
    }
    fn tick(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        if self.take_menu_bar_commands(cx) {
            return;
        }
        #[cfg(windows)]
        if windows_shell::take_quit_request() {
            self.save();
            cx.quit();
            return;
        }
        self.maybe_refresh_linked_folder();
        self.load_current_chapters();
        if self
            .deadline
            .is_some_and(|d| d <= std::time::Instant::now())
        {
            self.sleep = 0;
            self.deadline = None;
            if (self.pending || self.player.loaded()) && !self.player.paused {
                self.player.toggle_with_hold(self.resume_hold.is_some());
                self.save()
            }
            self.notice = "定时已结束".into();
            cx.notify();
        }
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Event::Parts(id, result) => {
                    if id != self.list_id {
                        continue;
                    }
                    match result {
                        Ok(rows) => {
                            self.status = if rows.is_empty() {
                                "没有找到相关音乐".into()
                            } else {
                                String::new()
                            };
                            self.parts = rows;
                        }
                        Err(e) => self.status = e,
                    }
                    cx.notify();
                }
                Event::SearchPage(id, query, page, result) => {
                    if id != self.search_id || query != self.query || page != self.page + 1 {
                        if account::fixture_view().as_deref() == Some("discover") {
                            eprintln!(
                                "fixture discovery stale result ignored: id={id} active={}",
                                self.search_id
                            );
                        }
                        continue;
                    }
                    self.search_loading = false;
                    match result.and_then(|(rows, more)| {
                        let count = merge_search_results(&self.query, &mut self.results, rows)?;
                        Ok((count, more))
                    }) {
                        Ok((count, more)) => {
                            self.page = page;
                            self.more = count > 0 && more;
                            if account::fixture_view().as_deref() == Some("search-cards")
                                && page > 1
                            {
                                eprintln!(
                                    "fixture search appended page={page} rows={}",
                                    self.results.len()
                                );
                            }
                            self.search_status = if self.results.is_empty() {
                                "没有找到相关音乐".into()
                            } else {
                                String::new()
                            };
                        }
                        Err(e) => self.search_status = e,
                    }
                    cx.notify();
                }
                Event::Audio(id, r) if id == self.play_id => {
                    self.pending = false;
                    match r {
                        Ok((mut t, s, factor)) => {
                            #[cfg(not(target_os = "macos"))]
                            let _ = factor;
                            #[cfg(target_os = "macos")]
                            {
                                self.track_attenuation =
                                    if account::fixture_view().as_deref() == Some("loudness") {
                                        Some(0.4)
                                    } else {
                                        factor
                                    };
                                self.apply_loudness();
                            }
                            self.library.apply_track_text(&mut t);
                            let source = &self.queue[self.index];
                            let checkpoint = self.library.resolve_resume_position(source, &t);
                            if !self.explicit_resume {
                                self.resume = if self.library.resume_threshold.enabled() {
                                    checkpoint
                                } else {
                                    0.
                                };
                            }
                            self.checkpoint_track = Some(t.media_key());
                            self.queue[self.index] = t;
                            let hold = self.resume.is_finite() && self.resume > 0.;
                            self.resume_hold = hold.then(std::time::Instant::now);
                            self.player.open(s, hold);
                            #[cfg(target_os = "macos")]
                            if account::fixture_view().as_deref() == Some("loudness") {
                                let master = self.player.volume;
                                assert!(!self.library.loudness_normalization);
                                assert!(
                                    (self.player.fixture_output_volume() - master).abs() < 0.0001
                                );
                                self.library.loudness_normalization = true;
                                self.apply_loudness();
                                assert!(
                                    (self.player.fixture_output_volume() - master * 0.4).abs()
                                        < 0.0001
                                );
                                self.player.volume(master / 2.);
                                assert!(
                                    (self.player.fixture_output_volume() - master * 0.2).abs()
                                        < 0.0001
                                );
                                self.library.loudness_normalization = false;
                                self.apply_loudness();
                                assert!(
                                    (self.player.fixture_output_volume() - master / 2.).abs()
                                        < 0.0001
                                );
                                assert_eq!(self.player.volume, master / 2.);
                                eprintln!(
                                    "fixture loudness actual AVPlayer: off=true attenuation=true master_independent=true restore=true"
                                );
                            }
                            #[cfg(target_os = "macos")]
                            now_playing(&self.queue[self.index]);
                            self.load_captions();
                        }
                        Err(e) => self.error = e,
                    }
                }
                Event::Account(id, u) if id == self.account.generation => self.update_account(u),
                Event::Folder(id, r) if id == self.folder_id => match r {
                    Ok((tracks, more)) => {
                        self.account.more = more;
                        self.account.tracks = tracks;
                        self.status = if self.account.tracks.is_empty() {
                            "本页暂无可播放内容".into()
                        } else {
                            String::new()
                        };
                    }
                    Err(e) => self.status = e,
                },
                Event::FolderImport(generation, folder, title, mode, result) => {
                    if generation != self.account.generation {
                        continue;
                    }
                    let Some(progress) = self.account.import_progress.as_mut() else {
                        continue;
                    };
                    progress.completed += 1;
                    let mut should_save = false;
                    match result {
                        Ok(tracks) => {
                            if matches!(
                                mode,
                                controls::FolderMode::Copy | controls::FolderMode::Link
                            ) {
                                self.account.import_selection.remove(&folder);
                            }
                            if mode != controls::FolderMode::Copy {
                                if let Some(uid) = self.account.uid
                                    && self.library.apply_linked_favorite(
                                        uid,
                                        folder,
                                        &title,
                                        tracks,
                                        mode == controls::FolderMode::Link,
                                    )
                                {
                                    progress.imported += 1;
                                    should_save = true;
                                }
                            } else if let Some((_name, _count)) =
                                self.library.import_playlist(&title, tracks)
                            {
                                progress.imported += 1;
                                should_save = true;
                            } else {
                                progress.empty += 1;
                            }
                        }
                        Err(err) => {
                            if matches!(
                                mode,
                                controls::FolderMode::Copy | controls::FolderMode::Link
                            ) {
                                self.account.import_selection.insert(folder);
                            }
                            progress.failures.push(format!("「{title}」：{err}"));
                        }
                    }
                    if progress.completed == progress.total {
                        self.folder_import = None;
                        if matches!(
                            mode,
                            controls::FolderMode::AutoRefresh | controls::FolderMode::Refresh
                        ) && let Some(uid) = self.account.uid
                        {
                            self.linked_refresh.finished(
                                uid,
                                progress.failures.is_empty(),
                                account::wall_seconds(),
                            );
                        }
                        if mode == controls::FolderMode::AutoRefresh {
                            if self.tab == 6
                                && self
                                    .library
                                    .linked_favorites
                                    .get(&self.playlist)
                                    .is_some_and(|link| link.folder == folder)
                            {
                                self.notice = progress.failures.first().map_or_else(
                                    || "已从 B 站同步收藏夹".into(),
                                    |e| format!("自动同步失败，已保留现有曲目：{e}"),
                                );
                            }
                        } else if self.tab != 5 || self.account.selected.is_some() {
                            self.notice = progress.label();
                        }
                    }
                    if should_save {
                        self.save();
                    }
                }
                Event::DownloadResolved(track, directory) => {
                    if let Some((active, bytes, total)) = &mut self.downloading {
                        let old = active.clone();
                        *active = track.clone();
                        if !old.same(&track) {
                            self.library.download_locations.remove(&old.media_key());
                            if let Some(quality) =
                                self.library.download_selections.remove(&old.media_key())
                            {
                                self.library
                                    .download_selections
                                    .insert(track.media_key(), quality);
                            }
                        }
                        self.library
                            .download_locations
                            .insert(track.media_key(), directory);
                        if let Some((position, length)) =
                            resumable::partial_progress(&self.library.audio_path(&track))
                        {
                            *bytes = position;
                            *total = Some(length);
                        }
                        self.library
                            .suspended_downloads
                            .retain(|t| !t.same(&track) && !t.same(&old));
                        self.library.suspended_downloads.push(track);
                        self.save();
                    }
                }
                Event::DownloadProgress(bytes, total) => {
                    if let Some((_, n, expected)) = &mut self.downloading {
                        *n = bytes;
                        *expected = total;
                    }
                }
                Event::Download(r, directory) => {
                    use resumable::TransferError::*;
                    let previous = self.downloading.take().map(|(track, _, _)| track);
                    self.download_cancel = None;
                    self.notice = match r {
                        Ok(track) => {
                            self.library.download_selections.remove(&track.media_key());
                            self.library.suspended_downloads.retain(|t| {
                                !t.same(&track) && previous.as_ref().is_none_or(|old| !t.same(old))
                            });
                            self.library.downloads.retain(|t| !t.same(&track));
                            self.library.downloads.insert(0, track);
                            "已保存到离线音乐".into()
                        }
                        Err(failed) => {
                            let (track, error) = *failed;
                            self.library.suspended_downloads.retain(|t| {
                                !t.same(&track) && previous.as_ref().is_none_or(|old| !t.same(old))
                            });
                            match error {
                                Paused => {
                                    self.library
                                        .download_locations
                                        .entry(track.media_key())
                                        .or_insert(directory);
                                    self.library.suspended_downloads.push(track);
                                    "已暂停；有可用断点时将继续".into()
                                }
                                Cancelled => {
                                    self.library.download_locations.remove(&track.media_key());
                                    self.library.download_selections.remove(&track.media_key());
                                    "已取消下载并清理断点".into()
                                }
                                Failed(message) => {
                                    if resumable::partial_progress(&self.library.audio_path(&track))
                                        .is_some()
                                    {
                                        self.library.suspended_downloads.push(track);
                                        format!("{message}；已保留可续传的断点")
                                    } else {
                                        self.failed_downloads.insert(0, (track, message.clone()));
                                        message
                                    }
                                }
                            }
                        }
                    };
                    self.save();
                    self.start_next_download();
                }
                Event::DownloadDiscard(track, result) => {
                    self.discarding_downloads.remove(&track.media_key());
                    match result {
                        Ok(()) => {
                            self.library.suspended_downloads.retain(|t| !t.same(&track));
                            self.library.download_locations.remove(&track.media_key());
                            self.library.download_selections.remove(&track.media_key());
                            self.notice = "已丢弃下载断点".into();
                            self.save();
                        }
                        Err(resumable::TransferError::Failed(e)) => self.notice = e,
                        _ => {}
                    }
                }
                Event::ExportComplete(id, outcome) => {
                    self.export_busy = false;
                    if self.export_form.as_ref().is_some_and(|form| form.id == id) {
                        match outcome {
                            Ok(r) => {
                                self.export_form = None;
                                self.notice = format!(
                                    "导出完成：{} 首 · 已存在 {} 首 · 文件缺失 {} 首 · 失败 {} 首",
                                    r.copied, r.skipped, r.missing, r.failed
                                );
                            }
                            Err(e) => {
                                if let Some(form) = self.export_form.as_mut() {
                                    form.feedback = e;
                                }
                            }
                        }
                    }
                }
                Event::Intro(id, body) => {
                    if let Some(intro) = self.song_intro.as_mut().filter(|intro| intro.id == id) {
                        intro.body = body;
                    }
                }
                Event::CaptionChoices(id, revision, result)
                    if self.caption_request_matches(id, revision) =>
                {
                    match result {
                        Ok(choices) => {
                            self.caption_choices = choices;
                            if let Some(version) = self
                                .caption_choices
                                .iter()
                                .enumerate()
                                .min_by_key(|(_, x)| (x.ai, x.language_key != "zh"))
                                .map(|(i, _)| i)
                            {
                                self.select_caption_version(version, false);
                            } else {
                                self.caption_msg = "此分 P 没有可选的 B 站字幕".into();
                                self.caption_ui = lyrics::CaptionUi::Unavailable;
                            }
                        }
                        Err(e) => {
                            self.caption_msg = format!("字幕列表读取失败：{e}");
                            self.caption_ui = lyrics::CaptionUi::Error;
                        }
                    }
                }
                Event::Captions(id, revision, version, explicit, result)
                    if self.caption_request_matches(id, revision) =>
                {
                    match result {
                        Ok(lines) if !lines.is_empty() => {
                            self.lines = lines;
                            self.caption_selected = Some(version);
                            if explicit {
                                self.lyrics_online = true;
                            }
                            self.caption_msg.clear();
                            self.caption_ui = lyrics::CaptionUi::Ready;
                        }
                        Ok(_) => {
                            self.caption_msg = "此版本没有可用字幕；已保留现有歌词".into();
                            self.caption_ui = lyrics::CaptionUi::EmptyVersion;
                        }
                        Err(e) => {
                            self.caption_msg = format!("字幕读取失败：{e}");
                            self.caption_ui = lyrics::CaptionUi::Error;
                        }
                    }
                }
                Event::Chapters(play, key, result) => {
                    self.apply_current_chapters(play, key, result)
                }
                Event::PlayerComments(id, result) => self.apply_player_comments(id, result),
                Event::PlayerReplies(play, id, root, result) => {
                    self.apply_player_replies(play, id, root, result)
                }
                Event::PlayerCreator(id, result) => self.apply_player_creator(id, result),
                Event::DetailArt(url, art) => {
                    self.detail_cover_loading.remove(&url);
                    if self.detail_covers.len() >= 24 {
                        self.detail_covers.clear();
                    }
                    self.detail_covers.insert(url, art);
                }
                Event::Art(url, img) => {
                    self.loading.remove(&url);
                    if let Some(art) = img {
                        if self.covers.len() >= 120 {
                            self.covers.clear();
                            self.cover_washes.clear();
                            self.cover_ratios.clear();
                        }
                        if let Some(wash) = art.wash {
                            self.cover_washes.insert(url.clone(), wash);
                        }
                        self.cover_ratios.insert(url.clone(), art.ratio);
                        self.covers.insert(url, art.image);
                    } else {
                        self.loading.insert(url);
                    }
                }
                _ => continue,
            }
            cx.notify();
        }
        #[cfg(target_os = "macos")]
        let command = unsafe { bm_remote() };
        #[cfg(target_os = "macos")]
        match command {
            4 | 5 => {
                self.step(command == 4);
                cx.notify();
            }
            1..=3 if command == 3 || (command == 1) == self.player.paused => {
                self.player.toggle_with_hold(self.resume_hold.is_some());
                self.save();
                cx.notify();
            }
            _ => {}
        }
        let engine_state = self.player.poll();
        if self.diagnostic_engine != engine_state {
            self.diagnostic_engine = engine_state;
            if self.diagnostic_open {
                cx.notify();
            }
        }
        if engine_state == 1 && account::fixture_view().as_deref() == Some("diagnostics") {
            static DIAGNOSTIC_SMOKE: std::sync::Once = std::sync::Once::new();
            DIAGNOSTIC_SMOKE.call_once(|| {
                eprintln!(
                    "fixture diagnostics {}",
                    self.diagnostic_report().replace('\n', "")
                )
            });
        }
        if account::fixture_view().as_deref() == Some("chapters")
            && self.player.duration > 8.
            && self.visible_chapters().len() == 2
        {
            if !self.chapters.open && self.player.seconds < 2. {
                self.chapters.open = true;
                self.player.toggle_with_hold(false);
                let before = (
                    self.queue.len(),
                    self.index,
                    self.play_id,
                    self.player.paused,
                );
                self.jump_to_chapter(1);
                assert_eq!(
                    before,
                    (
                        self.queue.len(),
                        self.index,
                        self.play_id,
                        self.player.paused
                    )
                );
                assert_eq!(self.player.seconds, 7.234);
            } else if self.chapters.open && (self.player.seconds - 7.234).abs() < 0.08 {
                static CONFIRMED: std::sync::Once = std::sync::Once::new();
                CONFIRMED.call_once(|| {
                    eprintln!(
                        "fixture chapter engine seek={:.3}; queue and paused state unchanged",
                        self.player.seconds
                    )
                });
            }
        }

        if let Some(held_at) = self.resume_hold
            && engine_state != -1
            && (self.player.duration > 0. || held_at.elapsed() >= Duration::from_secs(5))
        {
            let position = if self.explicit_resume {
                self.resume.min(self.player.duration)
            } else {
                self.library
                    .resume_threshold
                    .position(self.resume, self.player.duration)
            };
            if position > 0. && self.player.duration > 0. {
                self.player.seek(position / self.player.duration);
                self.player.seconds = position;
            }
            self.resume = 0.;
            self.explicit_resume = false;
            self.resume_hold = None;
            self.player.release_start_hold();
            cx.notify();
        }
        match engine_state {
            1 => {
                if self.player.started && (self.player.seconds - self.last_saved).abs() >= 5. {
                    self.save()
                }
                if !self.player.started {
                    self.player.started = true;
                    let t = self.queue[self.index].clone();
                    self.library.recent.retain(|x| !x.same(&t));
                    self.library.recent.insert(0, t);
                    self.library.recent.truncate(100);
                    self.save()
                }
                cx.notify();
            }
            2 => {
                if let Some(key) = self.checkpoint_track.take() {
                    self.library.checkpoint(key, 0., 0.);
                }
                if self.stop_after_current {
                    self.stop_after_current = false;
                    self.player.stop();
                    self.queue.clear();
                    self.index = 0;
                    self.lines.clear();
                    self.caption_msg.clear();
                    self.resume = 0.;
                    self.save();
                } else if self.library.mode == 1 {
                    self.play_at(self.index, 0.)
                } else if self.library.mode == 3 && self.index + 1 >= self.queue.len() {
                    let end = self.player.duration;
                    self.player.stop();
                    self.resume = end;
                    self.save();
                } else {
                    self.step(true)
                }
                cx.notify();
            }
            -1 => {
                if !self.retry {
                    let paused = self.player.paused;
                    let pos = self.player.seconds.max(self.resume);
                    if self.resume_hold.is_some() && !self.explicit_resume {
                        self.play(self.index);
                    } else {
                        self.play_at(self.index, pos);
                    }
                    self.retry = true;
                    self.player.paused = paused;
                    cx.notify();
                    return;
                }
                self.resume_hold = None;
                self.player.stop();
                self.error = "播放失败，请重试或切换曲目".into();
                cx.notify();
            }
            _ => {}
        }
        self.update_lyric_panel(cx);
        #[cfg(target_os = "macos")]
        {
            self.update_mini_player(cx);
            self.update_menu_bar();
        }
    }
    fn cover(&mut self, url: &str, side: f32) -> Div {
        self.cover_frame(url, side, side, ObjectFit::Cover)
    }
    fn cover_frame(&mut self, url: &str, width: f32, height: f32, fit: ObjectFit) -> Div {
        let d = div()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .rounded_md()
            .overflow_hidden()
            .bg(rgb(PALE))
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(BLUE));
        if let Some(im) = self.covers.get(url) {
            return d.child(img(im.clone()).size_full().object_fit(fit));
        }
        if !url.is_empty() && self.loading.insert(url.to_owned()) {
            let (tx, client, url) = (self.tx.clone(), self.client.clone(), url.to_owned());
            self.runtime.spawn(async move {
                let src = if url.starts_with("//") {
                    format!("https:{url}")
                } else {
                    url.replace("http://", "https://")
                };
                let im = async {
                    let host = reqwest::Url::parse(&src).ok()?;
                    if !host.host_str()?.ends_with(".hdslb.com") {
                        return None;
                    }
                    let bytes = client
                        .get(format!("{src}@160w.webp"))
                        .header("Referer", "https://www.bilibili.com/")
                        .send()
                        .await
                        .ok()?
                        .error_for_status()
                        .ok()?
                        .bytes()
                        .await
                        .ok()?;
                    let bytes = bytes.to_vec();
                    tokio::task::spawn_blocking(move || {
                        playback_detail::ImmersiveArt::decode(bytes)
                    })
                    .await
                    .ok()?
                }
                .await;
                let _ = tx.send(Event::Art(url, im));
            });
        }
        d.child(img(self.illustration.clone()).size_full().object_fit(fit))
    }
}
fn row() -> Div {
    div().flex().items_center().gap_3()
}
fn col() -> Div {
    div().flex().flex_col()
}
fn label(s: impl Into<SharedString>) -> Div {
    div()
        .text_color(rgb(MUTE))
        .text_size(px(12.))
        .truncate()
        .child(s.into())
}
fn button(id: impl Into<ElementId>, s: impl Into<SharedString>) -> Stateful<Div> {
    row()
        .id(id)
        .flex_none()
        .justify_center()
        .rounded_md()
        .px_3()
        .h(px(34.))
        .cursor_pointer()
        .hover(|d| d.bg(rgba(0x7892a526)))
        .child(s.into())
}
fn time(t: u64) -> String {
    if t >= 3600 {
        return format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60);
    }
    format!("{}:{:02}", t / 60, t % 60)
}
actions!(
    music_app,
    [
        Quit,
        Submit,
        Find,
        Escape,
        MediaToggle,
        ToggleFloatingLyrics,
        NextTrack,
        PrevTrack,
        MenuUp,
        MenuDown,
        MenuEnter
    ]
);
mod desktop;
mod diagnostics;
mod shortcuts;
#[cfg(windows)]
mod windows_mini;
fn main() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let handle = runtime.handle().clone();
    let application = Application::new().with_assets(icons::Icons);
    #[cfg(target_os = "macos")]
    application.on_reopen(|_| mini_player::reopen_main_window());
    application.run(move |cx| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let fixture = account::fixture_view();
        let (width, height) = if fixture.as_deref() == Some("immersive") && std::env::var_os("BM_IMMERSIVE_SMALL").is_some() {
            (1140., 666.)
        } else {
            (1280., 824.)
        };
        let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
        let main_window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                #[cfg(target_os = "macos")]
                titlebar: Some(TitlebarOptions {
                    title: Some("BiliMusic".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                window_min_size: Some(size(px(860.), px(560.))),
                ..Default::default()
            },
            move |w, cx| {
                w.set_window_title("BiliMusic");
                let input = input::create(cx);

                cx.new(move |cx| {
                    let (tx, rx) = mpsc::channel();
                    cx.spawn(async move |this, cx| {
                        loop {
                            Timer::after(Duration::from_millis(160)).await;
                            if this.update(cx, |m: &mut Music, cx| m.tick(cx)).is_err() {
                                break;
                            }
                        }
                    })
                    .detach();
                    let mut player = player::Player::default();
                    let mut library = Library::load().expect("音乐库读取失败，已保留原文件");
                    library.prepare_playback_checkpoints();
                    library.shortcuts.validate();
                    library.shortcuts.install(cx);
                    let entity = cx.entity().downgrade();
                    cx.intercept_keystrokes(move |event, _, cx| {
                        let consumed = entity
                            .update(cx, |app, cx| app.record_shortcut(&event.keystroke, cx))
                            .unwrap_or(false);
                        if consumed {
                            cx.stop_propagation();
                        }
                    })
                    .detach();
                    library.mode %= 4;
                    library.speed %= controls::SPEED.len();
                    player.speed(controls::SPEED[library.speed]);
                    library.quality %= 4;
                    player.volume(library.volume.unwrap_or(0.65));
                    cx.observe_window_appearance(w, |app: &mut Music, w, cx| {
                        app.system_light = matches!(
                            w.appearance(),
                            WindowAppearance::Light | WindowAppearance::VibrantLight
                        );
                        if app.library.follow_system_theme {
                            cx.notify();
                        }
                    })
                    .detach();
                    let mut app = Music {
                        focus: cx.focus_handle(),
                        drag: None,
                        pages: vec![],
                        menu: None,
                        song_intro: None,
                        intro_generation: 0,
                        drawer: false,
                        detail_download: None,
                        detail_download_quality: 0,
                        player_comments: None,
                        player_comments_id: 0,
                        player_metadata: None,
                        chapters: Default::default(),
                        player_creator: None,
                        clear_queue_prompt: false,
                        stop_after_current: false,
                        system_light: matches!(
                            w.appearance(),
                            WindowAppearance::Light | WindowAppearance::VibrantLight
                        ),
                        settings_expanded: [false; 8],
                        #[cfg(windows)]
                        windows_mini: Default::default(),
                        diagnostic_open: false,
                        diagnostic_copied: false,
                        diagnostic_engine: 0,
                        shortcut_recording: None,
                        shortcut_feedback: String::new(),
                        #[cfg(target_os = "macos")]
                        track_attenuation: None,
                        #[cfg(target_os = "macos")]
                        floating_color_edit: None,
                        #[cfg(target_os = "macos")]
                        floating_color_error: String::new(),
                        old_volume: 0.65,
                        illustration: Arc::new(Image::from_bytes(
                            ImageFormat::Svg,
                            include_bytes!("../assets/cover.svg").to_vec(),
                        )),
                        captions: false,
                        lyrics_online: false,
                        lyrics_panel: None,
                        lyric_source_note: String::new(),
                        lyric_edit: None,
                        lyric_panel_open: false,
                        #[cfg(target_os = "macos")]
                        mini_state: Default::default(),
                        lyric_panel_locked: false,
                        #[cfg(target_os = "macos")]
                        lyric_blur_cache: lyrics::BlurCache::default(),
                        #[cfg(target_os = "macos")]
                        lyric_panel_diagnostics: std::env::var_os("BM_ISOLATED_FIXTURE")
                            .is_some()
                            .then_some(-1),
                        lines: vec![],
                        caption_msg: String::new(),
                        caption_ui: Default::default(),
                        caption_revision: 0,
                        caption_choices: vec![],
                        caption_selected: None,
                        sleep: 0,
                        deadline: None,
                        input,
                        api: Arc::new(BilibiliProvider::new().unwrap()),
                        runtime: handle,
                        tx,
                        rx,
                        tab: 8,
                        results: vec![],
                        parts: vec![],
                        queue: library.queue.clone(),
                        index: library.index.min(library.queue.len().saturating_sub(1)),
                        resume: library
                            .queue
                            .get(library.index.min(library.queue.len().saturating_sub(1)))
                            .map_or(0., |track| {
                                library
                                    .resume_threshold
                                    .position(library.saved_position(track), track.seconds as f64)
                            }),
                        explicit_resume: false,
                        resume_hold: None,
                        checkpoint_track: None,
                        launch_after_account: false,
                        last_saved: 0.,
                        library,
                        player,
                        pending: false,
                        list_id: 0,
                        search_id: 0,
                        search_status: String::new(),
                        search_loading: false,
                        play_id: 0,
                        status: String::new(),
                        error: String::new(),
                        query: String::new(),
                        covers: HashMap::new(),
                        cover_ratios: HashMap::new(),
                        detail_covers: HashMap::new(),
                        detail_cover_loading: HashSet::new(),
                        cover_washes: HashMap::new(),
                        loading: HashSet::new(),
                        client: reqwest::Client::builder()
                            .timeout(Duration::from_secs(10))
                            .build()
                            .unwrap(),
                        account: Default::default(),
                        show_account_on_start: false,
                        page: 0,
                        more: false,
                        folder_id: 0,
                        folder_import: None,
                        linked_refresh: Default::default(),
                        playlist: String::new(),
                        adding: None,
                        playlist_rename: None,
                        playlist_rename_error: String::new(),
                        playlist_remove: None,
                        name: input::field(cx, "输入新歌单名称"),
                        notice: String::new(),
                        downloading: None,
                        download_cancel: None,
                        download_queue: Default::default(),
                        offline_mode: Default::default(),
                        offline_group: None,
                        offline_rows: vec![],
                        library_filter: input::field(cx, "搜索此列表"),
                        library_filter_open: false,
                        library_query: String::new(),
                        library_sort: 0,
                        library_filtered: vec![],
                        library_selecting: false,
                        library_selected: HashSet::new(),
                        export_busy: false,
                        export_form: None,
                        export_generation: 0,
                        failed_downloads: vec![],
                        discarding_downloads: HashSet::new(),
                        remove_download: None,
                        retry: false,
                    };
                    cx.observe(&app.input, |app, input, cx| {
                        if input.read(cx).content.trim().is_empty() {
                            app.clear_discovery_results();
                        }
                        cx.notify();
                    }).detach();
                    cx.observe(&app.library_filter, |app, input, cx| {
                        if app.library_filter_open {
                            app.library_query = input.read(cx).content.trim().to_lowercase();
                            app.library_selected.clear();
                            app.apply_library_filter();
                            cx.notify();
                        }
                    }).detach();
                    w.focus(&app.focus);
                    if let Some(view) = account::fixture_view() {
                        match view.as_str() {
                            "shortcuts" => {
                                app.fixture_settings();
                                app.shortcut_recording = Some(3);
                                let entity = cx.entity().downgrade();
                                w.on_next_frame(move |w, cx| {
                                    let record = Keystroke::parse("ctrl-alt-j").unwrap();
                                    w.dispatch_keystroke(record.clone(), cx);
                                    entity.update(cx, |app, _| {
                                        assert!(app.shortcut_recording.is_none());
                                        assert_eq!(app.shortcut_feedback, "已更新「搜索音乐」");
                                    }).unwrap();
                                    w.on_next_frame(move |w, cx| {
                                        w.dispatch_keystroke(Keystroke::parse("cmd-f").unwrap(), cx);
                                        entity.update(cx, |app, _| assert_eq!(app.tab, 9)).unwrap();
                                        w.dispatch_keystroke(record, cx);
                                        entity.update(cx, |app, _| assert_eq!(app.tab, 0)).unwrap();
                                        eprintln!("fixture shortcuts recording=true old_removed=true new_dispatch=true");
                                    });
                                });
                            }
                            "settings" => app.fixture_settings(),
                            "list-divider" => app.fixture_list_divider(cx),
                            "diagnostics" => {
                                app.fixture_settings();
                                app.diagnostic_open = true;
                                app.play(app.index);
                            }

                            "loudness" => {
                                app.fixture_settings();
                                app.play(app.index);
                            }

                            "resume" => {
                                app.fixture_settings();
                                app.launch_after_account = true;
                                app.maybe_start_on_launch();
                            }
                            "linked-auto" => {
                                if let Ok(uid) = std::env::var("BM_LINKED_UID")
                                    && let Ok(uid) = uid.parse()
                                {
                                    app.account.uid = Some(uid);
                                    app.account.name = "合成账号".into();
                                }
                                app.go(6);
                                app.playlist = "合成关联".into();
                            }
                            "discover" => app.go(0),
                            "search-cards" => app.submit_discovery("mako", cx),
                            "offline-audit" => {
                                app.go(7);
                                app.set_offline_mode(download_library::Mode::All, None);
                                app.library_filter_open = true;
                                app.library_query = "验收".into();
                                app.apply_library_filter();
                                assert_eq!(app.list().len(), 2);
                            },
                            "home-art" => { app.fixture_immersive(); app.go(8); },
                            "favorites" => {
                                app.account.name = "演示账号".into();
                                app.account.uid = Some(1);
                                app.account.folders = [
                                    "默认收藏夹",
                                    "日常循环",
                                    "现场演出",
                                    "音乐",
                                    "待听",
                                    "独立乐队",
                                    "电影配乐",
                                    "数码",
                                ]
                                .into_iter()
                                .enumerate()
                                .map(|(i, name)| bili_music::bili::FavoriteFolder {
                                    id: i as i64 + 1,
                                    title: name.into(),
                                    media_count: 3 + i as i64 * 2,
                                })
                                .collect();
                                app.account.import_selection.insert(2);
                                app.open_account();
                            }
                            "lyrics" => app.fixture_lyrics(cx),
                            "immersive" => {
                                app.fixture_immersive();
                                #[cfg(target_os = "macos")]
                                w.on_next_frame(|w, _| mini_player::report_immersive_fixture_window(w));
                            }

                            "chapters" => {
                                app.go(desktop::DETAIL);
                                app.play(app.index);
                            }

                            #[cfg(target_os = "macos")]
                            "mini-player" => {
                                app.play(app.index);
                            }
                            #[cfg(target_os = "macos")]
                            "floating-entry" => app.fixture_floating_entry(cx),
                            _ => {}
                        }
                    } else if std::env::args().any(|arg| arg == "--show-account") {
                        app.go(5);
                        app.show_account_on_start = true;
                        app.login(true);
                    } else if std::env::args().any(|arg| arg == "--login") {
                        app.open_account()
                    } else if !std::env::args().any(|arg| arg == "--guest") {
                        app.launch_after_account = app.library.play_on_launch
                            && !app.queue.is_empty()
                            && !std::env::args().any(|arg| arg == "--no-launch-playback");
                        app.login(true);
                    }
                    #[cfg(any(target_os = "macos", windows))]
                    if account::fixture_view().is_none()
                        && (app.library.floating_lyrics_enabled
                            || std::env::args().any(|arg| arg == "--show-floating-lyrics"))
                    {
                        app.set_floating_lyrics(true, cx);
                    }
                    #[cfg(target_os = "macos")]
                    if account::fixture_view().is_none()
                        && std::env::args().any(|arg| arg == "--show-mini-player")
                        && !app.queue.is_empty()
                    {
                        app.go(desktop::DETAIL);
                    }
                    app
                })
            },
        )
        .unwrap();
        #[cfg(target_os = "macos")]
        main_window.update(cx, |_, window, model_cx| {
            mini_player::register_main_window(window);
            let fixture = account::fixture_view();
            if fixture.as_deref() == Some("system-icons") {
                window.on_next_frame(|_, _| mini_player::check_system_icons_fixture());
            }
            if fixture.as_deref() == Some("titlebar") {
                window.on_next_frame(|window, _| mini_player::report_titlebar_fixture(window));
            }
            if fixture.as_deref() == Some("mini-player")
                || fixture.is_none() && std::env::args().any(|arg| arg == "--show-mini-player")
            {
                let entity = model_cx.entity().downgrade();
                window.on_next_frame(move |_, cx| {
                    let _ = entity.update(cx, |model, cx| model.toggle_mini_player(cx));
                });
            }
        }).expect("register main window");
        #[cfg(not(target_os = "macos"))]
        let _ = main_window;
        if account::fixture_view().is_none() {
            cx.activate(true);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{Library, Track, time};
    #[test]
    fn library_filter_and_sort_do_not_change_the_original_list() {
        let row = |bv: &str, title: &str, artist: &str| Track {
            bv: bv.into(),
            cid: 1,
            title: title.into(),
            artist: artist.into(),
            cover: String::new(),
            seconds: 0,
            collection: None,
        };
        let source = vec![
            row("BvA", "Z", "Mako"),
            row("BvB", "A", "mako"),
            row("BvC", "Other", "UP"),
        ];
        let filtered = super::library_rows_for_view(&source, "mako", 1);
        assert_eq!(
            filtered.iter().map(|t| t.bv.as_str()).collect::<Vec<_>>(),
            ["BvB", "BvA"]
        );
        assert_eq!(source[0].bv, "BvA");
        assert_eq!(super::library_rows_for_view(&source, "bvc", 0).len(), 1);
        assert!(super::library_rows_for_view(&source, "no results", 0).is_empty());
    }

    #[test]
    fn discovery_appends_matches_deduplicates_and_preserves_list_on_unrelated_page() {
        let row = |id: &str, title: &str, artist: &str| Track {
            bv: id.into(),
            cid: 0,
            title: title.into(),
            artist: artist.into(),
            cover: String::new(),
            seconds: 1,
            collection: None,
        };
        let mut current = vec![];
        let first: Vec<_> = (0..6)
            .map(|i| row(&format!("first{i}"), "Mako 音乐", "UP"))
            .collect();
        assert_eq!(
            super::merge_search_results("mako", &mut current, first).unwrap(),
            6
        );
        let wrong = vec![row("x", "GPT", "UP"), row("y", "Rust", "UP")];
        assert!(super::merge_search_results("mako", &mut current, wrong).is_err());
        assert_eq!(current.len(), 6);
        let second = vec![
            row("first0", "Mako 重复", "UP"),
            row("new", "小麦爱Mako", "UP"),
        ];
        assert_eq!(
            super::merge_search_results("mako", &mut current, second).unwrap(),
            1
        );
        assert_eq!(current.first().unwrap().bv, "first0");
        assert_eq!(current.last().unwrap().bv, "new");
    }

    #[tokio::test]
    #[ignore = "checks the actual provider for public mako page fixtures"]
    async fn live_discovery_keeps_first_page_and_adds_exact_query_page_two() {
        let api = super::BilibiliProvider::new().unwrap();
        let mut rows = Vec::new();
        let first = super::music::search(&api, "mako", 1).await.unwrap().0;
        assert!(!first.is_empty());
        super::merge_search_results("mako", &mut rows, first).unwrap();
        let previous = rows.iter().map(|row| row.bv.clone()).collect::<Vec<_>>();
        let page_two = super::music::search(&api, "mako", 2).await.unwrap().0;
        assert!(page_two.iter().any(|row| {
            format!("{} {}", row.title, row.artist)
                .to_ascii_lowercase()
                .contains("mako")
        }));
        let added = super::merge_search_results("mako", &mut rows, page_two).unwrap();
        assert!(added > 0);
        assert!(
            rows.iter()
                .take(previous.len())
                .map(|row| &row.bv)
                .eq(previous.iter())
        );
        println!(
            "mako: {} original rows, {} appended, first page preserved",
            previous.len(),
            added
        );
    }

    #[test]
    fn duration_formats() {
        assert_eq!(time(0), "0:00");
        assert_eq!(time(3599), "59:59");
        assert_eq!(time(3601), "1:00:01");
    }
    #[test]
    fn theme_keeps_old_preferences_and_follows_system_only_when_selected() {
        let mut library: Library = serde_json::from_str(r#"{"light":true}"#).unwrap();
        assert!(library.is_light(false));
        library.follow_system_theme = true;
        assert!(!library.is_light(false));
        assert!(library.is_light(true));
        let saved: Library =
            serde_json::from_slice(&serde_json::to_vec(&library).unwrap()).unwrap();
        assert!(saved.follow_system_theme);
        assert!(saved.light);
    }
    #[test]
    fn playlist_rename_preserves_song_order_and_rejects_duplicate() {
        let mut library = Library::default();
        let track = |cid| Track {
            bv: "test".into(),
            cid,
            title: String::new(),
            artist: String::new(),
            cover: String::new(),
            seconds: 0,
            collection: None,
        };
        library
            .playlists
            .insert("旧名".into(), vec![track(2), track(1)]);
        library.playlists.insert("已有".into(), vec![track(3)]);
        assert!(library.rename_playlist("旧名", "  已有 ").is_err());
        assert_eq!(library.rename_playlist("旧名", "  新名 ").unwrap(), "新名");
        assert!(!library.playlists.contains_key("旧名"));
        assert_eq!(
            library.playlists["新名"]
                .iter()
                .map(|t| t.cid)
                .collect::<Vec<_>>(),
            [2, 1]
        );
        assert_eq!(library.playlists["已有"][0].cid, 3);
    }
    #[test]
    fn favorite_import_preserves_order_and_existing_playlist() {
        let mut library = Library::default();
        let track = |cid| Track {
            bv: "fixture".into(),
            cid,
            title: String::new(),
            artist: String::new(),
            cover: String::new(),
            seconds: 0,
            collection: None,
        };
        library.playlists.insert("收藏".into(), vec![track(3)]);
        assert_eq!(
            library.import_playlist(" 收藏 ", vec![track(2), track(2), track(1)]),
            Some(("收藏 (2)".into(), 2))
        );
        assert_eq!(
            library.playlists["收藏 (2)"]
                .iter()
                .map(|t| t.cid)
                .collect::<Vec<_>>(),
            [2, 1]
        );
        assert_eq!(library.playlists["收藏"][0].cid, 3);
        assert_eq!(library.import_playlist("空歌单", vec![]), None);
        assert!(!library.playlists.contains_key("空歌单"));
    }
    #[test]
    fn adjacent_queue_move_tracks_current_song() {
        use super::controls::moved_index;
        assert_eq!(moved_index(2, 2, 1), 1);
        assert_eq!(moved_index(1, 2, 1), 2);
        assert_eq!(moved_index(0, 2, 1), 0);
    }
    #[test]
    fn reverse_queue_keeps_the_same_current_entry() {
        let mut items = [10, 20, 30, 40];
        let i = super::controls::reverse_preserving_index(&mut items, 1);
        assert_eq!(i, 2);
        assert_eq!(items[i], 20);
    }
    #[test]
    fn saved_parts_keep_identity() {
        let a = Track {
            bv: "BV1sX8A6bEPr".into(),
            cid: 1,
            title: "曲目".into(),
            artist: String::new(),
            cover: String::new(),
            seconds: 110,
            collection: None,
        };
        let b = Track {
            cid: 2,
            ..a.clone()
        };
        let lib = Library {
            likes: vec![a.clone(), b.clone()],
            recent: vec![b.clone()],
            ..Default::default()
        };
        let saved: Library = serde_json::from_slice(&serde_json::to_vec(&lib).unwrap()).unwrap();
        assert!(saved.likes[0].same(&a));
        assert!(!saved.likes[0].same(&b));
        assert!(saved.recent[0].same(&b));
    }
}
#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn bm_metadata(title: *const std::ffi::c_char, artist: *const std::ffi::c_char);
    fn bm_remote() -> i32;
}
#[cfg(target_os = "macos")]
fn now_playing(t: &Track) {
    if let (Ok(title), Ok(artist)) = (
        std::ffi::CString::new(t.title.as_str()),
        std::ffi::CString::new(t.artist.as_str()),
    ) {
        unsafe { bm_metadata(title.as_ptr(), artist.as_ptr()) }
    }
}
