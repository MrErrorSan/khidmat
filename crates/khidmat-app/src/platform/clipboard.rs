//! Copy text (Copy URL, Copy password). winit has no clipboard; Windows uses Win32, Linux the desktop's own tool
//! (wl-copy, xclip, xsel). thinkvision-control's `clipboard.rs`.

pub fn set(text: &str) -> bool {
    imp::set(text)
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    const CF_UNICODETEXT: u32 = 13;

    pub fn set(text: &str) -> bool {
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        // SAFETY: standard clipboard sequence; the buffer is sized for `wide` and ownership passes to the clipboard on
        // success (freed here only if SetClipboardData fails).
        unsafe {
            // Another app may hold the clipboard for a moment.
            let mut opened = false;
            for _ in 0..10 {
                if OpenClipboard(std::ptr::null_mut()) != 0 {
                    opened = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            if !opened {
                return false;
            }
            EmptyClipboard();
            let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
            let ok = !mem.is_null() && {
                let p = GlobalLock(mem).cast::<u16>();
                !p.is_null() && {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                    GlobalUnlock(mem);
                    !SetClipboardData(CF_UNICODETEXT, mem).is_null()
                }
            };
            if !ok && !mem.is_null() {
                GlobalFree(mem);
            }
            CloseClipboard();
            ok
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::io::Write;
    use std::process::{Command, Stdio};

    pub fn set(text: &str) -> bool {
        let tools: &[(&str, &[&str])] = &[
            ("wl-copy", &[]),
            ("xclip", &["-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--input"]),
        ];
        tools.iter().any(|(tool, args)| {
            let spawned = Command::new(tool)
                .args(*args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            let Ok(mut child) = spawned else {
                return false;
            };
            let wrote = child
                .stdin
                .take()
                .is_some_and(|mut s| s.write_all(text.as_bytes()).is_ok());
            wrote && child.wait().is_ok_and(|s| s.success())
        })
    }
}

#[cfg(test)]
mod tests {
    /// Overwrites the clipboard, so it runs only when asked for.
    #[test]
    #[ignore = "overwrites the clipboard"]
    fn copies_text() {
        assert!(super::set("khidmat clipboard test"));
    }
}
