//! The controller (plan step 7): it owns what the window and tray show and makes it real. It polls the services
//! (D10), starts and stops them on worker threads, runs the helper's jobs and tails their progress, reads each
//! server's databases (D15) and tracks their last update (D16), and keeps the logins and settings (D17, D18).
//!
//! Everything slow runs on a short-lived worker thread and posts its result back to the event loop with
//! `slint::invoke_from_event_loop`; the controller itself lives on the UI thread. Only `platform::` touches the OS.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use khidmat_core::catalog::{Catalog, Engine, Item, Kind};
use khidmat_core::config::{Config, Login, State};
use khidmat_core::conn::Conn;
use khidmat_core::dbs::{self, ReadError};
use khidmat_core::job::{self, Action, ErrorKey, Job, Line, Step};
use khidmat_core::svc::{self, Shown, SvcError, SvcInfo, SvcState};
use slint::{Timer, TimerMode};

use crate::app::{self, App};
use crate::platform::{self, ElevateError, Installed};
use crate::view::{
    self, AddError, AddItem, AddStep, Db, DbState, DialogModel, Glyph, HelperStep, Model, Page, Service, SettingsModel,
    SvcShown, Tool, ToolKind,
};

/// D10: every 2 s while the window is open, every 15 s while only the tray is.
const POLL_OPEN: Duration = Duration::from_secs(2);
const POLL_TRAY: Duration = Duration::from_secs(15);
/// Starting… / Stopping… last at most this long (A3).
const OP_TIMEOUT: Duration = Duration::from_secs(30);
/// Quit stops everything within this (A9).
const QUIT_CAP: Duration = Duration::from_secs(15);
/// Running → Stopped this soon after a start counts as a failed start (plan, "SCM": port check).
const EARLY_STOP: Duration = Duration::from_secs(10);
/// D15: a client run is killed after 5 s.
const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// The Composer probe's timeout.
const COMPOSER_TIMEOUT: Duration = Duration::from_secs(5);
/// The helper's progress file is read this often.
const TAIL_EVERY: Duration = Duration::from_millis(300);
/// How often a start/stop worker asks the SCM.
const STEP_WAIT: Duration = Duration::from_millis(250);
/// Jobs kept in `jobs\` (spec, "Files on disk").
const KEEP_JOBS: usize = 20;
/// `ERROR_SERVICE_CANNOT_ACCEPT_CTRL`: a stop sent while it is still starting; tried again.
const CANNOT_ACCEPT_CTRL: i32 = 1061;

// ---------------------------------------------------------------------------------------------------------------------
// Pure logic (tested below)

/// What the probe says about a catalog service (D9, as changed 2026-12-14).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// Neither the service nor an uninstall entry: no row.
    Absent,
    /// Installed, but Khidmat can't control it yet, or it isn't Manual, or (MySQL here) it has no service at all.
    NotSetUp,
    Ready(SvcInfo),
}

/// "Installed" = the service exists or the uninstall registry has it; it needs Set up when the service is missing or
/// `needs_setup()`.
pub fn probe(query: &Result<SvcInfo, SvcError>, in_registry: bool) -> Probe {
    match query {
        Ok(info) if info.needs_setup() => Probe::NotSetUp,
        Ok(info) => Probe::Ready(*info),
        Err(SvcError::NotInstalled | SvcError::Unsupported) if !in_registry => Probe::Absent,
        Err(_) => Probe::NotSetUp,
    }
}

/// D10's poll interval.
pub fn poll_interval(window_open: bool) -> Duration {
    if window_open {
        POLL_OPEN
    } else {
        POLL_TRAY
    }
}

fn shown_of(state: SvcState) -> SvcShown {
    match svc::shown(state) {
        Shown::Running => SvcShown::Running,
        Shown::Starting => SvcShown::Starting,
        Shown::Stopping => SvcShown::Stopping,
        Shown::Stopped | Shown::Error => SvcShown::Stopped,
    }
}

/// A row after a poll, when no start, stop or helper runs for it. An error line stays while the service stays
/// stopped (the owner reads it, then acts); `Absent` = no row.
pub fn after_poll(prev: Option<&SvcShown>, p: &Probe) -> Option<SvcShown> {
    match p {
        Probe::Absent => None,
        Probe::NotSetUp => Some(match prev {
            Some(SvcShown::Error(SvcError::AccessDenied)) => SvcShown::Error(SvcError::AccessDenied),
            _ => SvcShown::NotSetUp,
        }),
        Probe::Ready(info) => {
            let now = shown_of(info.state);
            Some(match prev {
                Some(SvcShown::Error(e)) if now == SvcShown::Stopped && *e != SvcError::AccessDenied => {
                    SvcShown::Error(*e)
                }
                _ => now,
            })
        }
    }
}

/// A failed helper job's error line on a row that isn't set up (a failed uninstall's `It stopped with an error.`):
/// it stays while the probe still says not set up; `held` is cleared by the row's next action. `None` = the poll
/// decides ([`after_poll`]).
pub fn held_error(prev: Option<&SvcShown>, p: &Probe, held: bool) -> Option<SvcShown> {
    match (prev, p) {
        (Some(e @ SvcShown::Error(_)), Probe::NotSetUp) if held => Some(e.clone()),
        _ => None,
    }
}

/// Something listens on the port and it isn't the service.
pub fn port_taken(listener: Option<u32>, own: Option<u32>) -> bool {
    matches!(listener, Some(p) if Some(p) != own)
}

/// A failed start's row error (UI-SPEC "Error lines", [`SvcError::line`]): another program on `port` turns any
/// other failure into `PortTaken`; the port is checked only when it can matter.
pub fn start_error(e: &SvcError, port: u16, port_taken: impl FnOnce() -> bool) -> SvcError {
    match e {
        SvcError::AccessDenied | SvcError::Timeout | SvcError::PortTaken(_) => *e,
        _ if port_taken() => SvcError::PortTaken(port),
        _ => *e,
    }
}

/// A service row's helper line: `Waiting for permission…` until the helper writes a step, then `Setting up…` or
/// `Uninstalling…`.
pub fn row_step(action: Action, step: Option<Step>) -> HelperStep {
    match (step, action) {
        (None, _) => HelperStep::Waiting,
        (Some(Step::Uninstall), _) | (Some(_), Action::Uninstall) => HelperStep::Uninstalling,
        (Some(_), _) => HelperStep::SettingUp,
    }
}

/// An Add row's line for the helper's step (UI-SPEC "Add › While installing"); no step yet = `Waiting…`.
pub fn add_step(step: Option<Step>) -> AddStep {
    match step {
        None => AddStep::Waiting,
        Some(Step::Buildtools) => AddStep::BuildTools,
        Some(Step::Install | Step::Uninstall) => AddStep::Installing,
        Some(Step::Setup) => AddStep::SettingUp,
        Some(Step::Pgvector) => AddStep::Pgvector,
        Some(Step::Done) => AddStep::Done,
    }
}

/// What the helper has written so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tail {
    pub step: Option<Step>,
    pub error: Option<(ErrorKey, String)>,
    /// The last non-empty `log` line (`Couldn't install. {text}` when the error line has none).
    pub last_log: String,
    /// A line not ended yet.
    partial: Vec<u8>,
}

impl Tail {
    /// New bytes of the progress file; `end` = the helper has exited, so a last unterminated line counts too.
    pub fn feed(&mut self, bytes: &[u8], end: bool) {
        self.partial.extend_from_slice(bytes);
        while let Some(pos) = self.partial.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.partial.drain(..=pos).collect();
            self.line(&String::from_utf8_lossy(&line));
        }
        if end && !self.partial.is_empty() {
            let line = std::mem::take(&mut self.partial);
            self.line(&String::from_utf8_lossy(&line));
        }
    }

    fn line(&mut self, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        match job::parse_line(text) {
            Line::Step(s) => self.step = Some(s),
            Line::Log(t) => {
                if !t.trim().is_empty() {
                    self.last_log = t.trim().to_string();
                }
            }
            Line::Error(k, t) => self.error = Some((k, t.trim().to_string())),
        }
    }
}

/// How a helper job ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// The UAC prompt was declined.
    Cancelled,
    Failed(AddError),
}

/// The job's end from `elevate`'s result and what the helper wrote: an `error` line wins; `done` is success; an exit
/// without either is a failure whose text is the last log line (else the exit code).
pub fn outcome(run: &Result<i32, ElevateError>, tail: &Tail) -> Outcome {
    if run == &Err(ElevateError::Cancelled) {
        return Outcome::Cancelled;
    }
    let last = |fallback: String| {
        if tail.last_log.is_empty() {
            fallback
        } else {
            tail.last_log.clone()
        }
    };
    if let Some((key, text)) = &tail.error {
        return Outcome::Failed(match key {
            ErrorKey::WingetMissing => AddError::WingetMissing,
            ErrorKey::Failed if text.is_empty() => AddError::Failed(last(String::new())),
            ErrorKey::Failed => AddError::Failed(text.clone()),
        });
    }
    if tail.step == Some(Step::Done) {
        return Outcome::Done;
    }
    Outcome::Failed(AddError::Failed(match run {
        Ok(code) => last(format!("The helper ended with code {code}.")),
        Err(ElevateError::Os(code)) => last(format!("Windows error {code}.")),
        Err(_) => last(String::new()),
    }))
}

/// `php composer.phar --version` → `2.9.2` (from `Composer version 2.9.2 2025-11-19 21:57:25`).
pub fn composer_version(stdout: &str) -> Option<String> {
    stdout.lines().find_map(|l| {
        let rest = l.trim().strip_prefix("Composer version ")?;
        rest.split_whitespace().next().map(str::to_string)
    })
}

/// Job file stems (`<stamp>-<id>`) to delete so only the newest `keep` remain; stamps are fixed-width, so name
/// order is time order.
pub fn jobs_to_prune(mut stems: Vec<String>, keep: usize) -> Vec<String> {
    stems.sort();
    stems.dedup();
    let old = stems.len().saturating_sub(keep);
    stems.truncate(old);
    stems
}

/// A failed read → the Databases state (UI-SPEC "Databases › States"). Only a sign-in error (`classify`: a wrong
/// password, or a missing role or database) on an engine with logins is the sign-in state (`Edit login` is the
/// fix); any other failure is the "didn't answer" state, whose `Try again` is the only other fix UI-SPEC has.
pub fn read_state(engine: Engine, e: &ReadError) -> DbState {
    match e {
        ReadError::ClientMissing => DbState::ClientMissing,
        ReadError::Unreachable => DbState::Stopped,
        ReadError::LoginFailed if engine != Engine::Redis => DbState::LoginFailed,
        ReadError::TimedOut | ReadError::LoginFailed | ReadError::Other(_) => DbState::TimedOut,
    }
}

/// A tried login "didn't work" only when the server refused it; a stopped or missing server can't say, so it is
/// saved.
pub fn login_refused(r: &Result<(), ReadError>) -> bool {
    matches!(r, Err(ReadError::LoginFailed | ReadError::Other(_)))
}

/// A database's own login shows `Login failed for {user}` only when the server refused it (A17), not when the
/// check timed out or couldn't reach the server.
pub fn login_check_failed(r: &Result<(), ReadError>) -> bool {
    matches!(r, Err(ReadError::LoginFailed))
}

/// Redis rows are `db{n}`; the connection's database is `n`.
pub fn db_key(engine: Engine, name: &str) -> &str {
    match engine {
        Engine::Redis => name.strip_prefix("db").unwrap_or(name),
        _ => name,
    }
}

/// `login:<service>[:<db>]` → (service, db). A database name keeps any `:` it has.
pub fn login_target(action: &str) -> Option<(&str, Option<&str>)> {
    let rest = action.strip_prefix("login:")?;
    Some(match rest.split_once(':') {
        Some((service, db)) => (service, Some(db)),
        None => (rest, None),
    })
}

// ---------------------------------------------------------------------------------------------------------------------
// Threads

/// Runs `f` on a short-lived worker thread.
fn spawn(f: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().stack_size(512 * 1024).spawn(f) {
        app::log(&format!("Worker not started ({e})"));
    }
}

/// Runs `f` on the event loop with the app and its controller.
fn post(f: impl FnOnce(&Rc<App>, &Rc<Controller>) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        app::with(|a| {
            if let Some(c) = a.ctl() {
                f(a, &c);
            }
        })
    });
}

/// Starts the service and waits until the SCM says Running, a stop, or 30 s. Also its last state.
fn run_start(item: &Item) -> (Result<(), SvcError>, Option<SvcInfo>) {
    let port = item.port;
    let fail = |e: SvcError, pid: Option<u32>| Err(start_error(&e, port, || port_taken(platform::port_pid(port), pid)));
    if let Err(e) = platform::svc_start(item) {
        return (fail(e, None), None);
    }
    let deadline = Instant::now() + OP_TIMEOUT;
    loop {
        std::thread::sleep(STEP_WAIT);
        match platform::svc_query(item) {
            Ok(i) if i.state == SvcState::Running => return (Ok(()), Some(i)),
            Ok(i) if i.state == SvcState::Stopped => return (fail(SvcError::Os(0), i.pid), Some(i)),
            Ok(i) if Instant::now() >= deadline => return (Err(SvcError::Timeout), Some(i)),
            Ok(_) => {}
            Err(e) => return (fail(e, None), None),
        }
    }
}

/// Stops the service and waits until the SCM says Stopped or `deadline`. Also its last state.
fn run_stop(item: &Item, deadline: Instant) -> (Result<(), SvcError>, Option<SvcInfo>) {
    loop {
        match platform::svc_stop(item) {
            Ok(()) => break,
            Err(SvcError::Os(CANNOT_ACCEPT_CTRL)) if Instant::now() < deadline => std::thread::sleep(STEP_WAIT),
            Err(e) => return (Err(e), None),
        }
    }
    loop {
        match platform::svc_query(item) {
            Ok(i) if i.state == SvcState::Stopped => return (Ok(()), Some(i)),
            Ok(i) if Instant::now() >= deadline => return (Err(SvcError::Timeout), Some(i)),
            Ok(_) => {}
            Err(e) => return (Err(e), None),
        }
        std::thread::sleep(STEP_WAIT);
    }
}

/// The item's client exe (`psql.exe`, `php.exe`, `dbeaver.exe`).
fn client_path(item: &Item, location: Option<&Path>) -> Option<PathBuf> {
    let client = item.os()?.client.as_deref()?;
    Some(platform::item_path(item, location, client))
}

/// The Composer version, when Composer is where the PHP init step puts it.
fn probe_composer(php: &Path) -> Option<String> {
    let phar = platform::composer_dir()?.join("composer.phar");
    if !phar.is_file() {
        return None;
    }
    let args = [phar.to_string_lossy().into_owned(), "--version".to_string()];
    let out = platform::run_hidden(php, &args, &[], COMPOSER_TIMEOUT);
    composer_version(&out.stdout)
}

/// One poll's answers.
struct Polled {
    started: Instant,
    scm: Vec<(String, Result<SvcInfo, SvcError>)>,
    /// A full probe also reads the uninstall registry.
    reg: Option<Vec<(String, Option<Installed>)>>,
    /// Looked for: the Composer version (`None` inside = no Composer).
    composer: Option<Option<String>>,
}

fn listed(cat: &Catalog) -> impl Iterator<Item = &Item> {
    cat.items
        .iter()
        .filter(|i| matches!(i.kind, Kind::Service | Kind::Tool) && i.os().is_some())
}

/// Asks the SCM about every catalog service (cheap: three `OpenService` calls); a full probe also reads the
/// uninstall registry, and the Composer version once.
fn poll_now(cat: &Catalog, full: bool, want_composer: bool) -> Polled {
    let started = Instant::now();
    let scm = cat
        .listed(Kind::Service)
        .into_iter()
        .map(|i| (i.id.clone(), platform::svc_query(i)))
        .collect();
    let reg: Option<Vec<(String, Option<Installed>)>> = full.then(|| {
        listed(cat)
            .map(|i| {
                let found = i
                    .os()
                    .and_then(|o| o.display_name.as_deref())
                    .and_then(platform::installed);
                (i.id.clone(), found)
            })
            .collect()
    });
    let composer = match (&reg, cat.get("php")) {
        (Some(reg), Some(php)) if want_composer => reg
            .iter()
            .find(|(id, _)| id == "php")
            .and_then(|(_, found)| found.as_ref())
            .map(|found| client_path(php, found.location.as_deref()).and_then(|exe| probe_composer(&exe))),
        _ => None,
    };
    Polled {
        started,
        scm,
        reg,
        composer,
    }
}

fn run_client(client: &Path, cmd: &dbs::Command) -> (Result<(), ReadError>, String) {
    let out = platform::run_hidden(client, &cmd.args, &cmd.env, READ_TIMEOUT);
    (
        dbs::from_run(out.code, out.timed_out, out.missing, &out.stderr),
        out.stdout,
    )
}

/// D15: the list as the server login.
fn read_now(item: &Item, cfg: &Config, client: &Path) -> Result<Vec<dbs::Db>, ReadError> {
    let conn = Conn::for_server(item, cfg);
    let (r, stdout) = run_client(client, &dbs::list_command(&conn));
    r.map(|()| dbs::parse(item.engine, &stdout))
}

/// A17: `SELECT 1` for each database with its own login, all at once; each result is posted as it comes.
fn check_logins(item: &Item, cfg: &Config, client: &Path, gen: u64, names: Vec<String>) {
    std::thread::scope(|scope| {
        for name in names {
            let spawned = std::thread::Builder::new()
                .stack_size(256 * 1024)
                .spawn_scoped(scope, move || {
                    let conn = Conn::for_db(item, cfg, &name);
                    let failed = login_check_failed(&run_client(client, &dbs::check_command(&conn)).0);
                    let id = item.id.clone();
                    post(move |a, c| c.login_checked(a, &id, gen, &name, failed));
                });
            if let Err(e) = spawned {
                app::log(&format!("Login check not started ({e})"));
            }
        }
    });
}

// ---------------------------------------------------------------------------------------------------------------------
// The controller

/// Start or stop, in flight for a service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpKind {
    Start,
    Stop,
}

/// The one helper job (one at a time).
struct JobRun {
    id: String,
    action: Action,
    log: PathBuf,
    offset: u64,
    tail: Tail,
    /// The row before the job (a declined UAC prompt puts it back): its state, held error and `Details` target.
    prior: Option<(SvcShown, bool, Option<PathBuf>)>,
    /// Reads the progress file every 300 ms.
    _timer: Timer,
}

pub struct Controller {
    cat: Arc<Catalog>,
    dirs: platform::Dirs,
    cfg: RefCell<Config>,
    state: RefCell<State>,
    /// The SCM's last answer per service id.
    scm: RefCell<HashMap<String, Result<SvcInfo, SvcError>>>,
    /// The uninstall-registry entry per listed item id (full probes only).
    reg: RefCell<HashMap<String, Option<Installed>>>,
    /// `None` = not looked for yet; `Some(None)` = no Composer.
    composer: RefCell<Option<Option<String>>>,
    window_open: Cell<bool>,
    timer: Timer,
    polling: Cell<bool>,
    want_full: Cell<bool>,
    next_gen: Cell<u64>,
    /// Start/stop in flight: service id → (generation, kind).
    ops: RefCell<HashMap<String, (u64, OpKind)>>,
    /// When the last start/stop ended (a poll that began before it is stale for that row).
    op_end: RefCell<HashMap<String, Instant>>,
    /// When a start succeeded (Running → Stopped within 10 s is a failed start).
    started: RefCell<HashMap<String, Instant>>,
    /// `Start {name}` on Databases: read once it runs.
    read_after_start: RefCell<Option<String>>,
    read_gen: Cell<u64>,
    login_gen: Cell<u64>,
    job: RefCell<Option<JobRun>>,
    /// What `Details` opens for a row with an error.
    details: RefCell<HashMap<String, PathBuf>>,
    /// Rows whose failed job's error line stays while they aren't set up ([`held_error`]).
    held: RefCell<HashSet<String>>,
    quitting: Cell<bool>,
}

impl Controller {
    pub fn new() -> Rc<Controller> {
        let dirs = platform::dirs();
        let cfg = Config::load(&dirs.config_file);
        let state = State::load(&dirs.state_file);
        Rc::new(Controller {
            cat: Arc::new(Catalog::shipped()),
            dirs,
            cfg: RefCell::new(cfg),
            state: RefCell::new(state),
            scm: RefCell::default(),
            reg: RefCell::default(),
            composer: RefCell::new(None),
            window_open: Cell::new(false),
            timer: Timer::default(),
            polling: Cell::new(false),
            want_full: Cell::new(false),
            next_gen: Cell::new(0),
            ops: RefCell::default(),
            op_end: RefCell::default(),
            started: RefCell::default(),
            read_after_start: RefCell::new(None),
            read_gen: Cell::new(0),
            login_gen: Cell::new(0),
            job: RefCell::new(None),
            details: RefCell::default(),
            held: RefCell::default(),
            quitting: Cell::new(false),
        })
    }

    fn gen(&self) -> u64 {
        self.next_gen.set(self.next_gen.get() + 1);
        self.next_gen.get()
    }

    /// The first model, from a probe on this thread (the window opens on real rows); Composer comes after.
    pub fn initial_model(&self) -> Model {
        let polled = poll_now(&self.cat, true, false);
        self.store(polled);
        let cfg = self.cfg.borrow();
        let mut m = Model {
            settings: SettingsModel {
                stop_on_quit: cfg.stop_on_quit,
                start_with_windows: cfg.start_with_windows,
                windows_accent: cfg.windows_accent,
            },
            ..Default::default()
        };
        drop(cfg);
        self.rebuild(&mut m);
        m
    }

    /// The poll timer (tray rate until the window shows) and the first full probe (Composer).
    pub fn start(self: &Rc<Self>, app: &Rc<App>) {
        self.restart_timer(app.window_open());
        self.poll(true);
    }

    fn restart_timer(&self, window_open: bool) {
        self.window_open.set(window_open);
        // Quitting: no more polls, so nothing overwrites the Stopping… rows.
        if self.quitting.get() {
            return;
        }
        self.timer.start(TimerMode::Repeated, poll_interval(window_open), || {
            app::with(|a| {
                if let Some(c) = a.ctl() {
                    c.poll(false);
                }
            })
        });
    }

    /// The window opened: poll at 2 s from now, probe everything again, and read the databases if they show.
    pub fn window_shown(self: &Rc<Self>, app: &Rc<App>) {
        if !self.window_open.get() {
            self.restart_timer(true);
            self.poll(true);
        }
        if app.model.borrow().page == Page::Databases {
            self.read_dbs(app);
        }
    }

    /// The window closed: the tray rate, and no database reads.
    pub fn window_closed(&self, app: &Rc<App>) {
        self.restart_timer(false);
        self.read_gen.set(self.read_gen.get() + 1);
        app.model.borrow_mut().dbs.reading = false;
    }

    /// The first close's notification was shown: saved so it never shows again.
    pub fn first_close_seen(&self) {
        self.cfg.borrow_mut().first_close_seen = true;
        self.save_cfg();
    }

    fn save_cfg(&self) {
        if let Err(e) = self.cfg.borrow().save(&self.dirs.config_file) {
            app::log(&format!("Config not saved ({e})"));
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // Polling (D10)

    fn poll(self: &Rc<Self>, full: bool) {
        if self.quitting.get() {
            return;
        }
        if self.polling.get() {
            if full {
                self.want_full.set(true);
            }
            return;
        }
        self.polling.set(true);
        let cat = self.cat.clone();
        let want_composer = full && self.composer.borrow().is_none();
        spawn(move || {
            let polled = poll_now(&cat, full, want_composer);
            post(move |a, c| c.apply_poll(a, polled));
        });
    }

    /// Keeps a poll's answers, except a row's SCM answer that predates the end of a start or stop.
    fn store(&self, polled: Polled) {
        {
            let op_end = self.op_end.borrow();
            let ops = self.ops.borrow();
            let mut scm = self.scm.borrow_mut();
            for (id, q) in polled.scm {
                let stale = op_end.get(&id).is_some_and(|t| *t > polled.started) || ops.contains_key(&id);
                if !stale {
                    scm.insert(id, q);
                }
            }
        }
        if let Some(reg) = polled.reg {
            *self.reg.borrow_mut() = reg.into_iter().collect();
        }
        if let Some(c) = polled.composer {
            *self.composer.borrow_mut() = Some(c);
        }
    }

    fn apply_poll(self: &Rc<Self>, app: &Rc<App>, polled: Polled) {
        self.polling.set(false);
        self.store(polled);
        let before = app.model.borrow().clone();
        let early = {
            let mut m = app.model.borrow_mut();
            let early = self.rebuild(&mut m);
            self.sync_dbs_state(&mut m);
            early
        };
        // The Databases view follows the server: read when it starts, the stopped state when it stops.
        let read = {
            let m = app.model.borrow();
            m.page == Page::Databases
                && app.window_open()
                && !m.dbs.reading
                && m.dbs.state == DbState::Stopped
                && self.scm_running(&m.dbs.service)
        };
        if *app.model.borrow() != before {
            app.render();
        }
        if read {
            self.read_dbs(app);
        }
        for id in early {
            self.check_early_stop(id);
        }
        if self.want_full.replace(false) {
            self.poll(true);
        }
    }

    fn scm_running(&self, id: &str) -> bool {
        matches!(self.scm.borrow().get(id), Some(Ok(i)) if i.state == SvcState::Running)
    }

    /// A server that stopped while its list shows: the stopped state (UI-SPEC "Server stopped").
    fn sync_dbs_state(&self, m: &mut Model) {
        if m.page == Page::Databases
            && !m.dbs.reading
            && m.dbs.state == DbState::List
            && m.service(&m.dbs.service).is_some()
            && !self.scm_running(&m.dbs.service)
        {
            m.dbs.state = DbState::Stopped;
            m.dbs.rows.clear();
        }
    }

    /// Running → Stopped within 10 s of a start: the port check, then the row's error line.
    fn check_early_stop(&self, id: String) {
        let Some(item) = self.cat.get(&id).cloned() else { return };
        spawn(move || {
            let taken = port_taken(platform::port_pid(item.port), None);
            post(move |a, c| {
                let mut m = a.model.borrow_mut();
                let Some(s) = m.service_mut(&id) else { return };
                if s.shown == SvcShown::Stopped {
                    s.shown = SvcShown::Error(if taken {
                        SvcError::PortTaken(item.port)
                    } else {
                        SvcError::Os(0)
                    });
                    drop(m);
                    c.set_details_logs(&id);
                    a.render();
                }
            });
        });
    }

    /// The model's rows from the probe, keeping what only the UI knows (Copied, errors, steps). Returns the services
    /// that went Running → Stopped within 10 s of a start.
    fn rebuild(&self, m: &mut Model) -> Vec<String> {
        let job = self.job.borrow();
        let ops = self.ops.borrow();
        let scm = self.scm.borrow();
        let reg = self.reg.borrow();
        let mut held = self.held.borrow_mut();
        let mut started = self.started.borrow_mut();
        let mut early = Vec::new();

        let mut services = Vec::new();
        for item in self.cat.listed(Kind::Service) {
            let Some(os) = item.os() else { continue };
            let id = item.id.as_str();
            // While Install runs for it, its row stays out of Home (Add shows the progress); EDB makes the service
            // mid-install.
            if job.as_ref().is_some_and(|j| j.id == id && j.action == Action::Install) {
                continue;
            }
            let query = scm.get(id).cloned().unwrap_or(Err(SvcError::NotInstalled));
            let found = reg.get(id).cloned().flatten();
            let p = probe(&query, found.is_some());
            let prev = m.service(id);
            let helper = job
                .as_ref()
                .filter(|j| j.id == id && j.action != Action::Install)
                .map(|j| row_step(j.action, j.tail.step));
            let kept = held_error(prev.map(|s| &s.shown), &p, held.contains(id));
            if kept.is_none() && helper.is_none() {
                held.remove(id);
            }
            let shown = match (helper, prev) {
                (Some(h), _) => Some(SvcShown::Helper(h)),
                (None, Some(prev)) if ops.contains_key(id) => Some(prev.shown.clone()),
                _ => kept.or_else(|| after_poll(prev.map(|s| &s.shown), &p)),
            };
            if prev.is_some_and(|s| s.shown == SvcShown::Running) && shown == Some(SvcShown::Stopped) {
                if started.get(id).is_some_and(|t| t.elapsed() < EARLY_STOP) {
                    early.push(id.to_string());
                }
                started.remove(id);
            }
            let Some(shown) = shown else { continue };
            let location = found.as_ref().and_then(|f| f.location.clone());
            let client = os.client.as_deref().unwrap_or_default();
            services.push(Service {
                id: id.into(),
                name: item.name.clone(),
                engine: item.engine,
                glyph: glyph(item),
                version: found
                    .as_ref()
                    .map(|f| f.version.clone())
                    .or_else(|| prev.map(|s| s.version.clone()))
                    .unwrap_or_default(),
                port: item.port,
                shown,
                copied: prev.is_some_and(|s| s.copied),
                dbeaver_driver: item.dbeaver_driver.is_some(),
                data_folder: os.data.as_deref().map(|d| {
                    platform::item_path(item, location.as_deref(), d)
                        .to_string_lossy()
                        .into_owned()
                }),
                client: Path::new(client)
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            });
        }
        m.services = services;

        let composer = self.composer.borrow().clone().flatten();
        m.tools = self
            .cat
            .listed(Kind::Tool)
            .into_iter()
            .filter_map(|item| {
                let found = reg.get(&item.id).cloned().flatten()?;
                Some(Tool {
                    id: item.id.clone(),
                    name: item.name.clone(),
                    version: found.version,
                    kind: if item.id == "php" {
                        ToolKind::Php {
                            composer: composer.clone(),
                        }
                    } else {
                        ToolKind::DBeaver
                    },
                })
            })
            .collect();

        let add = listed(&self.cat)
            .map(|item| {
                let prev = m.add.iter().find(|a| a.id == item.id);
                let installed = match item.kind {
                    Kind::Service => m.service(&item.id).is_some(),
                    _ => m.tools.iter().any(|t| t.id == item.id),
                };
                AddItem {
                    id: item.id.clone(),
                    name: item.add_name.clone().unwrap_or_else(|| item.name.clone()),
                    description: item.description.clone(),
                    glyph: glyph(item),
                    installed,
                    step: prev.and_then(|p| p.step),
                    error: prev.and_then(|p| p.error.clone()),
                }
            })
            .collect();
        m.add = add;
        m.job_running = job.is_some();
        m.quitting = self.quitting.get();
        early
    }

    fn rebuild_and_render(&self, app: &Rc<App>) {
        let early = self.rebuild(&mut app.model.borrow_mut());
        app.render();
        for id in early {
            self.check_early_stop(id);
        }
    }

    fn location(&self, id: &str) -> Option<PathBuf> {
        self.reg.borrow().get(id).cloned().flatten().and_then(|f| f.location)
    }

    fn item(&self, id: &str) -> Option<&Item> {
        self.cat.get(id)
    }

    // -----------------------------------------------------------------------------------------------------------------
    // Actions

    /// Every action with a real effect (`App::dispatch`'s ids).
    pub fn act(self: &Rc<Self>, app: &Rc<App>, id: &str, arg: &str) {
        if self.quitting.get() {
            return;
        }
        match id {
            "toggle" => self.toggle(app, arg),
            "stop-all" => {
                let targets = app.model.borrow().stop_all_targets();
                for t in targets {
                    self.stop_svc(app, &t);
                }
            }
            "set-up" => self.start_job(app, Action::Setup, arg),
            "install" => self.start_job(app, Action::Install, arg),
            "copy-url" => self.copy_url(app, arg),
            "open-dbeaver" => {
                if let Some(item) = self.item(arg) {
                    let conn = Conn::for_server(item, &self.cfg.borrow());
                    self.open_dbeaver(&conn, item, &item.name);
                }
            }
            "open-logs" => {
                if let Some(path) = self.logs_folder(arg) {
                    open(&path);
                }
            }
            "details" => self.details(app, arg),
            "open-php-ini" | "open-php-folder" => {
                let Some(item) = self.item(arg) else { return };
                if let Some(home) = platform::item_home(item, self.location(arg).as_deref()) {
                    open(&if id == "open-php-ini" {
                        home.join("php.ini")
                    } else {
                        home
                    });
                }
            }
            "open-dbeaver-app" => match self.dbeaver_exe() {
                Some(exe) if platform::spawn(&exe, &[]) => {}
                _ => app::log("DBeaver didn't start"),
            },
            "read-dbs" | "refresh" => self.read_dbs(app),
            "start-server" => {
                *self.read_after_start.borrow_mut() = Some(arg.to_string());
                self.start_svc(app, arg);
            }
            "db-copy" => self.db_copy(app, arg),
            "db-dbeaver" => {
                let service = app.model.borrow().dbs.service.clone();
                if let Some(item) = self.item(&service) {
                    let conn = Conn::for_db(item, &self.cfg.borrow(), db_key(item.engine, arg));
                    self.open_dbeaver(&conn, item, arg);
                }
            }
            "db-clear-login" => {
                let service = app.model.borrow().dbs.service.clone();
                self.clear_login(app, &service, arg);
            }
            "dialog-ok" => {
                if let Some(target) = arg.strip_prefix("uninstall:") {
                    app.model.borrow_mut().dialog = None;
                    self.start_job(app, Action::Uninstall, target);
                } else if let Some((service, db)) = login_target(arg) {
                    self.save_login(app, service.to_string(), db.map(str::to_string));
                }
            }
            "dialog-clear" => {
                if let Some((service, Some(db))) = login_target(arg) {
                    app.model.borrow_mut().dialog = None;
                    self.clear_login(app, service, db);
                }
            }
            "stop-on-quit" | "start-with-windows" | "windows-accent" => self.setting(app, id, arg == "1"),
            "quit" => self.quit(app),
            _ => app::log(&format!("Unknown action: {id} {arg}")),
        }
    }

    // ---- Start / stop (A3, A4)

    fn toggle(self: &Rc<Self>, app: &Rc<App>, id: &str) {
        let shown = app.model.borrow().service(id).map(|s| s.shown.clone());
        match shown {
            Some(SvcShown::Running) => self.stop_svc(app, id),
            Some(SvcShown::Stopped) => self.start_svc(app, id),
            Some(SvcShown::Error(e)) if e != SvcError::AccessDenied => self.start_svc(app, id),
            _ => {}
        }
    }

    fn begin_op(&self, app: &Rc<App>, id: &str, kind: OpKind) -> Option<(u64, Item)> {
        let item = self.item(id)?.clone();
        let gen = self.gen();
        self.ops.borrow_mut().insert(id.into(), (gen, kind));
        self.details.borrow_mut().remove(id);
        self.held.borrow_mut().remove(id);
        if let Some(s) = app.model.borrow_mut().service_mut(id) {
            s.shown = match kind {
                OpKind::Start => SvcShown::Starting,
                OpKind::Stop => SvcShown::Stopping,
            };
        }
        app.render();
        Some((gen, item))
    }

    /// Ends an op if it is still the current one; false = a newer op replaced it.
    fn end_op(&self, id: &str, gen: u64, last: Option<SvcInfo>) -> bool {
        let mut ops = self.ops.borrow_mut();
        if ops.get(id).map(|o| o.0) != Some(gen) {
            return false;
        }
        ops.remove(id);
        self.op_end.borrow_mut().insert(id.into(), Instant::now());
        if let Some(info) = last {
            self.scm.borrow_mut().insert(id.into(), Ok(info));
        }
        true
    }

    fn start_svc(self: &Rc<Self>, app: &Rc<App>, id: &str) {
        let Some((gen, item)) = self.begin_op(app, id, OpKind::Start) else {
            return;
        };
        spawn(move || {
            let (r, last) = run_start(&item);
            post(move |a, c| c.start_done(a, &item.id, gen, r, last));
        });
    }

    fn start_done(self: &Rc<Self>, app: &Rc<App>, id: &str, gen: u64, r: Result<(), SvcError>, last: Option<SvcInfo>) {
        if !self.end_op(id, gen, last) {
            return;
        }
        let shown = match r {
            Ok(()) => {
                self.started.borrow_mut().insert(id.into(), Instant::now());
                SvcShown::Running
            }
            Err(e) => {
                app::log(&format!("Start {id}: {e:?}"));
                self.set_details_logs(id);
                SvcShown::Error(e)
            }
        };
        if let Some(s) = app.model.borrow_mut().service_mut(id) {
            s.shown = shown.clone();
        }
        let read = self.read_after_start.borrow().as_deref() == Some(id);
        if read {
            self.read_after_start.borrow_mut().take();
        }
        self.rebuild_and_render(app);
        // No database reads in the tray (D10, D15).
        if read && shown == SvcShown::Running && app.window_open() && app.model.borrow().page == Page::Databases {
            self.read_dbs(app);
        }
        self.poll(false);
    }

    fn stop_svc(self: &Rc<Self>, app: &Rc<App>, id: &str) {
        let Some((gen, item)) = self.begin_op(app, id, OpKind::Stop) else {
            return;
        };
        spawn(move || {
            let (r, last) = run_stop(&item, Instant::now() + OP_TIMEOUT);
            post(move |a, c| c.stop_done(a, &item.id, gen, r, last));
        });
    }

    fn stop_done(&self, app: &Rc<App>, id: &str, gen: u64, r: Result<(), SvcError>, last: Option<SvcInfo>) {
        if !self.end_op(id, gen, last) {
            return;
        }
        self.started.borrow_mut().remove(id);
        let shown = match &r {
            Ok(()) => SvcShown::Stopped,
            Err(SvcError::AccessDenied) => SvcShown::Error(SvcError::AccessDenied),
            // Still stopping after 30 s: the SCM's word, from the next poll.
            Err(SvcError::Timeout) => last.map_or(SvcShown::Stopping, |i| shown_of(i.state)),
            Err(e) => {
                app::log(&format!("Stop {id}: {e:?}"));
                self.set_details_logs(id);
                SvcShown::Error(*e)
            }
        };
        if let Some(s) = app.model.borrow_mut().service_mut(id) {
            s.shown = shown;
        }
        self.rebuild_and_render(app);
    }

    /// A9: with Stop on quit on, every running set-up service stops (in parallel, at most 15 s), then Khidmat exits.
    fn quit(self: &Rc<Self>, app: &Rc<App>) {
        let targets = if self.cfg.borrow().stop_on_quit {
            app.model.borrow().stop_all_targets()
        } else {
            Vec::new()
        };
        if targets.is_empty() {
            let _ = slint::quit_event_loop();
            return;
        }
        self.quitting.set(true);
        self.timer.stop();
        // In flight: a late poll or start/stop result leaves these rows as Stopping….
        for id in &targets {
            let gen = self.gen();
            self.ops.borrow_mut().insert(id.clone(), (gen, OpKind::Stop));
        }
        {
            let mut m = app.model.borrow_mut();
            m.quitting = true;
            m.dialog = None;
            for id in &targets {
                if let Some(s) = m.service_mut(id) {
                    s.shown = SvcShown::Stopping;
                }
            }
        }
        app.render();
        app::log(&format!("Quit: stopping {}", targets.join(", ")));
        let items: Vec<Item> = targets.iter().filter_map(|id| self.item(id).cloned()).collect();
        spawn(move || {
            let deadline = Instant::now() + QUIT_CAP;
            let workers: Vec<_> = items
                .into_iter()
                .filter_map(|item| {
                    std::thread::Builder::new()
                        .stack_size(256 * 1024)
                        .spawn(move || (item.id.clone(), run_stop(&item, deadline).0))
                        .ok()
                })
                .collect();
            let results: Vec<String> = workers
                .into_iter()
                .filter_map(|w| w.join().ok())
                .map(|(id, r)| format!("{id}: {r:?}"))
                .collect();
            let _ = slint::invoke_from_event_loop(move || {
                app::log(&format!("Quit: {}", results.join(", ")));
                let _ = slint::quit_event_loop();
            });
        });
    }

    // ---- Menus (A7, A16)

    fn copy_url(&self, app: &Rc<App>, id: &str) {
        let Some(item) = self.item(id) else { return };
        let url = Conn::for_server(item, &self.cfg.borrow()).url();
        if !platform::copy_text(&url) {
            app::log("Clipboard: copy failed");
            return;
        }
        if let Some(s) = app.model.borrow_mut().service_mut(id) {
            s.copied = true;
        }
        let id = id.to_string();
        Timer::single_shot(view::FLASH, move || {
            app::with(|a| {
                if let Some(s) = a.model.borrow_mut().service_mut(&id) {
                    s.copied = false;
                }
                a.render();
            })
        });
    }

    fn db_copy(&self, app: &Rc<App>, name: &str) {
        let service = app.model.borrow().dbs.service.clone();
        let Some(item) = self.item(&service) else { return };
        let url = Conn::for_db(item, &self.cfg.borrow(), db_key(item.engine, name)).url();
        if !platform::copy_text(&url) {
            app::log("Clipboard: copy failed");
            return;
        }
        if let Some(d) = app.model.borrow_mut().dbs.rows.iter_mut().find(|d| d.name == name) {
            d.copied = true;
        }
        let name = name.to_string();
        Timer::single_shot(view::FLASH, move || {
            app::with(|a| {
                if let Some(d) = a.model.borrow_mut().dbs.rows.iter_mut().find(|d| d.name == name) {
                    d.copied = false;
                }
                a.render();
            })
        });
    }

    fn dbeaver_exe(&self) -> Option<PathBuf> {
        let item = self.item("dbeaver")?;
        client_path(item, self.location("dbeaver").as_deref())
    }

    /// Open in DBeaver: the connection named after the service, or after the database for a database row.
    fn open_dbeaver(&self, conn: &Conn, item: &Item, name: &str) {
        let Some(driver) = item.dbeaver_driver.as_deref() else {
            return;
        };
        let Some(exe) = self.dbeaver_exe() else { return };
        match conn.dbeaver_args(driver, name) {
            Ok(args) => {
                if !platform::spawn(&exe, &args) {
                    app::log(&format!("DBeaver didn't start: {}", exe.display()));
                }
            }
            Err(e) => app::log(&format!("Open in DBeaver: {e}")),
        }
    }

    fn logs_folder(&self, id: &str) -> Option<PathBuf> {
        let item = self.item(id)?;
        let logs = item.os()?.logs.as_deref()?;
        Some(platform::item_path(item, self.location(id).as_deref(), logs))
    }

    fn set_details_logs(&self, id: &str) {
        if let Some(path) = self.logs_folder(id) {
            self.details.borrow_mut().insert(id.into(), path);
        }
    }

    /// The newest job log for an item, from this run or an earlier one.
    fn newest_job_log(&self, id: &str) -> Option<PathBuf> {
        let suffix = format!("-{id}.log");
        std::fs::read_dir(&self.dirs.jobs)
            .ok()?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(&suffix))
            .max()
            .map(|n| self.dirs.jobs.join(n))
    }

    /// `Details`: Add's opens the item's newest job log; a service row's opens what its error came from (the job log
    /// or the service's logs folder).
    fn details(&self, app: &Rc<App>, id: &str) {
        let on_add = app.model.borrow().page == Page::Add;
        let target = if on_add {
            self.newest_job_log(id)
        } else {
            self.details
                .borrow()
                .get(id)
                .cloned()
                .or_else(|| self.logs_folder(id))
                .or_else(|| self.newest_job_log(id))
        };
        match target {
            Some(path) => open(&path),
            None => app::log(&format!("Details: nothing to open for {id}")),
        }
    }

    // ---- Settings (D2, D18, A10)

    fn setting(&self, app: &Rc<App>, id: &str, on: bool) {
        {
            let mut cfg = self.cfg.borrow_mut();
            let mut m = app.model.borrow_mut();
            match id {
                "stop-on-quit" => {
                    cfg.stop_on_quit = on;
                    m.settings.stop_on_quit = on;
                }
                "start-with-windows" => {
                    if let Err(e) = platform::set_autostart(on) {
                        app::log(&format!("Start with Windows not changed ({e})"));
                    } else {
                        cfg.start_with_windows = on;
                    }
                    m.settings.start_with_windows = cfg.start_with_windows;
                }
                _ => {
                    cfg.windows_accent = on;
                    m.settings.windows_accent = on;
                }
            }
        }
        self.save_cfg();
        app.render();
    }

    // ---- Helper jobs (A5, A8)

    /// Writes `jobs/<stamp>-<id>.toml`, runs it elevated on a worker, and tails its progress every 300 ms.
    fn start_job(self: &Rc<Self>, app: &Rc<App>, action: Action, id: &str) {
        if self.job.borrow().is_some() {
            app::log(&format!("{action:?} {id}: another job is running"));
            return;
        }
        if self.item(id).is_none() {
            return;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let stem = format!("{stamp:013}-{id}");
        let toml = self.dirs.jobs.join(format!("{stem}.toml"));
        let log = self.dirs.jobs.join(format!("{stem}.log"));
        let job = Job {
            action,
            id: id.into(),
            user_sid: platform::user_sid(),
            progress: log.to_string_lossy().into_owned(),
        };
        if let Err(e) = job.save(&toml) {
            app::log(&format!("Job not written ({e})"));
            return;
        }
        self.prune_jobs();
        app::log(&format!("Job {stem}: {action:?}"));
        let prior = app.model.borrow().service(id).map(|s| {
            (
                s.shown.clone(),
                self.held.borrow().contains(id),
                self.details.borrow().get(id).cloned(),
            )
        });
        self.held.borrow_mut().remove(id);
        let timer = Timer::default();
        timer.start(TimerMode::Repeated, TAIL_EVERY, || {
            app::with(|a| {
                if let Some(c) = a.ctl() {
                    c.tail(a, false);
                }
            })
        });
        *self.job.borrow_mut() = Some(JobRun {
            id: id.into(),
            action,
            log,
            offset: 0,
            tail: Tail::default(),
            prior,
            _timer: timer,
        });
        self.details.borrow_mut().remove(id);
        {
            let mut m = app.model.borrow_mut();
            if action == Action::Install {
                if let Some(a) = m.add.iter_mut().find(|a| a.id == id) {
                    a.step = Some(AddStep::Waiting);
                    a.error = None;
                }
            }
        }
        self.rebuild_and_render(app);
        spawn(move || {
            let r = platform::elevate(&toml);
            post(move |a, c| c.job_ended(a, r));
        });
    }

    /// Keeps the newest 20 jobs (`.toml` and `.log`).
    fn prune_jobs(&self) {
        let Ok(dir) = std::fs::read_dir(&self.dirs.jobs) else {
            return;
        };
        let stems: Vec<String> = dir
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.strip_suffix(".toml")
                    .or_else(|| name.strip_suffix(".log"))
                    .map(str::to_string)
            })
            .collect();
        for stem in jobs_to_prune(stems, KEEP_JOBS) {
            let _ = std::fs::remove_file(self.dirs.jobs.join(format!("{stem}.toml")));
            let _ = std::fs::remove_file(self.dirs.jobs.join(format!("{stem}.log")));
        }
    }

    /// Reads what the helper wrote since last time and shows its step.
    fn tail(&self, app: &Rc<App>, end: bool) {
        let changed = {
            let mut job = self.job.borrow_mut();
            let Some(j) = job.as_mut() else { return };
            let before = j.tail.step;
            if let Ok(mut f) = std::fs::File::open(&j.log) {
                let mut buf = Vec::new();
                if f.seek(SeekFrom::Start(j.offset)).is_ok() && f.read_to_end(&mut buf).is_ok() {
                    j.offset += buf.len() as u64;
                    j.tail.feed(&buf, end);
                } else if end {
                    j.tail.feed(&[], true);
                }
            }
            let step = j.tail.step;
            if j.action == Action::Install {
                if let Some(a) = app.model.borrow_mut().add.iter_mut().find(|a| a.id == j.id) {
                    a.step = Some(add_step(step));
                }
            }
            before != step
        };
        if changed {
            self.rebuild_and_render(app);
        }
    }

    fn job_ended(self: &Rc<Self>, app: &Rc<App>, r: Result<i32, ElevateError>) {
        self.tail(app, true);
        let Some(j) = self.job.borrow_mut().take() else { return };
        let result = outcome(&r, &j.tail);
        app::log(&format!("Job {:?} {}: {:?} ({:?})", j.action, j.id, result, r));
        let id = j.id.clone();
        if id == "php" {
            *self.composer.borrow_mut() = None;
        }
        {
            let mut m = app.model.borrow_mut();
            match j.action {
                Action::Install => {
                    if let Some(a) = m.add.iter_mut().find(|a| a.id == id) {
                        match &result {
                            Outcome::Done => a.step = Some(AddStep::Done),
                            Outcome::Cancelled => {
                                a.step = None;
                                a.error = Some(AddError::Permission);
                            }
                            Outcome::Failed(e) => {
                                a.step = None;
                                a.error = Some(e.clone());
                            }
                        }
                    }
                }
                Action::Setup | Action::Uninstall => {
                    if let Some(s) = m.service_mut(&id) {
                        // The probe decides; a failure keeps an error line with Details → the job log; a declined
                        // UAC prompt puts the row back as it was.
                        s.shown = match (&result, j.action, &j.prior) {
                            (Outcome::Failed(_), Action::Setup, _) => SvcShown::Error(SvcError::AccessDenied),
                            (Outcome::Failed(_), _, _) => {
                                self.held.borrow_mut().insert(id.clone());
                                SvcShown::Error(SvcError::Os(0))
                            }
                            (Outcome::Cancelled, _, Some((shown, held, details))) => {
                                if *held {
                                    self.held.borrow_mut().insert(id.clone());
                                }
                                if let Some(d) = details {
                                    self.details.borrow_mut().insert(id.clone(), d.clone());
                                }
                                shown.clone()
                            }
                            _ => SvcShown::NotSetUp,
                        };
                    }
                }
            }
        }
        if matches!(result, Outcome::Failed(_)) {
            self.details.borrow_mut().insert(id.clone(), j.log.clone());
        }
        if j.action == Action::Install && result == Outcome::Done {
            Timer::single_shot(view::FLASH, move || {
                app::with(|a| {
                    if let Some(x) = a.model.borrow_mut().add.iter_mut().find(|x| x.id == id) {
                        if x.step == Some(AddStep::Done) {
                            x.step = None;
                        }
                    }
                    a.render();
                })
            });
        }
        // Clear the Set up / Uninstall row's sticky state when the job worked: the probe says what is true now.
        self.rebuild_and_render(app);
        self.poll(true);
    }

    // ---- Databases (D15–D17, A15–A18)

    /// Reads the open service's databases on a worker, if it runs; else the stopped state.
    fn read_dbs(self: &Rc<Self>, app: &Rc<App>) {
        let service = app.model.borrow().dbs.service.clone();
        let Some(item) = self.item(&service).cloned() else {
            return;
        };
        let cfg = self.cfg.borrow().clone();
        let gen = self.read_gen.get() + 1;
        self.read_gen.set(gen);
        let running = self.scm_running(&service);
        {
            let mut m = app.model.borrow_mut();
            m.dbs.server_user = Conn::for_server(&item, &cfg).user;
            if !running {
                m.dbs.state = DbState::Stopped;
                m.dbs.rows.clear();
                m.dbs.reading = false;
            } else {
                m.dbs.reading = true;
            }
        }
        app.render();
        if !running {
            return;
        }
        let Some(client) = client_path(&item, self.location(&service).as_deref()) else {
            return;
        };
        spawn(move || {
            let r = read_now(&item, &cfg, &client);
            // A15: the list shows first; then each database's own login is checked (A17).
            let names: Vec<String> = r
                .as_ref()
                .map(|l| {
                    l.iter()
                        .filter(|d| cfg.db_login(&item.id, &d.name).is_some())
                        .map(|d| d.name.clone())
                        .collect()
                })
                .unwrap_or_default();
            let shown = item.clone();
            post(move |a, c| c.read_done(a, &shown, gen, r));
            check_logins(&item, &cfg, &client, gen, names);
        });
    }

    /// One database's own login was checked.
    fn login_checked(&self, app: &Rc<App>, service: &str, gen: u64, name: &str, failed: bool) {
        if gen != self.read_gen.get() {
            return;
        }
        let changed = {
            let mut m = app.model.borrow_mut();
            if m.dbs.service != service {
                return;
            }
            match m.dbs.rows.iter_mut().find(|d| d.name == name && d.login.is_some()) {
                Some(d) if d.login_failed != failed => {
                    d.login_failed = failed;
                    true
                }
                _ => false,
            }
        };
        if changed {
            app.render();
        }
    }

    fn read_done(&self, app: &Rc<App>, item: &Item, gen: u64, r: Result<Vec<dbs::Db>, ReadError>) {
        if gen != self.read_gen.get() {
            return;
        }
        let now = khidmat_core::now_unix();
        let offset = platform::utc_offset_secs();
        let cfg = self.cfg.borrow();
        let mut m = app.model.borrow_mut();
        if m.dbs.service != item.id {
            return;
        }
        m.dbs.reading = false;
        match r {
            Err(e) => {
                app::log(&format!("Databases {}: {e:?}", item.id));
                m.dbs.state = read_state(item.engine, &e);
                m.dbs.rows.clear();
            }
            Ok(list) => {
                m.dbs.state = DbState::List;
                let mut state = self.state.borrow_mut();
                let rows = list
                    .into_iter()
                    .map(|d| {
                        let changed = if item.engine == Engine::Redis {
                            String::new()
                        } else {
                            let entry = dbs::track(state.get(&item.id, &d.name), &d.counter, d.update_time, now);
                            let text = dbs::age_text(entry.changed, now, offset);
                            state.set(&item.id, &d.name, entry);
                            text
                        };
                        let copied = m.dbs.rows.iter().any(|r| r.name == d.name && r.copied);
                        let login = cfg.db_login(&item.id, &d.name).map(|l| l.user.clone());
                        // Until this read's check says otherwise, the last check's word stands.
                        let login_failed =
                            login.is_some() && m.dbs.rows.iter().any(|r| r.name == d.name && r.login_failed);
                        Db {
                            login,
                            login_failed,
                            size: d.size.map(dbs::size_text).unwrap_or_default(),
                            changed,
                            copied,
                            keys: d.keys,
                            owner: d.owner,
                            name: d.name,
                        }
                    })
                    .collect();
                m.dbs.rows = rows;
                if item.engine != Engine::Redis {
                    if let Err(e) = state.save(&self.dirs.state_file) {
                        app::log(&format!("State not saved ({e})"));
                    }
                }
            }
        }
        drop(m);
        drop(cfg);
        app.render();
    }

    /// The login a database (`db`) or the server uses now (its own, else the server's): the login dialog starts with
    /// it (UI audit m6).
    pub fn login_in_use(&self, service: &str, db: Option<&str>) -> (String, String) {
        let Some(item) = self.item(service) else {
            return Default::default();
        };
        let cfg = self.cfg.borrow();
        let conn = match db {
            Some(db) => Conn::for_db(item, &cfg, db_key(item.engine, db)),
            None => Conn::for_server(item, &cfg),
        };
        (conn.user, conn.password)
    }

    /// Login dialog `Save`: refuses `|` and `=`, tries the login once (Save disabled meanwhile), then saves it and
    /// reads again. With no client to try it with, it is saved unchecked (as when the client can't be run).
    fn save_login(self: &Rc<Self>, app: &Rc<App>, service: String, db: Option<String>) {
        let (user, password) = app.login_fields();
        let bad = [&user, &password].iter().any(|v| v.contains(['|', '=']));
        if let Some(DialogModel::Login {
            failed,
            bad_char,
            trying,
            ..
        }) = &mut app.model.borrow_mut().dialog
        {
            if *trying {
                return;
            }
            *bad_char = bad;
            *failed = false;
            *trying = !bad;
        }
        if bad {
            return app.render();
        }
        let Some(item) = self.item(&service).cloned() else {
            return;
        };
        let gen = self.login_gen.get() + 1;
        self.login_gen.set(gen);
        let login = Login { user, password };
        let Some(client) = client_path(&item, self.location(&service).as_deref()) else {
            return self.login_tried(app, gen, &service, db, login, Err(ReadError::ClientMissing));
        };
        app.render();
        let cfg = self.cfg.borrow().clone();
        spawn(move || {
            let mut conn = match &db {
                Some(db) => Conn::for_db(&item, &cfg, db_key(item.engine, db)),
                None => Conn::for_server(&item, &cfg),
            };
            conn.user = login.user.clone();
            conn.password = login.password.clone();
            // The server login is tried with the list query (MySQL's `SELECT 1` needs a database).
            let cmd = match db {
                Some(_) => dbs::check_command(&conn),
                None => dbs::list_command(&conn),
            };
            let (r, _) = run_client(&client, &cmd);
            post(move |a, c| c.login_tried(a, gen, &service, db, login, r));
        });
    }

    fn login_tried(
        self: &Rc<Self>,
        app: &Rc<App>,
        gen: u64,
        service: &str,
        db: Option<String>,
        login: Login,
        r: Result<(), ReadError>,
    ) {
        if gen != self.login_gen.get() {
            return;
        }
        let same = matches!(&app.model.borrow().dialog,
            Some(DialogModel::Login { service: s, db: d, .. }) if s == service && *d == db);
        if !same {
            return;
        }
        if login_refused(&r) {
            app::log(&format!("Login for {service} {db:?}: {r:?}"));
            if let Some(DialogModel::Login { failed, trying, .. }) = &mut app.model.borrow_mut().dialog {
                *failed = true;
                *trying = false;
            }
            return app.render();
        }
        self.cfg.borrow_mut().set_login(service, db.as_deref(), login);
        self.save_cfg();
        app.model.borrow_mut().dialog = None;
        app.render();
        self.read_dbs(app);
    }

    /// `Use server login`: that database goes back to the server's login.
    fn clear_login(self: &Rc<Self>, app: &Rc<App>, service: &str, db: &str) {
        self.cfg.borrow_mut().clear_db_login(service, db);
        self.save_cfg();
        if let Some(d) = app.model.borrow_mut().dbs.rows.iter_mut().find(|d| d.name == db) {
            d.login = None;
            d.login_failed = false;
        }
        app.render();
        self.read_dbs(app);
    }
}

fn glyph(item: &Item) -> Glyph {
    match (item.kind, item.engine) {
        (Kind::Service, Engine::Redis) => Glyph::Bolt,
        (Kind::Service, _) => Glyph::Database,
        _ if item.id == "php" => Glyph::Code,
        _ => Glyph::Table,
    }
}

fn open(path: &Path) {
    if !platform::open_path(path) {
        app::log(&format!("Couldn't open {}", path.display()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(state: SvcState, controllable: bool, manual: bool) -> SvcInfo {
        SvcInfo {
            state,
            controllable,
            manual,
            pid: None,
        }
    }

    #[test]
    fn mysql_binaries_without_a_service_show_set_up_not_nothing() {
        // D9 (2026-12-14): this PC's MySQL has an uninstall entry and no service.
        assert_eq!(probe(&Err(SvcError::NotInstalled), true), Probe::NotSetUp);
        assert_eq!(probe(&Err(SvcError::NotInstalled), false), Probe::Absent);
    }

    #[test]
    fn a_service_the_user_cannot_control_or_not_manual_needs_set_up() {
        let q = Ok(info(SvcState::Stopped, false, true));
        assert_eq!(probe(&q, true), Probe::NotSetUp);
        let q = Ok(info(SvcState::Stopped, true, false));
        assert_eq!(probe(&q, false), Probe::NotSetUp);
        let ok = info(SvcState::Running, true, true);
        assert_eq!(probe(&Ok(ok), false), Probe::Ready(ok));
    }

    #[test]
    fn a_service_that_exists_but_cannot_be_queried_still_gets_a_row() {
        assert_eq!(probe(&Err(SvcError::AccessDenied), false), Probe::NotSetUp);
        assert_eq!(probe(&Err(SvcError::Os(6)), false), Probe::NotSetUp);
    }

    #[test]
    fn polling_is_2s_with_the_window_and_15s_in_the_tray() {
        assert_eq!(poll_interval(true), Duration::from_secs(2));
        assert_eq!(poll_interval(false), Duration::from_secs(15));
    }

    #[test]
    fn poll_shows_the_scm_state_so_services_msc_changes_appear() {
        let ready = |s| Probe::Ready(info(s, true, true));
        let prev = SvcShown::Stopped;
        assert_eq!(
            after_poll(Some(&prev), &ready(SvcState::Running)),
            Some(SvcShown::Running)
        );
        assert_eq!(
            after_poll(None, &ready(SvcState::StartPending)),
            Some(SvcShown::Starting)
        );
        assert_eq!(
            after_poll(None, &ready(SvcState::StopPending)),
            Some(SvcShown::Stopping)
        );
        assert_eq!(after_poll(None, &ready(SvcState::Paused)), Some(SvcShown::Stopped));
        assert_eq!(after_poll(Some(&prev), &Probe::Absent), None);
        assert_eq!(after_poll(None, &Probe::NotSetUp), Some(SvcShown::NotSetUp));
    }

    #[test]
    fn an_error_line_stays_while_stopped_and_clears_when_it_runs() {
        let err = SvcShown::Error(SvcError::PortTaken(5432));
        let ready = |s| Probe::Ready(info(s, true, true));
        assert_eq!(after_poll(Some(&err), &ready(SvcState::Stopped)), Some(err.clone()));
        assert_eq!(
            after_poll(Some(&err), &ready(SvcState::Running)),
            Some(SvcShown::Running)
        );
    }

    #[test]
    fn access_denied_stays_until_set_up_works_then_clears() {
        let denied = SvcShown::Error(SvcError::AccessDenied);
        assert_eq!(after_poll(Some(&denied), &Probe::NotSetUp), Some(denied.clone()));
        let ready = Probe::Ready(info(SvcState::Stopped, true, true));
        assert_eq!(after_poll(Some(&denied), &ready), Some(SvcShown::Stopped));
    }

    #[test]
    fn a_failed_uninstall_line_stays_on_a_not_set_up_row_until_the_probe_changes() {
        let err = SvcShown::Error(SvcError::Os(0));
        assert_eq!(held_error(Some(&err), &Probe::NotSetUp, true), Some(err.clone()));
        // Without the hold the poll decides, which turns it back into the not-set-up line.
        assert_eq!(held_error(Some(&err), &Probe::NotSetUp, false), None);
        assert_eq!(after_poll(Some(&err), &Probe::NotSetUp), Some(SvcShown::NotSetUp));
        // Gone, or set up after all: the probe's word.
        assert_eq!(held_error(Some(&err), &Probe::Absent, true), None);
        let ready = Probe::Ready(info(SvcState::Stopped, true, true));
        assert_eq!(held_error(Some(&err), &ready, true), None);
        assert_eq!(held_error(Some(&SvcShown::NotSetUp), &Probe::NotSetUp, true), None);
    }

    #[test]
    fn a_database_login_fails_only_when_the_server_refuses_it() {
        assert!(login_check_failed(&Err(ReadError::LoginFailed)));
        assert!(!login_check_failed(&Ok(())));
        assert!(!login_check_failed(&Err(ReadError::TimedOut)));
        assert!(!login_check_failed(&Err(ReadError::Unreachable)));
        assert!(!login_check_failed(&Err(ReadError::Other("x".into()))));
    }

    #[test]
    fn port_is_taken_only_by_another_process() {
        assert!(port_taken(Some(42), None));
        assert!(port_taken(Some(42), Some(7)));
        assert!(!port_taken(Some(42), Some(42)));
        assert!(!port_taken(None, None));
    }

    #[test]
    fn start_errors_map_to_ui_spec_lines() {
        let never = || panic!("port checked for an error that doesn't need it");
        assert_eq!(
            start_error(&SvcError::AccessDenied, 5432, never),
            SvcError::AccessDenied
        );
        assert_eq!(start_error(&SvcError::Timeout, 5432, never), SvcError::Timeout);
        let taken = start_error(&SvcError::Os(1067), 5432, || true);
        assert_eq!(taken, SvcError::PortTaken(5432));
        assert_eq!(taken.line(), "Port 5432 is in use by another program.");
        let other = start_error(&SvcError::Os(1067), 5432, || false);
        assert_eq!(other, SvcError::Os(1067));
        assert_eq!(other.line(), "It stopped with an error.");
        assert_eq!(SvcError::Timeout.line(), "It didn't start in time.");
    }

    #[test]
    fn service_row_helper_lines_follow_the_helper_steps() {
        assert_eq!(row_step(Action::Setup, None), HelperStep::Waiting);
        assert_eq!(row_step(Action::Setup, Some(Step::Setup)), HelperStep::SettingUp);
        assert_eq!(row_step(Action::Setup, Some(Step::Install)), HelperStep::SettingUp);
        assert_eq!(row_step(Action::Uninstall, None), HelperStep::Waiting);
        assert_eq!(
            row_step(Action::Uninstall, Some(Step::Uninstall)),
            HelperStep::Uninstalling
        );
        assert_eq!(row_step(Action::Uninstall, Some(Step::Done)), HelperStep::Uninstalling);
    }

    #[test]
    fn add_row_lines_follow_the_helper_steps() {
        let line = |s| view::step_line(add_step(s));
        assert_eq!(line(None), "Waiting for permission…");
        assert_eq!(
            line(Some(Step::Buildtools)),
            "Installing Visual Studio Build Tools (once, about 3 GB)…"
        );
        assert_eq!(line(Some(Step::Install)), "Downloading and installing…");
        assert_eq!(line(Some(Step::Setup)), "Setting up…");
        assert_eq!(line(Some(Step::Pgvector)), "Building pgvector…");
        assert_eq!(line(Some(Step::Done)), "Done");
    }

    #[test]
    fn tail_reads_split_lines_and_keeps_the_last_step_error_and_log() {
        let mut t = Tail::default();
        t.feed(b"step\tinstall\nlog\tDownloading 4", false);
        assert_eq!(t.step, Some(Step::Install));
        assert_eq!(t.last_log, "");
        t.feed(b"0%\r\nstep\tsetup\n", false);
        assert_eq!(t.last_log, "Downloading 40%");
        assert_eq!(t.step, Some(Step::Setup));
        t.feed(b"error\tfailed\tMSI exited with code 1603", true);
        assert_eq!(t.error, Some((ErrorKey::Failed, "MSI exited with code 1603".into())));
    }

    #[test]
    fn job_outcomes_give_ui_spec_install_errors() {
        let mut t = Tail::default();
        assert_eq!(outcome(&Err(ElevateError::Cancelled), &t), Outcome::Cancelled);
        t.feed(b"step\tdone\n", true);
        assert_eq!(outcome(&Ok(0), &t), Outcome::Done);
        let mut t = Tail::default();
        t.feed(b"error\twinget-missing\twinget not found\n", true);
        let Outcome::Failed(e) = outcome(&Ok(1), &t) else {
            panic!()
        };
        assert_eq!(
            view::add_error_line(&e),
            "Windows Package Manager (winget) is missing. Install \"App Installer\" from the Microsoft Store."
        );
        let mut t = Tail::default();
        t.feed(b"log\tnmake: fatal error U1077\n", true);
        assert_eq!(
            outcome(&Ok(2), &t),
            Outcome::Failed(AddError::Failed("nmake: fatal error U1077".into()))
        );
        assert_eq!(view::add_error_line(&AddError::Permission), "Permission wasn't given.");
    }

    #[test]
    fn composer_version_is_read_from_its_banner() {
        assert_eq!(
            composer_version("Composer version 2.9.2 2025-11-19 21:57:25\nPHP version 8.4.28\n").as_deref(),
            Some("2.9.2")
        );
        assert_eq!(composer_version("Could not open input file"), None);
    }

    #[test]
    fn only_the_newest_20_jobs_are_kept() {
        let stems: Vec<String> = (0..23)
            .map(|i| format!("{:013}-php", 1_765_000_000_000u64 + i))
            .collect();
        let mut doubled = stems.clone();
        doubled.extend(stems.clone()); // .toml and .log share a stem
        let gone = jobs_to_prune(doubled, 20);
        assert_eq!(gone, stems[..3].to_vec());
        assert!(jobs_to_prune(stems[..5].to_vec(), 20).is_empty());
    }

    #[test]
    fn read_errors_pick_the_databases_state() {
        let pg = Engine::Postgres;
        assert_eq!(read_state(pg, &ReadError::ClientMissing), DbState::ClientMissing);
        assert_eq!(read_state(pg, &ReadError::TimedOut), DbState::TimedOut);
        assert_eq!(read_state(pg, &ReadError::Unreachable), DbState::Stopped);
        assert_eq!(read_state(pg, &ReadError::LoginFailed), DbState::LoginFailed);
        assert_eq!(read_state(Engine::Mysql, &ReadError::LoginFailed), DbState::LoginFailed);
        // Not a sign-in error: not the sign-in state.
        assert_eq!(read_state(pg, &ReadError::Other("x".into())), DbState::TimedOut);
        // Redis has no logins.
        assert_eq!(read_state(Engine::Redis, &ReadError::LoginFailed), DbState::TimedOut);
        assert_eq!(
            read_state(Engine::Redis, &ReadError::Other("x".into())),
            DbState::TimedOut
        );
    }

    #[test]
    fn a_login_is_refused_only_when_the_server_says_so() {
        assert!(login_refused(&Err(ReadError::LoginFailed)));
        assert!(!login_refused(&Ok(())));
        assert!(!login_refused(&Err(ReadError::Unreachable)));
    }

    #[test]
    fn redis_rows_connect_to_their_number() {
        assert_eq!(db_key(Engine::Redis, "db10"), "10");
        assert_eq!(db_key(Engine::Postgres, "db10"), "db10");
    }

    #[test]
    fn login_actions_name_service_and_database() {
        assert_eq!(login_target("login:postgresql"), Some(("postgresql", None)));
        assert_eq!(
            login_target("login:postgresql:dipgos_dev"),
            Some(("postgresql", Some("dipgos_dev")))
        );
        assert_eq!(login_target("uninstall:php"), None);
    }

    #[test]
    fn catalog_paths_resolve_against_the_installed_folder_first() {
        if std::env::consts::OS != "windows" {
            return; // v1's catalog has only Windows tables (D19)
        }
        let cat = Catalog::shipped();
        let dbeaver = cat.get("dbeaver").unwrap();
        // A folder that exists wins over the catalog's `home`; one that's gone doesn't.
        let loc = std::env::temp_dir();
        assert_eq!(client_path(dbeaver, Some(&loc)).unwrap(), loc.join("dbeaver.exe"));
        let gone = Path::new(r"C:\Users\u\AppData\Local\NoSuchDBeaver");
        let home = dbeaver
            .os()
            .unwrap()
            .home
            .as_deref()
            .map(|h| khidmat_core::catalog::expand_env(h, &|n| std::env::var(n).ok()));
        assert_eq!(
            client_path(dbeaver, Some(gone)).unwrap(),
            PathBuf::from(home.unwrap()).join("dbeaver.exe")
        );
        let mysql = cat.get("mysql").unwrap();
        let data = mysql.os().unwrap().data.clone().unwrap();
        assert_eq!(
            platform::item_path(mysql, Some(Path::new(r"C:\x")), &data),
            PathBuf::from(r"C:\ProgramData\Khidmat\mysql\data")
        );
    }
}
