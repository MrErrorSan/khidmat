//! The one elevated path (D6): run this exe as `--elevated "<job>"` as admin, wait, and return its exit code.
//! Windows: `ShellExecuteExW` verb `runas` (one UAC prompt). Linux: `pkexec` in v0.2.

use super::ElevateError;
use std::path::Path;

pub fn run(job: &Path) -> Result<i32, ElevateError> {
    imp::run(job)
}

/// The helper holds this until it ends: it can outlive the app that started it, and an update must not replace the exe
/// under it.
pub fn hold_job() {
    imp::hold_job();
}

/// A helper runs, started by this copy of the app or an earlier one.
pub fn job_runs() -> bool {
    imp::job_runs()
}

/// The setup is replacing this program.
pub fn setup_runs() -> bool {
    imp::setup_runs()
}

/// The helper's command line after the exe.
fn params(job: &Path) -> String {
    format!("--elevated \"{}\"", job.display())
}

#[cfg(windows)]
mod imp {
    use super::ElevateError;
    use crate::platform::wide;
    use std::path::Path;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED};
    use windows_sys::Win32::System::Threading::{CreateMutexW, GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    const JOB: &str = "Khidmat.Helper";

    pub fn hold_job() {
        // SAFETY: NUL-terminated name, default security. The handle is left open on purpose.
        unsafe { CreateMutexW(std::ptr::null(), 0, wide(JOB).as_ptr()) };
    }

    pub fn job_runs() -> bool {
        updater::mutex_exists(JOB)
    }

    pub fn setup_runs() -> bool {
        updater::mutex_exists("Khidmat.Setup")
    }

    pub fn run(job: &Path) -> Result<i32, ElevateError> {
        let exe = std::env::current_exe().map_err(|e| ElevateError::Os(e.raw_os_error().unwrap_or(0)))?;
        let verb = wide("runas");
        let file = wide(&exe.to_string_lossy());
        let params = wide(&super::params(job));
        // SAFETY: a zeroed struct with its size set; the strings outlive the call; the process handle is closed here.
        unsafe {
            let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
            info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
            info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
            info.lpVerb = verb.as_ptr();
            info.lpFile = file.as_ptr();
            info.lpParameters = params.as_ptr();
            info.nShow = SW_HIDE;
            if ShellExecuteExW(&mut info) == 0 {
                let code = GetLastError();
                return Err(if code == ERROR_CANCELLED {
                    ElevateError::Cancelled
                } else {
                    ElevateError::Os(code as i32)
                });
            }
            if info.hProcess.is_null() {
                return Err(ElevateError::Os(0));
            }
            WaitForSingleObject(info.hProcess, INFINITE);
            let mut code = 0u32;
            let ok = GetExitCodeProcess(info.hProcess, &mut code);
            let err = GetLastError();
            CloseHandle(info.hProcess);
            if ok == 0 {
                return Err(ElevateError::Os(err as i32));
            }
            Ok(code as i32)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::ElevateError;
    use std::path::Path;

    pub fn run(_: &Path) -> Result<i32, ElevateError> {
        Err(ElevateError::Unsupported)
    }

    pub fn hold_job() {}

    pub fn job_runs() -> bool {
        false
    }

    pub fn setup_runs() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn job_path_is_quoted() {
        let p = std::path::Path::new(r"C:\Users\A B\jobs\1.toml");
        assert_eq!(super::params(p), r#"--elevated "C:\Users\A B\jobs\1.toml""#);
    }

    /// If this breaks, an update replaces the exe while a helper is still installing something (U13).
    #[test]
    fn a_helper_is_seen_while_it_runs() {
        super::hold_job();
        assert_eq!(super::job_runs(), cfg!(windows));
    }
}
