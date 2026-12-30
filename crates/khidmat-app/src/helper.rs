//! The elevated helper (D6): `khidmat --elevated <job.toml>`. It loads the job, runs the item's install, uninstall or
//! set-up steps, and appends progress lines (`khidmat_core::job`) to the job's progress file, which the app tails.
//! The last line is `step\tdone` or one `error` line; the exit code is 0 or 1.
//!
//! What runs is planned first by [`plan`] (pure, tested), then each [`Task`] is carried out. Every child's output
//! goes into the progress file as `log` lines. No `cfg` here (A19): OS calls go through `platform`, and the few
//! Windows tools this needs (`winget`, `curl.exe`, `tar.exe`, `certutil`, `vswhere`, `reg` via PowerShell) are run
//! as child processes.
//!
//! Choices made here (helper task, 2026-12-14):
//! - winget runs with its default scope (no `--scope machine`): PHP and DBeaver are per-user packages whose catalog
//!   `home` is under `%LOCALAPPDATA%`, and the EDB and MSI installers install per machine on their own.
//!   `winget install` also gets `--source winget`, so the msstore source never matches the id.
//! - Never a start type other than Manual (A11): the only start-type call is `scm::set_manual`.

use crate::platform::{self, scm, RunOutput};
use khidmat_core::catalog::{self, Catalog, Engine, Item, Kind, OsItem};
use khidmat_core::job::{Action, ErrorKey, Job, Line, Step};
use khidmat_core::svc::{SvcError, SvcState};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// winget's "a version is already installed" (`APPINSTALLER_CLI_ERROR_PACKAGE_ALREADY_INSTALLED`).
const WINGET_ALREADY_INSTALLED: i32 = 0x8A15_0061_u32 as i32;
/// winget's "no applicable upgrade" (`APPINSTALLER_CLI_ERROR_UPDATE_NOT_APPLICABLE`, -1978335189): what `install`
/// returns for a package that is installed and current. The plan calls this code "already installed".
const WINGET_UPDATE_NOT_APPLICABLE: i32 = 0x8A15_002B_u32 as i32;
/// winget's "a restart is needed to complete the installation": installed (Build Tools with `--norestart`).
const WINGET_REBOOT_TO_FINISH: i32 = 0x8A15_0109_u32 as i32;
/// winget's "no matching packages were found": for uninstall, already gone.
const WINGET_NOT_FOUND: i32 = 0x8A15_0014_u32 as i32;

const INSTALL_OK: [i32; 4] = [
    0,
    WINGET_UPDATE_NOT_APPLICABLE,
    WINGET_ALREADY_INSTALLED,
    WINGET_REBOOT_TO_FINISH,
];
const UNINSTALL_OK: [i32; 3] = [0, WINGET_NOT_FOUND, WINGET_REBOOT_TO_FINISH];

/// How long a service gets to reach Running or Stopped.
const SERVICE_WAIT: Duration = Duration::from_secs(30);
/// `ERROR_SERVICE_CANNOT_ACCEPT_CTRL`: a stop sent while the service is still starting; sent again.
const CANNOT_ACCEPT_CTRL: i32 = 1061;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
const SHORT_TIMEOUT: Duration = Duration::from_secs(120);

const CA_BUNDLE_URL: &str = "https://curl.se/ca/cacert.pem";
const CA_BUNDLE_SHA256_URL: &str = "https://curl.se/ca/cacert.pem.sha256";
const COMPOSER_INSTALLER_URL: &str = "https://getcomposer.org/installer";
const COMPOSER_SIG_URL: &str = "https://composer.github.io/installer.sig";

/// The PHP extensions the `php` init step turns on (catalog-findings, "For the helper's `php` init step"). `exif`
/// comes after `mbstring`, which it depends on.
const PHP_EXTENSIONS: [&str; 15] = [
    "curl",
    "fileinfo",
    "gd",
    "intl",
    "mbstring",
    "exif",
    "mysqli",
    "openssl",
    "pdo_mysql",
    "pdo_pgsql",
    "pdo_sqlite",
    "pgsql",
    "sodium",
    "sqlite3",
    "zip",
];

/// Runs the job and returns the process exit code: 0 after `step\tdone`, 1 after an `error` line (or when the job
/// or its progress file can't be opened, since then there is nowhere to write).
pub fn run(job_path: &Path) -> i32 {
    platform::elevate::hold_job();
    // The administrator prompt can stay open longer than Khidmat, until after an update began.
    if platform::elevate::setup_runs() {
        return 1;
    }
    let Ok(job) = Job::load(job_path) else {
        return 1;
    };
    let progress = Path::new(&job.progress);
    if let Some(dir) = progress.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let Ok(file) = OpenOptions::new().create(true).append(true).open(progress) else {
        return 1;
    };
    let mut p = Progress::new(file);
    match execute(&job, &mut p) {
        Ok(()) => 0,
        Err(Fail(key, text)) => {
            p.line(&Line::Error(key, text));
            1
        }
    }
}

// ---- Planning (pure) ------------------------------------------------------------------------------------------

/// One thing the helper does. `Mark` writes a `step` line; the rest do work.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Task {
    Mark(Step),
    /// `winget install` of the catalog item with this id.
    Install(String),
    /// The `mysql` init: my.ini, data folder, the service (Manual from the start, A11).
    InitMysql,
    /// Root's password (D3): set when `root`/`root` doesn't sign in and no password does.
    MysqlRoot,
    /// D3 for a PostgreSQL adopted by Set up: bind it to 127.0.0.1. A sign-in it can't make is logged, not a failure.
    Loopback,
    /// The `php` init: php.ini, CA bundle, Composer, the user's Path.
    InitPhp,
    /// Manual start type, stopped, the user's ACE (D5, D9). The only start type ever set is Manual (A11).
    ServiceSetup,
    /// Build and install pgvector, then bind PostgreSQL to 127.0.0.1 (D3, D8).
    Pgvector,
    /// Stop the service and wait for it.
    StopService,
    /// `mysqld --remove <service>`.
    RemoveMysqlService,
    /// `winget uninstall` of the catalog item with this id.
    Uninstall(String),
    /// The Composer folder and its user Path entry.
    RemoveComposer,
}

fn has_init(item: &Item, name: &str) -> bool {
    item.init.iter().any(|i| i == name)
}

/// The tasks for `action` on `item`. `missing_requires`: the item's hidden dependencies that aren't installed
/// (install only). `service_exists`: the item's service exists now.
fn plan(action: Action, item: &Item, missing_requires: &[&Item], service_exists: bool) -> Vec<Task> {
    let service = item.kind == Kind::Service;
    let mysql_item = has_init(item, "mysql");
    let mysql = mysql_item && !service_exists;
    let mut t = Vec::new();
    match action {
        Action::Install => {
            for r in missing_requires {
                t.push(Task::Mark(Step::Buildtools));
                t.push(Task::Install(r.id.clone()));
            }
            t.push(Task::Mark(Step::Install));
            t.push(Task::Install(item.id.clone()));
            let php = has_init(item, "php");
            if service || mysql || php {
                t.push(Task::Mark(Step::Setup));
            }
            if mysql {
                t.push(Task::InitMysql);
            }
            if mysql_item {
                t.push(Task::MysqlRoot);
            }
            if php {
                t.push(Task::InitPhp);
            }
            if service {
                t.push(Task::ServiceSetup);
            }
            if has_init(item, "pgvector") {
                t.push(Task::Mark(Step::Pgvector));
                t.push(Task::Pgvector);
            }
        }
        Action::Setup => {
            t.push(Task::Mark(Step::Setup));
            if mysql {
                t.push(Task::InitMysql);
            }
            if mysql_item {
                t.push(Task::MysqlRoot);
            }
            if service && item.engine == Engine::Postgres {
                t.push(Task::Loopback);
            }
            if service {
                t.push(Task::ServiceSetup);
            }
        }
        Action::Uninstall => {
            t.push(Task::Mark(Step::Uninstall));
            if service && service_exists {
                t.push(Task::StopService);
                if has_init(item, "mysql") {
                    t.push(Task::RemoveMysqlService);
                }
            }
            t.push(Task::Uninstall(item.id.clone()));
            if has_init(item, "php") {
                t.push(Task::RemoveComposer);
            }
        }
    }
    t.push(Task::Mark(Step::Done));
    t
}

fn needs_winget(t: &Task) -> bool {
    matches!(t, Task::Install(_) | Task::Uninstall(_))
}

fn winget_install_args(id: &str, install_args: Option<&str>) -> Vec<String> {
    let mut a: Vec<String> = [
        "install",
        "--id",
        id,
        "-e",
        "--source",
        "winget",
        "--accept-package-agreements",
        "--accept-source-agreements",
        "--disable-interactivity",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    match install_args {
        Some(o) => a.extend(["--override".to_string(), o.to_string()]),
        None => a.push("--silent".into()),
    }
    a
}

fn winget_uninstall_args(id: &str) -> Vec<String> {
    [
        "uninstall",
        "--id",
        id,
        "-e",
        "--silent",
        "--disable-interactivity",
        "--accept-source-agreements",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

// ---- Text (pure) ----------------------------------------------------------------------------------------------

/// MySQL's option file. Forward slashes, so no backslash is read as an escape.
fn my_ini(basedir: &str, datadir: &str, port: u16) -> String {
    let fwd = |p: &str| p.replace('\\', "/");
    format!(
        "[mysqld]\r\nbasedir=\"{}\"\r\ndatadir=\"{}\"\r\nport={port}\r\nbind-address=127.0.0.1\r\nmysqlx-bind-address=127.0.0.1\r\n",
        fwd(basedir),
        fwd(datadir)
    )
}

/// A php.ini line read as `key = value`: whether it is commented out, the key, and the value without quotes or a
/// trailing comment. `None` for section headers, prose and blank lines.
fn ini_kv(line: &str) -> Option<(bool, &str, &str)> {
    let t = line.trim();
    let commented = t.starts_with(';');
    let body = t.trim_start_matches(';').trim_start();
    let (key, value) = body.split_once('=')?;
    let key = key.trim();
    if key.is_empty() || key.contains(char::is_whitespace) {
        return None;
    }
    let value = value.trim();
    let value = if let Some(rest) = value.strip_prefix('"') {
        rest.split('"').next().unwrap_or("")
    } else {
        value.split(';').next().unwrap_or("").trim()
    };
    Some((commented, key, value))
}

/// `php_curl.dll`, `"curl"` and `curl` all name `curl`.
fn ext_name(v: &str) -> &str {
    let v = v.trim_matches('"');
    let v = v.strip_prefix("php_").unwrap_or(v);
    v.strip_suffix(".dll").unwrap_or(v)
}

fn is_ext(line: &str, ext: &str, want_commented: bool) -> bool {
    matches!(ini_kv(line), Some((c, "extension", v)) if c == want_commented && ext_name(v) == ext)
}

/// Sets `key = value` in place: an active line is replaced (or kept, with `keep_active`), else the first commented
/// one preferring one whose value is `prefer`, else it is appended.
fn ini_set(lines: &mut Vec<String>, key: &str, value: &str, keep_active: bool, prefer: Option<&str>) {
    let new = format!("{key} = {value}");
    let find = |commented: bool, val: Option<&str>| {
        lines.iter().position(
            |l| matches!(ini_kv(l), Some((c, k, v)) if c == commented && k == key && val.is_none_or(|w| w == v)),
        )
    };
    if let Some(i) = find(false, None) {
        if !keep_active {
            lines[i] = new;
        }
        return;
    }
    let at = prefer.and_then(|p| find(true, Some(p))).or_else(|| find(true, None));
    match at {
        Some(i) => lines[i] = new,
        None => lines.push(new),
    }
}

/// php.ini with `extension_dir = "ext"` (unless one is set), every extension in `exts` on, `exif` after
/// `mbstring`, and `curl.cainfo` / `openssl.cafile` set to `cafile`. Commented-out lines are turned on where they
/// are; missing ones go after the last `extension=` line. Line endings are kept. Running it twice changes nothing.
fn php_ini(text: &str, exts: &[&str], cafile: &str) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();

    ini_set(&mut lines, "extension_dir", "\"ext\"", true, Some("ext"));
    for ext in exts {
        if lines.iter().any(|l| is_ext(l, ext, false)) {
            continue;
        }
        if let Some(i) = lines.iter().position(|l| is_ext(l, ext, true)) {
            lines[i] = lines[i].trim_start().trim_start_matches(';').trim_start().to_string();
            continue;
        }
        let after = lines
            .iter()
            .rposition(|l| matches!(ini_kv(l), Some((_, "extension", _))))
            .map_or(lines.len(), |i| i + 1);
        lines.insert(after, format!("extension={ext}"));
    }
    let active = |lines: &[String], e: &str| lines.iter().position(|l| is_ext(l, e, false));
    if let (Some(mb), Some(ex)) = (active(&lines, "mbstring"), active(&lines, "exif")) {
        if ex < mb {
            let line = lines.remove(ex);
            lines.insert(mb, line);
        }
    }
    let quoted = format!("\"{cafile}\"");
    ini_set(&mut lines, "curl.cainfo", &quoted, false, None);
    ini_set(&mut lines, "openssl.cafile", &quoted, false, None);

    let mut out = lines.join(nl);
    if text.is_empty() || text.ends_with('\n') {
        out.push_str(nl);
    }
    out
}

/// The hex digest in `certutil -hashfile` output (`hex_len` digits; older Windows prints it in spaced pairs).
fn parse_certutil(out: &str, hex_len: usize) -> Option<String> {
    out.lines().find_map(|l| {
        let h: String = l.chars().filter(|c| !c.is_whitespace()).collect();
        (h.len() == hex_len && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_ascii_lowercase())
    })
}

/// The digest at the start of a checksum file (`<hex>  cacert.pem`, or just `<hex>`).
fn parse_digest(text: &str, hex_len: usize) -> Option<String> {
    let h = text.split_whitespace().next()?.trim_start_matches('\u{feff}');
    (h.len() == hex_len && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_ascii_lowercase())
}

fn same_dir(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim().trim_end_matches(['\\', '/']).to_ascii_lowercase();
    !a.trim().is_empty() && norm(a) == norm(b)
}

/// The user Path with `dir` added at the end; `None` when it is already there.
fn path_with(path: &str, dir: &str) -> Option<String> {
    if path.split(';').any(|e| same_dir(e, dir)) {
        return None;
    }
    Some(if path.is_empty() {
        dir.to_string()
    } else if path.ends_with(';') {
        format!("{path}{dir}")
    } else {
        format!("{path};{dir}")
    })
}

/// The user Path without `dir`; `None` when it isn't there.
fn path_without(path: &str, dir: &str) -> Option<String> {
    let kept: Vec<&str> = path.split(';').filter(|e| !same_dir(e, dir)).collect();
    (kept.len() != path.split(';').count()).then(|| kept.join(";"))
}

/// The batch file that builds and installs pgvector (D8). A file rather than one `cmd /c` line, so no argument
/// quoting can break the `&&` chain; std runs `.bat` files through `cmd.exe` with safe quoting.
fn pgvector_bat(vcvars: &str, pgroot: &str, src: &str) -> String {
    format!(
        "@echo off\r\ncall \"{vcvars}\"\r\nset \"PGROOT={pgroot}\"\r\ncd /d \"{src}\" || exit /b 1\r\n\
         nmake /nologo /F Makefile.win || exit /b 1\r\nnmake /nologo /F Makefile.win install || exit /b 1\r\n"
    )
}

/// A line worth quoting in an error: has a letter or digit, isn't a spinner or a progress bar.
fn meaningful(line: &str) -> bool {
    let t = line.trim();
    t.chars().count() >= 3 && t.chars().any(char::is_alphanumeric) && !t.contains(['█', '▒', '▓', '░'])
}

/// An exit code as winget's docs write it: HRESULTs in hex, others in decimal.
fn code_text(code: i32) -> String {
    if code < 0 {
        format!("0x{:08X}", code as u32)
    } else {
        code.to_string()
    }
}

/// What a MySQL root sign-in check says to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RootStep {
    /// `root`/`root` signs in: nothing to do.
    Done,
    /// Root has no password: set it.
    Set,
    /// Root has some other password: left as it is.
    Other,
    /// The server isn't answering yet: try again.
    Wait,
}

fn mysql_denied(stderr: &str) -> bool {
    stderr.contains("ERROR 1045")
}

/// `with_pwd`: the sign-in with the catalog password; `without`: with `--skip-password` (run only when the first
/// failed). Each is (exit code, stderr).
fn root_step(with_pwd: (Option<i32>, &str), without: Option<(Option<i32>, &str)>) -> RootStep {
    if with_pwd.0 == Some(0) {
        return RootStep::Done;
    }
    match without {
        Some((Some(0), _)) => RootStep::Set,
        Some((_, e)) if mysql_denied(with_pwd.1) && mysql_denied(e) => RootStep::Other,
        _ => RootStep::Wait,
    }
}

/// psql's stderr says the server refused the sign-in (wrong password, no pg_hba entry, no such role or database),
/// as opposed to not answering yet.
fn psql_refused(stderr: &str) -> bool {
    let e = stderr.to_ascii_lowercase();
    e.contains("authentication failed") || e.contains("no pg_hba.conf entry") || e.contains("does not exist")
}

/// Stops `svc` and waits for it; a stop that meets a starting service (1061) is sent again for up to 30 s.
fn stop_service(svc: &str) -> Result<(), SvcError> {
    let deadline = Instant::now() + SERVICE_WAIT;
    loop {
        match scm::stop_and_wait(svc, SERVICE_WAIT) {
            Err(SvcError::Os(CANNOT_ACCEPT_CTRL)) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(250))
            }
            r => return r,
        }
    }
}

// ---- Progress file --------------------------------------------------------------------------------------------

struct Progress {
    file: File,
    /// The last meaningful output line of the current command, for the error text.
    last: String,
}

impl Progress {
    fn new(file: File) -> Progress {
        Progress {
            file,
            last: String::new(),
        }
    }

    fn line(&mut self, l: &Line) {
        let _ = writeln!(self.file, "{}", khidmat_core::job::format_line(l));
        let _ = self.file.flush();
    }

    /// Child output: logged, and remembered when it is meaningful.
    fn log(&mut self, text: &str) {
        let text = text.trim_end();
        if text.trim().is_empty() {
            return;
        }
        if meaningful(text) {
            self.last = text.trim().to_string();
        }
        self.line(&Line::Log(text.to_string()));
    }

    /// The helper's own note (what it runs): logged, never quoted as the last line.
    fn note(&mut self, text: &str) {
        self.line(&Line::Log(text.to_string()));
    }
}

/// A failed step: the error line's key and text.
#[derive(Debug)]
struct Fail(ErrorKey, String);

type R<T = ()> = Result<T, Fail>;

// ---- Running --------------------------------------------------------------------------------------------------

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn system32(exe: &str) -> PathBuf {
    PathBuf::from(env("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
        .join("System32")
        .join(exe)
}

fn powershell() -> PathBuf {
    system32(r"WindowsPowerShell\v1.0\powershell.exe")
}

/// winget on PATH, else the user's App Execution Alias (a reparse point, so only its link metadata is checked).
fn find_winget() -> Option<PathBuf> {
    let on_path = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join("winget.exe"));
    let alias = env("LOCALAPPDATA").map(|l| PathBuf::from(l).join(r"Microsoft\WindowsApps\winget.exe"));
    on_path.chain(alias).find(|p| fs::symlink_metadata(p).is_ok())
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn service_exists(os: &OsItem) -> bool {
    match os.service.as_deref() {
        Some(svc) => !matches!(scm::query(svc), Err(SvcError::NotInstalled | SvcError::Unsupported)),
        None => false,
    }
}

fn execute(job: &Job, p: &mut Progress) -> R {
    let catalog = Catalog::shipped();
    let failed = |t: String| Fail(ErrorKey::Failed, t);
    let item = catalog
        .get(&job.id)
        .ok_or_else(|| failed(format!("{} isn't in Khidmat's catalog", job.id)))?;
    let os = item
        .os()
        .ok_or_else(|| failed(format!("{} isn't available on this system", item.name)))?;
    let missing: Vec<&Item> = if job.action == Action::Install {
        os.requires
            .iter()
            .filter_map(|r| catalog.get(r))
            .filter(|r| {
                let name = r.os().and_then(|o| o.display_name.as_deref());
                name.is_none_or(|n| platform::installed(n).is_none())
            })
            .collect()
    } else {
        Vec::new()
    };
    let tasks = plan(job.action, item, &missing, service_exists(os));
    let winget = if tasks.iter().any(needs_winget) {
        let w = find_winget().ok_or_else(|| {
            Fail(
                ErrorKey::WingetMissing,
                "winget isn't installed. Get App Installer from the Microsoft Store.".into(),
            )
        })?;
        Some(w)
    } else {
        None
    };
    let mut cx = Ctx {
        job,
        catalog: &catalog,
        item,
        os,
        winget,
        p,
    };
    for t in &tasks {
        cx.task(t)?;
    }
    Ok(())
}

struct Ctx<'a> {
    job: &'a Job,
    catalog: &'a Catalog,
    item: &'a Item,
    os: &'a OsItem,
    winget: Option<PathBuf>,
    p: &'a mut Progress,
}

impl Ctx<'_> {
    /// A `failed` error: `what`, then the last meaningful output line when there is one.
    fn fail(&self, what: &str) -> Fail {
        let text = if self.p.last.is_empty() {
            what.to_string()
        } else {
            format!("{what}: {}", self.p.last)
        };
        Fail(ErrorKey::Failed, text)
    }

    fn task(&mut self, t: &Task) -> R {
        match t {
            Task::Mark(s) => {
                self.p.line(&Line::Step(*s));
                Ok(())
            }
            Task::Install(id) => self.winget_install(id),
            Task::InitMysql => self.init_mysql(),
            Task::MysqlRoot => self.mysql_root(),
            Task::Loopback => {
                let home = self.home()?;
                self.bind_loopback(&home, false)
            }
            Task::InitPhp => self.init_php(),
            Task::ServiceSetup => self.service_setup(),
            Task::Pgvector => self.pgvector(),
            Task::StopService => {
                let svc = self.service()?;
                match stop_service(&svc) {
                    Ok(()) | Err(SvcError::NotInstalled) => Ok(()),
                    Err(e) => Err(self.fail(&format!("Couldn't stop {svc} ({e:?})"))),
                }
            }
            Task::RemoveMysqlService => {
                let svc = self.service()?;
                let mysqld = self.home()?.join(r"bin\mysqld.exe");
                let code = self.stream("mysqld --remove", &mysqld, &s(&["--remove", &svc]), &[])?;
                if code != 0 {
                    return Err(self.fail(&format!("Couldn't remove the {svc} service (exit {code})")));
                }
                Ok(())
            }
            Task::Uninstall(id) => {
                let winget_id = self.winget_id(id)?;
                self.winget(&winget_uninstall_args(&winget_id), &UNINSTALL_OK, "winget uninstall")
            }
            Task::RemoveComposer => self.remove_composer(),
        }
    }

    // -- children --

    /// Runs `exe` with its output streamed into the log; its exit code.
    fn stream(&mut self, what: &str, exe: &Path, args: &[String], env: &[(String, String)]) -> R<i32> {
        self.p.note(&format!("> \"{}\" {}", exe.display(), args.join(" ")));
        self.p.last.clear();
        let p = &mut *self.p;
        match platform::run_streaming(exe, args, env, |l| p.log(l)) {
            Some(code) => Ok(code),
            None => Err(self.fail(&format!("{what} didn't run ({})", exe.display()))),
        }
    }

    /// Runs `exe` hidden with a timeout, its output logged afterwards.
    fn hidden(
        &mut self,
        what: &str,
        exe: &Path,
        args: &[String],
        env: &[(String, String)],
        timeout: Duration,
    ) -> R<RunOutput> {
        self.p.note(&format!("> \"{}\" {}", exe.display(), args.join(" ")));
        self.p.last.clear();
        let out = platform::run_hidden(exe, args, env, timeout);
        for l in out.stdout.lines().chain(out.stderr.lines()) {
            self.p.log(l);
        }
        if out.missing {
            return Err(self.fail(&format!("{what}: {} isn't there", exe.display())));
        }
        if out.timed_out {
            return Err(self.fail(&format!("{what} took too long")));
        }
        Ok(out)
    }

    fn hidden_ok(&mut self, what: &str, exe: &Path, args: &[String], timeout: Duration) -> R<RunOutput> {
        let out = self.hidden(what, exe, args, &[], timeout)?;
        match out.code {
            Some(0) => Ok(out),
            c => Err(self.fail(&format!("{what} failed (exit {})", c.map_or("?".into(), code_text)))),
        }
    }

    fn winget_id(&self, catalog_id: &str) -> R<String> {
        self.catalog
            .get(catalog_id)
            .and_then(|i| i.os())
            .map(|o| o.winget.clone())
            .ok_or_else(|| Fail(ErrorKey::Failed, format!("{catalog_id} has no winget id")))
    }

    fn winget(&mut self, args: &[String], ok: &[i32], what: &str) -> R {
        let Some(exe) = self.winget.clone() else {
            return Err(Fail(ErrorKey::WingetMissing, "winget isn't installed.".into()));
        };
        let code = self.stream(what, &exe, args, &[])?;
        if ok.contains(&code) {
            Ok(())
        } else {
            Err(self.fail(&format!("{what} {} failed (exit {})", args[2], code_text(code))))
        }
    }

    fn winget_install(&mut self, catalog_id: &str) -> R {
        let winget_id = self.winget_id(catalog_id)?;
        let args = self
            .catalog
            .get(catalog_id)
            .and_then(|i| i.os())
            .and_then(|o| o.install_args.clone());
        self.winget(
            &winget_install_args(&winget_id, args.as_deref()),
            &INSTALL_OK,
            "winget install",
        )
    }

    fn download(&mut self, url: &str, to: &Path) -> R {
        let args = s(&["-fsSL", "--retry", "2", "-o", &to.to_string_lossy(), url]);
        self.hidden_ok(
            &format!("Downloading {url}"),
            &system32("curl.exe"),
            &args,
            DOWNLOAD_TIMEOUT,
        )?;
        Ok(())
    }

    /// `certutil -hashfile` of `file` (`SHA256` / `SHA384`).
    fn file_hash(&mut self, file: &Path, algo: &str, hex_len: usize) -> R<String> {
        let args = s(&["-hashfile", &file.to_string_lossy(), algo]);
        let out = self.hidden_ok("certutil", &system32("certutil.exe"), &args, SHORT_TIMEOUT)?;
        parse_certutil(&out.stdout, hex_len).ok_or_else(|| self.fail("certutil gave no hash"))
    }

    /// Downloads `url` and checks it against the digest in `sum_url`.
    fn download_checked(&mut self, url: &str, sum_url: &str, to: &Path, algo: &str, hex_len: usize) -> R {
        let sum_file = to.with_extension("sum");
        self.download(sum_url, &sum_file)?;
        let want = fs::read_to_string(&sum_file)
            .ok()
            .and_then(|t| parse_digest(&t, hex_len))
            .ok_or_else(|| Fail(ErrorKey::Failed, format!("{sum_url} holds no {algo} digest")))?;
        self.download(url, to)?;
        let got = self.file_hash(to, algo, hex_len)?;
        let _ = fs::remove_file(&sum_file);
        if got != want {
            let _ = fs::remove_file(to);
            return Err(Fail(
                ErrorKey::Failed,
                format!("{url} doesn't match its {algo} checksum"),
            ));
        }
        self.p.note(&format!("{url}: {algo} checked"));
        Ok(())
    }

    // -- paths and services --

    /// The item's folder ([`platform::item_home`]): its uninstall entry's, else the catalog's `home`.
    fn home(&self) -> R<PathBuf> {
        let location = self
            .os
            .display_name
            .as_deref()
            .and_then(platform::installed)
            .and_then(|i| i.location);
        platform::item_home(self.item, location.as_deref())
            .ok_or_else(|| Fail(ErrorKey::Failed, format!("Can't find {}'s folder", self.item.name)))
    }

    /// A catalog path (`client`, `data`) resolved against the item's actual folder.
    fn item_path(&self, home: &Path, p: &str) -> PathBuf {
        PathBuf::from(catalog::resolve_path(Some(&home.to_string_lossy()), p, &env))
    }

    fn service(&self) -> R<String> {
        self.os
            .service
            .clone()
            .ok_or_else(|| Fail(ErrorKey::Failed, format!("{} has no service", self.item.name)))
    }

    fn cache(&self) -> R<PathBuf> {
        let dir = platform::dirs().cache;
        fs::create_dir_all(&dir).map_err(|e| Fail(ErrorKey::Failed, format!("Can't create {}: {e}", dir.display())))?;
        Ok(dir)
    }

    /// D5, D9: Manual (never anything else, A11), stopped, startable by the job's user.
    fn service_setup(&mut self) -> R {
        let svc = self.service()?;
        scm::set_manual(&svc).map_err(|e| self.fail(&format!("Couldn't make {svc} Manual ({e:?})")))?;
        stop_service(&svc).map_err(|e| self.fail(&format!("Couldn't stop {svc} ({e:?})")))?;
        scm::grant_user(&svc, &self.job.user_sid)
            .map_err(|e| self.fail(&format!("Couldn't let you start and stop {svc} ({e:?})")))?;
        self.p
            .note(&format!("{svc}: Manual, stopped, startable by {}", self.job.user_sid));
        Ok(())
    }

    fn start_and_wait(&mut self, svc: &str) -> R {
        scm::start(svc).map_err(|e| self.fail(&format!("Couldn't start {svc} ({e:?})")))?;
        let t = Instant::now();
        loop {
            match scm::query(svc).map(|i| i.state) {
                Ok(SvcState::Running) => return Ok(()),
                Ok(SvcState::Stopped) if t.elapsed() > Duration::from_secs(3) => {
                    return Err(self.fail(&format!("{svc} stopped right after starting")))
                }
                Err(e) => return Err(self.fail(&format!("Couldn't read {svc}'s state ({e:?})"))),
                _ if t.elapsed() > SERVICE_WAIT => return Err(self.fail(&format!("{svc} didn't start in time"))),
                _ => std::thread::sleep(Duration::from_millis(250)),
            }
        }
    }

    /// Runs a client command until it succeeds (the server may still be opening), at most ~30 s.
    fn client_retry(&mut self, what: &str, exe: &Path, args: &[String], env: &[(String, String)]) -> R {
        for _ in 0..15 {
            let out = self.hidden(what, exe, args, env, Duration::from_secs(15))?;
            if out.code == Some(0) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        Err(self.fail(&format!("{what} failed")))
    }

    /// Runs `f` with the service started, then stops it whatever `f` returned.
    fn while_running(&mut self, svc: &str, f: impl FnOnce(&mut Self) -> R) -> R {
        self.start_and_wait(svc)?;
        let r = f(self);
        let stopped = stop_service(svc);
        r?;
        stopped.map_err(|e| self.fail(&format!("Couldn't stop {svc} ({e:?})")))
    }

    // -- init steps --

    /// The `mysql` init: my.ini, the data folder, the service (Manual, not started). Root's password is `MysqlRoot`.
    fn init_mysql(&mut self) -> R {
        let svc = self.service()?;
        let home = self.home()?;
        let program_data = PathBuf::from(env("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into()));
        let dir = program_data.join(r"Khidmat\mysql");
        let data = match self.os.data.as_deref() {
            Some(d) => self.item_path(&home, d),
            None => dir.join("data"),
        };
        let ini = dir.join("my.ini");
        let text = my_ini(&home.to_string_lossy(), &data.to_string_lossy(), self.item.port);
        fs::create_dir_all(&dir)
            .and_then(|()| fs::write(&ini, text))
            .map_err(|e| Fail(ErrorKey::Failed, format!("Can't write {}: {e}", ini.display())))?;
        self.p.note(&format!("Wrote {}", ini.display()));

        let mysqld = home.join(r"bin\mysqld.exe");
        let defaults = format!("--defaults-file={}", ini.display());
        let fresh = !data.exists();
        if fresh {
            let args = s(&[&defaults, "--initialize-insecure", "--console"]);
            let code = self.stream("mysqld --initialize-insecure", &mysqld, &args, &[])?;
            if code != 0 {
                // Ours and half made: remove it so the next try initializes again.
                let _ = fs::remove_dir_all(&data);
                return Err(self.fail(&format!("MySQL's data folder wasn't created (exit {code})")));
            }
        }
        // `--install-manual`: Manual from the start, so a later failed step can't leave it Automatic (A11).
        let args = s(&["--install-manual", &svc, &defaults]);
        let code = self.stream("mysqld --install-manual", &mysqld, &args, &[])?;
        if code != 0 {
            return Err(self.fail(&format!("The {svc} service wasn't created (exit {code})")));
        }
        Ok(())
    }

    /// D3: root's password is the catalog's. Signs in with it; when that fails and no password works, sets it. A
    /// root with some other password is left as it is (logged). Ends stopped.
    fn mysql_root(&mut self) -> R {
        let svc = self.service()?;
        let home = self.home()?;
        let client = self.item_path(&home, self.os.client.as_deref().unwrap_or(r"bin\mysql.exe"));
        let port = self.item.port.to_string();
        let user = self.item.user.clone();
        let sign_in = |skip: bool| {
            let mut a = s(&["-u", &user, "-h", "127.0.0.1", "-P", &port]);
            if skip {
                a.push("--skip-password".into());
            }
            a.extend(s(&["-e", "SELECT 1"]));
            a
        };
        let (check, bare) = (sign_in(false), sign_in(true));
        let sql = format!(
            "ALTER USER '{}'@'localhost' IDENTIFIED BY '{}'",
            self.item.user, self.item.password
        );
        let alter = s(&[
            "-u",
            &user,
            "--skip-password",
            "-h",
            "127.0.0.1",
            "-P",
            &port,
            "-e",
            &sql,
        ]);
        let pwd = [("MYSQL_PWD".to_string(), self.item.password.clone())];
        let wait = Duration::from_secs(15);
        self.while_running(&svc, |cx| {
            for _ in 0..15 {
                let with = cx.hidden("Signing in to MySQL as root", &client, &check, &pwd, wait)?;
                let without = if with.code == Some(0) {
                    None
                } else {
                    Some(cx.hidden("Signing in to MySQL as root", &client, &bare, &[], wait)?)
                };
                let step = root_step(
                    (with.code, &with.stderr),
                    without.as_ref().map(|o| (o.code, o.stderr.as_str())),
                );
                match step {
                    RootStep::Done => {
                        cx.p.note("MySQL's root password is set");
                        return Ok(());
                    }
                    RootStep::Set => return cx.client_retry("Setting MySQL's root password", &client, &alter, &[]),
                    RootStep::Other => {
                        cx.p.note("MySQL's root has another password; left as it is");
                        return Ok(());
                    }
                    RootStep::Wait => std::thread::sleep(Duration::from_secs(2)),
                }
            }
            Err(cx.fail("MySQL didn't answer a sign-in"))
        })
    }

    /// The `php` init: php.ini, the CA bundle, Composer and its Path entry.
    fn init_php(&mut self) -> R {
        let home = self.home()?;
        let io = |what: String| move |e: std::io::Error| Fail(ErrorKey::Failed, format!("{what}: {e}"));
        let ini = home.join("php.ini");
        if !ini.exists() {
            fs::copy(home.join("php.ini-development"), &ini).map_err(io(format!("Can't create {}", ini.display())))?;
            self.p.note(&format!("Created {}", ini.display()));
        }

        let cache = self.cache()?;
        let ca_tmp = cache.join("cacert.pem");
        self.download_checked(CA_BUNDLE_URL, CA_BUNDLE_SHA256_URL, &ca_tmp, "SHA256", 64)?;
        let ca = home.join("cacert.pem");
        fs::copy(&ca_tmp, &ca).map_err(io(format!("Can't write {}", ca.display())))?;
        let _ = fs::remove_file(&ca_tmp);

        let text = fs::read_to_string(&ini).map_err(io(format!("Can't read {}", ini.display())))?;
        let new = php_ini(&text, &PHP_EXTENSIONS, &ca.to_string_lossy());
        if new != text {
            fs::write(&ini, new).map_err(io(format!("Can't write {}", ini.display())))?;
            self.p.note(&format!("Updated {}", ini.display()));
        }

        let setup = cache.join("composer-setup.php");
        self.download_checked(COMPOSER_INSTALLER_URL, COMPOSER_SIG_URL, &setup, "SHA384", 96)?;
        let dir = platform::composer_dir().ok_or_else(|| Fail(ErrorKey::Failed, "LOCALAPPDATA isn't set".into()))?;
        fs::create_dir_all(&dir).map_err(io(format!("Can't create {}", dir.display())))?;
        let args = s(&[
            &setup.to_string_lossy(),
            "--no-ansi",
            &format!("--install-dir={}", dir.display()),
            "--filename=composer.phar",
        ]);
        let code = self.stream("Composer's installer", &home.join("php.exe"), &args, &[])?;
        let _ = fs::remove_file(&setup);
        if code != 0 {
            return Err(self.fail(&format!("Composer wasn't installed (exit {code})")));
        }
        let bat = dir.join("composer.bat");
        fs::write(&bat, "@php \"%~dp0composer.phar\" %*\r\n").map_err(io(format!("Can't write {}", bat.display())))?;
        self.edit_user_path(&dir.to_string_lossy(), true)
    }

    fn remove_composer(&mut self) -> R {
        let Some(dir) = platform::composer_dir() else {
            return Ok(());
        };
        if dir.exists() {
            fs::remove_dir_all(&dir)
                .map_err(|e| Fail(ErrorKey::Failed, format!("Can't remove {}: {e}", dir.display())))?;
            self.p.note(&format!("Removed {}", dir.display()));
        }
        self.edit_user_path(&dir.to_string_lossy(), false)
    }

    /// Adds `dir` to (or removes it from) the user's Path (HKCU\Environment, REG_EXPAND_SZ, unexpanded), then
    /// broadcasts WM_SETTINGCHANGE. Through PowerShell's registry API: no `cfg` here (A19), and reading through
    /// `reg.exe` would pass the value through the console code page and could mangle non-ASCII entries.
    fn edit_user_path(&mut self, dir: &str, add: bool) -> R {
        const READ: &str = "$ErrorActionPreference='Stop';\
            [Console]::OutputEncoding=New-Object Text.UTF8Encoding $false;\
            $k=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment');\
            if($k){$v=$k.GetValue('Path',$null,'DoNotExpandEnvironmentNames');\
            if($null -ne $v){[Console]::Out.Write('='+$v)}}";
        const WRITE: &str = "$ErrorActionPreference='Stop';\
            $k=[Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment');\
            if($env:KHIDMAT_PATH){$k.SetValue('Path',$env:KHIDMAT_PATH,'ExpandString')}\
            else{$k.DeleteValue('Path',$false)};$k.Close();\
            [Environment]::SetEnvironmentVariable('KHIDMAT_SETTINGCHANGE',$null,'User')";
        let ps = powershell();
        let args = |script: &str| {
            s(&[
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                script,
            ])
        };
        let out = self.hidden_ok("Reading your Path", &ps, &args(READ), SHORT_TIMEOUT)?;
        let current = out
            .stdout
            .trim_start_matches('\u{feff}')
            .strip_prefix('=')
            .map(str::to_string);
        let new = match (add, current.as_deref()) {
            (true, cur) => path_with(cur.unwrap_or(""), dir),
            (false, Some(cur)) => path_without(cur, dir),
            (false, None) => None,
        };
        let Some(new) = new else {
            return Ok(());
        };
        let env = [("KHIDMAT_PATH".to_string(), new)];
        let out = self.hidden("Changing your Path", &ps, &args(WRITE), &env, SHORT_TIMEOUT)?;
        if out.code != Some(0) {
            return Err(self.fail("Couldn't change your Path"));
        }
        let did = if add { "Added" } else { "Removed" };
        self.p.note(&format!("{did} {dir} in your Path"));
        Ok(())
    }

    /// D8: build pgvector from its pinned tag and install it into PostgreSQL; then D3: bind to 127.0.0.1 (EDB's
    /// installer sets `listen_addresses = '*'`). Ends stopped; the new address applies at the next start.
    fn pgvector(&mut self) -> R {
        let tag = self
            .item
            .pgvector_tag
            .clone()
            .ok_or_else(|| Fail(ErrorKey::Failed, "No pgvector tag in the catalog".into()))?;
        let home = self.home()?;
        let cache = self.cache()?;
        let zip = cache.join(format!("pgvector-{tag}.zip"));
        let url = format!("https://github.com/pgvector/pgvector/archive/refs/tags/{tag}.zip");
        self.download(&url, &zip)?;
        let dir = cache.join(format!("pgvector-{tag}"));
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        fs::create_dir_all(&dir).map_err(|e| Fail(ErrorKey::Failed, format!("Can't create {}: {e}", dir.display())))?;
        let args = s(&["-xf", &zip.to_string_lossy(), "-C", &dir.to_string_lossy()]);
        self.hidden_ok("Unpacking pgvector", &system32("tar.exe"), &args, SHORT_TIMEOUT)?;
        let _ = fs::remove_file(&zip);
        let src =
            source_dir(&dir).ok_or_else(|| Fail(ErrorKey::Failed, format!("No Makefile.win in {}", dir.display())))?;

        let vcvars = self.vcvars()?;
        let bat = cache.join("pgvector-build.bat");
        let text = pgvector_bat(
            &vcvars.to_string_lossy(),
            &home.to_string_lossy(),
            &src.to_string_lossy(),
        );
        fs::write(&bat, text).map_err(|e| Fail(ErrorKey::Failed, format!("Can't write {}: {e}", bat.display())))?;
        let code = self.stream("pgvector's build", &bat, &[], &[])?;
        if code != 0 {
            return Err(self.fail(&format!("pgvector didn't build (exit {code})")));
        }

        self.bind_loopback(&home, true)
    }

    /// D3: `listen_addresses = '127.0.0.1'` (EDB's installer sets `'*'`), signed in as the catalog's user. Ends
    /// stopped; the new address applies at the next start. `strict` (after an install): a refused sign-in fails the
    /// job; otherwise (a PostgreSQL adopted by Set up, maybe with another password) it is logged and skipped.
    fn bind_loopback(&mut self, home: &Path, strict: bool) -> R {
        let svc = self.service()?;
        let psql = self.item_path(home, self.os.client.as_deref().unwrap_or(r"bin\psql.exe"));
        let port = self.item.port.to_string();
        let (user, db) = (self.item.user.clone(), self.item.database.clone());
        let sql = "ALTER SYSTEM SET listen_addresses = '127.0.0.1'";
        let args = s(&["-X", "-h", "127.0.0.1", "-p", &port, "-U", &user, "-d", &db, "-c", sql]);
        let env = [("PGPASSWORD".to_string(), self.item.password.clone())];
        if strict {
            return self.while_running(&svc, |cx| {
                cx.client_retry("Binding PostgreSQL to 127.0.0.1", &psql, &args, &env)
            });
        }
        self.while_running(&svc, |cx| {
            for _ in 0..15 {
                let out = cx.hidden(
                    "Binding PostgreSQL to 127.0.0.1",
                    &psql,
                    &args,
                    &env,
                    Duration::from_secs(15),
                )?;
                if out.code == Some(0) {
                    return Ok(());
                }
                if psql_refused(&out.stderr) {
                    cx.p.note(&format!(
                        "Couldn't sign in to PostgreSQL as {user}; listen_addresses left as it is"
                    ));
                    return Ok(());
                }
                std::thread::sleep(Duration::from_secs(2));
            }
            Err(cx.fail("Binding PostgreSQL to 127.0.0.1 failed"))
        })
    }

    /// `vcvars64.bat` of the newest Visual Studio with the x64 C++ tools, found with `vswhere`.
    fn vcvars(&mut self) -> R<PathBuf> {
        let pf86 = env("ProgramFiles(x86)").unwrap_or_else(|| r"C:\Program Files (x86)".into());
        let vswhere = PathBuf::from(pf86).join(r"Microsoft Visual Studio\Installer\vswhere.exe");
        let args = s(&[
            "-latest",
            "-products",
            "*",
            "-requires",
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
            "-property",
            "installationPath",
        ]);
        let out = self.hidden_ok("vswhere", &vswhere, &args, SHORT_TIMEOUT)?;
        out.stdout
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(|l| PathBuf::from(l).join(r"VC\Auxiliary\Build\vcvars64.bat"))
            .filter(|p| p.is_file())
            .ok_or_else(|| self.fail("Can't find the C++ build tools (vcvars64.bat)"))
    }
}

/// The unpacked source folder: `dir` or its one subfolder (`pgvector-1.0.0`) holding `Makefile.win`.
fn source_dir(dir: &Path) -> Option<PathBuf> {
    if dir.join("Makefile.win").is_file() {
        return Some(dir.to_path_buf());
    }
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.join("Makefile.win").is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use khidmat_core::job::parse_line;

    fn item(id: &str) -> Item {
        Catalog::shipped().get(id).unwrap().clone()
    }

    fn marks(t: &[Task]) -> Vec<Step> {
        t.iter()
            .filter_map(|t| match t {
                Task::Mark(s) => Some(*s),
                _ => None,
            })
            .collect()
    }

    fn pos(t: &[Task], x: &Task) -> usize {
        t.iter()
            .position(|y| y == x)
            .unwrap_or_else(|| panic!("{x:?} not in {t:?}"))
    }

    #[test]
    fn postgresql_install_without_build_tools_builds_them_first() {
        let bt = item("buildtools");
        let t = plan(Action::Install, &item("postgresql"), &[&bt], false);
        assert_eq!(
            t,
            [
                Task::Mark(Step::Buildtools),
                Task::Install("buildtools".into()),
                Task::Mark(Step::Install),
                Task::Install("postgresql".into()),
                Task::Mark(Step::Setup),
                Task::ServiceSetup,
                Task::Mark(Step::Pgvector),
                Task::Pgvector,
                Task::Mark(Step::Done),
            ]
        );
    }

    #[test]
    fn postgresql_install_with_build_tools_skips_them() {
        let t = plan(Action::Install, &item("postgresql"), &[], false);
        assert_eq!(marks(&t), [Step::Install, Step::Setup, Step::Pgvector, Step::Done]);
        assert!(!t.contains(&Task::Install("buildtools".into())));
    }

    #[test]
    fn mysql_setup_without_a_service_creates_it_first() {
        let t = plan(Action::Setup, &item("mysql"), &[], false);
        assert_eq!(
            t,
            [
                Task::Mark(Step::Setup),
                Task::InitMysql,
                Task::MysqlRoot,
                Task::ServiceSetup,
                Task::Mark(Step::Done)
            ]
        );
        // An existing MySQL84 service still gets root's password checked (D3).
        let t = plan(Action::Setup, &item("mysql"), &[], true);
        assert_eq!(
            t,
            [
                Task::Mark(Step::Setup),
                Task::MysqlRoot,
                Task::ServiceSetup,
                Task::Mark(Step::Done)
            ]
        );
    }

    #[test]
    fn postgresql_setup_binds_it_to_loopback_before_the_service_setup() {
        for exists in [false, true] {
            let t = plan(Action::Setup, &item("postgresql"), &[], exists);
            assert_eq!(
                t,
                [
                    Task::Mark(Step::Setup),
                    Task::Loopback,
                    Task::ServiceSetup,
                    Task::Mark(Step::Done)
                ]
            );
        }
        // The install binds it in its pgvector step; Memurai has nothing to bind.
        assert!(!plan(Action::Install, &item("postgresql"), &[], false).contains(&Task::Loopback));
        assert_eq!(
            plan(Action::Setup, &item("memurai"), &[], true),
            [Task::Mark(Step::Setup), Task::ServiceSetup, Task::Mark(Step::Done)]
        );
    }

    #[test]
    fn mysql_root_password_is_set_only_when_no_password_signs_in() {
        let ok = (Some(0), "");
        let denied = (
            Some(1),
            "ERROR 1045 (28000): Access denied for user 'root'@'localhost' (using password: YES)",
        );
        let down = (
            Some(1),
            "ERROR 2003 (HY000): Can't connect to MySQL server on '127.0.0.1:3306' (10061)",
        );
        assert_eq!(root_step(ok, None), RootStep::Done);
        assert_eq!(root_step(denied, Some(ok)), RootStep::Set);
        assert_eq!(root_step(denied, Some(denied)), RootStep::Other);
        assert_eq!(root_step(down, Some(down)), RootStep::Wait);
        assert_eq!(root_step((None, ""), Some((None, ""))), RootStep::Wait);
    }

    #[test]
    fn a_refused_psql_sign_in_is_told_from_a_server_not_up_yet() {
        assert!(psql_refused(
            "psql: error: connection to server at \"127.0.0.1\", port 5432 failed: FATAL:  password authentication failed for user \"postgres\""
        ));
        assert!(psql_refused("FATAL:  no pg_hba.conf entry for host \"127.0.0.1\""));
        assert!(psql_refused("FATAL:  database \"postgres\" does not exist"));
        assert!(!psql_refused(
            "psql: error: connection to server at \"127.0.0.1\", port 5432 failed: Connection refused (0x0000274D/10061)"
        ));
        assert!(!psql_refused("FATAL:  the database system is starting up"));
    }

    #[test]
    fn mysql_install_runs_its_init_before_the_service_setup() {
        let t = plan(Action::Install, &item("mysql"), &[], false);
        assert!(pos(&t, &Task::Install("mysql".into())) < pos(&t, &Task::InitMysql));
        assert!(pos(&t, &Task::InitMysql) < pos(&t, &Task::MysqlRoot));
        assert!(pos(&t, &Task::MysqlRoot) < pos(&t, &Task::ServiceSetup));
        let t = plan(Action::Install, &item("mysql"), &[], true);
        assert!(!t.contains(&Task::InitMysql) && t.contains(&Task::MysqlRoot));
    }

    #[test]
    fn php_install_runs_the_php_init_and_no_service_setup() {
        let t = plan(Action::Install, &item("php"), &[], false);
        assert_eq!(
            t,
            [
                Task::Mark(Step::Install),
                Task::Install("php".into()),
                Task::Mark(Step::Setup),
                Task::InitPhp,
                Task::Mark(Step::Done),
            ]
        );
    }

    #[test]
    fn dbeaver_install_is_install_then_done() {
        let t = plan(Action::Install, &item("dbeaver"), &[], false);
        assert_eq!(marks(&t), [Step::Install, Step::Done]);
    }

    #[test]
    fn mysql_uninstall_removes_the_service_before_winget() {
        let t = plan(Action::Uninstall, &item("mysql"), &[], true);
        assert_eq!(
            t,
            [
                Task::Mark(Step::Uninstall),
                Task::StopService,
                Task::RemoveMysqlService,
                Task::Uninstall("mysql".into()),
                Task::Mark(Step::Done),
            ]
        );
        let t = plan(Action::Uninstall, &item("mysql"), &[], false);
        assert!(!t.contains(&Task::RemoveMysqlService) && !t.contains(&Task::StopService));
    }

    #[test]
    fn php_uninstall_removes_composer_and_memurai_stops_first() {
        let t = plan(Action::Uninstall, &item("php"), &[], false);
        assert!(pos(&t, &Task::Uninstall("php".into())) < pos(&t, &Task::RemoveComposer));
        let t = plan(Action::Uninstall, &item("memurai"), &[], true);
        assert!(pos(&t, &Task::StopService) < pos(&t, &Task::Uninstall("memurai".into())));
    }

    #[test]
    fn every_plan_ends_done_and_services_end_with_manual_setup() {
        let c = Catalog::shipped();
        for i in &c.items {
            for a in [Action::Install, Action::Uninstall, Action::Setup] {
                for exists in [false, true] {
                    let t = plan(a, i, &[], exists);
                    assert_eq!(t.last(), Some(&Task::Mark(Step::Done)), "{} {a:?}", i.id);
                    let setup = t.iter().filter(|x| **x == Task::ServiceSetup).count();
                    let want = usize::from(i.kind == Kind::Service && a != Action::Uninstall);
                    assert_eq!(setup, want, "{} {a:?}", i.id);
                    // An install or set-up of a service always ends in ServiceSetup (Manual) or pgvector (ends stopped).
                    if want == 1 {
                        let before = [Task::InitMysql, Task::MysqlRoot, Task::Loopback];
                        let last = t.iter().rposition(|x| before.contains(x)).unwrap_or(0);
                        assert!(pos(&t, &Task::ServiceSetup) > last, "{} {a:?}", i.id);
                    }
                }
            }
        }
    }

    #[test]
    fn nothing_ever_sets_a_start_type_but_manual() {
        let src = include_str!("helper.rs");
        for bad in [
            concat!("AUTO", "_START"),
            concat!("set_", "auto"),
            concat!("start= ", "auto"),
            concat!("Automa", "tic\")"),
            // mysqld's bare `--install` makes an Automatic service; `--install-manual` is the one used.
            concat!("\"--ins", "tall\""),
        ] {
            assert!(!src.contains(bad), "{bad}");
        }
        // The only scm call that changes a start type is set_manual.
        assert!(src.contains("scm::set_manual("));
    }

    #[test]
    fn winget_args_use_the_override_or_silent() {
        let a = winget_install_args("PostgreSQL.PostgreSQL.18", Some("--mode unattended"));
        assert_eq!(&a[..4], ["install", "--id", "PostgreSQL.PostgreSQL.18", "-e"]);
        assert!(a.contains(&"--accept-package-agreements".into()) && a.contains(&"--disable-interactivity".into()));
        assert_eq!(&a[a.len() - 2..], ["--override", "--mode unattended"]);
        assert!(!a.contains(&"--silent".into()));
        let a = winget_install_args("PHP.PHP.NTS.8.4", None);
        assert_eq!(a.last().unwrap(), "--silent");
        assert!(!a.contains(&"--override".into()));
        let u = winget_uninstall_args("Oracle.MySQL");
        assert_eq!(&u[..5], ["uninstall", "--id", "Oracle.MySQL", "-e", "--silent"]);
        assert_eq!(WINGET_UPDATE_NOT_APPLICABLE, -1978335189);
        assert!(INSTALL_OK.contains(&-1978335189));
    }

    #[test]
    fn my_ini_has_forward_slashes_and_loopback() {
        let t = my_ini(
            r"C:\Program Files\MySQL\MySQL Server 8.4",
            r"C:\ProgramData\Khidmat\mysql\data",
            3306,
        );
        assert_eq!(
            t,
            "[mysqld]\r\nbasedir=\"C:/Program Files/MySQL/MySQL Server 8.4\"\r\n\
             datadir=\"C:/ProgramData/Khidmat/mysql/data\"\r\nport=3306\r\nbind-address=127.0.0.1\r\nmysqlx-bind-address=127.0.0.1\r\n"
        );
        assert!(!t.contains('\\'));
    }

    const INI: &str = "[PHP]\r\n\
        ;extension_dir = \"./\"\r\n\
        ; On windows:\r\n\
        ;extension_dir = \"ext\"\r\n\
        ;   extension=/path/to/extension/mysqli.so\r\n\
        ;extension=bz2\r\n\
        ;extension=curl\r\n\
        ;extension=mbstring\r\n\
        ;extension=exif      ; Must be after mbstring as it depends on it\r\n\
        ;extension=mysqli\r\n\
        ;extension=zip\r\n\
        [curl]\r\n\
        ;curl.cainfo =\r\n\
        [openssl]\r\n\
        ;openssl.cafile=\r\n";

    #[test]
    fn php_ini_turns_extensions_on_in_place() {
        let out = php_ini(INI, &["curl", "mbstring", "exif", "zip"], r"C:\php\cacert.pem");
        let lines: Vec<&str> = out.split("\r\n").collect();
        assert!(lines.contains(&"extension_dir = \"ext\""));
        assert!(lines.contains(&";extension_dir = \"./\""));
        assert!(lines.contains(&"extension=curl"));
        assert!(lines.contains(&"extension=exif      ; Must be after mbstring as it depends on it"));
        assert!(lines.contains(&";extension=bz2") && lines.contains(&";extension=mysqli"));
        assert!(lines.contains(&";   extension=/path/to/extension/mysqli.so"));
        assert!(lines.contains(&"curl.cainfo = \"C:\\php\\cacert.pem\""));
        assert!(lines.contains(&"openssl.cafile = \"C:\\php\\cacert.pem\""));
        assert!(out.ends_with("\r\n") && !out.replace("\r\n", "").contains('\n'));
        let mb = lines.iter().position(|l| *l == "extension=mbstring").unwrap();
        let ex = lines.iter().position(|l| l.starts_with("extension=exif")).unwrap();
        assert!(mb < ex);
    }

    #[test]
    fn php_ini_is_idempotent_and_keeps_an_active_extension_dir() {
        let once = php_ini(INI, &PHP_EXTENSIONS, r"C:\php\cacert.pem");
        assert_eq!(php_ini(&once, &PHP_EXTENSIONS, r"C:\php\cacert.pem"), once);
        for e in PHP_EXTENSIONS {
            assert_eq!(once.lines().filter(|l| is_ext(l, e, false)).count(), 1, "{e}");
        }
        let custom = "extension_dir = \"C:\\php\\ext\"\nextension=php_curl.dll\n";
        let out = php_ini(custom, &["curl"], "x");
        assert!(out.starts_with("extension_dir = \"C:\\php\\ext\"\n"));
        assert_eq!(
            out.matches("curl.dll").count() + out.matches("extension=curl\n").count(),
            1
        );
    }

    #[test]
    fn php_ini_adds_missing_extensions_after_the_last_one_and_moves_exif_after_mbstring() {
        let text = "[PHP]\nextension=exif\nextension=zip\n[curl]\n";
        let out = php_ini(text, &["mbstring", "exif", "gd"], "c.pem");
        let lines: Vec<&str> = out.lines().collect();
        let at = |s: &str| lines.iter().position(|l| *l == s).unwrap();
        assert!(at("extension=mbstring") < at("extension=exif"));
        assert!(at("extension=gd") < at("[curl]"));
        assert!(lines.contains(&"curl.cainfo = \"c.pem\""));
    }

    #[test]
    fn checksums_parse_from_certutil_and_the_published_files() {
        let out = "SHA384 hash of C:\\x\\h.txt:\r\n1D0F284EFE3EDEA4B9CA3BD514FA134B17EAE361CCC7A1EEFEFF801B9BD6604E01F21F6BF249EF030599F0C218F2BA8C\r\nCertUtil: -hashfile command completed successfully.\r\n";
        assert_eq!(
            parse_certutil(out, 96).unwrap(),
            "1d0f284efe3edea4b9ca3bd514fa134b17eae361ccc7a1eefeff801b9bd6604e01f21f6bf249ef030599f0c218f2ba8c"
        );
        let spaced = "SHA256 hash of f:\n2c f2 4d ba 5f b0 a3 0e 26 e8 3b 2a c5 b9 e2 9e 1b 16 1e 5c 1f a7 42 5e 73 04 33 62 93 8b 98 24\n";
        assert_eq!(parse_certutil(spaced, 64).unwrap().len(), 64);
        assert_eq!(parse_certutil("CertUtil: error", 64), None);
        let sha = "e356a5219f234da64b8589947e3a6f1ed9fc0906358c8d354d804bf3c0ff2f12  cacert.pem\n";
        assert_eq!(parse_digest(sha, 64).unwrap(), &sha[..64]);
        assert_eq!(parse_digest(sha, 96), None);
        let sig = "C8C37E2F8C0204C6B378C28A7894181507C6FD0D4B2D84EEA3AFA2C0D53B5DA2443A7B202CC6134AE01E73D1A32B93A4";
        assert_eq!(parse_digest(sig, 96).unwrap(), sig.to_ascii_lowercase());
        assert_eq!(parse_digest("<html>", 96), None);
    }

    #[test]
    fn user_path_entry_is_added_once_and_removed() {
        let dir = r"C:\Users\u\AppData\Local\Programs\composer";
        assert_eq!(path_with("", dir).unwrap(), dir);
        assert_eq!(
            path_with(r"%USERPROFILE%\bin", dir).unwrap(),
            format!(r"%USERPROFILE%\bin;{dir}")
        );
        assert_eq!(path_with(r"C:\a;", dir).unwrap(), format!(r"C:\a;{dir}"));
        assert_eq!(path_with(&format!(r"C:\a;{}\", dir.to_uppercase()), dir), None);
        assert_eq!(path_without(&format!(r"C:\a;{dir};C:\b"), dir).unwrap(), r"C:\a;C:\b");
        assert_eq!(path_without(dir, dir).unwrap(), "");
        assert_eq!(path_without(r"C:\a;C:\b", dir), None);
    }

    #[test]
    fn pgvector_batch_sets_pgroot_and_stops_on_failure() {
        let t = pgvector_bat(
            r"C:\BT\VC\Auxiliary\Build\vcvars64.bat",
            r"C:\Program Files\PostgreSQL\18",
            r"C:\c\pgvector-v1.0.0\pgvector-1.0.0",
        );
        assert!(t.contains("call \"C:\\BT\\VC\\Auxiliary\\Build\\vcvars64.bat\"\r\n"));
        assert!(t.contains("set \"PGROOT=C:\\Program Files\\PostgreSQL\\18\"\r\n"));
        let build = t.find("nmake /nologo /F Makefile.win ||").unwrap();
        let install = t.find("nmake /nologo /F Makefile.win install || exit /b 1").unwrap();
        assert!(build < install);
    }

    #[test]
    fn source_dir_finds_the_unpacked_folder() {
        let dir = std::env::temp_dir().join(format!("khidmat-helper-src-{}", std::process::id()));
        let sub = dir.join("pgvector-1.0.0");
        fs::create_dir_all(&sub).unwrap();
        assert_eq!(source_dir(&dir), None);
        fs::write(sub.join("Makefile.win"), "").unwrap();
        assert_eq!(source_dir(&dir), Some(sub));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn progress_lines_are_parseable_and_errors_quote_the_last_real_output() {
        let path = std::env::temp_dir().join(format!("khidmat-helper-progress-{}.log", std::process::id()));
        let _ = fs::remove_file(&path);
        let file = OpenOptions::new().create(true).append(true).open(&path).unwrap();
        let mut p = Progress::new(file);
        p.line(&Line::Step(Step::Install));
        p.log("Installer failed with exit code: 1603");
        p.log("  ██████▒▒▒  ");
        p.log("-");
        p.note("> winget install");
        assert_eq!(p.last, "Installer failed with exit code: 1603");
        p.line(&Line::Error(ErrorKey::Failed, "x\ty".into()));
        drop(p);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.ends_with('\n'));
        let lines: Vec<Line> = text.lines().map(parse_line).collect();
        assert_eq!(lines[0], Line::Step(Step::Install));
        assert_eq!(lines.last().unwrap(), &Line::Error(ErrorKey::Failed, "x y".into()));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn exit_codes_read_like_wingets_docs() {
        assert_eq!(code_text(1603), "1603");
        assert_eq!(code_text(WINGET_ALREADY_INSTALLED), "0x8A150061");
        assert!(meaningful("No applicable upgrade found."));
        assert!(!meaningful("\\") && !meaningful("  ") && !meaningful("▒▒▒ 12%"));
    }
}
