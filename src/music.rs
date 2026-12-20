use crate::stream;
use bili_music::bili::BilibiliProvider;
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Track {
    pub bv: String,
    pub cid: i64,
    pub title: String,
    pub artist: String,
    pub cover: String,
    pub seconds: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection: Option<Collection>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Collection {
    pub id: i64,
    pub uploader: i64,
    pub title: String,
}
impl Track {
    pub fn media_key(&self) -> String {
        format!("{}:{}", self.bv, self.cid)
    }
    pub fn same(&self, t: &Self) -> bool {
        self.bv == t.bv && self.cid == t.cid
    }
}

pub fn append_unique_tracks(
    tracks: &mut Vec<Track>,
    added: impl IntoIterator<Item = Track>,
) -> usize {
    let mut keys: std::collections::HashSet<_> = tracks.iter().map(Track::media_key).collect();
    let old_count = tracks.len();
    tracks.extend(
        added
            .into_iter()
            .filter(|track| keys.insert(track.media_key())),
    );
    tracks.len() - old_count
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrackText {
    pub title: String,
    pub artist: String,
}
impl TrackText {
    pub fn apply(&self, track: &mut Track) {
        track.title.clone_from(&self.title);
        track.artist.clone_from(&self.artist);
    }
}

const RESUME_CHECKPOINTS: usize = 512;
pub const RESUME_STEPS: usize = 61;

#[derive(Clone, Serialize, Deserialize)]
pub struct PlaybackCheckpoint {
    media: String,
    seconds: f64,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ResumeThreshold(Option<u32>);
impl Default for ResumeThreshold {
    fn default() -> Self {
        Self(Some(0))
    }
}
impl ResumeThreshold {
    pub fn step(self) -> usize {
        match self.0 {
            None => 0,
            Some(0) => RESUME_STEPS,
            Some(seconds) => {
                RESUME_STEPS - ((seconds.saturating_add(30) / 60) as usize).clamp(1, 60)
            }
        }
    }
    pub fn from_step(step: usize) -> Self {
        let step = step.min(RESUME_STEPS);
        Self((step != 0).then_some(((RESUME_STEPS - step) * 60) as u32))
    }
    pub fn label(self) -> String {
        match Self::from_step(self.step()).0 {
            None => "关闭".into(),
            Some(0) => "全部续播".into(),
            Some(seconds) => format!("≥ {} 分钟", seconds / 60),
        }
    }
    pub fn description(self) -> String {
        match Self::from_step(self.step()).0 {
            None => "单个视频每次从头播放".into(),
            Some(0) => "所有视频从上次听到的位置继续".into(),
            Some(seconds) => format!("仅续播时长不少于 {} 分钟的视频", seconds / 60),
        }
    }
    pub fn position(self, position: f64, duration: f64) -> f64 {
        let Some(threshold) = Self::from_step(self.step()).0 else {
            return 0.;
        };
        if (threshold == 0 || duration.is_finite() && duration >= f64::from(threshold))
            && checkpoint_valid(position, duration)
        {
            position
        } else {
            0.
        }
    }
    pub fn enabled(self) -> bool {
        self.0.is_some()
    }
}
fn checkpoint_valid(seconds: f64, duration: f64) -> bool {
    seconds.is_finite()
        && seconds >= 1.
        && (!duration.is_finite() || duration <= 0. || seconds < duration - 1.)
}

#[derive(Serialize, Deserialize)]
pub struct LinkedFavorite {
    pub account: i64,
    pub folder: i64,
    pub source_title: String,
    #[serde(default)]
    pub last_sync: u64,
    pub remote_keys: std::collections::BTreeSet<String>,
    #[serde(default)]
    pub local_keys: std::collections::BTreeSet<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub light: bool,
    pub list_dividers: bool,
    pub follow_system_theme: bool,
    pub linked_favorites: std::collections::BTreeMap<String, LinkedFavorite>,
    pub playlists: std::collections::BTreeMap<String, Vec<Track>>,
    pub downloads: Vec<Track>,
    pub download_directory: Option<PathBuf>,
    pub download_locations: DownloadLocations,
    pub download_quality: usize,
    pub download_selections: std::collections::BTreeMap<String, u32>,
    pub suspended_downloads: Vec<Track>,
    pub queue: Vec<Track>,
    pub index: usize,
    pub position: f64,
    pub play_on_launch: bool,
    pub resume_threshold: ResumeThreshold,
    pub playback_checkpoints: Option<Vec<PlaybackCheckpoint>>,
    pub mode: usize,
    pub speed: usize,
    pub quality: usize,
    pub volume: Option<f32>,
    pub loudness_normalization: bool,
    pub shortcuts: crate::shortcuts::Bindings,
    pub likes: Vec<Track>,
    pub recent: Vec<Track>,
    pub lyrics: std::collections::BTreeMap<String, Vec<bili_music::bili::SubtitleLine>>,
    pub track_text: std::collections::BTreeMap<String, TrackText>,
    pub floating_lyrics_enabled: bool,
    pub floating_colors: crate::lyrics::FloatColors,
    pub lyric_offsets: std::collections::BTreeMap<String, i64>,
}
fn path() -> PathBuf {
    #[cfg(windows)]
    return PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA"))
        .join("BiliMusic-GPUI/library.json");
    #[cfg(target_os = "macos")]
    PathBuf::from(std::env::var_os("HOME").expect("HOME"))
        .join("Library/Application Support/BiliMusic-GPUI/library.json")
}
pub type DownloadLocations = std::collections::BTreeMap<String, PathBuf>;

pub fn default_audio_directory() -> PathBuf {
    path().with_file_name("Audio")
}

pub fn audio_path(locations: &DownloadLocations, t: &Track) -> PathBuf {
    let dir = locations
        .get(&t.media_key())
        .cloned()
        .unwrap_or_else(default_audio_directory);
    audio_in(&dir, t)
}

fn audio_in(dir: &std::path::Path, t: &Track) -> PathBuf {
    let bv: String = t.bv.chars().filter(char::is_ascii_alphanumeric).collect();
    dir.join(format!("{}-{}.m4a", bv, t.cid))
}

pub fn check_download_directory(path: &std::path::Path) -> std::io::Result<()> {
    use std::fs::OpenOptions;
    if !path.is_absolute() || !path.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "下载目录不存在或已断开",
        ));
    }
    let probe = path.join(format!(
        ".bilimusic-write-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)?;
    drop(file);
    fs::remove_file(probe)
}

impl Library {
    pub fn audio_path(&self, track: &Track) -> PathBuf {
        audio_path(&self.download_locations, track)
    }

    pub fn prepare_playback_checkpoints(&mut self) {
        if let Some(checkpoints) = &mut self.playback_checkpoints {
            let mut seen = std::collections::HashSet::new();
            checkpoints.retain(|entry| {
                checkpoint_valid(entry.seconds, 0.)
                    && !entry.media.is_empty()
                    && seen.insert(entry.media.clone())
            });
            checkpoints.truncate(RESUME_CHECKPOINTS);
            return;
        }
        self.playback_checkpoints = Some(Vec::new());
        if let Some(track) = self
            .queue
            .get(self.index.min(self.queue.len().saturating_sub(1)))
        {
            self.checkpoint(track.media_key(), self.position, track.seconds as f64);
        }
    }

    pub fn saved_position(&self, track: &Track) -> f64 {
        let key = track.media_key();
        self.playback_checkpoints
            .as_deref()
            .unwrap_or_default()
            .iter()
            .find(|entry| entry.media == key)
            .map_or(0., |entry| entry.seconds)
    }

    pub fn checkpoint(&mut self, media: String, seconds: f64, duration: f64) {
        let checkpoints = self.playback_checkpoints.get_or_insert_default();
        checkpoints.retain(|entry| entry.media != media);
        if checkpoint_valid(seconds, duration) {
            checkpoints.insert(0, PlaybackCheckpoint { media, seconds });
            checkpoints.truncate(RESUME_CHECKPOINTS);
        }
    }

    pub fn resolve_resume_position(&mut self, source: &Track, resolved: &Track) -> f64 {
        let mut position = self.saved_position(resolved);
        if source.cid == 0 && source.bv == resolved.bv && resolved.cid != 0 {
            let legacy = self.saved_position(source);
            if legacy > 0. {
                self.checkpoint(source.media_key(), 0., 0.);
                if position == 0. {
                    self.checkpoint(resolved.media_key(), legacy, 0.);
                    position = legacy;
                }
            }
        }
        position
    }

    pub fn apply_track_text(&self, track: &mut Track) {
        if let Some(text) = self.track_text.get(&track.media_key()) {
            text.apply(track);
        }
    }

    pub fn is_light(&self, system_light: bool) -> bool {
        if self.follow_system_theme {
            system_light
        } else {
            self.light
        }
    }
    pub fn apply_linked_favorite(
        &mut self,
        account: i64,
        folder: i64,
        title: &str,
        tracks: Vec<Track>,
        create: bool,
    ) -> bool {
        let existing = self
            .linked_favorites
            .iter()
            .find(|(_, link)| link.account == account && link.folder == folder)
            .map(|(name, _)| name.clone());
        let name = if let Some(name) = existing {
            name
        } else if create {
            let base = title.trim();
            let base = if base.is_empty() {
                "B 站收藏夹"
            } else {
                base
            };
            let mut name: String = base.chars().take(40).collect();
            for n in 2.. {
                if !self.playlists.contains_key(&name) {
                    break;
                }
                let suffix = format!(" ({n})");
                name = base.chars().take(40 - suffix.len()).collect::<String>() + &suffix;
            }
            name
        } else {
            return false;
        };
        let mut remote_keys = std::collections::BTreeSet::new();
        let mut merged: Vec<_> = tracks
            .into_iter()
            .filter(|track| remote_keys.insert(track.media_key()))
            .collect();
        let mut local_keys = std::collections::BTreeSet::new();
        if let Some(old) = self.linked_favorites.get(&name)
            && let Some(local) = self.playlists.get(&name)
        {
            for track in local {
                let key = track.media_key();
                if old.local_keys.contains(&key) || !old.remote_keys.contains(&key) {
                    if !remote_keys.contains(&key) {
                        merged.push(track.clone());
                    }
                    local_keys.insert(key);
                }
            }
        }
        self.playlists.insert(name.clone(), merged);
        self.linked_favorites.insert(
            name,
            LinkedFavorite {
                account,
                folder,
                source_title: title.into(),
                last_sync: crate::account::wall_seconds(),
                remote_keys,
                local_keys,
            },
        );
        true
    }

    pub fn import_playlist(&mut self, title: &str, tracks: Vec<Track>) -> Option<(String, usize)> {
        let mut seen = std::collections::HashSet::new();
        let tracks: Vec<_> = tracks
            .into_iter()
            .filter(|track| seen.insert((track.bv.clone(), track.cid)))
            .collect();
        if tracks.is_empty() {
            return None;
        }
        let title = title.trim();
        let title = if title.is_empty() {
            "B 站收藏夹"
        } else {
            title
        };
        let mut key = title.chars().take(40).collect::<String>();
        for number in 2.. {
            if !self.playlists.contains_key(&key) {
                break;
            }
            let suffix = format!(" ({number})");
            key = title
                .chars()
                .take(40 - suffix.chars().count())
                .collect::<String>()
                + &suffix;
        }
        let count = tracks.len();
        self.playlists.insert(key.clone(), tracks);
        Some((key, count))
    }
    pub fn rename_playlist(&mut self, old: &str, name: &str) -> Result<String, &'static str> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err("请输入 1 至 40 个字符的歌单名");
        }
        if name == old {
            return Ok(name.to_owned());
        }
        if self.playlists.contains_key(name) {
            return Err("已存在同名歌单");
        }
        let tracks = self.playlists.remove(old).ok_or("未找到这个歌单")?;
        self.playlists.insert(name.to_owned(), tracks);
        if let Some(link) = self.linked_favorites.remove(old) {
            self.linked_favorites.insert(name.to_owned(), link);
        }
        Ok(name.to_owned())
    }
    pub fn load() -> io::Result<Self> {
        match fs::read(path()) {
            Ok(b) => Ok(serde_json::from_slice(&b)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    pub fn save(&self) -> io::Result<()> {
        let p = path();
        fs::create_dir_all(p.parent().unwrap())?;
        let tmp = p.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(tmp, p)
    }
}

pub async fn search(
    api: &BilibiliProvider,
    q: &str,
    number: u32,
) -> Result<(Vec<Track>, bool), String> {
    let page = api.search(q, number, 20).await.map_err(|e| e.to_string())?;
    if page.page != number {
        return Err("搜索接口返回了其它页，未更新当前结果".into());
    }
    let more =
        !page.items.is_empty() && u64::from(page.page) * u64::from(page.page_size) < page.total;
    Ok((
        page.items
            .into_iter()
            .map(|i| Track {
                bv: i.bvid,
                cid: 0,
                title: i.title,
                artist: i.uploader_name,
                cover: i.cover_url,
                seconds: i.duration_seconds,
                collection: None,
            })
            .collect(),
        more,
    ))
}

pub async fn parts(api: &BilibiliProvider, bv: &str) -> Result<Vec<Track>, String> {
    let v = api.video_parts(bv).await.map_err(|e| e.to_string())?;
    let multi = v.parts.len() > 1;
    let collection = v
        .season
        .as_ref()
        .filter(|season| season.id > 0 && !season.is_legacy_catalog())
        .map(|season| Collection {
            id: season.id,
            uploader: season.uploader_id,
            title: season.title.clone(),
        });
    if v.parts.is_empty() {
        return Err("没有可用分 P".into());
    }
    Ok(v.parts
        .into_iter()
        .map(|p| Track {
            bv: v.bvid.clone(),
            cid: p.cid,
            title: if multi && !p.title.is_empty() {
                p.title
            } else {
                v.title.clone()
            },
            artist: v.uploader_name.clone(),
            cover: v.cover_url.clone(),
            seconds: p.duration_seconds,
            collection: collection.clone(),
        })
        .collect())
}

pub async fn resolve(
    api: &BilibiliProvider,
    mut t: Track,
    quality: u32,
    locations: &DownloadLocations,
) -> Result<(Track, stream::Stream, Option<f32>), String> {
    if t.cid == 0 {
        t = parts(api, &t.bv).await?.remove(0);
    }
    let local = audio_path(locations, &t);
    if local.is_file() {
        let factor = api
            .cached_loudness(&t.bv, t.cid)
            .await
            .and_then(|descriptor| descriptor.attenuation_multiplier(&t.bv, t.cid));
        return Ok((t, stream::local(local)?, factor));
    }
    let (src, factor) = api
        .playback_source_and_attenuation(&t.bv, t.cid, quality)
        .await
        .map_err(|e| e.to_string())?;
    Ok((t, stream::serve(src).await?, factor))
}
pub const QUALITY: [u32; 4] = [0, 30216, 30232, 30280];
use crate::resumable::{self, DownloadSignal, TransferError};
async fn before_transfer<T>(
    signal: &mut tokio::sync::watch::Receiver<DownloadSignal>,
    task: impl Future<Output = Result<T, String>>,
) -> Result<T, TransferError> {
    tokio::select! {
        biased;
        action = signal.wait_for(|value| *value != DownloadSignal::Run) => {
            match action.map(|value| *value) {
                Ok(DownloadSignal::Pause) => Err(TransferError::Paused),
                _ => Err(TransferError::Cancelled),
            }
        }
        result = task => result.map_err(TransferError::Failed),
    }
}
pub type DownloadResult = Result<Track, Box<(Track, TransferError)>>;
pub async fn download(
    api: &BilibiliProvider,
    mut track: Track,
    quality: u32,
    mut signal: tokio::sync::watch::Receiver<DownloadSignal>,
    target: (PathBuf, DownloadLocations),
    resolved: impl FnOnce(Track, PathBuf),
    progress: impl FnMut(u64, Option<u64>),
) -> DownloadResult {
    if track.cid == 0 {
        track = before_transfer(&mut signal, parts(api, &track.bv))
            .await
            .map_err(|error| Box::new((track.clone(), error)))?
            .remove(0);
    }
    let (preferred, locations) = target;
    let prior = audio_path(&locations, &track);
    let mapped = locations.get(&track.media_key());
    if prior.is_file() {
        resumable::validate_audio_m4a(&prior).map_err(|error| Box::new((track.clone(), error)))?;
        resolved(track.clone(), prior.parent().unwrap().to_path_buf());
        return Ok(track);
    }
    let directory = mapped.cloned().unwrap_or(preferred);
    if directory != default_audio_directory() {
        check_download_directory(&directory).map_err(|e| {
            Box::new((
                track.clone(),
                TransferError::Failed(format!("下载目录无法写入：{e}")),
            ))
        })?;
    }
    let dest = audio_in(&directory, &track);
    if dest.exists() {
        return Err(Box::new((
            track,
            TransferError::Failed("下载目录已有同名文件，未覆盖".into()),
        )));
    }
    resolved(track.clone(), directory);
    let relay = before_transfer(&mut signal, async {
        let src = api
            .download_aac_source(&track.bv, track.cid, quality)
            .await
            .map_err(|e| e.to_string())?;
        stream::serve_download(src).await
    })
    .await;
    let relay = match relay {
        Ok(relay) => relay,
        Err(TransferError::Cancelled) => {
            let result = resumable::discard_partial(&dest).await;
            return Err(Box::new((
                track,
                result.err().unwrap_or(TransferError::Cancelled),
            )));
        }
        Err(error) => return Err(Box::new((track, error))),
    };
    resumable::transfer_m4a(&relay.url, &dest, &mut signal, progress)
        .await
        .map_err(|error| Box::new((track.clone(), error)))?;
    Ok(track)
}
pub fn parse_lrc(text: &str) -> Vec<bili_music::bili::SubtitleLine> {
    fn stamp(s: &str) -> Option<u64> {
        let (min, sec) = s.split_once(':')?;
        let (sec, frac) = sec.split_once('.').unwrap_or((sec, ""));
        let (min, sec) = (min.parse::<u64>().ok()?, sec.parse::<u64>().ok()?);
        if min > 1440 || sec >= 60 || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let millis = frac
            .bytes()
            .take(3)
            .enumerate()
            .map(|(i, b)| u64::from(b - b'0') * [100, 10, 1][i])
            .sum::<u64>();
        Some(min * 60_000 + sec * 1_000 + millis)
    }
    let text = text.trim_start_matches(char::from_u32(0xfeff).unwrap());
    let offset = text
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("[offset:")
                .and_then(|v| v.strip_suffix(']'))
                .and_then(|v| v.trim().parse::<i64>().ok())
        })
        .unwrap_or(0);
    let mut entries = std::collections::BTreeMap::<u64, String>::new();
    for line in text.lines() {
        let mut body = line.trim();
        let mut times = Vec::new();
        while let Some(rest) = body.strip_prefix('[') {
            let Some((tag, tail)) = rest.split_once(']') else {
                break;
            };
            let Some(t) = stamp(tag) else {
                break;
            };
            times.push(t.saturating_add_signed(offset));
            body = tail;
        }
        let body = body.trim();
        if body.is_empty() {
            continue;
        }
        for t in times {
            let entry = entries.entry(t).or_default();
            if !entry.is_empty() {
                entry.push_str("  /  ");
            }
            entry.push_str(body);
        }
    }
    let mut entries = entries.into_iter().peekable();
    let mut result = Vec::new();
    while let Some((time_ms, text)) = entries.next() {
        let end_time_ms = entries
            .peek()
            .map_or(time_ms.saturating_add(5_000), |(time, _)| *time);
        result.push(bili_music::bili::SubtitleLine {
            time_ms,
            end_time_ms,
            text,
        });
    }
    result
}
pub fn read_lrc(path: &std::path::Path) -> Result<Vec<bili_music::bili::SubtitleLine>, String> {
    use std::io::Read;
    if !path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("lrc"))
    {
        return Err("请选择 .lrc 歌词文件".into());
    }
    if !fs::metadata(path)
        .map_err(|e| format!("无法读取歌词：{e}"))?
        .is_file()
    {
        return Err("请选择普通 .lrc 文件".into());
    }
    let file = fs::File::open(path).map_err(|e| format!("无法读取歌词：{e}"))?;
    let mut raw = Vec::new();
    file.take(512 * 1024 + 1)
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    if raw.len() > 512 * 1024 {
        return Err("歌词文件超过 512 KB".into());
    }
    let raw = std::str::from_utf8(&raw).map_err(|_| "LRC 文件必须使用 UTF-8")?;
    let lines = parse_lrc(raw);
    if lines.is_empty() {
        return Err("没有找到带时间戳的歌词".into());
    }
    Ok(lines)
}
pub fn next(index: usize, n: usize, forward: bool, shuffle: bool) -> usize {
    if n <= 1 {
        return 0;
    }
    let offset = if !forward {
        n - 1
    } else if shuffle {
        1 + uuid::Uuid::new_v4().as_u128() as usize % (n - 1)
    } else {
        1
    };
    (index + offset) % n
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_library() {
        let l: Library = serde_json::from_str(r#"{"likes":[],"recent":[]}"#).unwrap();
        assert!(l.queue.is_empty());
        assert_eq!(l.mode, 0);
    }
    #[test]
    fn lrc_merges_timestamps_in_play_order() {
        let lines = parse_lrc(
            "[ti:歌]\n[offset:-100]\n[00:04.5]后句\n[00:00.01][00:03.000]首句\n[00:03.0]译文",
        );
        assert_eq!(
            lines.iter().map(|l| l.time_ms).collect::<Vec<_>>(),
            [0, 2900, 4400]
        );
        assert_eq!(lines[1].text, "首句  /  译文");
        assert_eq!(lines[1].end_time_ms, 4400);
        assert!(parse_lrc("[00:61.0]oops").is_empty());
    }
    #[test]
    fn queue_edges() {
        assert_eq!(next(0, 0, true, true), 0);
        assert_eq!(next(0, 7, false, false), 6);
        assert_eq!(next(6, 7, true, false), 0);
        for i in 0..24 {
            assert_ne!(next(i, 24, true, true), i)
        }
    }
}

#[cfg(test)]
mod resume_tests {
    use super::*;

    fn track(cid: i64, seconds: u64) -> Track {
        Track {
            bv: "BVFixture".into(),
            cid,
            title: "测试".into(),
            artist: String::new(),
            cover: String::new(),
            seconds,
            collection: None,
        }
    }

    #[test]
    fn resume_setting_defaults_and_boundaries_match_original() {
        let old: Library = serde_json::from_str("{}").unwrap();
        assert!(!old.play_on_launch);
        assert_eq!(old.resume_threshold.step(), 61);
        assert_eq!(ResumeThreshold::from_step(0).position(42., 9000.), 0.);
        assert_eq!(ResumeThreshold::from_step(1).label(), "≥ 60 分钟");
        let ten_minutes = ResumeThreshold::from_step(51);
        assert_eq!(ten_minutes.position(42., 599.9), 0.);
        assert_eq!(ten_minutes.position(42., 600.), 42.);
        assert_eq!(ten_minutes.position(42., f64::NAN), 0.);
        assert_eq!(old.resume_threshold.position(99., 100.), 0.);
        assert_eq!(old.resume_threshold.position(f64::NAN, 100.), 0.);
        assert_eq!(old.resume_threshold.position(0.99, 100.), 0.);
        for step in 0..=RESUME_STEPS {
            assert_eq!(ResumeThreshold::from_step(step).step(), step);
        }
        let configured: Library =
            serde_json::from_str(r#"{"play_on_launch":true,"resume_threshold":null}"#).unwrap();
        let configured: Library =
            serde_json::from_slice(&serde_json::to_vec(&configured).unwrap()).unwrap();
        assert!(configured.play_on_launch);
        assert!(!configured.resume_threshold.enabled());
    }

    #[test]
    fn legacy_checkpoint_moves_once_to_resolved_part_and_stays_isolated() {
        let source = track(0, 300);
        let first = track(11, 300);
        let second = track(22, 300);
        let mut lib = Library {
            queue: vec![source.clone()],
            position: 37.,
            ..Default::default()
        };
        lib.prepare_playback_checkpoints();
        assert_eq!(lib.resolve_resume_position(&source, &first), 37.);
        assert_eq!(lib.saved_position(&source), 0.);
        assert_eq!(lib.saved_position(&second), 0.);
        lib.checkpoint(second.media_key(), 85., 300.);
        lib.checkpoint(first.media_key(), 300., 300.);
        lib.prepare_playback_checkpoints();
        assert_eq!(lib.saved_position(&first), 0.);
        assert_eq!(lib.saved_position(&second), 85.);
        assert_eq!(lib.saved_position(&source), 0.);
    }

    #[test]
    fn checkpoint_history_is_bounded_and_recent_tracks_stay() {
        let mut lib = Library::default();
        let oldest = track(1, 300);
        lib.checkpoint(oldest.media_key(), 10., 300.);
        for i in 2..=RESUME_CHECKPOINTS as i64 {
            lib.checkpoint(track(i, 300).media_key(), 10., 300.);
        }
        lib.checkpoint(oldest.media_key(), 19., 300.);
        lib.checkpoint(track(513, 300).media_key(), 10., 300.);
        assert_eq!(lib.saved_position(&oldest), 19.);
        assert_eq!(lib.saved_position(&track(2, 300)), 0.);
        assert_eq!(lib.saved_position(&track(513, 300)), 10.);
        assert_eq!(lib.playback_checkpoints.unwrap().len(), RESUME_CHECKPOINTS);
    }
}

#[cfg(test)]
mod download_directory_tests {
    use super::*;

    #[test]
    fn destination_stays_pinned_when_default_changes_and_legacy_stays_put() {
        let t = Track {
            bv: "BVFixture".into(),
            cid: 1,
            title: String::new(),
            artist: String::new(),
            cover: String::new(),
            seconds: 0,
            collection: None,
        };
        let old = Library::default();
        assert_eq!(
            old.audio_path(&t),
            default_audio_directory().join("BVFixture-1.m4a")
        );
        let mut library = Library::default();
        library
            .download_locations
            .insert(t.media_key(), PathBuf::from("/tmp/fixture-old"));
        library.download_directory = Some(PathBuf::from("/tmp/fixture-new"));
        let restored: Library =
            serde_json::from_slice(&serde_json::to_vec(&library).unwrap()).unwrap();
        assert_eq!(
            restored.audio_path(&t),
            PathBuf::from("/tmp/fixture-old/BVFixture-1.m4a")
        );
        let part2 = Track { cid: 2, ..t };
        assert_eq!(
            restored.audio_path(&part2),
            default_audio_directory().join("BVFixture-2.m4a")
        );
    }

    #[test]
    fn disconnected_destination_is_not_recreated() {
        let directory =
            std::env::temp_dir().join(format!("bilimusic-path-test-{}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        check_download_directory(&directory).unwrap();
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
        let missing = directory.join("disconnected");
        assert!(check_download_directory(&missing).is_err());
        assert!(!missing.exists());
        std::fs::remove_dir(&directory).unwrap();
    }
}

#[cfg(test)]
mod linked_tests {
    use super::*;
    fn track(bv: &str) -> Track {
        Track {
            bv: bv.into(),
            cid: 0,
            title: bv.into(),
            artist: String::new(),
            cover: String::new(),
            seconds: 1,
            collection: None,
        }
    }
    #[test]
    fn linked_pull_is_account_scoped_and_removes_only_prior_remote_tracks() {
        let mut l = Library::default();
        assert!(l.apply_linked_favorite(7, 1, "Remote", vec![track("old")], true));
        l.playlists.get_mut("Remote").unwrap().push(track("local"));
        assert!(!l.apply_linked_favorite(8, 1, "Remote", vec![], false));
        assert!(l.apply_linked_favorite(
            7,
            1,
            "Remote",
            vec![track("local"), track("new"), track("new")],
            false
        ));
        assert_eq!(
            l.playlists["Remote"]
                .iter()
                .map(|t| t.bv.as_str())
                .collect::<Vec<_>>(),
            vec!["local", "new"]
        );
        assert!(l.apply_linked_favorite(7, 1, "Remote", vec![], false));
        assert_eq!(l.playlists["Remote"][0].bv, "local");
        assert_eq!(l.playlists["Remote"].len(), 1);
        l.rename_playlist("Remote", "Renamed").unwrap();
        assert!(l.linked_favorites.contains_key("Renamed"));
        l.linked_favorites.remove("Renamed");
        assert!(!l.apply_linked_favorite(7, 1, "Remote", vec![], false));
        assert_eq!(l.playlists["Renamed"][0].bv, "local");
    }
    #[test]
    fn same_name_copy_is_not_overwritten_by_new_link_and_empty_link_is_valid() {
        let mut l = Library::default();
        l.import_playlist("Remote", vec![track("mine")]).unwrap();
        assert!(l.apply_linked_favorite(7, 1, "Remote", vec![], true));
        assert_eq!(l.playlists["Remote"][0].bv, "mine");
        assert!(l.playlists["Remote (2)"].is_empty());
        let decoded: Library = serde_json::from_slice(&serde_json::to_vec(&l).unwrap()).unwrap();
        assert_eq!(decoded.linked_favorites["Remote (2)"].folder, 1);
    }
}
