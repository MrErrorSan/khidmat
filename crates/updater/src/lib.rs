//! Signed updates from GitHub releases: downloaded quietly, installed at the app's next start.
//! Knows nothing about the app or its windows. README.md beside this crate says what the app and its setup must do for
//! each kind of install. They share these names:
//! - mutex `<app>.Setup`: the setup is running;
//! - mutex `<app>.Running.<version>`: this version started properly;
//! - `--updated` or `--update-failed`: what the setup says when it starts the app again;
//! - `--updater-start`, then the app's own flags: the setup has administrator rights, the app must not get them;
//! - `/UPDATE=1`, and `/CURRENTUSER` or `/ALLUSERS`: what the setup is started with.
//!
//! Empty on anything but Windows.
#![cfg(windows)]
mod admin;
mod install;
pub mod manifest;
mod net;
mod state;

pub use install::{installed, mutex_exists, Install};
use manifest::{Release, Version};
use state::{Ended, Installing, Saved, Told};
use std::ffi::OsString;
use std::os::windows::io::OwnedHandle;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fs, io};

const HOUR: Duration = Duration::from_secs(60 * 60);
const AFTER_START: Duration = Duration::from_secs(120);

/// The app to itself, with administrator rights: install what is ready. Then the paths of `state` and `downloads`.
const INSTALL: &str = "--updater-install";
/// The setup to the app: start again as the signed-in user, with the flags that follow.
const START: &str = "--updater-start";
/// `START` to itself, once it runs as that user.
const START_HERE: &str = "--updater-start-here";
/// What `START` ends with when it couldn't. Any other code but 0 means that the program itself is broken.
const NOT_STARTED: i32 = 3;
/// ERROR_CANCELLED: the user refused the administrator prompt.
const REFUSED: i32 = 1223;

pub struct Config {
    /// The name in `update.json` and in the mutexes.
    pub app: &'static str,
    /// `owner/name` on GitHub.
    pub repo: &'static str,
    /// The setup's AppId, with its braces.
    pub app_id: &'static str,
    pub version: &'static str,
    /// Any of these may sign a release.
    pub keys: Vec<&'static str>,
    /// `updates.json`. System-wide and with administrator rights, this and `downloads` must be in a folder that exists
    /// and that only administrators can write to. Otherwise nothing is downloaded or installed.
    pub state: PathBuf,
    /// A folder of its own: it is emptied.
    pub downloads: PathBuf,
    /// Asked right before each install. `false`: not now. The update stays ready, and the app goes on.
    pub may_install: fn() -> bool,
    /// Test builds only: a local web server instead of GitHub.
    pub test_feed: Option<&'static str>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Banner {
    #[default]
    None,
    /// Downloaded, and installed at the next start. With `View::needs_admin`, and in a service, only by
    /// `Updater::restart`.
    Ready(String),
    Updated(String),
    Failed(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Check {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub banner: Banner,
    /// The user closed the banner. What it said is still true.
    pub dismissed: bool,
    pub check: Check,
    pub automatic: bool,
    /// The setup installed this copy, so it can be updated.
    pub installed: bool,
    /// Windows will ask for an administrator, so it waits for the user: show Update now instead of Restart now.
    pub needs_admin: bool,
}

enum Command {
    Check { retry: bool },
    Restart,
    Dismiss,
    SetAutomatic(bool),
}

/// This start of the app goes on.
pub struct Started {
    work: Work,
    /// The app was updated or not while its window was open, or the user just opened it.
    pub open_window: bool,
}

/// For an app that can be installed system-wide but runs without administrator rights. Call it first in `main`, before
/// anything looks at the arguments or for another copy. When this process was started for one of the updater's own
/// steps, it does that and never returns.
pub fn handle_flags(config: &Config) {
    let mut args = std::env::args_os().skip(1);
    let flag = args.next().unwrap_or_default();
    if flag == INSTALL {
        let paths = args.next().zip(args.next());
        let done = paths.and_then(|(state, downloads)| install_elevated(config, state.as_ref(), downloads.as_ref()));
        std::process::exit(if done.is_some() { 0 } else { 1 });
    }
    if flag == START || flag == START_HERE {
        let mut args: Vec<OsString> = args.collect();
        let started = if flag == START && admin::is_admin() {
            args.insert(0, START_HERE.into());
            admin::run_again_from_desktop(&args)
        } else {
            admin::run_again_with_own_environment(&args)
        };
        std::process::exit(if started.is_ok() { 0 } else { NOT_STARTED });
    }
}

/// With administrator rights, for a copy of the app without them. Both paths come from that copy, so what they lead to
/// is believed only once it is checked here: the signature, and the setup before and after it is copied beside this
/// program. That copy's user can also set variables for this process, so the setup doesn't get those.
fn install_elevated(config: &Config, state: &Path, downloads: &Path) -> Option<()> {
    // Not a network address: looking there would show this account's sign-in to another computer.
    let on_a_drive = |p: &Path| match p.components().next() {
        Some(Component::Prefix(start)) => matches!(start.kind(), Prefix::Disk(_)),
        _ => false,
    };
    let allowed = admin::is_admin() && installed(config.app_id) == Install::SystemWide;
    if !allowed || !on_a_drive(state) || !on_a_drive(downloads) {
        return None;
    }
    let version = Version::parse(config.version)?;
    let release = Saved::load(state).ready(&config.keys, config.app, install::os_build(), version)?;
    let exe = std::env::current_exe().ok()?;
    let program = exe.parent().filter(|p| admin::is_protected(p))?;
    let vars = admin::environment_for_setup().ok()?;
    let folder = program.join("update");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir(&folder).ok()?;
    let copy = install::take_in(&downloads.join(&release.file.name), &folder, &release.file);
    // This process then ends at once: the setup is about to replace its file.
    let started = copy.and_then(|(setup, _held)| install::run(&setup, Install::SystemWide, Some(vars)).ok());
    if started.is_none() {
        let _ = fs::remove_dir_all(&folder);
    }
    started.map(drop)
}

/// Call once this copy is the only one. `None`: a setup is at work and starts the app when it is done, so exit now.
pub fn start(config: Config, open_window: bool) -> Option<Started> {
    install::restore_temp();
    let has = |flag: &str| std::env::args_os().any(|a| a == flag);
    let told = match () {
        _ if has("--updated") => Told::Updated,
        _ if has("--update-failed") => Told::Failed,
        _ => Told::Nothing,
    };
    let work = Work::new(config);
    let setup_runs = install::setup_runs(work.config.app);
    work.begin(told, setup_runs, open_window)
}

/// For a Windows service, which has work to do before it can make way for a setup. It never installs by itself: when
/// the view says `Ready`, call `Updater::restart`, and the setup stops the service. How the last update ended comes
/// from the saved state and the running version alone, because a service gets no flags.
pub fn start_service(config: Config) -> Started {
    let mut work = Work::new(config);
    if work.end(Told::Nothing).is_none() {
        work.show_ready();
    }
    Started { work, open_window: false }
}

impl Started {
    /// What `run` will report first. `Banner::Failed` here means that the last update didn't work: an app that keeps
    /// its own copy of its settings puts it back now, before it reads them.
    pub fn view(&self) -> &View {
        &self.work.view
    }

    /// Tells the setup that this version works, so the old one is deleted. Call it once the windows exist: README.md.
    /// Then checks and downloads on its own thread; `on_change` runs there.
    pub fn run(self, on_change: impl Fn(View) + Send + 'static) -> Updater {
        let mut work = self.work;
        install::hold_mutex(&format!("{}.Running.{}", work.config.app, work.version));
        if work.unsaved {
            work.save();
        }
        let (commands, inbox) = mpsc::channel();
        let _ = std::thread::Builder::new().name("updater".into()).spawn(move || {
            on_change(work.view.clone());
            let mut wait = if work.config.test_feed.is_some() { Duration::from_secs(3) } else { AFTER_START };
            loop {
                match inbox.recv_timeout(wait) {
                    Ok(Command::Restart) => {
                        work.restart();
                        // A double click must not ask for an administrator twice.
                        for command in inbox.try_iter().filter(|c| !matches!(c, Command::Restart)) {
                            work.obey(command, &on_change);
                        }
                    }
                    Ok(command) => work.obey(command, &on_change),
                    Err(RecvTimeoutError::Timeout) => {
                        wait = HOUR;
                        work.tidy();
                        if work.view.installed && work.saved.due(now()) {
                            work.check(false, false, &on_change);
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                on_change(work.view.clone());
            }
        });
        Updater(commands)
    }
}

#[derive(Clone)]
pub struct Updater(Sender<Command>);

impl Updater {
    /// Check now, or Try again: also downloads a version that failed before.
    pub fn check(&self) {
        let _ = self.0.send(Command::Check { retry: true });
    }
    /// Check now, for an app without Try again: a version that failed is left alone until there is a newer one.
    pub fn check_without_retry(&self) {
        let _ = self.0.send(Command::Check { retry: false });
    }
    /// Restart now, or Update now: the only thing that asks for an administrator.
    pub fn restart(&self) {
        let _ = self.0.send(Command::Restart);
    }
    pub fn dismiss(&self) {
        let _ = self.0.send(Command::Dismiss);
    }
    pub fn set_automatic(&self, on: bool) {
        let _ = self.0.send(Command::SetAutomatic(on));
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

struct Work {
    config: Config,
    version: Version,
    os_build: u32,
    saved: Saved,
    view: View,
    install: Install,
    /// System-wide and with administrator rights: only folders that normal programs can't write to will do.
    guarded: bool,
    /// Guarded, and the folders are no good: nothing is read or written there.
    blocked: bool,
    /// "Updated" goes to disk only once this version says that it runs. If it dies before that, the old one must still
    /// find that an update was being installed.
    unsaved: bool,
}

impl Work {
    fn new(config: Config) -> Work {
        let install = installed(config.app_id);
        Work::with(config, install, admin::is_admin())
    }

    fn with(config: Config, install: Install, admin: bool) -> Work {
        let version = Version::parse(config.version).expect("the app's version is x.y.z");
        let guarded = install == Install::SystemWide && admin;
        let blocked = guarded && !admin::folders_are_protected(&config.state, &config.downloads);
        let saved = if blocked { Saved::default() } else { Saved::load(&config.state) };
        let installed = install != Install::NotInstalled && !config.keys.is_empty() && !blocked;
        let needs_admin = installed && install == Install::SystemWide && !admin;
        let view = View { automatic: saved.automatic, installed, needs_admin, ..View::default() };
        Work { config, version, os_build: install::os_build(), saved, view, install, guarded, blocked, unsaved: false }
    }

    fn begin(mut self, told: Told, setup_runs: bool, open_window: bool) -> Option<Started> {
        if told == Told::Nothing && setup_runs && self.saved.installing.is_some() {
            return None;
        }
        let ended = self.end(told);
        if ended.is_none() && self.view.installed && told == Told::Nothing {
            if let Some(release) = self.ready() {
                // A setup that someone started by hand: a second one would get in its way.
                if self.view.needs_admin || setup_runs || !(self.config.may_install)() {
                    self.show_ready();
                } else if let Some((mut setup, held)) = self.install(&release, open_window) {
                    // Until then this copy holds the app's place, so a second click doesn't open the old version.
                    if install::gets_to_work(self.config.app, &mut setup) {
                        std::mem::forget(held); // Until this process ends.
                        return None;
                    }
                    self.failed();
                }
            }
        }
        let open_window = open_window || ended.is_some_and(|e| e.open_window);
        Some(Started { work: self, open_window })
    }

    /// Takes in how the last update ended, if there was one.
    fn end(&mut self, told: Told) -> Option<Ended> {
        let ended = self.saved.finish(told, self.version)?;
        self.unsaved = ended.updated;
        if !self.unsaved {
            self.save();
        }
        self.show_ended(&ended);
        Some(ended)
    }

    /// For an update that waits for someone to start it.
    fn show_ready(&mut self) {
        if let Some(release) = self.ready().filter(|_| self.view.installed) {
            let version = release.version.to_string();
            self.view.dismissed = self.saved.dismissed.as_ref() == Some(&version);
            self.view.banner = Banner::Ready(version);
        }
    }

    fn save(&self) {
        if !self.blocked {
            let _ = self.saved.save(&self.config.state);
        }
    }

    fn ready(&self) -> Option<Release> {
        self.saved.ready(&self.config.keys, self.config.app, self.os_build, self.version)
    }

    /// The setup of `release`, held open so that it can't change, if it is all there.
    fn downloaded(&self, release: &Release) -> Option<fs::File> {
        let path = self.config.downloads.join(&release.file.name);
        let held = install::verified(&path, &release.file)?;
        (!self.guarded || admin::is_protected(&path)).then_some(held)
    }

    fn show_ended(&mut self, ended: &Ended) {
        let version = ended.version.clone();
        self.view.dismissed = false;
        self.view.banner = if ended.updated { Banner::Updated(version) } else { Banner::Failed(version) };
    }

    fn obey(&mut self, command: Command, on_change: &impl Fn(View)) {
        match command {
            Command::Check { retry } => self.check(true, retry, on_change),
            Command::Restart => self.restart(),
            Command::SetAutomatic(on) => self.set_automatic(on),
            Command::Dismiss => {
                self.view.dismissed = true;
                // It shows at every start until the user installs it, so this has to be remembered.
                if let (true, Banner::Ready(version)) = (self.view.needs_admin, &self.view.banner) {
                    self.saved.dismissed = Some(version.clone());
                    self.save();
                }
            }
        }
    }

    /// Verifies the downloaded setup once more and runs it. Keep the file open as long as it runs. `None`: it didn't start, and the banner says so if it
    /// should have.
    fn install(&mut self, release: &Release, open_window: bool) -> Option<(std::process::Child, fs::File)> {
        let Some(held) = self.downloaded(release) else {
            self.forget_damaged();
            return None;
        };
        if !self.note_installing(release, open_window) {
            return None;
        }
        let child = install::run(&self.config.downloads.join(&release.file.name), self.install, None);
        if child.is_err() {
            self.failed();
        }
        Some((child.ok()?, held))
    }

    /// Asks for an administrator through `ask`; the process that this starts does the installing. When the user
    /// refuses, nothing has happened, so nothing changes.
    fn install_as_admin(&mut self, release: &Release, ask: impl FnOnce(&Config) -> io::Result<OwnedHandle>) {
        if self.downloaded(release).is_none() {
            return self.forget_damaged();
        }
        if !self.note_installing(release, true) {
            return;
        }
        let asked = ask(&self.config);
        if asked.as_ref().is_err_and(|e| e.raw_os_error() == Some(REFUSED)) {
            self.saved.installing = None;
            return self.save();
        }
        if asked.is_ok_and(|elevated| admin::succeeded(&elevated)) {
            // A setup that works ends this process first.
            install::wait_for_setup(self.config.app);
        }
        self.failed();
    }

    /// Damaged or gone: it is downloaded again.
    fn forget_damaged(&mut self) {
        self.saved.ready = None;
        self.saved.last_check = None;
        self.view.banner = Banner::None;
        self.save();
    }

    /// `false`: it can't be written down, so don't start the setup. If that failed, nothing would remember it, and it
    /// would be tried again at every start.
    fn note_installing(&mut self, release: &Release, open_window: bool) -> bool {
        self.saved.installing = Some(Installing { version: release.version.to_string(), open_window });
        let noted = self.saved.save(&self.config.state).is_ok();
        if !noted {
            self.saved.installing = None;
            self.show_ready();
        }
        noted
    }

    fn failed(&mut self) {
        if let Some(ended) = self.saved.finish(Told::Failed, self.version) {
            self.save();
            self.show_ended(&ended);
        }
    }

    fn restart(&mut self) {
        let Some(release) = self.ready() else { return };
        if install::setup_runs(self.config.app) || !(self.config.may_install)() {
            return;
        }
        if self.view.needs_admin {
            return self.install_as_admin(&release, |config| {
                let paths = [&config.state, &config.downloads];
                let [state, downloads] = paths.map(|p| p.clone().into_os_string());
                admin::run_again_as_admin(&[INSTALL.into(), state, downloads])
            });
        }
        if let Some((mut setup, _held)) = self.install(&release, true) {
            // A setup that works ends this process first.
            let _ = setup.wait();
            self.failed();
        }
    }

    fn set_automatic(&mut self, on: bool) {
        self.saved.automatic = on;
        self.view.automatic = on;
        if !on {
            self.saved.ready = None;
            if matches!(self.view.banner, Banner::Ready(_)) {
                self.view.banner = Banner::None;
            }
        }
        self.save();
        self.tidy();
    }

    /// The setup that just updated the app can't be deleted while it is still closing, so this is tried again hourly.
    fn tidy(&self) {
        if self.saved.ready.is_none() && !self.blocked {
            let _ = fs::remove_dir_all(&self.config.downloads);
        }
    }

    /// `asked`: the user pressed a button. `retry`: also a version that failed before.
    fn check(&mut self, asked: bool, retry: bool, on_change: &impl Fn(View)) {
        self.view.check = Check::Checking;
        on_change(self.view.clone());
        let result = self.look(asked, retry);
        self.view.check = match result {
            Some(newer) if !newer => Check::UpToDate,
            None if asked => Check::Failed,
            _ => Check::Idle,
        };
        self.save();
    }

    /// `Some(true)`: a newer version is ready. `None`: no trustworthy answer, or the download failed.
    fn look(&mut self, asked: bool, retry: bool) -> Option<bool> {
        if self.blocked {
            return None;
        }
        let latest = match self.config.test_feed {
            Some(feed) => format!("{feed}/update.json"),
            None => format!("https://github.com/{}/releases/latest/download/update.json", self.config.repo),
        };
        let https_only = self.config.test_feed.is_none();
        let text = net::text(&latest, https_only)?;
        let release = manifest::open(&text, &self.config.keys, self.config.app, self.os_build).ok()?;
        let Some(release) = release.filter(|r| r.version > self.version) else {
            // Also when a release was pulled: what is downloaded no longer counts.
            self.saved.ready = None;
            if matches!(self.view.banner, Banner::Ready(_)) {
                self.view.banner = Banner::None;
            }
            self.saved.last_check = Some(now());
            return Some(false);
        };
        if !self.saved.wants(&release, self.version, retry) {
            self.saved.last_check = Some(now());
            return Some(true);
        }
        if self.downloaded(&release).is_none() {
            self.saved.ready = None;
            self.tidy();
            fs::create_dir_all(&self.config.downloads).ok()?;
            let url = match self.config.test_feed {
                Some(feed) => format!("{feed}/{}", release.file.name),
                None => {
                    let (repo, version, name) = (self.config.repo, release.version, &release.file.name);
                    format!("https://github.com/{repo}/releases/download/v{version}/{name}")
                }
            };
            let path = self.config.downloads.join(&release.file.name);
            if !net::file(&url, &path, release.file.size, https_only) || self.downloaded(&release).is_none() {
                self.tidy();
                return None;
            }
        }
        self.saved.failed = None;
        self.saved.ready = Some(text);
        self.saved.last_check = Some(now());
        let banner = Banner::Ready(release.version.to_string());
        if asked || self.view.banner != banner {
            self.view.dismissed = false;
        }
        self.view.banner = banner;
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::tests::{pair, sign, text, HASH};
    use sha2::{Digest, Sha256};

    /// An installed 0.0.2 with 0.0.3 downloaded. The "setup" can't run, so an attempt to install it shows as `Failed`.
    fn with_update_ready(test: &'static str, install: Install, may_install: fn() -> bool) -> Work {
        with_setup(test, install, may_install, b"abc")
    }

    fn with_setup(test: &'static str, install: Install, may_install: fn() -> bool, setup: &[u8]) -> Work {
        let dir = std::env::temp_dir().join(format!("updater-{test}-{}", std::process::id()));
        fs::create_dir_all(dir.join("update")).unwrap();
        fs::write(dir.join("update").join("App-Setup.exe"), setup).unwrap();
        let (key, public) = pair();
        let hash: String = Sha256::digest(setup).iter().map(|b| format!("{b:02x}")).collect();
        let size = format!("\"size\":{}", setup.len());
        let release = text(test, "0.0.3").replace(HASH, &hash).replace("\"size\":9", &size);
        let saved = Saved { ready: Some(sign(&key, &release)), ..Saved::default() };
        saved.save(&dir.join("updates.json")).unwrap();
        let config = Config {
            app: test,
            repo: "",
            app_id: "",
            version: "0.0.2",
            keys: vec![public.leak()],
            state: dir.join("updates.json"),
            downloads: dir.join("update"),
            may_install,
            test_feed: None,
        };
        Work { os_build: 26200, ..Work::with(config, install, false) }
    }

    fn still_ready(work: &Work) -> bool {
        let saved = Saved::load(&work.config.state);
        let on_disk = saved.ready.is_some() && saved.installing.is_none() && saved.failed.is_none();
        on_disk && work.ready().is_some() && work.view.banner == Banner::Ready("0.0.3".into())
    }

    fn clean(work: Work) {
        fs::remove_dir_all(work.config.state.parent().unwrap()).unwrap();
    }

    /// If this breaks, Windows asks for an administrator out of nowhere at start, or saying no to that ends the update.
    #[test]
    fn without_admin_rights_it_waits_for_the_user_and_a_refused_prompt_is_not_a_failure() {
        let work = with_update_ready("refused", Install::SystemWide, || true);
        let mut work = work.begin(Told::Nothing, false, false).unwrap().work;
        assert!(work.view.needs_admin && still_ready(&work));
        let release = work.ready().unwrap();
        work.install_as_admin(&release, |_| Err(io::Error::from_raw_os_error(REFUSED)));
        assert!(still_ready(&work));
        // Any other error is a failure, so the check above means something.
        work.install_as_admin(&release, |_| Err(io::Error::from_raw_os_error(5)));
        assert_eq!(work.view.banner, Banner::Failed("0.0.3".into()));
        clean(work);
    }

    /// If this breaks, a setup runs while the app still needs its files, or saying "not now" ends the update.
    #[test]
    fn not_now_leaves_the_update_ready() {
        let work = with_update_ready("not-now", Install::PerUser, || false);
        let mut work = work.begin(Told::Nothing, false, false).unwrap().work;
        assert!(still_ready(&work));
        work.restart();
        assert!(still_ready(&work));
        work.config.may_install = || true;
        work.restart();
        assert_eq!(work.view.banner, Banner::Failed("0.0.3".into()));
        clean(work);
    }

    /// If this breaks, two setups replace the same files, or the app waits for ever for one that it didn't start.
    #[test]
    fn a_setup_that_already_runs_means_not_now() {
        let work = with_update_ready("busy", Install::PerUser, || true);
        let mut work = work.begin(Told::Nothing, true, false).unwrap().work;
        assert!(still_ready(&work));
        install::hold_mutex("busy.Setup");
        work.restart();
        assert!(still_ready(&work));
        clean(work);
    }

    /// If this breaks, opening the app again right after an update started says that the update failed.
    #[test]
    fn it_makes_way_only_once_the_setup_is_at_work() {
        // A program that doesn't know the setup's arguments, so it ends at once.
        let ends = fs::read(install::system32().join("where.exe")).unwrap();
        let work = with_setup("ends", Install::PerUser, || true, &ends);
        let work = work.begin(Told::Nothing, false, false).expect("it left without a setup").work;
        assert_eq!(work.view.banner, Banner::Failed("0.0.3".into()));
        clean(work);

        let mut setup = std::process::Command::new(install::system32().join("ping.exe"));
        let mut setup = setup.args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let unpacks = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(300));
            install::hold_mutex("late.Setup");
        });
        assert!(install::gets_to_work("late", &mut setup) && install::setup_runs("late"));
        setup.kill().unwrap();
        unpacks.join().unwrap();
    }

    /// If this breaks, a setup that fails is started again at every start, because nothing remembers it.
    #[test]
    fn no_setup_runs_when_that_cannot_be_written_down() {
        let work = with_update_ready("unsaved", Install::PerUser, || true);
        fs::create_dir(work.config.state.with_extension("json.tmp")).unwrap(); // Where `save` writes first.
        let mut work = work.begin(Told::Nothing, false, false).unwrap().work;
        assert!(still_ready(&work));
        work.install_as_admin(&work.ready().unwrap(), |_| panic!("asked for an administrator"));
        assert!(still_ready(&work));
        clean(work);
    }

    /// If this breaks, a version that dies at start is installed again and again.
    #[test]
    fn a_version_that_dies_before_it_runs_is_remembered_as_failed() {
        for install in [Install::PerUser, Install::SystemWide] {
            let mut work = with_update_ready("dies", install, || true);
            work.note_installing(&work.ready().unwrap(), false);
            work.version = Version::parse("0.0.3").unwrap();
            assert!(work.end(Told::Nothing).unwrap().updated);
            // It never got to `run`, and the setup put 0.0.2 back.
            work.saved = Saved::load(&work.config.state);
            work.version = Version::parse("0.0.2").unwrap();
            assert!(!work.end(Told::Nothing).unwrap().updated);
            assert_eq!(Saved::load(&work.config.state).failed.as_deref(), Some("0.0.3"));
            clean(work);
        }
    }
}
