use crate::{Event, Music, Track, input};
use gpui::{Context, Entity, PathPromptOptions, Window};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mode {
    #[default]
    All,
    Collections,
    Playlists,
}

pub struct Group {
    pub key: String,
    pub name: String,
    pub description: String,
    pub tracks: Vec<Track>,
}

pub fn groups(
    mode: Mode,
    downloaded: &[Track],
    playlists: &BTreeMap<String, Vec<Track>>,
) -> Vec<Group> {
    match mode {
        Mode::All => vec![],
        Mode::Collections => {
            let mut groups = BTreeMap::<String, Group>::new();
            for track in downloaded {
                let (key, name, description) = if let Some(collection) = &track.collection {
                    (
                        format!("season:{}:{}", collection.uploader, collection.id),
                        collection.title.clone(),
                        "B 站合集".into(),
                    )
                } else {
                    (
                        format!("video:{}", track.bv),
                        track.title.clone(),
                        track.bv.clone(),
                    )
                };
                let g = groups.entry(key.clone()).or_insert_with(|| Group {
                    key,
                    name,
                    description,
                    tracks: vec![],
                });
                g.tracks.push(track.clone());
            }
            for group in groups.values_mut() {
                group.tracks.sort_by_key(|track| track.cid);
            }
            groups.into_values().collect()
        }
        Mode::Playlists => playlists
            .iter()
            .filter_map(|(name, members)| {
                let tracks: Vec<_> = downloaded
                    .iter()
                    .filter(|t| {
                        members
                            .iter()
                            .any(|member| member.same(t) || (member.cid == 0 && member.bv == t.bv))
                    })
                    .cloned()
                    .collect();
                (!tracks.is_empty()).then(|| Group {
                    key: name.clone(),
                    name: name.clone(),
                    description: "本地歌单".into(),
                    tracks,
                })
            })
            .collect(),
    }
}

pub(super) fn select_download_jobs(
    tracks: impl IntoIterator<Item = Track>,
    capacity: usize,
    eligible: impl Fn(&Track) -> bool,
) -> Vec<Track> {
    let mut seen = std::collections::HashSet::new();
    tracks
        .into_iter()
        .filter(|track| seen.insert(track.media_key()) && eligible(track))
        .take(capacity)
        .collect()
}

#[derive(Default)]
pub(super) struct ExportReport {
    pub copied: usize,
    pub skipped: usize,
    pub missing: usize,
    pub failed: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ExportFormat {
    #[default]
    Original,
    Mp3,
}

impl ExportFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Original => "m4a",
            Self::Mp3 => "mp3",
        }
    }
}

pub(super) fn ffmpeg_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    for bin in [
        "/opt/homebrew/bin/ffmpeg",
        "/usr/local/bin/ffmpeg",
        "/opt/local/bin/ffmpeg",
    ] {
        let path = PathBuf::from(bin);
        if path.is_file() {
            return Some(path);
        }
    }
    let executable = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(executable))
        .find(|bin| bin.is_file())
}

fn exported_filename(track: &Track, format: ExportFormat) -> String {
    let mut text = String::new();
    for ch in track.title.chars() {
        let ch = if ch.is_control() || "/\\:*?\"<>|".contains(ch) {
            '_'
        } else {
            ch
        };
        if text.len() + ch.len_utf8() > 130 {
            break;
        }
        text.push(ch);
    }
    let text = text.trim_matches([' ', '.']);
    let text = if text.is_empty() { "音频" } else { text };
    let id = track
        .bv
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(30)
        .collect::<String>();
    format!("{text} - {id}-{}.{}", track.cid, format.extension())
}

fn copy_exclusive(source: &Path, dest: &Path) -> io::Result<bool> {
    let mut input = File::open(source)?;
    let tmp = dest.with_file_name(format!(".bilimusic-{}.part", uuid::Uuid::new_v4()));
    let outcome = (|| {
        let mut output = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        io::copy(&mut input, &mut output)?;
        output.sync_all()?;
        match fs::hard_link(&tmp, dest) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            Err(_) => {
                // Removable and network filesystems may not support hard links.
                // Exclusive creation still prevents replacing a user's file.
                let mut output = match OpenOptions::new().write(true).create_new(true).open(dest) {
                    Ok(file) => file,
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
                    Err(e) => return Err(e),
                };
                let result = File::open(&tmp)
                    .and_then(|mut input| io::copy(&mut input, &mut output))
                    .and_then(|_| output.sync_all());
                if result.is_err() {
                    drop(output);
                    let _ = fs::remove_file(dest);
                }
                result.map(|_| true)
            }
        }
    })();
    let _ = fs::remove_file(tmp);
    outcome
}

fn transcode_mp3(encoder: &Path, source: &Path, destination: &Path) -> io::Result<bool> {
    use std::process::{Command, Stdio};

    // Never give the external encoder the final filename. It writes to a
    // directory reserved by this job; exclusive publication handles conflicts.
    let temp = destination.with_file_name(format!(".bilimusic-mp3-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&temp)?;
    let staged = temp.join("converted.mp3");
    let outcome = (|| {
        let status = Command::new(encoder)
            .args([
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-n",
                "-protocol_whitelist",
                "file",
                "-i",
            ])
            .arg(source)
            .args([
                "-map",
                "0:a:0",
                "-vn",
                "-sn",
                "-dn",
                "-map_metadata",
                "-1",
                "-c:a",
                "libmp3lame",
                "-q:a",
                "2",
                "-f",
                "mp3",
            ])
            .arg(&staged)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        if !status.success() || fs::metadata(&staged)?.len() == 0 {
            return Err(io::Error::other("MP3 encoding failed"));
        }
        copy_exclusive(&staged, destination)
    })();
    let _ = fs::remove_file(staged);
    let _ = fs::remove_dir(temp);
    outcome
}

fn export_directory(
    dest: PathBuf,
    tracks: Vec<(Track, PathBuf)>,
    format: ExportFormat,
    encoder: Option<&Path>,
) -> ExportReport {
    let mut report = ExportReport::default();
    for (track, source) in tracks {
        if !source.is_file() {
            report.missing += 1;
            continue;
        }
        let path = dest.join(exported_filename(&track, format));
        if path.exists() {
            report.skipped += 1;
            continue;
        }
        let result = match format {
            ExportFormat::Original => copy_exclusive(&source, &path),
            ExportFormat::Mp3 => encoder
                .ok_or_else(|| io::Error::other("MP3 encoder unavailable"))
                .and_then(|bin| transcode_mp3(bin, &source, &path)),
        };
        match result {
            Ok(true) => report.copied += 1,
            Ok(false) => report.skipped += 1,
            Err(_) => report.failed += 1,
        }
    }
    report
}

pub(super) struct ExportForm {
    pub id: u64,
    pub tracks: Vec<(Track, PathBuf)>,
    pub path: Entity<input::TextInput>,
    pub feedback: String,
    pub format: ExportFormat,
    pub mp3_encoder: Option<PathBuf>,
}

impl Music {
    pub(super) fn offline_groups(&self) -> Vec<Group> {
        groups(
            self.offline_mode,
            &self.library.downloads,
            &self.library.playlists,
        )
    }
    pub(super) fn refresh_offline_group(&mut self) {
        self.offline_rows = if let Some(key) = &self.offline_group {
            self.offline_groups()
                .into_iter()
                .find(|g| &g.key == key)
                .map(|g| g.tracks)
                .unwrap_or_default()
        } else {
            vec![]
        };
    }
    pub(super) fn set_offline_mode(&mut self, mode: Mode, group: Option<String>) {
        self.offline_mode = mode;
        self.offline_group = group;
        self.clear_library_view_tools();
        self.refresh_offline_group();
    }
    pub(super) fn export_audio(&mut self, cx: &mut Context<Self>) {
        self.export_tracks(self.list().to_vec(), cx);
    }
    pub(super) fn export_tracks(&mut self, selected: Vec<Track>, cx: &mut Context<Self>) {
        if self.export_busy {
            return;
        }
        let tracks = selected
            .into_iter()
            .map(|t| {
                let path = self.library.audio_path(&t);
                (t, path)
            })
            .collect::<Vec<_>>();
        if tracks.is_empty() {
            self.notice = "目前没有可以导出的音乐".into();
            cx.notify();
            return;
        }
        self.export_generation = self.export_generation.wrapping_add(1);
        self.export_form = Some(ExportForm {
            id: self.export_generation,
            tracks,
            path: input::field(cx, "输入绝对路径，或选择文件夹"),
            feedback: String::new(),
            format: ExportFormat::Original,
            mp3_encoder: ffmpeg_path(),
        });
        cx.notify();
    }
    pub(super) fn choose_export_dir(&mut self, cx: &mut Context<Self>) {
        let Some(form) = &mut self.export_form else {
            return;
        };
        let id = form.id;
        form.feedback = "选好目录后回到此窗口点击导出。也可直接粘贴文件夹路径。".into();
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择离线音乐的导出目录".into()),
        });
        cx.spawn(async move |weak, cx| {
            let outcome = picker.await;
            let _ = weak.update(cx, |model, cx| {
                let Some(form) = model.export_form.as_mut().filter(|f| f.id == id) else {
                    return;
                };
                match outcome {
                    Ok(Ok(Some(paths))) if !paths.is_empty() => {
                        form.path = input::field_with_text(
                            cx,
                            "文件夹路径",
                            paths[0].to_string_lossy().into_owned(),
                        );
                        form.feedback = "已选定目录，请点击导出。".into();
                    }
                    Ok(Err(e)) => form.feedback = format!("无法打开目录选择：{e}"),
                    _ => form.feedback = "未选定目录。也可以直接粘贴路径。".into(),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn begin_export_copy(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.export_busy {
            return;
        }
        let Some(form) = &mut self.export_form else {
            return;
        };
        let raw = form.path.read(cx).content.trim();
        let path = if let Some(relative) = raw.strip_prefix("~/") {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|p| p.join(relative))
        } else {
            let dir = PathBuf::from(raw);
            dir.is_absolute().then_some(dir)
        };
        let Some(path) = path else {
            form.feedback = "请输入完整的文件夹路径，或点击选择文件夹。".into();
            cx.notify();
            return;
        };
        let tracks = form.tracks.clone();
        let id = form.id;
        let format = form.format;
        let encoder = form.mp3_encoder.clone();
        if format == ExportFormat::Mp3 && encoder.is_none() {
            form.feedback = "未找到 FFmpeg，无法转换成 MP3。仍可导出原始 M4A。".into();
            cx.notify();
            return;
        }
        self.export_busy = true;
        form.feedback = match format {
            ExportFormat::Original => "正在复制原始音频，请稍候…",
            ExportFormat::Mp3 => "正在转码为 MP3，请稍候…",
        }
        .into();
        let tx = self.tx.clone();
        self.runtime.spawn_blocking(move || {
            let result = if path.is_dir() {
                let report = export_directory(path, tracks, format, encoder.as_deref());
                if format == ExportFormat::Mp3 && report.copied == 0 && report.failed > 0 {
                    Err("未能转成 MP3。请检查 FFmpeg 是否带 MP3 编码器、音源和目录权限。原始文件未改。".into())
                } else { Ok(report) }
            } else {
                Err("找不到指定文件夹或无法读取；请选择一个现有目录。".into())
            };
            let _ = tx.send(Event::ExportComplete(id, result));
        });
        w.focus(&self.focus);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{ExportFormat, Mode, copy_exclusive, exported_filename, groups};
    use crate::Track;
    use std::{collections::BTreeMap, fs};

    fn track(bv: &str, cid: i64, title: &str) -> Track {
        Track {
            bv: bv.into(),
            cid,
            title: title.into(),
            artist: String::new(),
            cover: String::new(),
            seconds: 1,
            collection: None,
        }
    }
    #[test]
    fn batch_confirmation_excludes_duplicates_and_occupied_slots_without_reordering() {
        let entries = vec![
            track("BV1", 1, "已经下载"),
            track("BV2", 2, "第二首"),
            track("BV2", 2, "同一首"),
            track("BV3", 3, "第三首"),
        ];
        let selected = super::select_download_jobs(entries.clone(), 2, |track| track.cid != 1);
        assert_eq!(selected.iter().map(|t| t.cid).collect::<Vec<_>>(), [2, 3]);
        assert!(super::select_download_jobs(entries, 0, |_| true).is_empty());
    }

    #[test]
    fn groups_collections_and_resolves_generic_playlist_entries() {
        let a = track("BV1", 1, "分 P 1");
        let b = track("BV1", 2, "分 P 2");
        let c = track("BV2", 1, "别首");
        let downloads = vec![b.clone(), c, a.clone()];
        let library = BTreeMap::from([
            ("收藏".into(), vec![track("BV1", 0, "合集")]),
            ("精确".into(), vec![a]),
        ]);
        let folders = groups(Mode::Collections, &downloads, &library);
        assert_eq!(
            folders[0].tracks.iter().map(|t| t.cid).collect::<Vec<_>>(),
            [1, 2]
        );
        let playlists = groups(Mode::Playlists, &downloads, &library);
        assert_eq!(playlists[0].tracks.len(), 2);
        assert_eq!(playlists[1].tracks.len(), 1);
        let mut first = downloads[0].clone();
        first.collection = Some(crate::music::Collection {
            id: 8,
            uploader: 7,
            title: "跨视频合集".into(),
        });
        let mut second = downloads[1].clone();
        second.collection.clone_from(&first.collection);
        let folders = groups(Mode::Collections, &[first, second], &library);
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].name, "跨视频合集");
        assert_eq!(folders[0].tracks.len(), 2);
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn mp3_export_encodes_audio_and_preserves_m4a_and_existing_mp3() {
        use std::process::{Command, Stdio};
        let Some(ffmpeg) = super::ffmpeg_path() else {
            return;
        };
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let m4a = dir.join("audio.m4a");
        let mp3 = dir.join("audio.mp3");
        assert!(
            Command::new(&ffmpeg)
                .args([
                    "-nostdin",
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=1",
                    "-c:a",
                    "aac"
                ])
                .arg(&m4a)
                .status()
                .unwrap()
                .success()
        );
        let original = fs::read(&m4a).unwrap();
        assert!(super::transcode_mp3(&ffmpeg, &m4a, &mp3).unwrap());
        let bytes = fs::read(&mp3).unwrap();
        assert_ne!(bytes, original);
        assert!(bytes.starts_with(b"ID3") || bytes.starts_with(&[0xff, 0xfb]));
        assert!(
            Command::new(&ffmpeg)
                .args(["-nostdin", "-v", "error", "-xerror", "-f", "mp3", "-i"])
                .arg(&mp3)
                .args(["-f", "null", "-"])
                .stdout(Stdio::null())
                .status()
                .unwrap()
                .success()
        );
        assert!(!super::transcode_mp3(&ffmpeg, &m4a, &mp3).unwrap());
        assert_eq!(fs::read(&mp3).unwrap(), bytes);
        assert_eq!(fs::read(&m4a).unwrap(), original);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn export_name_is_single_component_and_copy_never_overwrites() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("source");
        let dst = dir.join(exported_filename(
            &track("../BV1", 2, "../测试/歌曲\0"),
            ExportFormat::Original,
        ));
        assert_eq!(dst.parent(), Some(dir.as_path()));
        fs::write(&src, b"new sample").unwrap();
        fs::write(&dst, b"personal file").unwrap();
        assert!(!copy_exclusive(&src, &dst).unwrap());
        assert_eq!(fs::read(&dst).unwrap(), b"personal file");
        fs::remove_file(&dst).unwrap();
        assert!(copy_exclusive(&src, &dst).unwrap());
        assert_eq!(fs::read(&dst).unwrap(), b"new sample");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_dir_all(dir).unwrap();
    }
}
