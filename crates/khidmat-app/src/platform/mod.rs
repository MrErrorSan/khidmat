//! OS integration (D19): the only place with `cfg(target_os)` / `cfg(windows)` or `windows-sys`. The rest of the app
//! calls only the functions below. One module per concern, `#[cfg(target_os)]` inside each (thinkvision-control's
//! layout); v1 fills Windows, and other OSes compile to stubs that return `Unsupported` until v0.2.
//!
//! SKELETON: every body here is a stub; the `platform` task fills them (plan, "Platform API").
#![allow(dead_code)]

use khidmat_core::catalog::Item;
use khidmat_core::svc::{SvcError, SvcInfo};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Khidmat's folders (spec, "Files on disk").
#[derive(Clone, Debug)]
pub struct Dirs {
    /// `%APPDATA%\Khidmat\config.toml`
    pub config_file: PathBuf,
    /// `%APPDATA%\Khidmat\state.toml`
    pub state_file: PathBuf,
    /// `%LOCALAPPDATA%\Khidmat\jobs\`
    pub jobs: PathBuf,
    /// `%LOCALAPPDATA%\Khidmat\cache\`
    pub cache: PathBuf,
    /// `%LOCALAPPDATA%\Khidmat\khidmat.log`
    pub log_file: PathBuf,
}

/// An uninstall-registry entry (D9 "installed", the version line, and the item's folder).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub version: String,
    /// `InstallLocation`, else the folder of `UninstallString`'s exe.
    pub location: Option<PathBuf>,
}

/// A hidden child's result.
#[derive(Clone, Debug, Default)]
pub struct RunOutput {
    /// Exit code; `None` when it didn't start or was killed at the timeout.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    /// The exe wasn't found.
    pub missing: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ElevateError {
    /// The user declined the prompt (`ERROR_CANCELLED`, 1223).
    Cancelled,
    Os(i32),
    Unsupported,
}

/// The installed service's state, or `Err(NotInstalled)`.
pub fn svc_query(_item: &Item) -> Result<SvcInfo, SvcError> {
    Err(SvcError::Unsupported)
}

pub fn svc_start(_item: &Item) -> Result<(), SvcError> {
    Err(SvcError::Unsupported)
}

pub fn svc_stop(_item: &Item) -> Result<(), SvcError> {
    Err(SvcError::Unsupported)
}

/// Runs `khidmat --elevated <job>` as admin (Windows `runas`; Linux `pkexec` in v0.2) and waits; its exit code.
pub fn elevate(_job: &Path) -> Result<i32, ElevateError> {
    Err(ElevateError::Unsupported)
}

/// Runs `exe` with no window, extra `env`, killed after `timeout`.
pub fn run_hidden(_exe: &Path, _args: &[String], _env: &[(String, String)], _timeout: Duration) -> RunOutput {
    RunOutput::default()
}

/// Start with Windows (`HKCU\…\Run\Khidmat` = `"<exe>" --tray`).
pub fn set_autostart(_on: bool) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

pub fn copy_text(_text: &str) -> bool {
    false
}

/// Opens a folder or file with its default program.
pub fn open_path(_path: &Path) -> bool {
    false
}

pub fn open_url(_url: &str) -> bool {
    false
}

/// Starts `exe` detached (DBeaver).
pub fn spawn(_exe: &Path, _args: &[String]) -> bool {
    false
}

pub fn dirs() -> Dirs {
    let base = std::env::temp_dir().join("Khidmat");
    Dirs {
        config_file: base.join("config.toml"),
        state_file: base.join("state.toml"),
        jobs: base.join("jobs"),
        cache: base.join("cache"),
        log_file: base.join("khidmat.log"),
    }
}

/// The uninstall-registry entry whose `DisplayName` starts with `display_name`.
pub fn installed(_display_name: &str) -> Option<Installed> {
    None
}

/// The current user's SID string (`S-1-5-21-…`).
pub fn user_sid() -> String {
    String::new()
}

/// Local time's offset from UTC, in seconds.
pub fn utc_offset_secs() -> i64 {
    0
}

/// The process listening on 127.0.0.1:`port`, if any.
pub fn port_pid(_port: u16) -> Option<u32> {
    None
}

// ---- Shell helpers (Raasta's `platform/mod.rs`; the window and tray code calls these) ----

pub mod efficiency;
pub mod instance;

/// The screen Khidmat opens on: the primary one, or the one at `--screen-at X,Y` (a test flag for the UI audit).
pub static SCREEN_AT: std::sync::OnceLock<(i32, i32)> = std::sync::OnceLock::new();

/// Per-monitor DPI awareness before any window exists.
pub fn dpi_aware() {}

/// That screen's work area in physical pixels (x, y, width, height) and its DPI scale (1.0 = 96 dpi).
pub fn work_area() -> ((i32, i32, i32, i32), f32) {
    ((0, 0, 1920, 1040), 1.0)
}

/// True when the taskbar is light (the tray badge's background).
pub fn taskbar_light() -> bool {
    false
}

/// Windows 11 rounds the window's corners.
pub fn round_corners(_hwnd: isize) {}

/// A tray notification on Slint's tray icon (the first close, UI-SPEC).
pub fn notify(_title: &str, _text: &str) {}
