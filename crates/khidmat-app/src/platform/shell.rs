//! The window and tray's OS helpers (Raasta's `platform/mod.rs`): DPI awareness, the screen's work area, the taskbar
//! theme, window corners, tray notifications, and opening a file, folder or URL.

/// The screen Khidmat opens on: the primary one, or the one at `--screen-at X,Y` (a test flag for the UI audit).
pub static SCREEN_AT: std::sync::OnceLock<(i32, i32)> = std::sync::OnceLock::new();

/// Per-monitor DPI awareness before any window exists, so the work area and DPI below are real pixels.
pub fn dpi_aware() {
    imp::dpi_aware()
}

/// That screen's work area in physical pixels (x, y, width, height) and its DPI scale (1.0 = 96 dpi).
pub fn work_area() -> ((i32, i32, i32, i32), f32) {
    imp::work_area()
}

/// True when the taskbar is light (the tray badge's background).
pub fn taskbar_light() -> bool {
    imp::taskbar_light()
}

/// Windows 11 rounds the window's corners.
pub fn round_corners(hwnd: isize) {
    imp::round_corners(hwnd)
}

/// A tray notification on Slint's tray icon (the first close, UI-SPEC).
pub fn notify(title: &str, text: &str) {
    imp::notify(title, text)
}

/// Opens a file, folder or URL with its default program.
pub fn open(target: &str) -> bool {
    imp::open(target)
}

#[cfg(windows)]
mod imp {
    use super::SCREEN_AT;
    use crate::platform::wide;
    use std::ptr::null;
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
    use windows_sys::Win32::UI::HiDpi::{
        GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
    };

    pub fn dpi_aware() {
        // SAFETY: no pointers; fails harmlessly when already set.
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    }

    pub fn work_area() -> ((i32, i32, i32, i32), f32) {
        let (x, y) = SCREEN_AT.get().copied().unwrap_or((0, 0));
        // SAFETY: plain out-parameters with their sizes set.
        unsafe {
            let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTOPRIMARY);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            let r = if GetMonitorInfoW(monitor, &mut info) != 0 {
                info.rcWork
            } else {
                std::mem::zeroed()
            };
            let (mut dx, mut dy) = (96u32, 96u32);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            (
                (r.left, r.top, r.right - r.left, r.bottom - r.top),
                dx.max(96) as f32 / 96.0,
            )
        }
    }

    /// `SystemUsesLightTheme`: the taskbar follows "Windows mode", not the app mode.
    pub fn taskbar_light() -> bool {
        use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let name = wide("SystemUsesLightTheme");
        let mut value: u32 = 0;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: valid NUL-terminated strings and a DWORD-sized out buffer whose size is passed.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut value as *mut u32).cast(),
                &mut size,
            )
        };
        status == 0 && value != 0
    }

    pub fn round_corners(hwnd: isize) {
        use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
        let pref = DWMWCP_ROUND;
        // SAFETY: a live window handle and a DWORD-sized attribute.
        unsafe {
            DwmSetWindowAttribute(
                hwnd as HWND,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&pref as *const i32).cast(),
                size_of::<i32>() as u32,
            )
        };
    }

    /// On Slint's own tray icon (its hidden window, uID 1): Slint 1.18's tray has no notification API.
    pub fn notify(title: &str, text: &str) {
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;
        use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIF_INFO, NIM_MODIFY, NOTIFYICONDATAW};
        use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId, HWND_MESSAGE};
        let class = wide("SlintSystemTrayWindow");
        // SAFETY: NUL-terminated strings, a zeroed struct with its size set, and fixed-size copies into its buffers.
        unsafe {
            let mut hwnd: HWND = std::ptr::null_mut();
            loop {
                hwnd = FindWindowExW(HWND_MESSAGE, hwnd, class.as_ptr(), null());
                let mut pid = 0;
                if hwnd.is_null() || (GetWindowThreadProcessId(hwnd, &mut pid) != 0 && pid == GetCurrentProcessId()) {
                    break;
                }
            }
            if hwnd.is_null() {
                return;
            }
            let mut data: NOTIFYICONDATAW = std::mem::zeroed();
            data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            data.hWnd = hwnd;
            data.uID = 1;
            data.uFlags = NIF_INFO;
            for (dst, src) in [(&mut data.szInfoTitle[..], title), (&mut data.szInfo[..], text)] {
                let n = dst.len() - 1;
                for (d, s) in dst.iter_mut().take(n).zip(src.encode_utf16()) {
                    *d = s;
                }
            }
            Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }

    /// `ShellExecuteW` "open"; it returns a value above 32 on success.
    pub fn open(target: &str) -> bool {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let verb = wide("open");
        let file = wide(target);
        // SAFETY: NUL-terminated strings that outlive the call.
        let r = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        r as isize > 32
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn dpi_aware() {}
    pub fn work_area() -> ((i32, i32, i32, i32), f32) {
        ((0, 0, 1920, 1040), 1.0)
    }
    pub fn taskbar_light() -> bool {
        false
    }
    pub fn round_corners(_: isize) {}
    pub fn notify(_: &str, _: &str) {}
    pub fn open(_: &str) -> bool {
        false
    }
}
