//! Small OS facts: the user's SID (D5's ACE), local time's UTC offset (D16's dates), and who listens on a port.

pub fn user_sid() -> String {
    imp::user_sid()
}

pub fn utc_offset_secs() -> i64 {
    imp::utc_offset_secs()
}

pub fn port_pid(port: u16) -> Option<u32> {
    imp::port_pid(port)
}

#[cfg(windows)]
mod imp {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows_sys::Win32::Networking::WinSock::AF_INET;
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};

    /// `GetTimeZoneInformation`'s "daylight saving time is in effect".
    const TIME_ZONE_ID_DAYLIGHT: u32 = 2;
    const TIME_ZONE_ID_INVALID: u32 = u32::MAX;

    pub fn user_sid() -> String {
        // SAFETY: the token is closed here; the TOKEN_USER buffer is u64-aligned and sized by the API; the SID string
        // is LocalAlloc'd by the API and freed here.
        unsafe {
            let mut token = null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return String::new();
            }
            let mut buf = [0u64; 64];
            let mut len = 0u32;
            let size = size_of_val(&buf) as u32;
            let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), size, &mut len);
            CloseHandle(token);
            if ok == 0 {
                return String::new();
            }
            let sid = (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let mut text = null_mut();
            if ConvertSidToStringSidW(sid, &mut text) == 0 {
                return String::new();
            }
            let n = (0..).take_while(|&i| *text.add(i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
            LocalFree(text.cast());
            s
        }
    }

    pub fn utc_offset_secs() -> i64 {
        // SAFETY: fills a plain struct.
        let (id, tz) = unsafe {
            let mut tz: TIME_ZONE_INFORMATION = std::mem::zeroed();
            (GetTimeZoneInformation(&mut tz), tz)
        };
        if id == TIME_ZONE_ID_INVALID {
            return 0;
        }
        // UTC = local + bias (minutes); the standard or daylight bias is added on top.
        let extra = if id == TIME_ZONE_ID_DAYLIGHT {
            tz.DaylightBias
        } else {
            tz.StandardBias
        };
        -(i64::from(tz.Bias) + i64::from(extra)) * 60
    }

    pub fn port_pid(port: u16) -> Option<u32> {
        let table = |buf: *mut u64, size: &mut u32| {
            // SAFETY: `buf` is null with `size` 0, or a buffer of at least `size` bytes.
            unsafe { GetExtendedTcpTable(buf.cast(), size, 0, u32::from(AF_INET), TCP_TABLE_OWNER_PID_LISTENER, 0) }
        };
        let mut size = 0u32;
        table(null_mut(), &mut size);
        // The table can grow between calls; retry a few times with the size asked for.
        for _ in 0..4 {
            let mut buf = vec![0u64; (size as usize).div_ceil(8) + 16];
            let mut cap = (buf.len() * 8) as u32;
            match table(buf.as_mut_ptr(), &mut cap) {
                NO_ERROR => return find(&buf, port),
                ERROR_INSUFFICIENT_BUFFER => size = cap,
                _ => return None,
            }
        }
        None
    }

    /// The listener on `port` in a filled `MIB_TCPTABLE_OWNER_PID`.
    fn find(buf: &[u64], port: u16) -> Option<u32> {
        let max = (buf.len() * 8 - size_of::<u32>()) / size_of::<MIB_TCPROW_OWNER_PID>();
        // SAFETY: the API filled the u64-aligned buffer; rows are read only up to `dwNumEntries` and within it.
        let rows = unsafe {
            let table = buf.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
            let count = ((*table).dwNumEntries as usize).min(max);
            std::slice::from_raw_parts(std::ptr::addr_of!((*table).table).cast::<MIB_TCPROW_OWNER_PID>(), count)
        };
        // dwLocalPort holds the port in network byte order in its low 16 bits.
        rows.iter()
            .find(|r| u16::from_be(r.dwLocalPort as u16) == port)
            .map(|r| r.dwOwningPid)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    pub fn user_sid() -> String {
        String::new()
    }

    pub fn utc_offset_secs() -> i64 {
        // SAFETY: plain out-parameters; localtime_r is the thread-safe form.
        unsafe {
            let now = libc::time(std::ptr::null_mut());
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&now, &mut tm).is_null() {
                return 0;
            }
            tm.tm_gmtoff
        }
    }

    pub fn port_pid(_: u16) -> Option<u32> {
        None
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    pub fn user_sid() -> String {
        String::new()
    }
    pub fn utc_offset_secs() -> i64 {
        0
    }
    pub fn port_pid(_: u16) -> Option<u32> {
        None
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn user_sid_is_a_sid() {
        let sid = user_sid();
        assert!(sid.starts_with("S-1-5-"), "{sid}");
    }

    #[test]
    fn utc_offset_is_whole_minutes_within_a_day() {
        let off = utc_offset_secs();
        assert_eq!(off % 60, 0);
        assert!(off.abs() <= 14 * 3600, "{off}");
    }

    #[test]
    fn finds_our_own_listener() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        assert_eq!(port_pid(port), Some(std::process::id()));
        drop(l);
        assert_eq!(port_pid(port), None);
    }
}
