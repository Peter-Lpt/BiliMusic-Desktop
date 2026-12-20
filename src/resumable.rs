use reqwest::{
    Response, StatusCode,
    header::{self, HeaderMap, HeaderValue},
};
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{fs, io::AsyncWriteExt, sync::watch};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadSignal {
    Run,
    Pause,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferError {
    Paused,
    Cancelled,
    Failed(String),
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Validator {
    Etag(String),
    Modified(String),
}

#[derive(Serialize, Deserialize)]
struct Resume {
    version: u8,
    total: u64,
    validator: Validator,
}

fn side_path(dest: &Path, suffix: &str) -> PathBuf {
    let mut name = dest.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}
fn part(dest: &Path) -> PathBuf {
    side_path(dest, ".part")
}
fn meta(dest: &Path) -> PathBuf {
    side_path(dest, ".part.json")
}
fn io_failure(e: io::Error) -> TransferError {
    TransferError::Failed(format!("下载文件操作失败：{}", e.kind()))
}
async fn remove(path: PathBuf) -> Result<(), TransferError> {
    match fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_failure(e)),
    }
}

/// Call only when no transfer for this destination is active.
pub async fn discard_partial(dest: &Path) -> Result<(), TransferError> {
    remove(meta(dest)).await?;
    remove(part(dest)).await
}

fn valid_etag(s: &str) -> bool {
    s.strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .is_some_and(|inner| {
            inner
                .bytes()
                .all(|b| b == 0x21 || (0x23..=0x7e).contains(&b))
        })
}
fn value(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    let mut values = headers.get_all(name).iter();
    let result = values.next()?.to_str().ok()?;
    (values.next().is_none() && result.len() <= 512).then_some(result)
}
fn validator(headers: &HeaderMap) -> Option<Validator> {
    if let Some(tag) = value(headers, header::ETAG).filter(|s| valid_etag(s)) {
        return Some(Validator::Etag(tag.to_owned()));
    }
    // RFC 9110: a cached Last-Modified can stand in for a strong validator only
    // if the server's Date is at least 60 seconds later.
    let raw = value(headers, header::LAST_MODIFIED)?;
    let modified = httpdate::parse_http_date(raw).ok()?;
    let date = httpdate::parse_http_date(value(headers, header::DATE)?).ok()?;
    (date.duration_since(modified).ok()?.as_secs() >= 60)
        .then(|| Validator::Modified(raw.to_owned()))
}
impl Validator {
    fn header(&self) -> Option<HeaderValue> {
        match self {
            Self::Etag(s) if valid_etag(s) => HeaderValue::from_str(s).ok(),
            Self::Modified(s) if httpdate::parse_http_date(s).is_ok() => {
                HeaderValue::from_str(s).ok()
            }
            _ => None,
        }
    }
    fn matches(&self, headers: &HeaderMap) -> bool {
        match self {
            Self::Etag(s) => value(headers, header::ETAG) == Some(s.as_str()),
            Self::Modified(s) => value(headers, header::LAST_MODIFIED) == Some(s.as_str()),
        }
    }
}
fn saved(dest: &Path) -> Option<(u64, Resume)> {
    let metadata = std::fs::symlink_metadata(meta(dest)).ok()?;
    let body = std::fs::symlink_metadata(part(dest)).ok()?;
    if !metadata.is_file() || !body.is_file() || metadata.len() > 2048 {
        return None;
    }
    let saved: Resume = serde_json::from_slice(&std::fs::read(meta(dest)).ok()?).ok()?;
    (saved.version == 1
        && saved.validator.header().is_some()
        && body.len() > 0
        && body.len() < saved.total)
        .then_some((body.len(), saved))
}
pub fn partial_progress(dest: &Path) -> Option<(u64, u64)> {
    saved(dest).map(|(bytes, saved)| (bytes, saved.total))
}

fn content_range(headers: &HeaderMap) -> Option<(u64, u64, u64)> {
    let (range, size) = value(headers, header::CONTENT_RANGE)?
        .strip_prefix("bytes ")?
        .split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let (start, end, size) = (start.parse().ok()?, end.parse().ok()?, size.parse().ok()?);
    (start <= end && end < size).then_some((start, end, size))
}
fn length(res: &Response) -> Option<u64> {
    value(res.headers(), header::CONTENT_LENGTH)?.parse().ok()
}
fn identity(res: &Response) -> bool {
    !res.headers().contains_key(header::CONTENT_ENCODING)
        || value(res.headers(), header::CONTENT_ENCODING)
            .is_some_and(|s| s.eq_ignore_ascii_case("identity"))
}
fn change(signal: &watch::Receiver<DownloadSignal>) -> Option<TransferError> {
    match *signal.borrow() {
        DownloadSignal::Pause => Some(TransferError::Paused),
        DownloadSignal::Cancel => Some(TransferError::Cancelled),
        DownloadSignal::Run if signal.has_changed().is_err() => Some(TransferError::Cancelled),
        DownloadSignal::Run => None,
    }
}
async fn interruption(signal: &mut watch::Receiver<DownloadSignal>) -> TransferError {
    loop {
        if let Some(error) = change(signal) {
            return error;
        }
        if signal.changed().await.is_err() {
            return TransferError::Cancelled;
        }
    }
}
async fn request(
    client: &reqwest::Client,
    url: &str,
    from: Option<(u64, &Resume)>,
    signal: &mut watch::Receiver<DownloadSignal>,
) -> Result<Response, TransferError> {
    let mut request = client.get(url).header(header::ACCEPT_ENCODING, "identity");
    if let Some((start, value)) =
        from.and_then(|(start, saved)| saved.validator.header().map(|value| (start, value)))
    {
        request = request
            .header(header::RANGE, format!("bytes={start}-"))
            .header(header::IF_RANGE, value);
    }
    tokio::select! {
        biased;
        error = interruption(signal) => Err(error),
        result = request.send() => result.map_err(|_| TransferError::Failed("无法连接音频源".into())),
    }
}
fn failed(message: &str) -> TransferError {
    TransferError::Failed(message.into())
}

// Check the actual downloaded container, not just the HTTP MIME or suffix.
pub fn validate_audio_m4a(path: &Path) -> Result<(), TransferError> {
    use std::{
        fs::File,
        io::{Read, Seek, SeekFrom},
    };

    fn headers(file: &mut File, mut offset: u64, end: u64) -> io::Result<Vec<([u8; 4], u64, u64)>> {
        let invalid = || io::Error::from(io::ErrorKind::InvalidData);
        let mut result = Vec::new();
        while offset < end {
            if end - offset < 8 || result.len() >= 65_536 {
                return Err(invalid());
            }
            file.seek(SeekFrom::Start(offset))?;
            let mut header = [0u8; 8];
            file.read_exact(&mut header)?;
            let size = u32::from_be_bytes(header[..4].try_into().unwrap());
            let kind = header[4..].try_into().unwrap();
            let (size, head) = match size {
                0 => (end - offset, 8),
                1 => {
                    file.read_exact(&mut header)?;
                    (u64::from_be_bytes(header), 16)
                }
                n => (u64::from(n), 8),
            };
            if size < head || size > end - offset {
                return Err(invalid());
            }
            result.push((kind, offset + head, offset + size));
            offset += size;
        }
        Ok(result)
    }

    fn is_audio_only(path: &Path) -> io::Result<bool> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let top = headers(&mut file, 0, len)?;
        if !top
            .iter()
            .any(|(kind, pos, end)| kind == b"ftyp" && end - pos >= 8)
            || !top
                .iter()
                .any(|(kind, pos, end)| kind == b"mdat" && end > pos)
        {
            return Ok(false);
        }
        let mut sound = false;
        for (_, start, end) in top.into_iter().filter(|(kind, ..)| kind == b"moov") {
            for (_, start, end) in headers(&mut file, start, end)?
                .into_iter()
                .filter(|(k, ..)| k == b"trak")
            {
                for (_, start, end) in headers(&mut file, start, end)?
                    .into_iter()
                    .filter(|(k, ..)| k == b"mdia")
                {
                    for (_, start, end) in headers(&mut file, start, end)?
                        .into_iter()
                        .filter(|(k, ..)| k == b"hdlr")
                    {
                        if end - start < 12 {
                            return Ok(false);
                        }
                        let mut handler = [0; 4];
                        file.seek(SeekFrom::Start(start + 8))?;
                        file.read_exact(&mut handler)?;
                        if &handler == b"vide" {
                            return Ok(false);
                        }
                        sound |= &handler == b"soun";
                    }
                }
            }
        }
        Ok(sound)
    }

    match is_audio_only(path) {
        Ok(true) => Ok(()),
        _ => Err(failed("文件不是完整的纯音频 M4A；未覆盖现有文件")),
    }
}

pub async fn transfer_m4a(
    url: &str,
    dest: &Path,
    signal: &mut watch::Receiver<DownloadSignal>,
    progress: impl FnMut(u64, Option<u64>),
) -> Result<(), TransferError> {
    transfer_checked(url, dest, signal, progress, Some(validate_audio_m4a)).await
}

/// Downloads through a local playback relay. Never append unless its range,
/// total and representation validator match the saved partial exactly.
#[cfg(test)]
pub async fn transfer(
    url: &str,
    dest: &Path,
    signal: &mut watch::Receiver<DownloadSignal>,
    progress: impl FnMut(u64, Option<u64>),
) -> Result<(), TransferError> {
    transfer_checked(url, dest, signal, progress, None).await
}

async fn transfer_checked(
    url: &str,
    dest: &Path,
    signal: &mut watch::Receiver<DownloadSignal>,
    progress: impl FnMut(u64, Option<u64>),
    validate: Option<fn(&Path) -> Result<(), TransferError>>,
) -> Result<(), TransferError> {
    let result = transfer_inner(url, dest, signal, progress, validate).await;
    match &result {
        Ok(()) | Err(TransferError::Cancelled) => discard_partial(dest).await?,
        _ if partial_progress(dest).is_none() => discard_partial(dest).await?,
        _ => {}
    }
    result
}
async fn transfer_inner(
    url: &str,
    dest: &Path,
    signal: &mut watch::Receiver<DownloadSignal>,
    mut progress: impl FnMut(u64, Option<u64>),
    validate: Option<fn(&Path) -> Result<(), TransferError>>,
) -> Result<(), TransferError> {
    if let Some(error) = change(signal) {
        return Err(error);
    }
    if fs::metadata(dest).await.is_ok_and(|m| m.is_file()) {
        return validate.map_or(Ok(()), |check| check(dest));
    }
    if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).await.map_err(io_failure)?;
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| failed("无法启动下载连接"))?;
    let existing = saved(dest);
    let mut response = request(
        &client,
        url,
        existing.as_ref().map(|(n, c)| (*n, c)),
        signal,
    )
    .await?;
    let mut offset = 0;
    if let Some((start, saved)) = existing {
        if response.status() == StatusCode::PARTIAL_CONTENT
            && identity(&response)
            && saved.validator.matches(response.headers())
            && content_range(response.headers()) == Some((start, saved.total - 1, saved.total))
            && (length(&response) == Some(saved.total - start)
                || !response.headers().contains_key(header::CONTENT_LENGTH))
        {
            offset = start;
        } else if response.status() != StatusCode::OK {
            // A rejected or inconsistent range never gets appended to. A
            // separate full request can recover without risking mixed bytes.
            response = request(&client, url, None, signal).await?;
        }
    }
    if !identity(&response)
        || (offset == 0
            && (response.status() != StatusCode::OK
                || response.headers().contains_key(header::CONTENT_RANGE)))
    {
        return Err(failed("音频源未返回有效下载内容"));
    }
    let total = if offset > 0 {
        content_range(response.headers()).map(|(_, _, count)| count)
    } else {
        let total = length(&response);
        if total == Some(0)
            || (total.is_none() && response.headers().contains_key(header::CONTENT_LENGTH))
        {
            return Err(failed("音频源返回无效的文件长度"));
        }
        total
    };
    let mut file = if offset > 0 {
        let file = fs::OpenOptions::new()
            .append(true)
            .open(part(dest))
            .await
            .map_err(io_failure)?;
        if file.metadata().await.map_err(io_failure)?.len() != offset {
            return Err(failed("下载暂存文件大小有变动"));
        }
        file
    } else {
        discard_partial(dest).await?;
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(part(dest))
            .await
            .map_err(io_failure)?;
        if let Some((total, validator)) = total.zip(validator(response.headers())) {
            let bytes = serde_json::to_vec(&Resume {
                version: 1,
                total,
                validator,
            })
            .map_err(|_| failed("无法生成下载恢复信息"))?;
            let mut data = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(meta(dest))
                .await
                .map_err(io_failure)?;
            data.write_all(&bytes).await.map_err(io_failure)?;
            data.sync_all().await.map_err(io_failure)?;
        }
        file
    };
    let mut count = offset;
    progress(count, total);
    loop {
        let chunk = tokio::select! {
            biased;
            error = interruption(signal) => { file.flush().await.map_err(io_failure)?; return Err(error); },
            next = response.chunk() => next,
        };
        match chunk {
            Ok(Some(chunk)) => {
                count = count
                    .checked_add(chunk.len() as u64)
                    .ok_or_else(|| failed("下载大小超限"))?;
                if total.is_some_and(|max| count > max) {
                    drop(file);
                    discard_partial(dest).await?;
                    return Err(failed("音频数据超过预期长度"));
                }
                file.write_all(&chunk).await.map_err(io_failure)?;
                progress(count, total);
            }
            Ok(None) => break,
            Err(_) => {
                file.flush().await.map_err(io_failure)?;
                return Err(failed("下载中断，可重试"));
            }
        }
    }
    file.sync_all().await.map_err(io_failure)?;
    drop(file);
    if let Some(error) = change(signal) {
        return Err(error);
    }
    if count == 0 || total.is_some_and(|size| size != count) {
        return Err(failed("下载内容不完整，可重试"));
    }
    if let Some(check) = validate {
        let staged = part(dest);
        let result = tokio::task::spawn_blocking(move || check(&staged))
            .await
            .map_err(|_| failed("无法校验下载文件"))?;
        if let Err(error) = result {
            discard_partial(dest).await?;
            return Err(error);
        }
        if let Some(error) = change(signal) {
            return Err(error);
        }
    }
    // The completed file becomes visible atomically without overwriting an
    // existing audio file. Both names are in the same directory.
    fs::hard_link(part(dest), dest).await.map_err(io_failure)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{io::AsyncReadExt, net::TcpListener};

    #[test]
    fn audio_validation_rejects_text_truncation_and_video() {
        fn atom(typ: &[u8; 4], body: Vec<u8>) -> Vec<u8> {
            [
                (8u32 + body.len() as u32).to_be_bytes().to_vec(),
                typ.to_vec(),
                body,
            ]
            .concat()
        }
        fn track(kind: &[u8; 4]) -> Vec<u8> {
            atom(
                b"trak",
                atom(b"mdia", atom(b"hdlr", [vec![0; 8], kind.to_vec()].concat())),
            )
        }
        let fixture = Fixture::new();
        let path = fixture.dest();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let file = |tracks| {
            [
                atom(b"ftyp", b"M4A \0\0\0\0".to_vec()),
                atom(b"moov", tracks),
                atom(b"mdat", vec![42]),
            ]
            .concat()
        };
        let mut good = file(track(b"soun"));
        std::fs::write(&path, &good).unwrap();
        assert!(validate_audio_m4a(&path).is_ok());
        good.pop();
        for bad in [
            good,
            b"<html>service error</html>".to_vec(),
            file([track(b"soun"), track(b"vide")].concat()),
        ] {
            std::fs::write(&path, bad).unwrap();
            assert!(validate_audio_m4a(&path).is_err());
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn download_writes_real_aac_m4a_and_refuses_text() {
        let temp = Fixture::new();
        let dest = temp.dest();
        std::fs::create_dir_all(&temp.0).unwrap();
        let sample_count = 22050u32;
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + sample_count * 2).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(22050u32.to_le_bytes());
        wav.extend(44100u32.to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((sample_count * 2).to_le_bytes());
        wav.resize(44 + sample_count as usize * 2, 0);
        let input = temp.0.join("fixture.wav");
        let source = temp.0.join("source.m4a");
        std::fs::write(&input, wav).unwrap();
        assert!(
            std::process::Command::new("/usr/bin/afconvert")
                .args(["-f", "m4af", "-d", "aac"])
                .arg(&input)
                .arg(&source)
                .status()
                .unwrap()
                .success()
        );
        let audio = std::fs::read(&source).unwrap();
        let data = audio.clone();
        let origin = axum::Router::new()
            .route(
                "/song",
                axum::routing::get(move || {
                    let body = data.clone();
                    async move { body }
                }),
            )
            .route(
                "/bad",
                axum::routing::get(|| async { "<html>bad response</html>" }),
            );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, origin).await;
        });
        let (_source, mut receiver) = watch::channel(DownloadSignal::Run);
        let mut progress = vec![];
        transfer_m4a(&format!("{base}/song"), &dest, &mut receiver, |n, max| {
            progress.push((n, max))
        })
        .await
        .unwrap();
        assert_eq!(progress.first().unwrap().0, 0);
        assert_eq!(progress.last().unwrap().0, audio.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), audio);
        let invalid = temp.0.join("bad.m4a");
        assert!(
            transfer_m4a(&format!("{base}/bad"), &invalid, &mut receiver, |_, _| {})
                .await
                .is_err()
        );
        assert!(!invalid.exists() && !part(&invalid).exists());
        server.abort();
    }

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("bm-transfer-{}", uuid::Uuid::new_v4())))
        }
        fn dest(&self) -> PathBuf {
            self.0.join("track.m4a")
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    async fn server(
        replies: Vec<(&'static str, &'static str)>,
    ) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            let mut requests = Vec::new();
            for (head, body) in replies {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let n = socket.read_u8().await.unwrap();
                    request.push(n);
                }
                requests.push(String::from_utf8(request).unwrap().to_lowercase());
                socket.write_all(head.as_bytes()).await.unwrap();
                socket.write_all(body.as_bytes()).await.unwrap();
                socket.shutdown().await.unwrap();
            }
            requests
        });
        (url, task)
    }
    async fn seeded(dest: &Path) {
        fs::create_dir_all(dest.parent().unwrap()).await.unwrap();
        fs::write(part(dest), b"abcd").await.unwrap();
        let data = Resume {
            version: 1,
            total: 8,
            validator: Validator::Etag("\"tag1\"".into()),
        };
        fs::write(meta(dest), serde_json::to_vec(&data).unwrap())
            .await
            .unwrap();
        assert_eq!(partial_progress(dest), Some((4, 8)));
    }
    #[tokio::test]
    async fn exact_suffix_and_etag_resume() {
        let temp = Fixture::new();
        let dest = temp.dest();
        seeded(&dest).await;
        let (url, server) = server(vec![(
            "HTTP/1.1 206 Partial Content\r\nContent-Length: 4\r\nContent-Range: bytes 4-7/8\r\nETag: \"tag1\"\r\nConnection: close\r\n\r\n",
            "efgh",
        )]).await;
        let (_tx, mut rx) = watch::channel(DownloadSignal::Run);
        let mut observed = vec![];
        transfer(&url, &dest, &mut rx, |n, t| observed.push((n, t)))
            .await
            .unwrap();
        assert_eq!(observed.first(), Some(&(4, Some(8))));
        assert_eq!(observed.last(), Some(&(8, Some(8))));
        assert_eq!(fs::read(&dest).await.unwrap(), b"abcdefgh");
        assert!(!part(&dest).exists() && !meta(&dest).exists());
        let request = server.await.unwrap().remove(0);
        assert!(request.contains("range: bytes=4-\r\n"));
        assert!(request.contains("if-range: \"tag1\"\r\n"));
    }
    #[tokio::test]
    async fn wrong_validator_never_appended_then_full_restart() {
        let temp = Fixture::new();
        let dest = temp.dest();
        seeded(&dest).await;
        let (url, server) = server(vec![
            ("HTTP/1.1 206 Partial Content\r\nContent-Length: 4\r\nContent-Range: bytes 4-7/8\r\nETag: \"changed\"\r\nConnection: close\r\n\r\n", "efgh"),
            ("HTTP/1.1 200 OK\r\nContent-Length: 8\r\nETag: \"changed\"\r\nConnection: close\r\n\r\n", "ijklmnop"),
        ]).await;
        let (_tx, mut rx) = watch::channel(DownloadSignal::Run);
        transfer(&url, &dest, &mut rx, |_, _| {}).await.unwrap();
        let requests = server.await.unwrap();
        assert!(requests[0].contains("if-range:"));
        assert!(!requests[1].contains("range:"));
        assert_eq!(fs::read(&dest).await.unwrap(), b"ijklmnop");
    }
    #[tokio::test]
    async fn server_can_reply_full_to_if_range_without_second_request() {
        let temp = Fixture::new();
        let dest = temp.dest();
        seeded(&dest).await;
        let (url, server) = server(vec![(
            "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\n",
            "fresh!",
        )])
        .await;
        let (_tx, mut rx) = watch::channel(DownloadSignal::Run);
        transfer(&url, &dest, &mut rx, |_, _| {}).await.unwrap();
        assert_eq!(server.await.unwrap().len(), 1);
        assert_eq!(fs::read(&dest).await.unwrap(), b"fresh!");
    }
    #[tokio::test]
    async fn interruption_retains_valid_partial_pause_cancels_it_explicitly() {
        let temp = Fixture::new();
        let dest = temp.dest();
        let (url, server) = server(vec![(
            "HTTP/1.1 200 OK\r\nContent-Length: 8\r\nETag: \"tag1\"\r\nConnection: close\r\n\r\n",
            "abcd",
        )])
        .await;
        let (tx, mut rx) = watch::channel(DownloadSignal::Run);
        let result = transfer(&url, &dest, &mut rx, |n, _| {
            if n == 4 {
                tx.send(DownloadSignal::Pause).unwrap();
            }
        })
        .await;
        assert_eq!(result, Err(TransferError::Paused));
        assert_eq!(partial_progress(&dest), Some((4, 8)));
        assert!(!dest.exists());
        tx.send(DownloadSignal::Cancel).unwrap();
        assert_eq!(
            transfer(&url, &dest, &mut rx, |_, _| {}).await,
            Err(TransferError::Cancelled)
        );
        assert!(!part(&dest).exists() && !meta(&dest).exists());
        server.await.unwrap();
    }
    #[tokio::test]
    async fn interrupted_weak_etag_is_not_reusable() {
        let temp = Fixture::new();
        let dest = temp.dest();
        let (url, server) = server(vec![(
            "HTTP/1.1 200 OK\r\nContent-Length: 8\r\nETag: W/\"tag1\"\r\nConnection: close\r\n\r\n",
            "abcd",
        )])
        .await;
        let (_tx, mut rx) = watch::channel(DownloadSignal::Run);
        assert!(matches!(
            transfer(&url, &dest, &mut rx, |_, _| {}).await,
            Err(TransferError::Failed(_))
        ));
        assert!(!dest.exists() && !part(&dest).exists() && !meta(&dest).exists());
        server.await.unwrap();
    }
    #[tokio::test]
    async fn misaligned_range_and_failed_restart_leave_valid_old_partial() {
        let temp = Fixture::new();
        let dest = temp.dest();
        seeded(&dest).await;
        let (url, server) = server(vec![
            ("HTTP/1.1 206 Partial Content\r\nContent-Length: 4\r\nContent-Range: bytes 3-6/8\r\nETag: \"tag1\"\r\nConnection: close\r\n\r\n", "defg"),
            ("HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", ""),
        ]).await;
        let (_tx, mut rx) = watch::channel(DownloadSignal::Run);
        assert!(matches!(
            transfer(&url, &dest, &mut rx, |_, _| {}).await,
            Err(TransferError::Failed(_))
        ));
        assert!(!dest.exists());
        assert_eq!(partial_progress(&dest), Some((4, 8)));
        assert_eq!(fs::read(part(&dest)).await.unwrap(), b"abcd");
        let requests = server.await.unwrap();
        assert!(!requests[1].contains("range:"));
    }

    #[test]
    fn last_modified_is_accepted_only_when_old_enough() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::LAST_MODIFIED,
            HeaderValue::from_static("Sun, 06 Nov 1994 08:48:37 GMT"),
        );
        assert!(validator(&headers).is_none());
        headers.insert(
            header::DATE,
            HeaderValue::from_static("Sun, 06 Nov 1994 08:49:36 GMT"),
        );
        assert!(validator(&headers).is_none());
        headers.insert(
            header::DATE,
            HeaderValue::from_static("Sun, 06 Nov 1994 08:49:37 GMT"),
        );
        assert!(matches!(validator(&headers), Some(Validator::Modified(_))));
    }
}
