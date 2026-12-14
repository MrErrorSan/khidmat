//! Child processes with no console window: short reads with a timeout (database clients, D15), long streamed runs
//! for the helper (winget, nmake), and detached launches (DBeaver).

use super::RunOutput;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// How long to wait for a pipe's last bytes once the child is gone (a grandchild may still hold the pipe open).
const DRAIN: Duration = Duration::from_millis(500);

pub fn run_hidden(exe: &Path, args: &[String], env: &[(String, String)], timeout: Duration) -> RunOutput {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    imp::hide(&mut cmd);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return RunOutput {
                missing: e.kind() == std::io::ErrorKind::NotFound,
                ..RunOutput::default()
            }
        }
    };
    let out = read_all(child.stdout.take());
    let err = read_all(child.stderr.take());
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(15)),
            Ok(None) => {
                timed_out = true;
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Err(_) => {
                let _ = child.kill();
                break None;
            }
        }
    };
    RunOutput {
        code,
        stdout: lossy(out.recv_timeout(DRAIN).unwrap_or_default()),
        stderr: lossy(err.recv_timeout(DRAIN).unwrap_or_default()),
        timed_out,
        missing: false,
    }
}

/// Reads a pipe to its end on a thread; the bytes arrive on the receiver.
fn read_all(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    if let Some(mut pipe) = pipe {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            let _ = tx.send(buf);
        });
    }
    rx
}

fn lossy(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Runs `exe` with no window and no timeout, calling `on_line` with each non-empty line of stdout and stderr as it
/// comes (`\r` also ends a line, for progress bars). The exit code; `None` when it didn't start.
pub fn run_streaming(
    exe: &Path,
    args: &[String],
    env: &[(String, String)],
    mut on_line: impl FnMut(&str),
) -> Option<i32> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    imp::hide(&mut cmd);
    let mut child = cmd.spawn().ok()?;
    let (tx, rx) = mpsc::channel::<String>();
    if let Some(out) = child.stdout.take() {
        read_lines(out, tx.clone());
    }
    if let Some(err) = child.stderr.take() {
        read_lines(err, tx.clone());
    }
    drop(tx);
    let mut exited = None::<Instant>;
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => on_line(&line),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => match exited {
                Some(at) if at.elapsed() >= DRAIN => break,
                Some(_) => {}
                None => {
                    if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
                        exited = Some(Instant::now());
                    }
                }
            },
        }
    }
    wait_code(&mut child)
}

fn wait_code(child: &mut Child) -> Option<i32> {
    child.wait().ok().and_then(|s| s.code())
}

/// Splits a pipe into lines on `\n` and `\r` on a thread.
fn read_lines(pipe: impl Read + Send + 'static, tx: mpsc::Sender<String>) {
    thread::spawn(move || {
        let mut reader = BufReader::new(pipe);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    for part in String::from_utf8_lossy(&buf).split(['\r', '\n']) {
                        if !part.trim().is_empty() && tx.send(part.to_owned()).is_err() {
                            return;
                        }
                    }
                }
            }
        }
    });
}

/// Starts `exe` detached, no console window, not waited for.
pub fn spawn(exe: &Path, args: &[String]) -> bool {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    imp::detach(&mut cmd);
    cmd.spawn().is_ok()
}

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};

    pub fn hide(cmd: &mut Command) {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    pub fn detach(cmd: &mut Command) {
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
}

#[cfg(not(windows))]
mod imp {
    use std::process::Command;

    pub fn hide(_: &mut Command) {}

    pub fn detach(_: &mut Command) {}
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::path::Path;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn captures_output_and_env() {
        let env = [("KHIDMAT_T".to_string(), "hi".to_string())];
        let out = run_hidden(
            Path::new("cmd"),
            &s(&["/c", "echo %KHIDMAT_T%& echo err 1>&2"]),
            &env,
            Duration::from_secs(10),
        );
        assert_eq!(out.code, Some(0));
        assert_eq!(out.stdout.trim(), "hi");
        assert_eq!(out.stderr.trim(), "err");
        assert!(!out.timed_out && !out.missing);
    }

    #[test]
    fn kills_at_the_timeout() {
        let t = Instant::now();
        let out = run_hidden(
            Path::new("ping"),
            &s(&["-n", "5", "127.0.0.1"]),
            &[],
            Duration::from_millis(500),
        );
        assert!(out.timed_out);
        assert_eq!(out.code, None);
        assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    }

    #[test]
    fn missing_exe() {
        let out = run_hidden(Path::new("khidmat-no-such-exe"), &[], &[], Duration::from_secs(1));
        assert!(out.missing);
        assert_eq!(out.code, None);
    }

    #[test]
    fn streams_lines_and_exit_code() {
        let mut lines = Vec::new();
        let code = run_streaming(
            Path::new("cmd"),
            &s(&["/c", "echo one& echo two 1>&2& exit 3"]),
            &[],
            |l| lines.push(l.trim().to_string()),
        );
        assert_eq!(code, Some(3));
        lines.sort();
        assert_eq!(lines, ["one", "two"]);
        assert_eq!(run_streaming(Path::new("khidmat-no-such-exe"), &[], &[], |_| {}), None);
    }
}
