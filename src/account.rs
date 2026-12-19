use super::{Event, Track};
use bili_music::bili::{BilibiliProvider, FavoriteFolder};
use gpui::{Image, ImageFormat};
#[cfg(target_os = "macos")]
use security_framework::passwords::*;
use std::collections::HashSet;
use std::sync::{Arc, mpsc::Sender};
use std::time::Duration;

const SERVICE: &str = "local.bilimusic.gpui";
const KEY: &str = "bilibili";
pub enum Update {
    Code(Arc<Image>),
    Message(String),
    SignedIn(Arc<BilibiliProvider>, String, Option<i64>, Option<String>),
    Folders(Result<Vec<FavoriteFolder>, String>),
}
#[derive(Default)]
pub struct Account {
    pub name: String,
    pub uid: Option<i64>,
    pub message: String,
    pub qr: Option<Arc<Image>>,
    pub folders: Vec<FavoriteFolder>,
    pub selected: Option<i64>,
    pub import_selection: HashSet<i64>,
    pub import_progress: Option<ImportProgress>,
    pub tracks: Vec<Track>,
    pub page: u32,
    pub more: bool,
    pub generation: u64,
    pub job: Option<tokio::task::JoinHandle<()>>,
}
pub const LINK_FRESH_SECONDS: u64 = 300;

#[derive(Default)]
pub struct LinkedRefresh {
    visit: Option<(i64, i64)>,
    cooldown: Option<(i64, u64, u32)>,
}
impl LinkedRefresh {
    pub fn should_start(&mut self, target: Option<(i64, i64, u64)>, busy: bool, now: u64) -> bool {
        let Some((uid, folder, last)) = target else {
            self.visit = None;
            return false;
        };
        let key = (uid, folder);
        if self.visit == Some(key) || busy {
            return false;
        }
        self.visit = Some(key);
        let backed_off = self
            .cooldown
            .is_some_and(|(account, until, _)| account == uid && now < until);
        !backed_off && (last == 0 || last > now || now.saturating_sub(last) >= LINK_FRESH_SECONDS)
    }

    pub fn finished(&mut self, uid: i64, succeeded: bool, now: u64) {
        if succeeded {
            self.cooldown = None;
        } else {
            let count = self
                .cooldown
                .filter(|state| state.0 == uid)
                .map_or(1, |state| (state.2 + 1).min(4));
            let seconds = LINK_FRESH_SECONDS * (1_u64 << (count - 1));
            self.cooldown = Some((uid, now.saturating_add(seconds), count));
        }
    }
}

pub fn wall_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub struct ImportProgress {
    pub total: usize,
    pub linking: bool,
    pub completed: usize,
    pub imported: usize,
    pub empty: usize,
    pub failures: Vec<String>,
}
impl ImportProgress {
    pub fn new(total: usize, linking: bool) -> Self {
        Self {
            total,
            linking,
            completed: 0,
            imported: 0,
            empty: 0,
            failures: vec![],
        }
    }

    pub fn label(&self) -> String {
        if self.completed < self.total {
            format!(
                "正在{} · {} / {} · 剩余 {} 个收藏夹",
                if self.linking { "同步" } else { "导入" },
                self.completed,
                self.total,
                self.total - self.completed
            )
        } else {
            let mut label = if self.linking {
                format!("同步完成 · 已处理 {} 个关联收藏夹", self.imported)
            } else {
                format!("导入完成 · 已复制 {} 个歌单", self.imported)
            };
            if self.empty > 0 {
                label.push_str(&format!(" · {} 个无可导入曲目", self.empty));
            }
            if !self.failures.is_empty() {
                label.push_str(&format!(" · {} 个失败，可重试", self.failures.len()));
            }
            label
        }
    }
}

impl Account {
    pub fn all_selected(&self) -> bool {
        !self.folders.is_empty()
            && self
                .folders
                .iter()
                .all(|folder| self.import_selection.contains(&folder.id))
    }

    pub fn toggle_all_folders(&mut self) {
        if self.all_selected() {
            self.import_selection.clear();
        } else {
            self.import_selection = self.folders.iter().map(|folder| folder.id).collect();
        }
    }

    pub fn selected_folders(&self) -> Vec<(i64, String)> {
        self.folders
            .iter()
            .filter(|folder| self.import_selection.contains(&folder.id))
            .map(|folder| (folder.id, folder.title.clone()))
            .collect()
    }
}

pub async fn collect_folder<F>(mut load: impl FnMut(u32) -> F) -> Result<Vec<Track>, String>
where
    F: std::future::Future<Output = Result<(Vec<Track>, bool), String>>,
{
    let mut tracks = Vec::new();
    for page in 1..=50 {
        let (rows, more) = load(page).await?;
        tracks.extend(rows);
        if !more {
            return Ok(tracks);
        }
    }
    Err("收藏夹超过一次可导入的 50 页；可先按曲目加入歌单".into())
}
#[cfg(windows)]
#[path = "windows_vault.rs"]
mod vault;
#[cfg(windows)]
pub use vault::{forget, remember, restore};
#[cfg(target_os = "macos")]
fn restore() -> Result<Option<String>, String> {
    match get_generic_password(SERVICE, KEY) {
        Ok(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| "登录已失效".into()),
        Err(e) if e.code() == -25300 => Ok(None),
        Err(_) => Err("无法读取钥匙串，请重新登录".into()),
    }
}
#[cfg(target_os = "macos")]
pub fn remember(cookie: &str) -> Result<(), String> {
    set_generic_password(SERVICE, KEY, cookie.as_bytes())
        .map_err(|_| "钥匙串保存失败，仅本次登录有效".into())
}
#[cfg(target_os = "macos")]
pub fn forget() -> Result<(), String> {
    match delete_generic_password(SERVICE, KEY) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == -25300 => Ok(()),
        _ => Err("钥匙串清除失败，请重试退出登录".into()),
    }
}
fn qr_image(url: &str) -> Result<Arc<Image>, String> {
    let qr = qrcode::QrCode::new(url).map_err(|e| e.to_string())?;
    let w = qr.width();
    let side = (w + 8) * 6;
    let mut pixels = vec![255; side * side];
    for y in 0..w {
        for x in 0..w {
            if qr[(x, y)] == qrcode::Color::Dark {
                for dy in 0..6 {
                    let start = ((y + 4) * 6 + dy) * side + (x + 4) * 6;
                    pixels[start..start + 6].fill(0);
                }
            }
        }
    }
    let mut out = vec![];
    let mut encoder = png::Encoder::new(&mut out, side as u32, side as u32);
    encoder.set_color(png::ColorType::Grayscale);
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(&pixels))
        .map_err(|e| e.to_string())?;
    Ok(Arc::new(Image::from_bytes(ImageFormat::Png, out)))
}
pub(super) fn ephemeral_login() -> bool {
    std::env::var_os("BM_ISOLATED_FIXTURE").is_some()
        && std::env::args().any(|arg| arg == "--ephemeral-login")
}
pub(super) fn fixture_view() -> Option<String> {
    std::env::var_os("BM_ISOLATED_FIXTURE")?;
    if !std::env::args().any(|arg| arg == "--guest") {
        return None;
    }
    std::env::args().find_map(|arg| arg.strip_prefix("--fixture-view=").map(str::to_owned))
}
pub async fn login(id: u64, tx: Sender<Event>, restore: bool) -> Result<(), String> {
    let send = |u| {
        tx.send(Event::Account(id, u))
            .map_err(|_| "窗口已关闭".to_owned())
    };
    let api = Arc::new(BilibiliProvider::new().map_err(|e| e.to_string())?);
    let cookie = if restore {
        if ephemeral_login() {
            return send(Update::Message(String::new()));
        }
        let Some(cookie) = self::restore()? else {
            return send(Update::Message(String::new()));
        };
        cookie
    } else {
        let qr = api.qr_login_generate().await.map_err(|e| e.to_string())?;
        send(Update::Code(qr_image(&qr.url)?))?;
        loop {
            tokio::time::sleep(Duration::from_secs(3)).await;
            let s = api
                .qr_login_poll(&qr.key)
                .await
                .map_err(|e| e.to_string())?;
            match s.status.as_str() {
                "waiting" => continue,
                "confirmed" => send(Update::Message("已扫码，请在手机上确认".into()))?,
                "authenticated" => break s.cookie_header.ok_or("未获得登录凭据")?,
                _ => return Err("二维码失效，请重新扫码".into()),
            }
        }
    };
    api.set_session_cookie(Some(cookie.clone())).await;
    let p = api.account_profile().await.map_err(|e| e.to_string())?;
    if !p.logged_in {
        return Err("登录已过期，请重新扫码".into());
    }
    send(Update::SignedIn(
        api,
        p.name.unwrap_or_else(|| "B 站用户".into()),
        p.user_id,
        (!restore && !ephemeral_login()).then_some(cookie),
    ))
}
pub async fn page(
    api: &BilibiliProvider,
    id: i64,
    page: u32,
) -> Result<(Vec<Track>, bool), String> {
    page_with_priority(api, id, page, bili_music::bili::RequestPriority::Foreground).await
}
pub async fn page_with_priority(
    api: &BilibiliProvider,
    id: i64,
    page: u32,
    priority: bili_music::bili::RequestPriority,
) -> Result<(Vec<Track>, bool), String> {
    let r = api
        .favorite_videos_with_priority(id, page, priority)
        .await
        .map_err(|e| e.to_string())?;
    Ok((
        r.medias
            .unwrap_or_default()
            .into_iter()
            .filter(|v| !v.bvid.is_empty())
            .map(|v| Track {
                bv: v.bvid,
                cid: 0,
                title: v.title,
                artist: "B 站收藏夹".into(),
                cover: v.cover,
                seconds: v.duration,
                collection: None,
            })
            .collect(),
        r.has_more,
    ))
}
pub(super) fn fixture_import(id: i64) -> Result<Vec<Track>, String> {
    match id {
        7 => Err("演示：暂时无法读取，请重试".into()),
        8 => Ok(vec![]),
        _ => Ok((1..=2)
            .map(|song| Track {
                bv: format!("FIXTURE-{id}-{song}"),
                cid: 0,
                title: format!("演示曲目 {id}-{song}"),
                artist: "演示账号".into(),
                cover: String::new(),
                seconds: 120,
                collection: None,
            })
            .collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_keeps_folder_order_and_supports_select_all() {
        let mut account = Account {
            folders: [5, 2, 3]
                .into_iter()
                .map(|id| FavoriteFolder {
                    id,
                    title: id.to_string(),
                    media_count: 2,
                })
                .collect(),
            ..Default::default()
        };
        account.import_selection.extend([2, 5]);
        assert_eq!(
            account.selected_folders(),
            vec![(5, "5".into()), (2, "2".into())]
        );
        assert!(!account.all_selected());
        account.toggle_all_folders();
        assert!(account.all_selected());
        account.toggle_all_folders();
        assert!(account.selected_folders().is_empty());
    }

    #[tokio::test]
    async fn folder_page_errors_never_return_a_partial_playlist() {
        let completed =
            collect_folder(|p| async move { Ok((fixture_import(i64::from(p)).unwrap(), p < 2)) })
                .await
                .unwrap();
        assert_eq!(completed.len(), 4);
        let failed = collect_folder(|p| async move {
            if p == 2 {
                Err("offline".into())
            } else {
                Ok((fixture_import(1).unwrap(), true))
            }
        })
        .await;
        assert_eq!(failed.unwrap_err(), "offline");
        assert!(
            collect_folder(|_| async { Ok((vec![], true)) })
                .await
                .unwrap_err()
                .contains("50")
        );
    }

    #[test]
    fn linked_auto_only_runs_on_stale_entry_after_busy_clears() {
        let mut s = LinkedRefresh::default();
        assert!(!s.should_start(None, false, 1000));
        assert!(!s.should_start(Some((7, 3, 701)), false, 1000));
        assert!(!s.should_start(Some((7, 3, 701)), false, 2000));
        assert!(!s.should_start(None, false, 2000));
        assert!(!s.should_start(Some((7, 3, 701)), true, 2000));
        assert!(s.should_start(Some((7, 3, 701)), false, 2000));
        assert!(!s.should_start(Some((7, 3, 701)), false, 3000));
    }

    #[test]
    fn linked_auto_backoff_is_capped_and_scoped_to_account() {
        let mut s = LinkedRefresh::default();
        for _ in 0..20 {
            s.finished(7, false, 1000);
        }
        assert_eq!(s.cooldown, Some((7, 3400, 4)));
        assert!(!s.should_start(Some((7, 3, 0)), false, 3399));
        assert!(s.should_start(Some((8, 3, 0)), false, 3399));
        assert!(s.should_start(Some((7, 3, 0)), false, 3400));
        s.finished(7, true, 3401);
        assert!(s.cooldown.is_none());
    }

    #[test]
    fn renders_qr() {
        assert!(super::qr_image("https://www.bilibili.com/").is_ok());
    }
}

#[tokio::test]
#[ignore = "uses the Bilibili QR endpoint without submitting credentials"]
async fn live_qr() {
    let api = BilibiliProvider::new().unwrap();
    let qr = api.qr_login_generate().await.unwrap();
    assert!(!qr.key.is_empty());
    assert!(qr_image(&qr.url).is_ok());
    let status = api.qr_login_poll(&qr.key).await.unwrap();
    assert_eq!(status.status, "waiting");
}
