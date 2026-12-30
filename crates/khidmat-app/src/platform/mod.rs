//! OS integration (D19): the only place with `cfg(target_os)` / `cfg(windows)` or `windows-sys`. The rest of the app
//! calls only the functions below. One module per concern, `#[cfg(...)]` inside each (thinkvision-control's
//! layout); v1 fills Windows, Linux keeps thinkvision-control's branches (instance, autostart, clipboard, folders),
//! and the rest compiles to stubs that return `Unsupported` until v0.2.

pub mod autostart;
pub mod clipboard;
pub mod efficiency;
pub mod elevate;
pub mod events;
pub mod installed;
pub mod instance;
pub mod run;
pub mod scm;
pub mod shell;
pub mod sys;
pub mod updates;

use khidmat_core::catalog::{self, Item};
use khidmat_core::svc::{SvcError, SvcInfo};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub use run::run_streaming;
pub use shell::{dpi_aware, notify, taskbar_light, work_area, SCREEN_AT};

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
    /// The stubs' answer until v0.2 (D19).
    #[cfg_attr(windows, allow(dead_code))]
    Unsupported,
}

/// The installed service's state, or `Err(NotInstalled)`.
pub fn svc_query(item: &Item) -> Result<SvcInfo, SvcError> {
    scm::query(service_name(item)?)
}

pub fn svc_start(item: &Item) -> Result<(), SvcError> {
    scm::start(service_name(item)?)
}

pub fn svc_stop(item: &Item) -> Result<(), SvcError> {
    scm::stop(service_name(item)?)
}

/// The item's service name on this OS; an item without one is "not installed" as a service.
fn service_name(item: &Item) -> Result<&str, SvcError> {
    item.os()
        .and_then(|os| os.service.as_deref())
        .ok_or(SvcError::NotInstalled)
}

/// Runs `khidmat --elevated <job>` as admin (Windows `runas`; Linux `pkexec` in v0.2) and waits; its exit code.
pub fn elevate(job: &Path) -> Result<i32, ElevateError> {
    elevate::run(job)
}

/// Runs `exe` with no window, extra `env`, killed after `timeout`.
pub fn run_hidden(exe: &Path, args: &[String], env: &[(String, String)], timeout: Duration) -> RunOutput {
    run::run_hidden(exe, args, env, timeout)
}

/// Start with Windows (`HKCU\…\Run\Khidmat` = `"<exe>" --tray`).
pub fn set_autostart(on: bool) -> io::Result<()> {
    autostart::apply(on)
}

pub fn copy_text(text: &str) -> bool {
    clipboard::set(text)
}

/// Opens a folder or file with its default program.
pub fn open_path(path: &Path) -> bool {
    shell::open(&path.to_string_lossy())
}

pub fn open_url(url: &str) -> bool {
    shell::open(url)
}

/// Starts `exe` detached (DBeaver).
pub fn spawn(exe: &Path, args: &[String]) -> bool {
    run::spawn(exe, args)
}

/// Windows: `%APPDATA%\Khidmat\{config,state}.toml`, `%LOCALAPPDATA%\Khidmat\{jobs,cache,khidmat.log}`.
/// Linux (v0.2 settles it): `$XDG_CONFIG_HOME/khidmat/{config,state}.toml`, `$XDG_STATE_HOME/khidmat/{jobs,khidmat.log}`,
/// `$XDG_CACHE_HOME/khidmat`.
pub fn dirs() -> Dirs {
    #[cfg(windows)]
    let (roaming, local, cache) = {
        let env = |name: &str, rel: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home().join(rel))
                .join("Khidmat")
        };
        let local = env("LOCALAPPDATA", r"AppData\Local");
        (env("APPDATA", r"AppData\Roaming"), local.clone(), local.join("cache"))
    };
    #[cfg(not(windows))]
    let (roaming, local, cache) = (
        xdg("XDG_CONFIG_HOME", ".config").join("khidmat"),
        xdg("XDG_STATE_HOME", ".local/state").join("khidmat"),
        xdg("XDG_CACHE_HOME", ".cache").join("khidmat"),
    );
    Dirs {
        config_file: roaming.join("config.toml"),
        state_file: roaming.join("state.toml"),
        jobs: local.join("jobs"),
        cache,
        log_file: local.join("khidmat.log"),
    }
}

fn home() -> PathBuf {
    #[allow(deprecated)]
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// An XDG base directory when set to an absolute path, else `~/<fallback>`.
#[cfg(not(windows))]
fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(fallback))
}

/// `$XDG_CONFIG_HOME` or `~/.config` (the autostart folder lives under it).
#[cfg(not(windows))]
fn config_home() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config")
}

/// The uninstall-registry entry whose `DisplayName` starts with `display_name`.
pub fn installed(display_name: &str) -> Option<Installed> {
    installed::find(display_name)
}

fn env_var(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// Where `item` is installed: `location` (its uninstall entry's folder) when that folder exists, else the catalog's
/// `home` ([`catalog::install_dir`]). The controller and the helper both ask this.
pub fn item_home(item: &Item, location: Option<&Path>) -> Option<PathBuf> {
    let location = location.map(|l| l.to_string_lossy());
    let home = item.os().and_then(|o| o.home.as_deref());
    catalog::install_dir(location.as_deref(), home, &env_var, &|p| Path::new(p).is_dir()).map(PathBuf::from)
}

/// One of `item`'s catalog paths (`client`, `logs`, `data`) made whole against [`item_home`].
pub fn item_path(item: &Item, location: Option<&Path>, rel: &str) -> PathBuf {
    let home = item_home(item, location).map(|h| h.to_string_lossy().into_owned());
    PathBuf::from(catalog::resolve_path(home.as_deref(), rel, &env_var))
}

/// Composer's folder ([`catalog::COMPOSER_DIR`]); `None` when `LOCALAPPDATA` isn't set.
pub fn composer_dir() -> Option<PathBuf> {
    env_var("LOCALAPPDATA")?;
    Some(PathBuf::from(catalog::expand_env(catalog::COMPOSER_DIR, &env_var)))
}

/// The current user's SID string (`S-1-5-21-…`).
pub fn user_sid() -> String {
    sys::user_sid()
}

/// Local time's offset from UTC, in seconds.
pub fn utc_offset_secs() -> i64 {
    sys::utc_offset_secs()
}

/// The process listening on 127.0.0.1:`port`, if any.
pub fn port_pid(port: u16) -> Option<u32> {
    sys::port_pid(port)
}

/// A NUL-terminated UTF-16 copy of `s` for Win32 calls.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirs_are_under_khidmat() {
        let d = dirs();
        assert!(d.config_file.ends_with("config.toml"));
        assert!(d
            .state_file
            .parent()
            .unwrap()
            .ends_with(if cfg!(windows) { "Khidmat" } else { "khidmat" }));
        assert!(d.jobs.ends_with("jobs"));
        assert!(d.log_file.ends_with("khidmat.log"));
    }

    #[test]
    fn wide_ends_with_nul() {
        assert_eq!(wide("ab"), [97, 98, 0]);
    }
}
