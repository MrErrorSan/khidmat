//! Downloads with Windows' own curl.exe, so no app carries a network library.
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MANIFEST_LIMIT: u64 = 64 * 1024;

fn curl(url: &str, limit: u64, https_only: bool) -> Command {
    let mut c = Command::new(crate::install::system32().join("curl.exe"));
    // -q must come first: without it curl obeys a .curlrc, which any program can write.
    c.args(["-q", "-sSL", "--fail", "--max-redirs", "5", "--connect-timeout", "10"]);
    c.args(["--speed-limit", "100", "--speed-time", "30", "--max-filesize", &limit.to_string()]);
    if https_only {
        c.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
    c.arg(url).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).stderr(Stdio::null());
    c
}

pub fn text(url: &str, https_only: bool) -> Option<String> {
    let out = curl(url, MANIFEST_LIMIT, https_only).output().ok()?;
    let fits = out.status.success() && out.stdout.len() as u64 <= MANIFEST_LIMIT;
    fits.then(|| String::from_utf8(out.stdout).ok()).flatten()
}

pub fn file(url: &str, to: &Path, size: u64, https_only: bool) -> bool {
    curl(url, size, https_only).arg("-o").arg(to).stdout(Stdio::null()).status().is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// If this breaks, any program on the PC can make an app that runs as administrator write files for it.
    #[test]
    fn a_planted_settings_file_is_ignored() {
        let dir = std::env::temp_dir().join(format!("updater-curl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let planted = dir.join("planted.txt");
        let rc = format!("output = \"{}\"\n", planted.display().to_string().replace('\\', "/"));
        std::fs::write(dir.join(".curlrc"), rc).unwrap();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for client in server.incoming().flatten() {
                let mut client = client;
                let _ = client.read(&mut [0; 1024]);
                let _ = client.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
            }
        });
        let run = |skip: usize| {
            let ours = curl(&url, 100, false);
            let args: Vec<_> = ours.get_args().skip(skip).collect();
            Command::new(ours.get_program()).args(args).env("CURL_HOME", &dir).output().unwrap().stdout
        };
        assert_eq!(run(0), b"ok");
        assert!(!planted.exists());
        // Without -q the same file does take over, so the check above means something.
        run(1);
        assert!(planted.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
