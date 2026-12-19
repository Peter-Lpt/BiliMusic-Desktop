use axum::{
    Router,
    body::Body,
    http::{HeaderMap, StatusCode, header::*},
    response::Response,
    routing::get,
};
use bili_music::bili::PlaybackSource;
use tokio::task::JoinHandle;

pub struct Stream {
    pub url: String,
    server: Option<JoinHandle<()>>,
}
impl Drop for Stream {
    fn drop(&mut self) {
        if let Some(s) = self.server.take() {
            s.abort()
        }
    }
}

// Each playback owns a private range endpoint. AVPlayer can seek without
// receiving Bilibili cookies or needing undocumented HTTP header options.
pub async fn serve(source: PlaybackSource) -> Result<Stream, String> {
    relay(source.audio_url, source.backup_urls, "audio/mp4", "m4a").await
}
async fn relay(
    primary: String,
    backups: Vec<String>,
    mime: &'static str,
    ext: &str,
) -> Result<Stream, String> {
    let client=reqwest::Client::builder().user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 Chrome/140.0.0.0 Safari/537.36")
        .no_gzip().no_brotli().no_deflate().no_zstd()
        .connect_timeout(std::time::Duration::from_secs(8)).read_timeout(std::time::Duration::from_secs(18))
        .build().map_err(|e|e.to_string())?;
    let path = format!("/{}.{ext}", uuid::Uuid::new_v4());
    let router = Router::new().route(
        &path,
        get(move |headers: HeaderMap| {
            let client = client.clone();
            let primary = primary.clone();
            let backups = backups.clone();
            async move {
                for url in std::iter::once(primary).chain(backups) {
                    let mut req = client
                        .get(url)
                        .header(REFERER, "https://www.bilibili.com/")
                        .header(ACCEPT_ENCODING, "identity");
                    if let Some(range) = headers.get(RANGE) {
                        req = req.header(RANGE, range);
                        if let Some(validator) = headers.get(IF_RANGE) {
                            req = req.header(IF_RANGE, validator);
                        }
                    }
                    let Ok(res) = req.send().await else { continue };
                    if !(res.status().is_success()
                        || headers.contains_key(RANGE)
                            && res.status() == StatusCode::RANGE_NOT_SATISFIABLE)
                    {
                        continue;
                    }
                    let mut out = Response::builder()
                        .status(res.status())
                        .header(CONTENT_TYPE, mime);
                    for h in [
                        CONTENT_LENGTH,
                        CONTENT_RANGE,
                        ACCEPT_RANGES,
                        CONTENT_ENCODING,
                        ETAG,
                        DATE,
                        LAST_MODIFIED,
                    ] {
                        if h == LAST_MODIFIED && !res.headers().contains_key(DATE) {
                            // Do not let a synthetic relay Date strengthen an origin timestamp.
                            continue;
                        }
                        for v in res.headers().get_all(&h).iter() {
                            out = out.header(&h, v);
                        }
                    }
                    return out
                        .body(Body::from_stream(res.bytes_stream()))
                        .map_err(|_| StatusCode::BAD_GATEWAY);
                }
                Err(StatusCode::BAD_GATEWAY)
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| e.to_string())?;
    let url = format!(
        "http://{}{path}",
        listener.local_addr().map_err(|e| e.to_string())?
    );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    Ok(Stream {
        url,
        server: Some(server),
    })
}
pub fn local(path: std::path::PathBuf) -> Result<Stream, String> {
    Ok(Stream {
        url: reqwest::Url::from_file_path(path)
            .map_err(|_| "本地文件路径无效")?
            .into(),
        server: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn relay_preserves_if_range_validation_and_identity() {
        let server = Router::new().route(
            "/audio",
            get(|headers: HeaderMap| async move {
                assert_eq!(headers[RANGE], "bytes=3-");
                assert_eq!(headers[IF_RANGE], "\"part-v1\"");
                assert_eq!(headers[ACCEPT_ENCODING], "identity");
                Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(CONTENT_RANGE, "bytes 3-5/6")
                    .header(CONTENT_LENGTH, "3")
                    .header(ETAG, "\"part-v1\"")
                    .header(DATE, "Sun, 06 Nov 1994 08:51:37 GMT")
                    .header(LAST_MODIFIED, "Sun, 06 Nov 1994 08:49:37 GMT")
                    .body(Body::from("def"))
                    .unwrap()
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let origin = tokio::spawn(async move {
            axum::serve(listener, server).await.unwrap();
        });
        let relay = serve(PlaybackSource {
            quality_id: 0,
            audio_url: format!("http://{address}/audio"),
            backup_urls: vec![],
            mime_type: "audio/mp4".into(),
            codecs: String::new(),
            bandwidth: 0,
        })
        .await
        .unwrap();
        let response = reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .get(&relay.url)
            .header(RANGE, "bytes=3-")
            .header(IF_RANGE, "\"part-v1\"")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.headers()[CONTENT_RANGE], "bytes 3-5/6");
        assert_eq!(response.headers()[ETAG], "\"part-v1\"");
        assert_eq!(response.headers()[DATE], "Sun, 06 Nov 1994 08:51:37 GMT");
        assert_eq!(
            response.headers()[LAST_MODIFIED],
            "Sun, 06 Nov 1994 08:49:37 GMT"
        );
        assert_eq!(response.bytes().await.unwrap().as_ref(), b"def");
        origin.abort();
    }
    #[tokio::test]
    async fn pause_and_resume_against_mock_cdn_through_relay() {
        use crate::resumable::{DownloadSignal, TransferError, partial_progress, transfer};
        use axum::body::Bytes;
        use std::convert::Infallible;
        let server = Router::new().route(
            "/audio",
            get(|headers: HeaderMap| async move {
                if headers.contains_key(RANGE) {
                    assert_eq!(headers[RANGE], "bytes=3-");
                    assert_eq!(headers[IF_RANGE], "\"test-cdn\"");
                    return Response::builder()
                        .status(StatusCode::PARTIAL_CONTENT)
                        .header(ETAG, "\"test-cdn\"")
                        .header(CONTENT_RANGE, "bytes 3-5/6")
                        .header(CONTENT_LENGTH, "3")
                        .body(Body::from("def"))
                        .unwrap();
                }
                let chunks = futures_util::stream::unfold(0, |phase| async move {
                    match phase {
                        0 => Some((Ok::<_, Infallible>(Bytes::from_static(b"abc")), 1)),
                        1 => {
                            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                            Some((Ok(Bytes::from_static(b"def")), 2))
                        }
                        _ => None,
                    }
                });
                Response::builder()
                    .header(ETAG, "\"test-cdn\"")
                    .header(CONTENT_LENGTH, "6")
                    .body(Body::from_stream(chunks))
                    .unwrap()
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let origin = tokio::spawn(async move {
            axum::serve(listener, server).await.unwrap();
        });
        let relay = serve(PlaybackSource {
            quality_id: 0,
            audio_url: format!("http://{address}/audio"),
            backup_urls: vec![],
            mime_type: "audio/mp4".into(),
            codecs: String::new(),
            bandwidth: 0,
        })
        .await
        .unwrap();
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let file = dir.join("combined.m4a");
        let (sender, mut signal) = tokio::sync::watch::channel(DownloadSignal::Run);
        assert_eq!(
            transfer(&relay.url, &file, &mut signal, |bytes, _| {
                if bytes == 3 {
                    sender.send(DownloadSignal::Pause).unwrap();
                }
            })
            .await,
            Err(TransferError::Paused)
        );
        assert_eq!(partial_progress(&file), Some((3, 6)));
        assert!(!file.exists());
        let (_sender, mut signal) = tokio::sync::watch::channel(DownloadSignal::Run);
        transfer(&relay.url, &file, &mut signal, |_, _| {})
            .await
            .unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"abcdef");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
        origin.abort();
    }
}
