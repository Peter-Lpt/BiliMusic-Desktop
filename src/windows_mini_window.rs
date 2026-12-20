//! Compact chrome is applied to the existing GPUI HWND, not a new window.
//! GPUI 0.2.2 retains the main window's stored min size and sends another
//! SetWindowPos on WM_DPICHANGED. Override both constraints only in mini mode.
use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT, DWMWCP_ROUND,
                DWM_WINDOW_CORNER_PREFERENCE, DwmSetWindowAttribute,
            },
            Gdi::{CreateRoundRectRgn, DeleteObject, ScreenToClient, SetWindowRgn},
        },
        UI::{
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::GetCapture,
            Shell::{DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                DefWindowProcW, GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetWindowLongW,
                GetWindowPlacement, GetWindowRect, HTCAPTION, HTCLIENT, HWND_NOTOPMOST,
                HWND_TOPMOST, IsIconic, IsZoomed, MINMAXINFO, PostMessageW, SC_MAXIMIZE, SC_MOVE,
                SW_HIDE, SW_RESTORE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
                SetWindowLongW, SetWindowPlacement, SetWindowPos, ShowWindow, WINDOWPLACEMENT,
                WINDOWPOS, WM_APP, WM_CLOSE, WM_DPICHANGED, WM_GETMINMAXINFO, WM_NCCALCSIZE,
                WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_SYSCOMMAND,
                WM_WINDOWPOSCHANGING, WS_CAPTION, WS_EX_TOPMOST, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
                WS_SYSMENU, WS_THICKFRAME,
            },
        },
    },
    core::{Error, HRESULT, Result},
};

const SUBCLASS_ID: usize = 0x424d_6d69;
const REASSERT_MINI: u32 = WM_APP + 0x362;
const FRAME: i32 =
    (WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0) as i32;

#[derive(Clone, Copy)]
pub(super) struct MainPlacement {
    placement: WINDOWPLACEMENT,
    style: i32,
    was_topmost: bool,
}

pub(super) fn handle(window: &Window) -> Option<HWND> {
    let native = HasWindowHandle::window_handle(window).ok()?;
    match native.as_raw() {
        RawWindowHandle::Win32(raw) => Some(HWND(raw.hwnd.get() as *mut _)),
        _ => None,
    }
}

fn logical_scale(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1. } else { dpi as f32 / 96. }
}
fn pixels(hwnd: HWND) -> (i32, i32) {
    let scale = logical_scale(hwnd);
    let mut height = 72;
    unsafe {
        let _ = GetWindowSubclass(hwnd, Some(mini_proc), SUBCLASS_ID, Some(&mut height));
    }
    (
        (480. * scale).round() as i32,
        (height as f32 * scale).round() as i32,
    )
}
pub(super) fn resize(hwnd: HWND, height: usize) -> Result<()> {
    let mut previous = 72;
    unsafe {
        if !GetWindowSubclass(hwnd, Some(mini_proc), SUBCLASS_ID, Some(&mut previous)).as_bool()
            || !SetWindowSubclass(hwnd, Some(mini_proc), SUBCLASS_ID, height).as_bool()
        {
            return Err(compact_error());
        }
    }
    if let Err(e) = repair(hwnd) {
        unsafe {
            let _ = SetWindowSubclass(hwnd, Some(mini_proc), SUBCLASS_ID, previous);
        }
        let _ = repair(hwnd);
        return Err(e);
    }
    Ok(())
}
fn compact_error() -> Error {
    Error::from(HRESULT(0x80004005_u32 as i32))
}

fn round_corners(hwnd: HWND) -> Result<()> {
    let preference = DWMWCP_ROUND;
    let native = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&preference).cast(),
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        )
    }
    .is_ok();
    if native {
        unsafe {
            let _ = SetWindowRgn(hwnd, None, true);
        }
        return Ok(());
    }
    // Windows 10 lacks the DWM corner preference; clip with a rounded region instead.
    let (width, height) = pixels(hwnd);
    let radius = (10. * logical_scale(hwnd)).round() as i32;
    let region = unsafe { CreateRoundRectRgn(0, 0, width + 1, height + 1, radius * 2, radius * 2) };
    if region.0.is_null() {
        return Err(compact_error());
    }
    if unsafe { SetWindowRgn(hwnd, Some(region), true) } == 0 {
        unsafe {
            let _ = DeleteObject(region.into());
        }
        return Err(compact_error());
    }
    Ok(())
}

fn reset_corners(hwnd: HWND) {
    let preference = DWMWCP_DEFAULT;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&preference).cast(),
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        let _ = SetWindowRgn(hwnd, None, true);
    }
}

pub(super) fn compact(hwnd: HWND) -> bool {
    let mut client = RECT::default();
    let (width, height) = pixels(hwnd);
    unsafe {
        GetWindowSubclass(hwnd, Some(mini_proc), SUBCLASS_ID, None).as_bool()
            && GetClientRect(hwnd, &mut client).is_ok()
            && client.right - client.left == width
            && client.bottom - client.top == height
            && GetWindowLongW(hwnd, GWL_STYLE) & FRAME == 0
            && GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as i32 != 0
    }
}

fn trace(hwnd: HWND, action: &str) {
    if std::env::var_os("BM_ISOLATED_FIXTURE").is_none()
        && std::env::var_os("BM_WINDOWS_MINI_TRACE").is_none()
    {
        return;
    }
    let mut client = RECT::default();
    let mut outer = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut client);
        let _ = GetWindowRect(hwnd, &mut outer);
        eprintln!(
            "windows mini {action}: dpi={} client={}x{} outer={}x{} no_frame={} topmost={} valid={}",
            GetDpiForWindow(hwnd),
            client.right - client.left,
            client.bottom - client.top,
            outer.right - outer.left,
            outer.bottom - outer.top,
            GetWindowLongW(hwnd, GWL_STYLE) & FRAME == 0,
            GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as i32 != 0,
            compact(hwnd)
        );
    }
}

pub(super) fn repair(hwnd: HWND) -> Result<()> {
    if compact(hwnd) {
        return round_corners(hwnd);
    }
    let (width, height) = pixels(hwnd);
    unsafe {
        if !GetWindowSubclass(hwnd, Some(mini_proc), SUBCLASS_ID, None).as_bool() {
            return Err(compact_error());
        }
        SetWindowLongW(hwnd, GWL_STYLE, GetWindowLongW(hwnd, GWL_STYLE) & !FRAME);
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            width,
            height,
            SWP_NOMOVE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )?;
    }
    trace(hwnd, "frame");
    if compact(hwnd) {
        round_corners(hwnd)
    } else {
        Err(compact_error())
    }
}

pub(super) fn restore(hwnd: HWND, main: MainPlacement) -> Result<()> {
    reset_corners(hwnd);
    unsafe {
        let _ = RemoveWindowSubclass(hwnd, Some(mini_proc), SUBCLASS_ID);
        SetWindowLongW(hwnd, GWL_STYLE, main.style);
        let result = SetWindowPos(
            hwnd,
            Some(if main.was_topmost {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            }),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        let placement = SetWindowPlacement(hwnd, &main.placement);
        result.and(placement)
    }
}

pub(super) fn enter(hwnd: HWND) -> Result<MainPlacement> {
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    let main = unsafe {
        GetWindowPlacement(hwnd, &mut placement)?;
        let main = MainPlacement {
            placement,
            style: GetWindowLongW(hwnd, GWL_STYLE),
            was_topmost: GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as i32 != 0,
        };
        if IsZoomed(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        if !SetWindowSubclass(hwnd, Some(mini_proc), SUBCLASS_ID, 72).as_bool() {
            let _ = SetWindowPlacement(hwnd, &main.placement);
            return Err(compact_error());
        }
        main
    };
    match repair(hwnd) {
        Ok(()) => Ok(main),
        Err(e) => {
            let _ = restore(hwnd, main);
            Err(e)
        }
    }
}

pub(super) fn hide(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn draggable_body(x: f32, y: f32) -> bool {
    (76. ..282.).contains(&x) && (0. ..47.).contains(&y)
}

unsafe extern "system" fn mini_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    unsafe {
        match message {
            WM_GETMINMAXINFO => {
                let forwarded = DefSubclassProc(hwnd, message, wparam, lparam);
                if let Some(info) = (lparam.0 as *mut MINMAXINFO).as_mut() {
                    let (x, y) = pixels(hwnd);
                    info.ptMinTrackSize = POINT { x, y };
                    info.ptMaxTrackSize = POINT { x, y };
                }
                forwarded
            }
            WM_WINDOWPOSCHANGING => {
                let forwarded = DefSubclassProc(hwnd, message, wparam, lparam);
                if let Some(position) = (lparam.0 as *mut WINDOWPOS).as_mut()
                    && !position.flags.contains(SWP_NOSIZE)
                    && !IsIconic(hwnd).as_bool()
                {
                    (position.cx, position.cy) = pixels(hwnd);
                }
                forwarded
            }
            // The entire 480×72 rectangle is client space while this subclass exists.
            WM_NCCALCSIZE => LRESULT(0),
            WM_NCHITTEST => {
                let mut point = POINT {
                    x: lparam.0 as i16 as i32,
                    y: (lparam.0 >> 16) as i16 as i32,
                };
                let scale = logical_scale(hwnd);
                if GetCapture().is_invalid()
                    && ScreenToClient(hwnd, &mut point).as_bool()
                    && draggable_body(point.x as f32 / scale, point.y as f32 / scale)
                {
                    LRESULT(HTCAPTION as isize)
                } else {
                    LRESULT(HTCLIENT as isize)
                }
            }
            WM_NCLBUTTONDOWN if wparam.0 == HTCAPTION as usize => {
                // Delegate to the shell's regular caption move loop, preserving snap/multi-monitor dragging.
                DefWindowProcW(
                    hwnd,
                    WM_SYSCOMMAND,
                    WPARAM((SC_MOVE | HTCAPTION) as usize),
                    lparam,
                )
            }
            WM_NCLBUTTONDBLCLK if wparam.0 == HTCAPTION as usize => LRESULT(0),
            WM_SYSCOMMAND if wparam.0 & 0xfff0 == SC_MAXIMIZE as usize => LRESULT(0),
            WM_DPICHANGED => {
                let forwarded = DefSubclassProc(hwnd, message, wparam, lparam);
                // GPUI's DPI handler may resize using the original non-client geometry.
                let _ = PostMessageW(Some(hwnd), REASSERT_MINI, WPARAM(0), LPARAM(0));
                forwarded
            }
            REASSERT_MINI => {
                if !IsIconic(hwnd).as_bool() {
                    let _ = repair(hwnd);
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                hide(hwnd);
                LRESULT(0)
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(mini_proc), SUBCLASS_ID);
                DefSubclassProc(hwnd, message, wparam, lparam)
            }
            _ => DefSubclassProc(hwnd, message, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::draggable_body;
    #[test]
    fn native_drag_skips_controls_and_seek_rail() {
        for point in [(76., 3.), (150., 24.), (281., 46.)] {
            assert!(draggable_body(point.0, point.1));
        }
        for point in [
            (14., 26.),
            (47., 26.),
            (282., 26.),
            (295., 20.),
            (100., 49.),
            (-1., 22.),
        ] {
            assert!(!draggable_body(point.0, point.1));
        }
    }
}
