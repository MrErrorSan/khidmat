//! Start with the OS (A10), with `--tray`. Re-applied on every settings save, so `apply` must be idempotent.
//! thinkvision-control's `autostart.rs`.

use std::io;

/// Turns start-at-login on or off. Windows: HKCU Run value `Khidmat` = `"<exe>" --tray`.
/// Linux: `~/.config/autostart/khidmat.desktop`.
pub fn apply(enabled: bool) -> io::Result<()> {
    imp::apply(enabled)
}

#[cfg(windows)]
mod imp {
    use crate::platform::wide;
    use std::io;
    use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows_sys::Win32::System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "Khidmat";

    pub fn apply(enabled: bool) -> io::Result<()> {
        let key = wide(RUN_KEY);
        let name = wide(VALUE);
        let status = if enabled {
            let exe = std::env::current_exe()?;
            let data = wide(&format!("\"{}\" --tray", exe.display()));
            // SAFETY: NUL-terminated strings; the byte count covers `data` including its NUL.
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                )
            }
        } else {
            // SAFETY: NUL-terminated strings.
            match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
                ERROR_FILE_NOT_FOUND => 0,
                status => status,
            }
        };
        if status == 0 {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(status as i32))
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::{fs, io};

    pub fn apply(enabled: bool) -> io::Result<()> {
        let path = crate::platform::config_home().join("autostart").join("khidmat.desktop");
        if !enabled {
            return match fs::remove_file(&path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                other => other,
            };
        }
        let exe = std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or("khidmat".into());
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, super::desktop_entry(&exe))
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    pub fn apply(_: bool) -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// The XDG autostart entry for `exe`.
#[cfg(any(target_os = "linux", test))]
fn desktop_entry(exe: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Khidmat\n\
         Exec={} --tray\nTryExec={}\nIcon=khidmat\nTerminal=false\n\
         X-GNOME-Autostart-enabled=true\n",
        quote_exec_argument(exe),
        escape_string(exe)
    )
}

/// One Exec argument per the Desktop Entry spec: double-quoted with `" ` $ \` backslash-escaped, then the general
/// string escaping on top (a literal backslash becomes four), and `%` doubled.
#[cfg(any(target_os = "linux", test))]
fn quote_exec_argument(arg: &str) -> String {
    let mut quoted = String::from("\"");
    for c in arg.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    escape_string(&quoted).replace('%', "%%")
}

/// The general escaping for desktop-file string values.
#[cfg(any(target_os = "linux", test))]
fn escape_string(value: &str) -> String {
    value
        .replace('\\', r"\\")
        .replace('\n', r"\n")
        .replace('\t', r"\t")
        .replace('\r', r"\r")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_argument_is_quoted_and_escaped() {
        assert_eq!(quote_exec_argument("/opt/khidmat/khidmat"), r#""/opt/khidmat/khidmat""#);
        assert_eq!(quote_exec_argument("/home/a b/khidmat"), r#""/home/a b/khidmat""#);
        assert_eq!(quote_exec_argument(r#"/x/"$`"#), r#""/x/\\"\\$\\`""#);
        assert_eq!(quote_exec_argument(r"/x\y"), r#""/x\\\\y""#);
        assert_eq!(quote_exec_argument("/x/100%"), r#""/x/100%%""#);
    }

    #[test]
    fn entry_starts_with_tray() {
        let entry = desktop_entry("/home/me/My Apps/khidmat");
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains("\nExec=\"/home/me/My Apps/khidmat\" --tray\n"));
        assert!(entry.contains("\nTryExec=/home/me/My Apps/khidmat\n"));
        assert!(entry.ends_with("X-GNOME-Autostart-enabled=true\n"));
    }
}
