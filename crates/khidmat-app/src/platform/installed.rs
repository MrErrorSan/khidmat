//! "Installed" (D9): the OS's list of installed programs. Windows: the Uninstall keys (64-bit, 32-bit, per-user);
//! Linux: the package manager in v0.2.

use super::Installed;
use std::path::PathBuf;

/// The first entry whose display name starts with `display_name`.
pub fn find(display_name: &str) -> Option<Installed> {
    imp::find(display_name)
}

/// `InstallLocation` without its trailing backslash, else the folder of `UninstallString`'s exe.
fn location(install_location: Option<&str>, uninstall: Option<&str>) -> Option<PathBuf> {
    let dir = install_location
        .map(|s| s.trim().trim_end_matches(['\\', '/']))
        .filter(|s| !s.is_empty());
    dir.map(PathBuf::from).or_else(|| uninstall.and_then(uninstall_dir))
}

/// The folder of the exe an `UninstallString` runs; `None` for MSI and winget entries (they name no install folder).
fn uninstall_dir(cmd: &str) -> Option<PathBuf> {
    let cmd = cmd.trim();
    let lower = cmd.to_ascii_lowercase();
    if lower.contains("msiexec") || lower.contains("winget") {
        return None;
    }
    let exe = if let Some(rest) = cmd.strip_prefix('"') {
        &rest[..rest.find('"')?]
    } else {
        let end = lower.find(".exe").map(|i| i + 4).unwrap_or(cmd.len());
        &cmd[..end]
    };
    let dir = PathBuf::from(exe.trim()).parent()?.to_path_buf();
    (!dir.as_os_str().is_empty()).then_some(dir)
}

#[cfg(windows)]
mod imp {
    use super::Installed;
    use crate::platform::wide;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ,
        KEY_WOW64_32KEY, KEY_WOW64_64KEY, RRF_RT_REG_SZ,
    };

    const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: we own this key.
            unsafe { RegCloseKey(self.0) };
        }
    }

    pub fn find(display_name: &str) -> Option<Installed> {
        // 64-bit view, the 32-bit view (`WOW6432Node`), then per-user installs.
        let roots = [
            (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
            (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
            (HKEY_CURRENT_USER, 0),
        ];
        roots
            .into_iter()
            .find_map(|(root, view)| search(root, view, display_name))
    }

    fn search(root: HKEY, view: u32, display_name: &str) -> Option<Installed> {
        let path = wide(UNINSTALL);
        let mut key = null_mut();
        // SAFETY: a NUL-terminated path and an out-parameter; the key is closed by `Key`.
        if unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, KEY_READ | view, &mut key) } != ERROR_SUCCESS {
            return None;
        }
        let key = Key(key);
        let mut name = [0u16; 256];
        for index in 0.. {
            let mut len = name.len() as u32;
            // SAFETY: the buffer and its length in characters are passed together.
            let status = unsafe {
                RegEnumKeyExW(
                    key.0,
                    index,
                    name.as_mut_ptr(),
                    &mut len,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if status != ERROR_SUCCESS {
                // ERROR_NO_MORE_ITEMS ends the list; a name over 255 chars (ERROR_MORE_DATA) isn't a program's key.
                if status == windows_sys::Win32::Foundation::ERROR_MORE_DATA {
                    continue;
                }
                break;
            }
            let sub = &name[..len as usize];
            let value = |v: &str| string(&key, sub, v);
            if !value("DisplayName").is_some_and(|n| n.starts_with(display_name)) {
                continue;
            }
            return Some(Installed {
                version: value("DisplayVersion").unwrap_or_default().trim().to_owned(),
                location: super::location(value("InstallLocation").as_deref(), value("UninstallString").as_deref()),
            });
        }
        None
    }

    /// A string value (REG_EXPAND_SZ expanded) of `key\sub`.
    fn string(key: &Key, sub: &[u16], value: &str) -> Option<String> {
        let mut sub_z = sub.to_vec();
        sub_z.push(0);
        let value = wide(value);
        let mut bytes = 0u32;
        // SAFETY: NUL-terminated strings; the data buffer is sized by the first call and its byte size passed.
        unsafe {
            let flags = RRF_RT_REG_SZ;
            if RegGetValueW(
                key.0,
                sub_z.as_ptr(),
                value.as_ptr(),
                flags,
                null_mut(),
                null_mut(),
                &mut bytes,
            ) != ERROR_SUCCESS
            {
                return None;
            }
            let mut buf = vec![0u16; (bytes as usize).div_ceil(2) + 1];
            bytes = (buf.len() * 2) as u32;
            let data = buf.as_mut_ptr().cast();
            if RegGetValueW(
                key.0,
                sub_z.as_ptr(),
                value.as_ptr(),
                flags,
                null_mut(),
                data,
                &mut bytes,
            ) != ERROR_SUCCESS
            {
                return None;
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..len]))
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Installed;

    pub fn find(_: &str) -> Option<Installed> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_prefers_install_location() {
        let p = location(
            Some(r"C:\Program Files\MySQL\MySQL Server 8.4\"),
            Some(r#""C:\x\u.exe""#),
        );
        assert_eq!(p, Some(PathBuf::from(r"C:\Program Files\MySQL\MySQL Server 8.4")));
        assert_eq!(location(Some("  "), None), None);
    }

    /// Windows paths: `Path::parent` splits on `\` only there.
    #[cfg(windows)]
    #[test]
    fn location_from_uninstall_string() {
        let quoted = r#""C:\Users\User\AppData\Local\DBeaver\Uninstall.exe" /currentuser"#;
        assert_eq!(
            location(None, Some(quoted)),
            Some(PathBuf::from(r"C:\Users\User\AppData\Local\DBeaver"))
        );
        let bare = r"C:\Program Files\Tool\unins000.exe /SILENT";
        assert_eq!(uninstall_dir(bare), Some(PathBuf::from(r"C:\Program Files\Tool")));
        assert_eq!(uninstall_dir("MsiExec.exe /X{1234}"), None);
        assert_eq!(uninstall_dir("winget uninstall --product-code x"), None);
        assert_eq!(uninstall_dir("uninstall.exe"), None);
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "needs this PC's installs"]
    fn finds_this_pcs_programs() {
        let mysql = find("MySQL Server 8.4").expect("MySQL Server 8.4");
        assert!(mysql.version.starts_with("8.4"), "{mysql:?}");
        assert_eq!(
            mysql.location,
            Some(PathBuf::from(r"C:\Program Files\MySQL\MySQL Server 8.4"))
        );
        let dbeaver = find("DBeaver").expect("DBeaver");
        assert!(dbeaver.location.unwrap().ends_with(r"AppData\Local\DBeaver"));
        let php = find("PHP 8.4").expect("PHP 8.4");
        assert!(php.version.starts_with("8.4"), "{php:?}");
        assert!(find("Visual Studio Build Tools 2022").is_some());
        assert_eq!(find("Khidmat No Such Program"), None);
    }
}
