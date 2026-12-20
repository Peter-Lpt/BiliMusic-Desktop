//! Native Windows decoration and notification-area integration for the existing GPUI HWND.
use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{cell::Cell, mem::size_of, time::Instant};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Dwm::{
            DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
            DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Controls::LoadIconWithScaleDown,
            HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
            Shell::{
                DefSubclassProc, GetWindowSubclass, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP,
                NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETFOCUS, NIM_SETVERSION, NIN_SELECT,
                NOTIFYICON_VERSION_4, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER, RemoveWindowSubclass,
                SetWindowSubclass, Shell_NotifyIconGetRect, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, FLASHW_TRAY, FLASHWINFO,
                FlashWindowEx, GetCursorPos, HICON, ICON_BIG, ICON_SMALL, IsIconic, IsWindow,
                IsWindowVisible, MF_STRING, PostMessageW, RegisterWindowMessageW, SM_CXICON,
                SM_CXSMICON, SM_CYICON, SM_CYSMICON, SPI_GETHIGHCONTRAST, SW_RESTORE, SW_SHOW,
                SendMessageW, SetForegroundWindow, ShowWindow, SystemParametersInfoW, TPM_NONOTIFY,
                TPM_RETURNCMD, TPM_RIGHTBUTTON, TPMPARAMS, TrackPopupMenuEx, WM_APP,
                WM_CONTEXTMENU, WM_DPICHANGED, WM_LBUTTONUP, WM_NCDESTROY, WM_NULL, WM_RBUTTONUP,
                WM_SETICON, WM_SETTINGCHANGE, WM_THEMECHANGED,
            },
        },
    },
    core::{PCWSTR, w},
};

const ICON_RESOURCE: u16 = 101;
const TRAY_ICON_ID: u32 = 1;
const TRAY_MESSAGE: u32 = WM_APP + 0x361;
const SUBCLASS_ID: usize = 0x424d_7368;
const NIN_KEYSELECT_VALUE: u32 = NIN_SELECT | 1;

const MENU_SHOW: u32 = 1;
const MENU_QUIT: u32 = 2;

thread_local! {
    static QUIT_WINDOW: Cell<Option<HWND>> = const { Cell::new(None) };
}

/// Called by the GPUI app tick, never while inside a native menu callback.
pub(super) fn take_quit_request() -> bool {
    let Some(hwnd) = QUIT_WINDOW.with(|intent| intent.take()) else {
        return false;
    };
    unsafe {
        let mut data = 0usize;
        if !GetWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID, Some(&mut data)).as_bool() {
            return false;
        }
        let state = &*(data as *const Shell);
        state.quitting.set(true);
        delete_tray(hwnd, state);
    }
    true
}

struct Shell {
    taskbar_created: u32,
    read_theme: Cell<Option<bool>>,
    request_dark: Cell<bool>,
    retry_at: Cell<Option<Instant>>,
    tray_present: Cell<bool>,
    modern_callback: Cell<bool>,
    quitting: Cell<bool>,
    big: Cell<HICON>,
    small: Cell<HICON>,
    dpi: Cell<u32>,
}

pub(super) fn refresh(window: &Window, light: bool) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    // Refresh is called on the GPUI thread that owns the HWND. The subclass is
    // installed once and owns its state until WM_NCDESTROY.
    unsafe {
        let mut data = 0usize;
        if !GetWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID, Some(&mut data)).as_bool() {
            let state = Box::new(Shell {
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                read_theme: Cell::new(None),
                request_dark: Cell::new(!light),
                retry_at: Cell::new(None),
                tray_present: Cell::new(false),
                modern_callback: Cell::new(false),
                quitting: Cell::new(false),
                big: Cell::new(HICON::default()),
                small: Cell::new(HICON::default()),
                dpi: Cell::new(0),
            });
            data = Box::into_raw(state) as usize;
            if !SetWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID, data).as_bool() {
                drop(Box::from_raw(data as *mut Shell));
                return;
            }
        }
        let state = &*(data as *const Shell);
        if state.request_dark.replace(!light) != !light || state.read_theme.get().is_none() {
            apply_theme(hwnd, state);
        }
        update_icons(hwnd, state);
        if !state.tray_present.get()
            && state
                .retry_at
                .get()
                .is_none_or(|last| last.elapsed().as_secs() >= 3)
        {
            add_tray(hwnd, state);
        }
    }
}

unsafe fn apply_theme(hwnd: HWND, state: &Shell) {
    unsafe {
        let mut contrast = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        let contrast_on = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&mut contrast as *mut HIGHCONTRASTW).cast()),
            Default::default(),
        )
        .is_ok()
            && contrast.dwFlags.contains(HCF_HIGHCONTRASTON);
        let dark = state.request_dark.get() && !contrast_on;
        if state.read_theme.replace(Some(dark)) == Some(dark) {
            return;
        }
        let flag = i32::from(dark);
        let value = (&flag as *const i32).cast();
        let size = size_of::<i32>() as u32;
        // 20 is the documented attribute; older Windows 10 builds used 19.
        if DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, value, size).is_err() {
            let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(19), value, size);
        }
        // Windows 11's documented caption colors keep an explicit in-app dark
        // theme dark even when Windows itself is light. Reset both to the OS
        // defaults for light/high-contrast; Win10 ignores these newer attrs.
        const SYSTEM_COLOR: u32 = 0xffff_ffff;
        let (caption, text) = if dark {
            (0x231a10u32, 0xf6f0e8u32)
        } else {
            (SYSTEM_COLOR, SYSTEM_COLOR)
        };
        for (attribute, color) in [(DWMWA_CAPTION_COLOR, caption), (DWMWA_TEXT_COLOR, text)] {
            let _ = DwmSetWindowAttribute(
                hwnd,
                attribute,
                (&color as *const u32).cast(),
                size_of::<u32>() as u32,
            );
        }
    }
}

unsafe fn resource_icon(width: i32, height: i32) -> Option<HICON> {
    unsafe {
        let module = GetModuleHandleW(PCWSTR::null()).ok()?;
        // MAKEINTRESOURCEW(ICON_RESOURCE): this is an ordinal, not a string pointer.
        let name = PCWSTR(usize::from(ICON_RESOURCE) as *const u16);
        LoadIconWithScaleDown(Some(HINSTANCE(module.0)), name, width, height).ok()
    }
}

unsafe fn update_icons(hwnd: HWND, state: &Shell) {
    unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96);
        if state.dpi.get() == dpi {
            return;
        }
        let Some(big) = resource_icon(
            GetSystemMetricsForDpi(SM_CXICON, dpi),
            GetSystemMetricsForDpi(SM_CYICON, dpi),
        ) else {
            return;
        };
        let Some(small) = resource_icon(
            GetSystemMetricsForDpi(SM_CXSMICON, dpi),
            GetSystemMetricsForDpi(SM_CYSMICON, dpi),
        ) else {
            let _ = DestroyIcon(big);
            return;
        };
        state.dpi.set(dpi);
        let old_big = state.big.replace(big);
        let old_small = state.small.replace(small);
        let _ = SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_BIG as usize)),
            Some(LPARAM(big.0 as isize)),
        );
        let _ = SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_SMALL as usize)),
            Some(LPARAM(small.0 as isize)),
        );
        if state.tray_present.get() {
            let mut notice = notification(hwnd);
            notice.uFlags = NIF_ICON;
            notice.hIcon = small;
            if !Shell_NotifyIconW(NIM_MODIFY, &notice).as_bool() {
                state.tray_present.set(false);
                state.retry_at.set(None);
            }
        }
        free_icon(old_big);
        free_icon(old_small);
    }
}

unsafe fn free_icon(icon: HICON) {
    if !icon.0.is_null() {
        let _ = unsafe { DestroyIcon(icon) };
    }
}

fn notification(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        ..Default::default()
    }
}

unsafe fn add_tray(hwnd: HWND, state: &Shell) {
    unsafe {
        if state.quitting.get() {
            return;
        }
        state.retry_at.set(Some(Instant::now()));
        let icon = state.small.get();
        if icon.0.is_null() {
            return;
        }
        let mut notice = notification(hwnd);
        notice.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        notice.uCallbackMessage = TRAY_MESSAGE;
        notice.hIcon = icon;
        let mut tooltip = [0; 128];
        for (dest, value) in tooltip.iter_mut().zip("BiliMusic".encode_utf16()) {
            *dest = value;
        }
        notice.szTip = tooltip;
        let added = Shell_NotifyIconW(NIM_ADD, &notice).as_bool();
        state.tray_present.set(added);
        if added {
            notice.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            state
                .modern_callback
                .set(Shell_NotifyIconW(NIM_SETVERSION, &notice).as_bool());
        }
    }
}

fn delete_tray(hwnd: HWND, state: &Shell) {
    if state.tray_present.replace(false) {
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &notification(hwnd)) };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrayAction {
    Show,
    Menu,
}

fn tray_action(modern: bool, wparam: WPARAM, lparam: LPARAM) -> Option<TrayAction> {
    if modern {
        let packed = lparam.0 as u32;
        if packed >> 16 != TRAY_ICON_ID {
            return None;
        }
        match packed & 0xffff {
            NIN_SELECT | NIN_KEYSELECT_VALUE => Some(TrayAction::Show),
            // In a version-four WM_CONTEXTMENU notification, wParam is
            // undefined (unlike the native mouse notifications).
            WM_CONTEXTMENU => Some(TrayAction::Menu),
            _ => None,
        }
    } else if wparam.0 == TRAY_ICON_ID as usize {
        match lparam.0 as u32 {
            WM_LBUTTONUP => Some(TrayAction::Show),
            WM_RBUTTONUP | WM_CONTEXTMENU => Some(TrayAction::Menu),
            _ => None,
        }
    } else {
        None
    }
}

fn menu_origin(icon: RECT) -> (i32, i32) {
    (
        icon.left + (icon.right - icon.left) / 2,
        icon.top + (icon.bottom - icon.top) / 2,
    )
}

unsafe fn tray_menu(hwnd: HWND) {
    unsafe {
        let identifier = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            ..Default::default()
        };
        let exclude = Shell_NotifyIconGetRect(&identifier)
            .ok()
            .map(|rect| TPMPARAMS {
                cbSize: size_of::<TPMPARAMS>() as u32,
                rcExclude: rect,
            });
        let position = exclude
            .as_ref()
            .map(|params| menu_origin(params.rcExclude))
            .or_else(|| {
                let mut cursor = POINT::default();
                GetCursorPos(&mut cursor).ok().map(|_| (cursor.x, cursor.y))
            });
        let Some((x, y)) = position else {
            return;
        };
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let command = if AppendMenuW(menu, MF_STRING, MENU_SHOW as usize, w!("显示 BiliMusic"))
            .is_ok()
            && AppendMenuW(menu, MF_STRING, MENU_QUIT as usize, w!("退出 BiliMusic")).is_ok()
        {
            // Required for native popup dismissal. Do not restore or show the
            // underlying player just to open the menu.
            let _ = SetForegroundWindow(hwnd);
            TrackPopupMenuEx(
                menu,
                TPM_RETURNCMD.0 | TPM_NONOTIFY.0 | TPM_RIGHTBUTTON.0,
                x,
                y,
                hwnd,
                exclude.as_ref().map(std::ptr::from_ref),
            )
            .0 as u32
        } else {
            0
        };
        let _ = DestroyMenu(menu);
        if !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        // Required for the next popup to dismiss properly after focus moved.
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        match command {
            MENU_SHOW => show_app(hwnd),
            MENU_QUIT => QUIT_WINDOW.with(|intent| intent.set(Some(hwnd))),
            _ => {
                let _ = Shell_NotifyIconW(NIM_SETFOCUS, &notification(hwnd));
            }
        }
    }
}

unsafe fn show_app(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else if !IsWindowVisible(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        if !SetForegroundWindow(hwnd).as_bool() {
            let info = FLASHWINFO {
                cbSize: size_of::<FLASHWINFO>() as u32,
                hwnd,
                dwFlags: FLASHW_TRAY,
                uCount: 2,
                dwTimeout: 0,
            };
            let _ = FlashWindowEx(&info);
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _subclass: usize,
    data: usize,
) -> LRESULT {
    unsafe {
        if message == WM_NCDESTROY {
            let state = Box::from_raw(data as *mut Shell);
            let _ = RemoveWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID);
            delete_tray(hwnd, &state);
            let handled = DefSubclassProc(hwnd, message, wparam, lparam);
            free_icon(state.big.get());
            free_icon(state.small.get());
            return handled;
        }
        let state = &*(data as *const Shell);
        if message == TRAY_MESSAGE {
            if state.tray_present.get() && !state.quitting.get() {
                match tray_action(state.modern_callback.get(), wparam, lparam) {
                    Some(TrayAction::Show) => show_app(hwnd),
                    Some(TrayAction::Menu) => tray_menu(hwnd),
                    None => {}
                }
            }
            return LRESULT(0);
        }
        if message != 0 && message == state.taskbar_created {
            state.tray_present.set(false);
            add_tray(hwnd, state);
            return LRESULT(0);
        }
        // Keep GPUI in control of all frame, input, close, and DPI messages.
        // Re-evaluate system high contrast/theming on its normal broadcasts.
        if matches!(message, WM_THEMECHANGED | WM_SETTINGCHANGE) {
            apply_theme(hwnd, state);
        } else if message == WM_DPICHANGED {
            update_icons(hwnd, state);
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn event(id: u32, action: u32) -> LPARAM {
        LPARAM(((id << 16) | action) as isize)
    }

    #[test]
    fn tray_activation_accepts_only_our_icon_for_mouse_or_keyboard() {
        for action in [NIN_SELECT, NIN_KEYSELECT_VALUE] {
            assert_eq!(
                tray_action(true, WPARAM(0), event(TRAY_ICON_ID, action)),
                Some(TrayAction::Show)
            );
            assert_eq!(
                tray_action(true, WPARAM(0), event(TRAY_ICON_ID + 1, action)),
                None
            );
        }
        assert_eq!(
            tray_action(
                false,
                WPARAM(TRAY_ICON_ID as usize),
                LPARAM(WM_LBUTTONUP as isize)
            ),
            Some(TrayAction::Show)
        );
        assert_eq!(
            tray_action(false, WPARAM(2), LPARAM(WM_LBUTTONUP as isize)),
            None
        );
    }

    #[test]
    fn context_menu_ignores_undefined_wparam_and_anchors_by_signed_icon_rect() {
        for wparam in [WPARAM(0), WPARAM(usize::MAX), WPARAM(0x1234_abcd)] {
            assert_eq!(
                tray_action(true, wparam, event(TRAY_ICON_ID, WM_CONTEXTMENU)),
                Some(TrayAction::Menu)
            );
        }
        assert_eq!(
            menu_origin(RECT {
                left: -1920,
                right: -1880,
                top: -240,
                bottom: -208
            }),
            (-1900, -224)
        );
        assert_eq!(tray_action(true, WPARAM(0), event(2, WM_CONTEXTMENU)), None);
        assert_eq!(
            tray_action(true, WPARAM(0), event(TRAY_ICON_ID, WM_RBUTTONUP)),
            None
        );
        for action in [WM_RBUTTONUP, WM_CONTEXTMENU] {
            assert_eq!(
                tray_action(false, WPARAM(1), LPARAM(action as isize)),
                Some(TrayAction::Menu)
            );
            assert_eq!(tray_action(false, WPARAM(2), LPARAM(action as isize)), None);
        }
    }
}
