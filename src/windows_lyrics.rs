//! Windows layered, non-activating desktop lyric surface. Runtime state is
//! owned by the existing audio model; the window never creates a player.
use std::{cell::RefCell, mem::size_of, ptr, slice};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, GetCapture, ReleaseCapture, SetCapture, VK_LBUTTON,
            },
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

#[path = "windows_lyrics_hit.rs"]
mod hit;
use hit::{BUTTONS, Click, DRAG_BODY, HEIGHT, WIDTH, scale};

const HOVER_TIMER: usize = 1;
const HOVER_MS: u32 = 32;
const DRAG_BODY_ALPHA: u8 = 5; // ~2% on hover only, like the AppKit capture surface.
const CLASS: windows::core::PCWSTR = w!("BiliMusicFloatingLyricsWindow");
pub(super) const PREVIOUS: u8 = 1;
pub(super) const PLAY_PAUSE: u8 = 2;
pub(super) const NEXT: u8 = 4;
const CHROME: u32 = 0x4b6276;

thread_local! {
    static PANEL: RefCell<Panel> = RefCell::new(Panel::default());
}

struct Panel {
    window: HWND, // Passive lyric pixels never receive clicks.
    input: HWND,  // The second layered HWND displays only hover chrome / drag target.
    armed: bool,
    visible: bool,
    hovered: bool,
    chrome_visible: bool,
    timer: bool,
    dragging: Option<[i32; 2]>,
    pressed: Option<Click>,
    actions: u8,
    current: String,
    following: String,
    playing: bool,
    sung: u32,
    unsung: u32,
    dpi: u32,
    origin: POINT,
    placed: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            window: HWND::default(),
            input: HWND::default(),
            armed: false,
            visible: false,
            hovered: false,
            chrome_visible: false,
            timer: false,
            dragging: None,
            pressed: None,
            actions: 0,
            current: String::new(),
            following: String::new(),
            playing: false,
            sung: 0xb4f3e9,
            unsung: 0x91a6b5,
            dpi: 96,
            origin: POINT::default(),
            placed: false,
        }
    }
}

pub(super) fn enabled() -> bool {
    PANEL.with_borrow(|s| s.armed)
}

pub(super) fn take_actions() -> u8 {
    PANEL.with_borrow_mut(|s| std::mem::take(&mut s.actions))
}

pub(super) fn enable(open: bool) -> windows::core::Result<()> {
    PANEL.with_borrow_mut(|s| {
        if open && s.window.is_invalid() {
            s.open_window()?;
        }
        s.armed = open;
        if !open {
            s.hide();
            s.actions = 0;
        }
        Ok(())
    })
}

pub(super) fn update(current: &str, following: &str, playing: bool, sung: u32, unsung: u32) {
    PANEL.with_borrow_mut(|s| {
        if !s.armed {
            return;
        }
        // Keep the toggle armed during a subtitle gap or on a lyric-less song.
        // Do not leave even a transparent intercepting HWND on the desktop.
        if current.is_empty() && following.is_empty() {
            s.hide();
            return;
        }
        let next_dpi = unsafe { GetDpiForWindow(s.window) }.max(96);
        let dpi_changed = s.dpi != next_dpi;
        s.dpi = next_dpi;
        let changed = dpi_changed
            || !s.visible
            || s.current != current
            || s.following != following
            || s.sung != sung
            || s.unsung != unsung;
        let transport_changed = s.playing != playing;
        s.playing = playing;
        if changed {
            if s.current != current {
                s.current = current.to_string();
            }
            if s.following != following {
                s.following = following.to_string();
            }
            s.sung = sung;
            s.unsung = unsung;
            if s.paint_lyrics().is_ok() && !s.visible {
                unsafe {
                    let _ = ShowWindow(s.window, SW_SHOWNOACTIVATE);
                }
                s.visible = true;
                s.timer = unsafe { SetTimer(Some(s.input), HOVER_TIMER, HOVER_MS, None) } != 0;
            }
        }
        // Native timer drives immediate hover independently of the playback tick.
        // Also refresh here on initial show, palette or DPI changes.
        if s.visible && (changed || transport_changed || !s.timer) {
            s.refresh_hover(mouse_screen(), dpi_changed || transport_changed);
        }
    });
}

impl Panel {
    fn px(&self, value: i32) -> i32 {
        scale(value, self.dpi)
    }
    fn extent(&self) -> (i32, i32) {
        (self.px(WIDTH), self.px(HEIGHT))
    }
    fn local(&self, mouse: POINT) -> [i32; 2] {
        hit::relative([mouse.x, mouse.y], [self.origin.x, self.origin.y])
    }
    fn hide(&mut self) {
        if self.dragging.take().is_some() && unsafe { GetCapture() } == self.input {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        if self.timer {
            unsafe {
                let _ = KillTimer(Some(self.input), HOVER_TIMER);
            }
        }
        self.timer = false;
        self.visible = false;
        unsafe {
            let _ = ShowWindow(self.window, SW_HIDE);
            let _ = ShowWindow(self.input, SW_HIDE);
        }
        self.hovered = false;
        self.chrome_visible = false;
        self.pressed = None;
    }

    fn refresh_hover(&mut self, mouse: Option<POINT>, repaint: bool) {
        if !self.visible {
            return;
        }
        let (width, height) = self.extent();
        let hovered = self.dragging.is_some()
            || mouse.is_some_and(|mouse| hit::contains([0, 0, width, height], self.local(mouse)));
        let changed = hovered != self.hovered;
        self.hovered = hovered;
        if hovered && (changed || repaint || !self.chrome_visible) {
            if self.paint_input().is_ok() && !self.chrome_visible {
                unsafe {
                    let _ = SetWindowPos(
                        self.input,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
                self.chrome_visible = true;
            }
        } else if !hovered && self.chrome_visible {
            unsafe {
                let _ = ShowWindow(self.input, SW_HIDE);
            }
            self.chrome_visible = false;
            self.pressed = None;
        }
    }

    fn move_drag(&mut self, mouse: POINT) {
        if let Some(anchor) = self.dragging {
            let [x, y] = hit::drag_origin([mouse.x, mouse.y], anchor);
            if x == self.origin.x && y == self.origin.y {
                return;
            }
            self.origin = POINT { x, y };
            unsafe {
                for hwnd in [self.window, self.input] {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        x,
                        y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }

    fn tick(&mut self) {
        let mouse = mouse_screen();
        if self.dragging.is_some() {
            // SetCapture is limited when our non-activating overlay isn't the
            // foreground HWND; polling only while a drag exists fills that gap.
            if let Some(mouse) = mouse {
                self.move_drag(mouse);
            }
            if unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } >= 0 {
                self.finish_drag();
            }
        }
        self.refresh_hover(mouse, false);
    }

    fn finish_drag(&mut self) {
        self.dragging = None;
        self.pressed = None;
        if unsafe { GetCapture() } == self.input {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
    }

    fn open_window(&mut self) -> windows::core::Result<()> {
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let wc = WNDCLASSW {
                hInstance: instance,
                lpszClassName: CLASS,
                lpfnWndProc: Some(window_proc),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            // Class lifetime is the process lifetime, matching the single overlay.
            if RegisterClassW(&wc) == 0 {
                return Err(windows::core::Error::from_thread());
            }
            let mut mouse = POINT::default();
            let _ = GetCursorPos(&mut mouse);
            let monitor = MonitorFromPoint(mouse, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                info.rcWork = RECT {
                    left: 0,
                    top: 0,
                    right: GetSystemMetrics(SM_CXSCREEN).max(WIDTH),
                    bottom: GetSystemMetrics(SM_CYSCREEN).max(HEIGHT),
                };
            }
            let work = info.rcWork;
            let common = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
            let create = |extra, title| {
                CreateWindowExW(
                    common | extra,
                    CLASS,
                    title,
                    WS_POPUP,
                    work.left,
                    work.top,
                    WIDTH,
                    HEIGHT,
                    None,
                    None,
                    Some(instance),
                    None,
                )
            };
            // Always pass through the lyric glyphs in the passive window. The
            // active layer relies on alpha hit-testing across all processes.
            let created = create(WS_EX_TRANSPARENT, w!("BiliMusic 悬浮歌词"));
            let window = match created {
                Ok(window) => window,
                Err(error) => {
                    let _ = UnregisterClassW(CLASS, Some(instance));
                    return Err(error);
                }
            };
            let input = match create(WINDOW_EX_STYLE(0), w!("BiliMusic 悬浮歌词操作")) {
                Ok(input) => input,
                Err(error) => {
                    let _ = DestroyWindow(window);
                    let _ = UnregisterClassW(CLASS, Some(instance));
                    return Err(error);
                }
            };
            self.window = window;
            self.input = input;
            self.dpi = GetDpiForWindow(window).max(96);
            let (width, height) = self.extent();
            if !self.placed {
                self.origin = POINT {
                    x: work.left + (work.right - work.left - width).max(0) / 2,
                    y: (work.bottom - height - self.px(42)).max(work.top),
                };
                self.placed = true;
            }
        }
        Ok(())
    }

    fn paint_lyrics(&self) -> windows::core::Result<()> {
        let (width, height) = self.extent();
        let mut surface = Surface::new(width, height)?;
        let mut image = vec![0u32; (width * height) as usize];
        let lyric_flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
        for (text, baseline, color, direction) in [
            (self.current.as_str(), 29, self.sung, DT_LEFT),
            (self.following.as_str(), 61, self.unsung, DT_RIGHT),
        ] {
            if !text.is_empty() {
                let row = self.rect([13, baseline, WIDTH - 13, baseline + 32]);
                surface.text(text, row, self.px(28), 600, lyric_flags | direction);
                let mask = surface.mask();
                // A small soft offset shadow, not an opaque window backdrop.
                for y in 1..height as usize {
                    for x in 0..width as usize {
                        let src = (y - 1) * width as usize + x;
                        let alpha = ((mask[src] & 255) * 104 / 255) as u8;
                        let index = y * width as usize + x;
                        image[index] = blend(premultiplied(0, alpha), image[index]);
                    }
                }
                apply_mask(&mut image, mask, color);
            }
        }
        surface.mask_mut().copy_from_slice(&image);
        self.present(self.window, &surface, width, height)
    }

    fn paint_input(&self) -> windows::core::Result<()> {
        let (width, height) = self.extent();
        let mut surface = Surface::new(width, height)?;
        let mut image = vec![0u32; (width * height) as usize];
        let mut put = |r: RECT, color: u32, alpha: u8| {
            for y in r.top.max(0)..r.bottom.min(height) {
                for x in r.left.max(0)..r.right.min(width) {
                    image[(y * width + x) as usize] = premultiplied(color, alpha);
                }
            }
        };
        put(self.rect(DRAG_BODY), 0, DRAG_BODY_ALPHA);
        for button in BUTTONS {
            put(self.rect(button.bounds), CHROME, 174);
        }
        for button in BUTTONS {
            let title = if button.action == Click::Play && self.playing {
                "Ⅱ"
            } else {
                button.title
            };
            surface.text(
                title,
                self.rect(button.bounds),
                self.px(13),
                600,
                DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX,
            );
            apply_mask(&mut image, surface.mask(), 0xf3f8fc);
        }
        surface.mask_mut().copy_from_slice(&image);
        self.present(self.input, &surface, width, height)
    }

    fn present(
        &self,
        window: HWND,
        surface: &Surface,
        width: i32,
        height: i32,
    ) -> windows::core::Result<()> {
        unsafe {
            let alpha = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                window,
                None,
                Some(&self.origin),
                Some(&SIZE {
                    cx: width,
                    cy: height,
                }),
                Some(surface.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&alpha),
                ULW_ALPHA,
            )
        }
    }
    fn rect(&self, a: [i32; 4]) -> RECT {
        RECT {
            left: self.px(a[0]),
            top: self.px(a[1]),
            right: self.px(a[2]),
            bottom: self.px(a[3]),
        }
    }
    fn target(&self, mouse: POINT) -> Option<Click> {
        hit::target(self.local(mouse), self.dpi, self.hovered)
    }
}

fn mouse_screen() -> Option<POINT> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point).ok()? };
    Some(point)
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_CLOSE => {
            PANEL.with(|p| {
                if let Ok(mut p) = p.try_borrow_mut() {
                    p.armed = false;
                    p.hide();
                }
            });
            return LRESULT(0);
        }
        WM_TIMER if wp.0 == HOVER_TIMER => {
            PANEL.with(|p| {
                if let Ok(mut p) = p.try_borrow_mut()
                    && p.input == hwnd
                {
                    p.tick();
                }
            });
            return LRESULT(0);
        }
        WM_NCHITTEST => {
            let actionable = PANEL.with(|p| {
                p.try_borrow().ok().is_some_and(|p| {
                    p.input == hwnd && mouse_screen().and_then(|mouse| p.target(mouse)).is_some()
                })
            });
            return LRESULT(if actionable {
                HTCLIENT as isize
            } else {
                HTTRANSPARENT as isize
            });
        }
        WM_SETCURSOR => {
            let target = PANEL.with(|p| {
                let p = p.try_borrow().ok()?;
                if p.input != hwnd {
                    return None;
                }
                mouse_screen().and_then(|mouse| p.target(mouse))
            });
            if let Some(target) = target
                && let Ok(cursor) = unsafe {
                    LoadCursorW(
                        None,
                        if target == Click::Drag {
                            IDC_SIZEALL
                        } else {
                            IDC_HAND
                        },
                    )
                }
            {
                unsafe {
                    SetCursor(Some(cursor));
                }
                return LRESULT(1);
            }
        }
        WM_DPICHANGED => {
            PANEL.with(|p| {
                if let Ok(mut p) = p.try_borrow_mut()
                    && p.window == hwnd
                    && p.visible
                {
                    p.dpi = ((wp.0 & 0xffff) as u32).max(96);
                    let _ = p.paint_lyrics();
                    p.refresh_hover(mouse_screen(), true);
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            if let Some(mouse) = mouse_screen() {
                let drag = PANEL.with(|p| {
                    let Ok(mut p) = p.try_borrow_mut() else {
                        return false;
                    };
                    if p.input != hwnd {
                        return false;
                    }
                    p.pressed = p.target(mouse);
                    if p.pressed == Some(Click::Drag) {
                        p.dragging = Some(p.local(mouse));
                        true
                    } else {
                        false
                    }
                });
                if drag {
                    unsafe {
                        SetCapture(hwnd);
                    }
                }
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            if let Some(mouse) = mouse_screen() {
                PANEL.with(|p| {
                    if let Ok(mut p) = p.try_borrow_mut()
                        && p.input == hwnd
                    {
                        p.move_drag(mouse);
                    }
                });
            }
            return LRESULT(0);
        }
        WM_CANCELMODE => {
            PANEL.with(|p| {
                if let Ok(mut p) = p.try_borrow_mut()
                    && p.input == hwnd
                {
                    p.finish_drag();
                }
            });
        }
        WM_CAPTURECHANGED => {
            // Stay in explicitly initiated drag while the hardware button is
            // held, even if Win32 hands capture back to the foreground app.
            PANEL.with(|p| {
                if let Ok(mut p) = p.try_borrow_mut()
                    && p.input == hwnd
                    && unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } >= 0
                {
                    p.finish_drag();
                }
            });
        }
        WM_LBUTTONUP => {
            PANEL.with(|p| {
                let Ok(mut p) = p.try_borrow_mut() else {
                    return;
                };
                if p.input != hwnd {
                    return;
                }
                if p.dragging.is_some() {
                    if let Some(mouse) = mouse_screen() {
                        p.move_drag(mouse);
                    }
                    p.finish_drag();
                    p.refresh_hover(mouse_screen(), false);
                    return;
                }
                let target = mouse_screen().and_then(|point| p.target(point));
                if target != p.pressed.take() {
                    return;
                }
                match target {
                    Some(Click::Close) => {
                        p.armed = false;
                        p.hide();
                    }
                    Some(Click::Previous) => p.actions |= PREVIOUS,
                    Some(Click::Play) => p.actions |= PLAY_PAUSE,
                    Some(Click::Next) => p.actions |= NEXT,
                    _ => {}
                }
            });
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn premultiplied(color: u32, alpha: u8) -> u32 {
    let alpha = u32::from(alpha);
    let red = ((color >> 16) & 255) * alpha / 255;
    let green = ((color >> 8) & 255) * alpha / 255;
    let blue = (color & 255) * alpha / 255;
    (alpha << 24) | (red << 16) | (green << 8) | blue
}
fn blend(front: u32, back: u32) -> u32 {
    let remain = 255 - (front >> 24);
    [0, 8, 16, 24]
        .into_iter()
        .map(|shift| {
            ((((front >> shift) & 255) + ((back >> shift) & 255) * remain / 255) & 255) << shift
        })
        .fold(0, |whole, byte| whole | byte)
}
fn apply_mask(out: &mut [u32], mask: &[u32], color: u32) {
    for (pixel, coverage) in out.iter_mut().zip(mask) {
        *pixel = blend(premultiplied(color, (coverage & 255) as u8), *pixel);
    }
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    len: usize,
}
impl Surface {
    fn new(width: i32, height: i32) -> windows::core::Result<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Err(windows::core::Error::from_thread());
            }
            let mut bits = ptr::null_mut();
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(bitmap) => bitmap,
                Err(error) => {
                    let _ = DeleteDC(dc);
                    return Err(error);
                }
            };
            let old = SelectObject(dc, HGDIOBJ(bitmap.0));
            Ok(Self {
                dc,
                bitmap,
                old,
                bits: bits.cast(),
                len: (width * height) as usize,
            })
        }
    }
    fn mask(&self) -> &[u32] {
        unsafe { slice::from_raw_parts(self.bits, self.len) }
    }
    fn mask_mut(&mut self) -> &mut [u32] {
        unsafe { slice::from_raw_parts_mut(self.bits, self.len) }
    }
    fn text(
        &mut self,
        text: &str,
        mut rect: RECT,
        size: i32,
        weight: i32,
        flags: DRAW_TEXT_FORMAT,
    ) {
        self.mask_mut().fill(0);
        let mut wide: Vec<_> = text.encode_utf16().collect();
        unsafe {
            let font = CreateFontW(
                -size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                DEFAULT_PITCH.0 as u32,
                w!("Segoe UI"),
            );
            let old = SelectObject(self.dc, HGDIOBJ(font.0));
            SetBkMode(self.dc, TRANSPARENT);
            SetTextColor(self.dc, COLORREF(0xffffff));
            DrawTextW(self.dc, &mut wide, &mut rect, flags);
            let _ = GdiFlush();
            SelectObject(self.dc, old);
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_layer_keeps_empty_pixels_and_preserves_color() {
        assert_eq!(premultiplied(0xb4f3e9, 0), 0);
        assert_eq!(premultiplied(0xb4f3e9, 255), 0xffb4f3e9);
        assert_eq!(blend(0, 0x57302010), 0x57302010);
        assert_eq!(blend(0xff208040, 0x57302010), 0xff208040);
    }

    #[test]
    fn coordinates_scale_for_windows_display_dpi() {
        assert_eq!(scale(32, 96), 32);
        assert_eq!(scale(32, 144), 48);
        assert_eq!(scale(WIDTH, 192), 2 * WIDTH);
    }
}
