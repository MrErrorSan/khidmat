//! A hidden top-level window that hears the close request which Windows (sign-out), the setup and the uninstaller send.
//! The setup finds the running app by its class, `Khidmat.Events` (packaging/windows/Khidmat.iss: keep them in step).

/// `on_close` runs on this window's thread and must have asked the app to end when it returns.
pub fn on_close_request(on_close: impl Fn() + Send + Sync + 'static) {
    imp::on_close_request(Box::new(on_close));
}

#[cfg(windows)]
mod imp {
    use crate::platform::wide;
    use std::ptr::{null, null_mut};
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW, MSG, WM_ENDSESSION,
        WM_QUERYENDSESSION, WNDCLASSW, WS_OVERLAPPED,
    };

    type OnClose = Box<dyn Fn() + Send + Sync>;
    static ON_CLOSE: OnceLock<OnClose> = OnceLock::new();

    pub fn on_close_request(on_close: OnClose) {
        let _ = ON_CLOSE.set(on_close);
        let _ = std::thread::Builder::new().name("khidmat-events".into()).spawn(|| {
            let class = wide("Khidmat.Events");
            // SAFETY: the class name outlives both calls; a standard message loop for this thread's window.
            unsafe {
                let instance = GetModuleHandleW(null());
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(wnd_proc),
                    hInstance: instance,
                    lpszClassName: class.as_ptr(),
                    ..std::mem::zeroed()
                };
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    null(),
                    WS_OVERLAPPED,
                    0,
                    0,
                    0,
                    0,
                    null_mut(),
                    null_mut(),
                    instance,
                    null(),
                );
                if hwnd.is_null() {
                    return;
                }
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&msg);
                }
            }
        });
    }

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_QUERYENDSESSION => return 1,
            WM_ENDSESSION if wparam != 0 => {
                if let Some(on_close) = ON_CLOSE.get() {
                    on_close();
                }
                // Windows may end the process once this returns; the main thread exits it first.
                std::thread::sleep(std::time::Duration::from_secs(1));
                return 0;
            }
            _ => {}
        }
        // SAFETY: the message as Windows sent it.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn on_close_request(_: Box<dyn Fn() + Send + Sync>) {}
}
