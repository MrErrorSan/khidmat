//! Services (D5, D10). The app runs as the user: the SCM is opened with `SC_MANAGER_CONNECT` only, and a service with
//! the rights D5's ACE grants (query, start, stop). `set_manual`, `grant_user` and `stop_and_wait` are for the
//! elevated helper (D6). Windows: the SCM; Linux: systemd in v0.2.

use khidmat_core::svc::{SvcError, SvcInfo};
use std::time::Duration;

/// State, start type and whether this user may start and stop it; `Err(NotInstalled)` when it doesn't exist.
pub fn query(service: &str) -> Result<SvcInfo, SvcError> {
    imp::query(service)
}

/// Starts it; already running counts as done.
pub fn start(service: &str) -> Result<(), SvcError> {
    imp::start(service)
}

/// Asks it to stop; already stopped counts as done.
pub fn stop(service: &str) -> Result<(), SvcError> {
    imp::stop(service)
}

/// Helper only: start type Manual, nothing else changed (A11).
pub fn set_manual(service: &str) -> Result<(), SvcError> {
    imp::set_manual(service)
}

/// Helper only: adds D5's ACE for `sid` (`khidmat_core::sddl::grant`) to the service's DACL.
pub fn grant_user(service: &str, sid: &str) -> Result<(), SvcError> {
    imp::grant_user(service, sid)
}

/// Helper only: stops it and waits until it reports Stopped; `Err(Timeout)` after `timeout`.
pub fn stop_and_wait(service: &str, timeout: Duration) -> Result<(), SvcError> {
    imp::stop_and_wait(service, timeout)
}

#[cfg(windows)]
mod imp {
    use crate::platform::wide;
    use khidmat_core::sddl;
    use khidmat_core::svc::{SvcError, SvcInfo, SvcState};
    use std::ptr::{null, null_mut};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{
        GetLastError, LocalFree, ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, ERROR_SERVICE_ALREADY_RUNNING,
        ERROR_SERVICE_NOT_ACTIVE,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;
    use windows_sys::Win32::Storage::FileSystem::{READ_CONTROL, WRITE_DAC};
    use windows_sys::Win32::System::Services::{
        ChangeServiceConfigW, CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceConfigW,
        QueryServiceObjectSecurity, QueryServiceStatusEx, SetServiceObjectSecurity, StartServiceW,
        QUERY_SERVICE_CONFIGW, SC_HANDLE, SC_MANAGER_CONNECT, SC_STATUS_PROCESS_INFO, SERVICE_CHANGE_CONFIG,
        SERVICE_CONTROL_STOP, SERVICE_DEMAND_START, SERVICE_NO_CHANGE, SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS,
        SERVICE_START, SERVICE_STATUS, SERVICE_STATUS_PROCESS, SERVICE_STOP, SERVICE_STOPPED,
    };

    /// An SCM or service handle, closed on drop.
    struct Sc(SC_HANDLE);
    impl Drop for Sc {
        fn drop(&mut self) {
            // SAFETY: we own this handle.
            unsafe { CloseServiceHandle(self.0) };
        }
    }

    fn last_error() -> i32 {
        // SAFETY: no arguments.
        unsafe { GetLastError() as i32 }
    }

    fn err(code: i32) -> SvcError {
        SvcError::from_code(code)
    }

    /// Opens `service` with `access`; the raw Win32 error on failure.
    fn open_raw(service: &str, access: u32) -> Result<Sc, i32> {
        // SAFETY: NUL-terminated strings; handles are closed by `Sc`.
        unsafe {
            let scm = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
            if scm.is_null() {
                return Err(last_error());
            }
            let scm = Sc(scm);
            let name = wide(service);
            let h = OpenServiceW(scm.0, name.as_ptr(), access);
            if h.is_null() {
                Err(last_error())
            } else {
                Ok(Sc(h))
            }
        }
    }

    fn open(service: &str, access: u32) -> Result<Sc, SvcError> {
        open_raw(service, access).map_err(err)
    }

    fn status(h: &Sc) -> Result<SERVICE_STATUS_PROCESS, SvcError> {
        // SAFETY: a zeroed struct and its exact size.
        unsafe {
            let mut s: SERVICE_STATUS_PROCESS = std::mem::zeroed();
            let mut needed = 0u32;
            let size = size_of::<SERVICE_STATUS_PROCESS>() as u32;
            if QueryServiceStatusEx(
                h.0,
                SC_STATUS_PROCESS_INFO,
                (&mut s as *mut SERVICE_STATUS_PROCESS).cast(),
                size,
                &mut needed,
            ) == 0
            {
                return Err(err(last_error()));
            }
            Ok(s)
        }
    }

    /// `dwStartType` from `QueryServiceConfigW` (sized by a first call).
    fn start_type(h: &Sc) -> Result<u32, SvcError> {
        // SAFETY: the buffer is u64-aligned and at least `needed` bytes; the strings in it are not read.
        unsafe {
            let mut needed = 0u32;
            if QueryServiceConfigW(h.0, null_mut(), 0, &mut needed) == 0 {
                let code = last_error();
                if code != ERROR_INSUFFICIENT_BUFFER as i32 {
                    return Err(err(code));
                }
            }
            let bytes = (needed as usize).max(size_of::<QUERY_SERVICE_CONFIGW>());
            let mut buf = vec![0u64; bytes.div_ceil(8)];
            let config = buf.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
            if QueryServiceConfigW(h.0, config, (buf.len() * 8) as u32, &mut needed) == 0 {
                return Err(err(last_error()));
            }
            Ok((*config).dwStartType)
        }
    }

    pub fn query(service: &str) -> Result<SvcInfo, SvcError> {
        let query = SERVICE_QUERY_STATUS | SERVICE_QUERY_CONFIG;
        let (h, controllable) = match open_raw(service, query | SERVICE_START | SERVICE_STOP) {
            Ok(h) => (h, true),
            Err(code) if code == ERROR_ACCESS_DENIED as i32 => (open(service, query)?, false),
            Err(code) => return Err(err(code)),
        };
        let s = status(&h)?;
        Ok(SvcInfo {
            state: SvcState::from_scm(s.dwCurrentState),
            controllable,
            manual: start_type(&h)? == SERVICE_DEMAND_START,
            pid: (s.dwProcessId != 0).then_some(s.dwProcessId),
        })
    }

    pub fn start(service: &str) -> Result<(), SvcError> {
        let h = open(service, SERVICE_START)?;
        // SAFETY: a valid handle and no arguments.
        if unsafe { StartServiceW(h.0, 0, null()) } == 0 {
            let code = last_error();
            if code != ERROR_SERVICE_ALREADY_RUNNING as i32 {
                return Err(err(code));
            }
        }
        Ok(())
    }

    pub fn stop(service: &str) -> Result<(), SvcError> {
        let h = open(service, SERVICE_STOP)?;
        // SAFETY: a valid handle and a zeroed status out-parameter.
        let ok = unsafe {
            let mut s: SERVICE_STATUS = std::mem::zeroed();
            ControlService(h.0, SERVICE_CONTROL_STOP, &mut s)
        };
        if ok == 0 {
            let code = last_error();
            if code != ERROR_SERVICE_NOT_ACTIVE as i32 {
                return Err(err(code));
            }
        }
        Ok(())
    }

    pub fn set_manual(service: &str) -> Result<(), SvcError> {
        let h = open(service, SERVICE_CHANGE_CONFIG)?;
        // SAFETY: a valid handle; null pointers leave those settings unchanged.
        let ok = unsafe {
            ChangeServiceConfigW(
                h.0,
                SERVICE_NO_CHANGE,
                SERVICE_DEMAND_START,
                SERVICE_NO_CHANGE,
                null(),
                null(),
                null_mut(),
                null(),
                null(),
                null(),
                null(),
            )
        };
        if ok == 0 {
            return Err(err(last_error()));
        }
        Ok(())
    }

    pub fn grant_user(service: &str, sid: &str) -> Result<(), SvcError> {
        let h = open(service, READ_CONTROL | WRITE_DAC)?;
        let current = dacl_sddl(&h)?;
        let granted = sddl::grant(&current, sid);
        if granted == current {
            return Ok(());
        }
        let text = wide(&granted);
        // SAFETY: a NUL-terminated SDDL; the descriptor is LocalAlloc'd by the API and freed here.
        unsafe {
            let mut sd = null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(text.as_ptr(), SDDL_REVISION_1, &mut sd, null_mut())
                == 0
            {
                return Err(err(last_error()));
            }
            let ok = SetServiceObjectSecurity(h.0, DACL_SECURITY_INFORMATION, sd);
            let code = last_error();
            LocalFree(sd);
            if ok == 0 {
                return Err(err(code));
            }
        }
        Ok(())
    }

    /// The service's DACL as SDDL (`D:…`).
    fn dacl_sddl(h: &Sc) -> Result<String, SvcError> {
        // SAFETY: the descriptor buffer is sized by a first call; the string is LocalAlloc'd by the API, read with
        // its returned length and freed here.
        unsafe {
            let mut needed = 0u32;
            if QueryServiceObjectSecurity(h.0, DACL_SECURITY_INFORMATION, null_mut(), 0, &mut needed) == 0 {
                let code = last_error();
                if code != ERROR_INSUFFICIENT_BUFFER as i32 {
                    return Err(err(code));
                }
            }
            let mut buf = vec![0u64; (needed as usize).div_ceil(8).max(1)];
            let size = (buf.len() * 8) as u32;
            if QueryServiceObjectSecurity(
                h.0,
                DACL_SECURITY_INFORMATION,
                buf.as_mut_ptr().cast(),
                size,
                &mut needed,
            ) == 0
            {
                return Err(err(last_error()));
            }
            let mut text = null_mut();
            let mut len = 0u32;
            if ConvertSecurityDescriptorToStringSecurityDescriptorW(
                buf.as_mut_ptr().cast(),
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut text,
                &mut len,
            ) == 0
            {
                return Err(err(last_error()));
            }
            let slice = std::slice::from_raw_parts(text, len as usize);
            let s = String::from_utf16_lossy(slice).trim_end_matches('\0').to_owned();
            LocalFree(text.cast());
            Ok(s)
        }
    }

    pub fn stop_and_wait(service: &str, timeout: Duration) -> Result<(), SvcError> {
        stop(service)?;
        let h = open(service, SERVICE_QUERY_STATUS)?;
        let deadline = Instant::now() + timeout;
        loop {
            if status(&h)?.dwCurrentState == SERVICE_STOPPED {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(SvcError::Timeout);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::Foundation::ERROR_SERVICE_DOES_NOT_EXIST;

        #[test]
        fn missing_service_is_not_installed() {
            assert_eq!(
                open_raw("KhidmatNoSuchSvc", SERVICE_QUERY_STATUS).err(),
                Some(ERROR_SERVICE_DOES_NOT_EXIST as i32)
            );
            assert_eq!(
                query("KhidmatNoSuchSvc"),
                Err(SvcError::from_code(ERROR_SERVICE_DOES_NOT_EXIST as i32))
            );
        }

        /// The print spooler exists on every Windows; a non-admin user may query it but not start or stop it.
        #[test]
        #[ignore = "needs a non-elevated session"]
        fn spooler_reads_as_not_controllable() {
            let info = query("Spooler").expect("Spooler exists");
            assert!(!info.controllable);
            assert!(matches!(info.state, SvcState::Running | SvcState::Stopped));
        }

        /// `grant_user`'s read half: interactive users have READ_CONTROL on services by default.
        #[test]
        fn reads_a_service_dacl_as_sddl() {
            let h = open("Spooler", READ_CONTROL).expect("READ_CONTROL on Spooler");
            let text = dacl_sddl(&h).unwrap();
            assert!(text.starts_with("D:"), "{text}");
            assert!(!text.contains("S:"), "{text}");
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use khidmat_core::svc::{SvcError, SvcInfo};
    use std::time::Duration;

    pub fn query(_: &str) -> Result<SvcInfo, SvcError> {
        Err(SvcError::Unsupported)
    }
    pub fn start(_: &str) -> Result<(), SvcError> {
        Err(SvcError::Unsupported)
    }
    pub fn stop(_: &str) -> Result<(), SvcError> {
        Err(SvcError::Unsupported)
    }
    pub fn set_manual(_: &str) -> Result<(), SvcError> {
        Err(SvcError::Unsupported)
    }
    pub fn grant_user(_: &str, _: &str) -> Result<(), SvcError> {
        Err(SvcError::Unsupported)
    }
    pub fn stop_and_wait(_: &str, _: Duration) -> Result<(), SvcError> {
        Err(SvcError::Unsupported)
    }
}
