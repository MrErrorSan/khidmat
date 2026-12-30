//! The view layer: a [`Model`] (the whole UI state) turned into the window's and the tray's Slint properties. Every
//! string here is UI-SPEC's, word for word; Slint only lays them out. The controller owns the `Model`,
//! changes it, and calls `App::render`. [`UiState`] builds the sample models for `--ui-state`.

use khidmat_core::catalog::Engine;
use khidmat_core::dbs::keys_text;
use khidmat_core::svc::{self, Shown, SvcError};
use slint::{ModelRc, SharedString, VecModel};

use crate::platform::updates::{self, Banner, Check};
use crate::tray::Badge;
use crate::{
    AddRow, DbPage, DbRow, Dialog, Home, Labels, MainWindow, MenuEntry, ServiceRow, Settings, ToolRow, TrayItem,
    Update, Win,
};
use slint::{ComponentHandle, Model as _};

// ---------------------------------------------------------------------------------------------------------------------
// The model

/// The four views (UI-SPEC "Windows and sizes").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Services,
    Databases,
    Add,
    Settings,
}

/// A service's icon (UI-SPEC: `database` for PostgreSQL / MySQL, `bolt` for Redis; `code` PHP, `table` DBeaver).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Database,
    Bolt,
    Code,
    Table,
}

impl Glyph {
    fn name(self) -> &'static str {
        match self {
            Glyph::Database => "database",
            Glyph::Bolt => "bolt",
            Glyph::Code => "code",
            Glyph::Table => "table",
        }
    }
}

/// What a service row shows (UI-SPEC "Row states").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SvcShown {
    Stopped,
    Running,
    Starting,
    Stopping,
    /// Installed, not set up (D9): `Set up`, no switch.
    NotSetUp,
    /// After a failed action; the line under the row ([`SvcError::line`]). `AccessDenied` shows `Set up` instead of
    /// the switch.
    Error(SvcError),
    /// The helper runs for it: its progress line, the bar, no switch, no `⋯`.
    Helper(HelperStep),
}

impl SvcShown {
    /// Core's status word for it: an error is `Error`; not set up and the helper's lines count as stopped.
    fn word(&self) -> Shown {
        match self {
            SvcShown::Running => Shown::Running,
            SvcShown::Starting => Shown::Starting,
            SvcShown::Stopping => Shown::Stopping,
            SvcShown::Error(_) => Shown::Error,
            SvcShown::Stopped | SvcShown::NotSetUp | SvcShown::Helper(_) => Shown::Stopped,
        }
    }
}

/// The helper's current progress line on a service row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelperStep {
    Waiting,
    SettingUp,
    Uninstalling,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Service {
    /// The catalog id (`postgresql`, `mysql`, `memurai`).
    pub id: String,
    /// `PostgreSQL 18`, `MySQL 8.4`, `Redis (Memurai)`.
    pub name: String,
    /// The server kind: the Databases view's Owner part is PostgreSQL's alone.
    pub engine: Engine,
    pub glyph: Glyph,
    pub version: String,
    pub port: u16,
    pub shown: SvcShown,
    /// `Copied` replaces the secondary line for 2 s.
    pub copied: bool,
    /// DBeaver Community has a driver for it (false for Redis: no `Open in DBeaver` at all).
    pub dbeaver_driver: bool,
    /// The uninstall dialog's `{data folder}`; `None` = Redis' text (its data goes too).
    pub data_folder: Option<String>,
    /// The Databases client exe's file name (`psql.exe`, `mysql.exe`, `memurai-cli.exe`).
    pub client: String,
}

impl Service {
    fn running(&self) -> bool {
        self.shown == SvcShown::Running
    }

    /// Set up and not in the helper: the tray lists it.
    fn set_up(&self) -> bool {
        !matches!(
            self.shown,
            SvcShown::NotSetUp | SvcShown::Helper(_) | SvcShown::Error(SvcError::AccessDenied)
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolKind {
    /// `{php version} · Composer {composer version}`, or `{php version}`.
    Php {
        composer: Option<String>,
    },
    DBeaver,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    pub id: String,
    /// `PHP 8.4`, `DBeaver`.
    pub name: String,
    pub version: String,
    pub kind: ToolKind,
}

/// The Databases view's state (UI-SPEC "Databases › States"); `List` with no rows is the Empty state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DbState {
    #[default]
    List,
    Stopped,
    ClientMissing,
    LoginFailed,
    TimedOut,
}

/// One database row. Sizes and ages arrive formatted (core's `size_text` / `age_text`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Db {
    pub name: String,
    /// PostgreSQL only.
    pub owner: Option<String>,
    pub size: String,
    /// `Changed 2 h ago`, `No changes seen yet`, …
    pub changed: String,
    /// Its own login (D17), if any.
    pub login: Option<String>,
    pub login_failed: bool,
    pub copied: bool,
    /// Redis: the key count (the other fields unused).
    pub keys: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DbView {
    /// The service whose databases show.
    pub service: String,
    pub state: DbState,
    pub reading: bool,
    pub rows: Vec<Db>,
    /// The server login's user (`Signed in as {user}`).
    pub server_user: String,
}

/// The install steps (UI-SPEC "Add › While installing").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddStep {
    Waiting,
    BuildTools,
    Installing,
    SettingUp,
    Pgvector,
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddError {
    Permission,
    WingetMissing,
    /// `Couldn't install. {last line from the job log}`
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddItem {
    pub id: String,
    /// Add's title (`MySQL 8.4 LTS`, `DBeaver Community`).
    pub name: String,
    pub description: String,
    pub glyph: Glyph,
    pub installed: bool,
    pub step: Option<AddStep>,
    pub error: Option<AddError>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SettingsModel {
    pub start_with_windows: bool,
    pub windows_accent: bool,
}

/// The open dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogModel {
    /// `Uninstall {name}?` for a service or tool id.
    Uninstall { id: String },
    /// `Login for {database}` (`db` set) or `Login for {service name}`. The fields live in the window
    /// (`login-user` / `login-password`) while it is open.
    Login {
        service: String,
        db: Option<String>,
        /// The fields' starting values (the window owns them while the dialog is open).
        user: String,
        password: String,
        failed: bool,
        /// Save refused a `|` or `=` (`conn::DBEAVER_BAD_CHAR`).
        bad_char: bool,
        /// Save is trying the login: Save is disabled until it answers (UI audit m5).
        trying: bool,
    },
}

/// The whole UI state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub page: Page,
    /// Installed catalog services, in catalog order.
    pub services: Vec<Service>,
    /// Installed tools (PHP, DBeaver), in catalog order.
    pub tools: Vec<Tool>,
    pub dbs: DbView,
    /// One per listed catalog item, in catalog order.
    pub add: Vec<AddItem>,
    pub settings: SettingsModel,
    pub dialog: Option<DialogModel>,
    /// A helper job (install, set-up, uninstall) runs: one at a time, so Add's `Install` buttons are disabled.
    pub job_running: bool,
    /// What the updater last said.
    pub update: updates::View,
    /// Restart now was pressed: the setup is about to replace Khidmat, so no job may start.
    pub restarting: bool,
}

impl Model {
    pub fn service(&self, id: &str) -> Option<&Service> {
        self.services.iter().find(|s| s.id == id)
    }

    pub fn service_mut(&mut self, id: &str) -> Option<&mut Service> {
        self.services.iter_mut().find(|s| s.id == id)
    }

    pub fn dbeaver_installed(&self) -> bool {
        self.tools.iter().any(|t| t.kind == ToolKind::DBeaver)
    }

    /// The services `Stop all` stops: Running and Starting… (UI-SPEC; [`svc::stop_all_targets`]).
    pub fn stop_all_targets(&self) -> Vec<String> {
        let rows: Vec<(String, Shown)> = self.services.iter().map(|s| (s.id.clone(), s.shown.word())).collect();
        svc::stop_all_targets(&rows)
    }

    pub fn running(&self) -> usize {
        self.services.iter().filter(|s| s.running()).count()
    }

    /// News from the updater. When it was asked to restart and still says something, the setup didn't start. A check that
    /// was under way when it was asked reports first, and says nothing about that.
    pub fn set_update(&mut self, news: updates::View) {
        let from_check = [&self.update, &news].iter().any(|v| v.check == Check::Checking);
        self.restarting &= from_check && matches!(news.banner, Banner::Ready(_));
        self.update = news;
    }

    /// Any install is under way (one at a time), or Khidmat's own update.
    pub fn installing(&self) -> bool {
        self.job_running || self.restarting || self.add.iter().any(|a| a.step.is_some())
    }

    /// A helper job runs (an install, or a row's set-up or uninstall): `Set up` and `Uninstall…` wait (UI audit m7).
    pub fn job_busy(&self) -> bool {
        self.installing() || self.services.iter().any(|s| matches!(s.shown, SvcShown::Helper(_)))
    }

    /// A service's or tool's display name.
    pub fn name_of(&self, id: &str) -> String {
        self.service(id)
            .map(|s| s.name.clone())
            .or_else(|| self.tools.iter().find(|t| t.id == id).map(|t| t.name.clone()))
            .unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// UI-SPEC's words

pub const APP: &str = "Khidmat";
pub const FIRST_CLOSE_TITLE: &str = "Khidmat is still running";
pub const FIRST_CLOSE_TEXT: &str = "It's in the tray. Right-click the icon to start or stop services, or to quit.";
pub const SOURCE_URL: &str = "https://github.com/MrErrorSan/khidmat";
/// How long `Copied` and `Done` stay (UI-SPEC).
pub const FLASH: std::time::Duration = std::time::Duration::from_secs(2);

/// The fixed words of the window.
pub fn labels() -> Labels {
    let s = |t: &str| SharedString::from(t);
    Labels {
        window_title: s(APP),
        back: s("Back"),
        stop_all: s("Stop all"),
        add: s("Add services and tools"),
        settings: s("Settings"),
        refresh: s("Refresh"),
        services: s("Services"),
        tools: s("Tools"),
        no_services: s("No services yet."),
        no_services_text: s("Add PostgreSQL, MySQL or Redis to get started."),
        details: s("Details"),
        set_up: s("Set up"),
        edit: s("Edit"),
        install: s("Install"),
        installed: s("Installed"),
        add_title: s("Add services and tools"),
        settings_title: s("Settings"),
        start_with_windows: s("Start Khidmat with Windows, in the tray"),
        windows_accent: s("Use the Windows accent colour"),
        about: s("About"),
        check_now: s("Check now"),
        update_automatically: s("Update automatically"),
        dismiss: s("Dismiss"),
        version: format!("Khidmat {}", env!("CARGO_PKG_VERSION")).into(),
        open_log_folder: s("Open log folder"),
        source: s("Source on GitHub"),
        cancel: s("Cancel"),
        user: s("User"),
        password: s("Password"),
        show_password: s("Show password"),
        use_server_login: s("Use server login"),
        no_databases: s("No databases yet."),
        no_databases_text: s("Create one in DBeaver, then press Refresh."),
    }
}

const NOW: &str = env!("CARGO_PKG_VERSION");
const NO_ANSWER: &str = "Couldn't check for updates on GitHub.";

/// Settings › About: the check's result, the update button and its panel (UI-SPEC "Settings").
pub fn update(m: &Model) -> Update {
    let u = &m.update;
    let checking = u.check == Check::Checking;
    let (kind, title, text, row) = match &u.banner {
        Banner::None => (0, String::new(), String::new(), String::new()),
        Banner::Ready(v) => (
            1,
            format!("Khidmat {v} is ready"),
            "It will be installed the next time Khidmat starts.".into(),
            format!("{v} is ready and will be installed the next time Khidmat starts."),
        ),
        Banner::Updated(v) => (2, format!("Khidmat was updated to {v}"), String::new(), String::new()),
        Banner::Failed(v) => (
            3,
            format!("Khidmat {v} didn't install"),
            if u.check == Check::Failed {
                NO_ANSWER.into()
            } else {
                format!("You still have Khidmat {NOW}.")
            },
            format!("The update to {v} didn't install."),
        ),
    };
    let (primary, action, enabled) = match kind {
        1 => ("Restart now", "update-restart", !m.job_busy()),
        3 if checking => ("Checking…", "update-check", false),
        3 => ("Try again", "update-check", true),
        _ => ("", "", false),
    };
    Update {
        kind: if u.dismissed { 0 } else { kind },
        title: title.into(),
        text: text.into(),
        primary: primary.into(),
        primary_action: action.into(),
        primary_enabled: enabled,
        page: if kind == 3 { "Download" } else { "What's new" }.into(),
        result: match u.check {
            _ if !u.installed => "This copy doesn't update itself.".into(),
            Check::Idle => row.into(),
            Check::Checking => "Checking for updates…".into(),
            Check::UpToDate => "You have the latest version.".into(),
            Check::Failed => NO_ANSWER.into(),
        },
        available: u.installed,
        automatic: u.automatic,
        checking,
    }
}

/// The tray's update item ("" = none) and whether it is enabled (UI-SPEC "Tray").
pub fn tray_update(m: &Model) -> (String, bool) {
    match &m.update.banner {
        Banner::Ready(v) => (format!("Restart to update to {v}"), !m.job_busy()),
        _ => Default::default(),
    }
}

/// The page of the release that the update panel is about.
pub fn release_url(u: &updates::View) -> String {
    match &u.banner {
        Banner::Ready(v) | Banner::Updated(v) | Banner::Failed(v) => format!("{SOURCE_URL}/releases/tag/v{v}"),
        Banner::None => format!("{SOURCE_URL}/releases/latest"),
    }
}

pub fn count_line(running: usize) -> String {
    match running {
        0 => "Nothing running".into(),
        n => format!("{n} running"),
    }
}

fn status(shown: &SvcShown) -> (&'static str, i32) {
    match shown {
        SvcShown::Running => ("Running", 1),
        SvcShown::Stopped => ("Stopped", 0),
        SvcShown::Starting => ("Starting…", 2),
        SvcShown::Stopping => ("Stopping…", 2),
        SvcShown::Error(_) => ("Error", 3),
        SvcShown::NotSetUp | SvcShown::Helper(_) => ("", 0),
    }
}

fn helper_line(h: HelperStep) -> &'static str {
    match h {
        HelperStep::Waiting => "Waiting for permission…",
        HelperStep::SettingUp => "Setting up…",
        HelperStep::Uninstalling => "Uninstalling…",
    }
}

pub fn step_line(s: AddStep) -> &'static str {
    match s {
        AddStep::Waiting => "Waiting for permission…",
        AddStep::BuildTools => "Installing Visual Studio Build Tools (once, about 3 GB)…",
        AddStep::Installing => "Downloading and installing…",
        AddStep::SettingUp => "Setting up…",
        AddStep::Pgvector => "Building pgvector…",
        AddStep::Done => "Done",
    }
}

pub fn add_error_line(e: &AddError) -> String {
    match e {
        AddError::Permission => "Permission wasn't given.".into(),
        AddError::WingetMissing => {
            "Windows Package Manager (winget) is missing. Install \"App Installer\" from the Microsoft Store.".into()
        }
        AddError::Failed(last) => format!("Couldn't install. {last}"),
    }
}

fn entry(text: &str, action: &str, arg: &str) -> MenuEntry {
    MenuEntry {
        text: text.into(),
        action: action.into(),
        arg: arg.into(),
        enabled: true,
        tip: SharedString::new(),
        separator: false,
    }
}

fn separator() -> MenuEntry {
    MenuEntry {
        separator: true,
        enabled: true,
        ..Default::default()
    }
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

/// `Uninstall…`, disabled (no tooltip: UI-SPEC has no words for it) while a helper job runs (UI audit m7).
fn uninstall_entry(id: &str, job: bool) -> MenuEntry {
    MenuEntry {
        enabled: !job,
        ..entry("Uninstall…", "uninstall", id)
    }
}

/// A service row's `⋯` menu (UI-SPEC "Services").
fn service_menu(s: &Service, dbeaver: bool, job: bool) -> Vec<MenuEntry> {
    let id = s.id.as_str();
    if matches!(s.shown, SvcShown::NotSetUp) {
        return vec![
            entry("Open logs", "open-logs", id),
            separator(),
            uninstall_entry(id, job),
        ];
    }
    let mut menu = Vec::new();
    if s.dbeaver_driver {
        let mut e = entry("Open in DBeaver", "open-dbeaver", id);
        if !dbeaver {
            e.enabled = false;
            e.tip = "Install DBeaver from Add".into();
        }
        menu.push(e);
    }
    menu.extend([
        entry("Copy connection URL", "copy-url", id),
        entry("Open logs", "open-logs", id),
        separator(),
        uninstall_entry(id, job),
    ]);
    menu
}

/// The tool menus as plain items ("" = separator); index → action in [`tool_action`].
fn tool_menu(t: &Tool) -> Vec<SharedString> {
    let items: &[&str] = match t.kind {
        ToolKind::Php { .. } => &["Open php.ini", "Open PHP folder", "", "Uninstall…"],
        ToolKind::DBeaver => &["Open DBeaver", "", "Uninstall…"],
    };
    items.iter().map(|&s| s.into()).collect()
}

/// A tool menu's `("tool-menu", "<id>:<index>")` → (action, id): `open-php-ini`, `open-php-folder`,
/// `open-dbeaver-app`, `uninstall`.
pub fn tool_action(m: &Model, arg: &str) -> Option<(&'static str, String)> {
    let (id, index) = arg.rsplit_once(':')?;
    let index: usize = index.parse().ok()?;
    let tool = m.tools.iter().find(|t| t.id == id)?;
    let action = match (&tool.kind, index) {
        (ToolKind::Php { .. }, 0) => "open-php-ini",
        (ToolKind::Php { .. }, 1) => "open-php-folder",
        (ToolKind::Php { .. }, 3) => "uninstall",
        (ToolKind::DBeaver, 0) => "open-dbeaver-app",
        (ToolKind::DBeaver, 2) => "uninstall",
        _ => return None,
    };
    Some((action, id.to_string()))
}

pub fn service_row(s: &Service, dbeaver: bool, job: bool) -> ServiceRow {
    let (word, tone) = status(&s.shown);
    let line = match &s.shown {
        SvcShown::NotSetUp => "Installed · not set up yet".to_string(),
        SvcShown::Helper(h) => helper_line(*h).to_string(),
        _ if s.copied => "Copied".to_string(),
        _ => format!("{} · port {}", s.version, s.port),
    };
    let error = match &s.shown {
        SvcShown::Error(e) => e.line(),
        _ => String::new(),
    };
    let denied = s.shown == SvcShown::Error(SvcError::AccessDenied);
    let setup = s.shown == SvcShown::NotSetUp || denied;
    let busy = matches!(s.shown, SvcShown::Helper(_));
    // A row showing `Set up` or the helper's progress doesn't open Databases (UI-SPEC, UI audit M2).
    let opens = !setup && !busy;
    ServiceRow {
        id: s.id.as_str().into(),
        name: s.name.as_str().into(),
        icon: s.glyph.name().into(),
        line: line.into(),
        status: word.into(),
        tone,
        on: matches!(s.shown, SvcShown::Running | SvcShown::Starting),
        switch_enabled: !matches!(s.shown, SvcShown::Starting | SvcShown::Stopping),
        setup,
        busy,
        error: error.into(),
        dbeaver,
        has_dbeaver_item: s.dbeaver_driver,
        menu: model(service_menu(s, dbeaver, job)),
        more_label: format!("More for {}", s.name).into(),
        opens,
        // The approved mock's row name (UI-SPEC "Services", UI audit m3); the switch keeps `{name}`.
        row_label: if opens {
            format!("{}, open databases", s.name)
        } else {
            s.name.clone()
        }
        .into(),
        setup_enabled: !job,
    }
}

pub fn tool_row(t: &Tool, job: bool) -> ToolRow {
    let line = match &t.kind {
        ToolKind::Php { composer: Some(c) } => format!("{} · Composer {c}", t.version),
        _ => t.version.clone(),
    };
    ToolRow {
        id: t.id.as_str().into(),
        name: t.name.as_str().into(),
        icon: match t.kind {
            ToolKind::Php { .. } => Glyph::Code,
            ToolKind::DBeaver => Glyph::Table,
        }
        .name()
        .into(),
        line: line.into(),
        entries: model(tool_entries(t, job)),
        menu: model(tool_menu(t)),
        more_label: format!("More for {}", t.name).into(),
    }
}

/// The tool menu as `⋯` entries: each item sends `("tool-menu", "<id>:<index>")` ([`tool_action`]); "" is a
/// separator; `Uninstall…` waits while a helper job runs (UI audit m7).
fn tool_entries(t: &Tool, job: bool) -> Vec<MenuEntry> {
    tool_menu(t)
        .iter()
        .enumerate()
        .map(|(i, text)| match text.as_str() {
            "" => separator(),
            "Uninstall…" => MenuEntry {
                enabled: !job,
                ..entry(text, "tool-menu", &format!("{}:{i}", t.id))
            },
            _ => entry(text, "tool-menu", &format!("{}:{i}", t.id)),
        })
        .collect()
}

pub fn db_row(d: &Db, redis: bool, postgres: bool) -> DbRow {
    let (line, tone) = if d.copied {
        ("Copied".to_string(), 0)
    } else if d.login_failed {
        (
            format!("Login failed for {}", d.login.as_deref().unwrap_or_default()),
            3,
        )
    } else if redis {
        (keys_text(d.keys.unwrap_or(0)), 0)
    } else {
        let mut parts: Vec<String> = Vec::new();
        if postgres {
            if let Some(o) = &d.owner {
                parts.push(format!("Owner {o}"));
            }
        }
        parts.push(d.size.clone());
        parts.push(d.changed.clone());
        if let Some(l) = &d.login {
            parts.push(format!("Login {l}"));
        }
        (parts.join(" · "), 0)
    };
    let name = d.name.as_str();
    let menu = if redis {
        vec![entry("Copy connection URL", "db-copy", name)]
    } else {
        let mut m = vec![
            entry("Open in DBeaver", "db-dbeaver", name),
            entry("Copy connection URL", "db-copy", name),
            entry("Edit login…", "db-login", name),
        ];
        if d.login.is_some() {
            m.push(entry("Use server login", "db-clear-login", name));
        }
        m
    };
    DbRow {
        name: name.into(),
        line: line.into(),
        line_tone: tone,
        own_login: d.login.is_some(),
        dbeaver: !redis,
        menu: model(menu),
        more_label: format!("More for {name}").into(),
    }
}

pub fn db_page(m: &Model) -> DbPage {
    let v = &m.dbs;
    let Some(s) = m.service(&v.service) else {
        return DbPage::default();
    };
    let redis = s.glyph == Glyph::Bolt;
    let name = s.name.as_str();
    let (state, message, button, accent, action) = match v.state {
        DbState::List => (0, String::new(), String::new(), false, ""),
        DbState::Stopped => (
            1,
            format!("{name} is stopped."),
            format!("Start {name}"),
            true,
            "start-server",
        ),
        DbState::ClientMissing => (
            2,
            format!("Can't find {}. Reinstall {name} from Add.", s.client),
            String::new(),
            false,
            "",
        ),
        DbState::LoginFailed => (
            3,
            format!("Khidmat couldn't sign in as {}.", v.server_user),
            "Edit login".to_string(),
            false,
            "edit-server-login",
        ),
        DbState::TimedOut => (
            4,
            format!("{name} didn't answer in 5 seconds."),
            "Try again".to_string(),
            false,
            "refresh",
        ),
    };
    // `Start {name}` was pressed: the reading bar and a disabled button until the server runs (UI audit m4).
    let starting = v.state == DbState::Stopped && s.shown == SvcShown::Starting;
    // The server line shows with the list (and its empty state); Redis has none.
    let login_line = if redis || v.state != DbState::List {
        String::new()
    } else {
        format!("Signed in as {}", v.server_user)
    };
    DbPage {
        service: s.id.as_str().into(),
        title: name.into(),
        sub: format!("Databases · 127.0.0.1:{}", s.port).into(),
        login_line: login_line.into(),
        reading: v.reading || starting,
        state,
        message: message.into(),
        button: button.into(),
        button_accent: accent,
        button_action: action.into(),
        button_busy: starting,
    }
}

pub fn add_row(a: &AddItem, installing: bool) -> AddRow {
    let busy = a.step.is_some();
    AddRow {
        id: a.id.as_str().into(),
        name: a.name.as_str().into(),
        text: a.description.as_str().into(),
        installed: a.installed,
        enabled: !installing,
        busy,
        step: a.step.map(step_line).unwrap_or_default().into(),
        error: a.error.as_ref().map(add_error_line).unwrap_or_default().into(),
        tooltip: if installing && !busy {
            "One install at a time".into()
        } else {
            SharedString::new()
        },
        icon: a.glyph.name().into(),
        done: a.step == Some(AddStep::Done),
    }
}

/// A folder path that wraps as one unit (UI audit m8): no-break spaces, and word joiners around `:` and `\\`, so a
/// line never breaks inside it. The characters shown are the same.
pub fn unbroken_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len() * 2);
    for c in path.chars() {
        match c {
            ' ' => out.push('\u{a0}'),
            ':' | '\\' | '/' => {
                out.push('\u{2060}');
                out.push(c);
                out.push('\u{2060}');
            }
            _ => out.push(c),
        }
    }
    out
}

pub fn dialog(m: &Model) -> Dialog {
    let Some(d) = &m.dialog else {
        return Dialog::default();
    };
    match d {
        DialogModel::Uninstall { id } => {
            let name = m.name_of(id);
            let text = match m.service(id) {
                Some(Service {
                    data_folder: Some(folder),
                    ..
                }) => format!(
                    "This removes the program. Your data stays in {}.",
                    unbroken_path(folder)
                ),
                Some(_) => "This removes Redis (Memurai). Its data is removed too.".to_string(),
                None => format!("This removes {name} from this PC."),
            };
            Dialog {
                shown: true,
                title: format!("Uninstall {name}?").into(),
                text: text.into(),
                primary: "Uninstall".into(),
                action: format!("uninstall:{id}").into(),
                ..Default::default()
            }
        }
        DialogModel::Login {
            service,
            db,
            failed,
            bad_char,
            trying,
            ..
        } => {
            let title = match db {
                Some(db) => format!("Login for {db}"),
                None => format!("Login for {}", m.name_of(service)),
            };
            let own = db
                .as_ref()
                .and_then(|n| m.dbs.rows.iter().find(|r| &r.name == n))
                .is_some_and(|r| r.login.is_some());
            Dialog {
                shown: true,
                title: title.into(),
                primary: "Save".into(),
                action: match db {
                    Some(db) => format!("login:{service}:{db}"),
                    None => format!("login:{service}"),
                }
                .into(),
                login: true,
                error: if *bad_char {
                    khidmat_core::conn::DBEAVER_BAD_CHAR
                } else if *failed {
                    "That login didn't work."
                } else {
                    ""
                }
                .into(),
                clear: own,
                busy: *trying,
                ..Default::default()
            }
        }
    }
}

fn same_menu<T: Clone + PartialEq + 'static>(a: &ModelRc<T>, b: &ModelRc<T>) -> bool {
    a.iter().eq(b.iter())
}

/// Puts `new` into the window's list in place: only changed rows are replaced, so the others keep their controls
/// (an open `⋯` menu, the focus, the hover and its tooltip). A row's nested menu is kept when its items are the
/// same (`menus`, `keep`). A list whose length changes is rebuilt; returns true then.
fn sync<T: Clone + PartialEq + 'static>(
    cur: ModelRc<T>,
    new: Vec<T>,
    menus: impl Fn(&T, &T) -> bool,
    keep: impl Fn(&mut T, &T),
    set: impl FnOnce(ModelRc<T>),
) -> bool {
    let Some(vm) = cur.as_any().downcast_ref::<VecModel<T>>() else {
        set(model(new));
        return true;
    };
    if vm.row_count() != new.len() {
        vm.set_vec(new);
        return true;
    }
    for (i, mut row) in new.into_iter().enumerate() {
        let Some(old) = vm.row_data(i) else { continue };
        if menus(&old, &row) {
            keep(&mut row, &old);
            if row == old {
                continue;
            }
        }
        vm.set_row_data(i, row);
    }
    false
}

/// Pushes the model into the window.
pub fn render(ui: &MainWindow, m: &Model) {
    let dbeaver = m.dbeaver_installed();
    ui.set_view(match m.page {
        Page::Services => crate::View::Services,
        Page::Databases => crate::View::Databases,
        Page::Add => crate::View::Add,
        Page::Settings => crate::View::Settings,
    });
    ui.set_home(Home {
        title: APP.into(),
        count: count_line(m.running()).into(),
        stop_all_enabled: !m.stop_all_targets().is_empty(),
        empty: m.services.is_empty(),
    });
    let job = m.job_busy();
    let mut rebuilt = false;
    rebuilt |= sync(
        ui.get_services(),
        m.services.iter().map(|s| service_row(s, dbeaver, job)).collect(),
        |a, b| same_menu(&a.menu, &b.menu),
        |n, o| n.menu = o.menu.clone(),
        |v| ui.set_services(v),
    );
    rebuilt |= sync(
        ui.get_tools(),
        m.tools.iter().map(|t| tool_row(t, job)).collect(),
        |a, b| same_menu(&a.entries, &b.entries) && a.menu.iter().eq(b.menu.iter()),
        |n, o| {
            n.entries = o.entries.clone();
            n.menu = o.menu.clone();
        },
        |v| ui.set_tools(v),
    );
    let redis = m.service(&m.dbs.service).is_some_and(|s| s.glyph == Glyph::Bolt);
    let postgres = m.service(&m.dbs.service).is_some_and(|s| s.engine == Engine::Postgres);
    // Rows arrive in UI-SPEC order from core (`dbs::parse`: by name, Redis by number).
    rebuilt |= sync(
        ui.get_dbs(),
        m.dbs.rows.iter().map(|d| db_row(d, redis, postgres)).collect(),
        |a, b| same_menu(&a.menu, &b.menu),
        |n, o| n.menu = o.menu.clone(),
        |v| ui.set_dbs(v),
    );
    ui.set_db(db_page(m));
    let installing = m.installing();
    rebuilt |= sync(
        ui.get_add_rows(),
        m.add.iter().map(|a| add_row(a, installing)).collect(),
        |_, _| true,
        |_, _| {},
        |v| ui.set_add_rows(v),
    );
    // Rows that were rebuilt took their hovered controls with them: their tooltip goes too (UI audit M3).
    if rebuilt {
        ui.global::<Win>().set_tip(SharedString::new());
    }
    ui.set_settings(Settings {
        start_with_windows: m.settings.start_with_windows,
        windows_accent: m.settings.windows_accent,
    });
    ui.set_windows_accent(m.settings.windows_accent);
    ui.set_update(update(m));
    ui.set_dialog(dialog(m));
}

/// The tray: badge, tooltip, one item per set-up service, and whether `Stop all` is enabled (UI-SPEC "Tray").
pub fn tray(m: &Model) -> (Badge, String, Vec<TrayItem>, bool) {
    let running = m.running();
    let badge = if running > 0 { Badge::Check } else { Badge::Off };
    let tip = if running == 0 {
        "Khidmat · nothing running".to_string()
    } else {
        format!("Khidmat · {running} running")
    };
    let items = m
        .services
        .iter()
        .filter(|s| s.set_up())
        .map(|s| {
            let (text, enabled) = match s.shown {
                SvcShown::Starting => (format!("{} (starting…)", s.name), false),
                SvcShown::Stopping => (format!("{} (stopping…)", s.name), false),
                SvcShown::Running => (format!("Stop {}", s.name), true),
                _ => (format!("Start {}", s.name), true),
            };
            TrayItem {
                id: s.id.as_str().into(),
                text: text.into(),
                enabled,
            }
        })
        .collect();
    (badge, tip, items, !m.stop_all_targets().is_empty())
}

pub const TRAY_STOP_ALL: &str = "Stop all";
pub const TRAY_OPEN: &str = "Open Khidmat";
pub const TRAY_QUIT: &str = "Quit";

// ---------------------------------------------------------------------------------------------------------------------
// Sample states (`--ui-state <name>`), with realistic values

/// The `--ui-state` names. Between them they show every UI-SPEC state and string; the rest (the menus, the other
/// dialog variants, the helper and install steps in motion) are reached from them by clicking (`app.rs`, sample path).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiState {
    Off,
    HomeEmpty,
    Home,
    HomeRunning,
    HomeBusy,
    HomeSetup,
    HomeError,
    Dbs,
    DbsStopped,
    DbsEmpty,
    DbsLoginFailed,
    DbsRedis,
    Add,
    AddInstalling,
    AddError,
    Settings,
    UpdateReady,
    UpdateUpdated,
    UpdateFailed,
    DialogUninstall,
    DialogLogin,
}

impl UiState {
    pub const NAMES: [&'static str; 20] = [
        "home-empty",
        "home",
        "home-running",
        "home-busy",
        "home-setup",
        "home-error",
        "dbs",
        "dbs-stopped",
        "dbs-empty",
        "dbs-login-failed",
        "dbs-redis",
        "add",
        "add-installing",
        "add-error",
        "settings",
        "update-ready",
        "update-updated",
        "update-failed",
        "dialog-uninstall",
        "dialog-login",
    ];

    pub fn from_name(name: &str) -> Option<UiState> {
        use UiState::*;
        Some(match name {
            "home-empty" => HomeEmpty,
            "home" => Home,
            "home-running" => HomeRunning,
            "home-busy" => HomeBusy,
            "home-setup" => HomeSetup,
            "home-error" => HomeError,
            "dbs" => Dbs,
            "dbs-stopped" => DbsStopped,
            "dbs-empty" => DbsEmpty,
            "dbs-login-failed" => DbsLoginFailed,
            "dbs-redis" => DbsRedis,
            "add" => Add,
            "add-installing" => AddInstalling,
            "add-error" => AddError,
            "settings" => Settings,
            "update-ready" => UpdateReady,
            "update-updated" => UpdateUpdated,
            "update-failed" => UpdateFailed,
            "dialog-uninstall" => DialogUninstall,
            "dialog-login" => DialogLogin,
            _ => return None,
        })
    }
}

pub fn sample_service(id: &str, shown: SvcShown) -> Service {
    let (name, engine, glyph, version, port, folder, client) = match id {
        "postgresql" => (
            "PostgreSQL 18",
            Engine::Postgres,
            Glyph::Database,
            "18.7",
            5432,
            Some(r"C:\Program Files\PostgreSQL\18\data"),
            "psql.exe",
        ),
        "mysql" => (
            "MySQL 8.4",
            Engine::Mysql,
            Glyph::Database,
            "8.4.9",
            3306,
            Some(r"C:\ProgramData\Khidmat\mysql\data"),
            "mysql.exe",
        ),
        _ => (
            "Redis (Memurai)",
            Engine::Redis,
            Glyph::Bolt,
            "4.1.2",
            6379,
            None,
            "memurai-cli.exe",
        ),
    };
    Service {
        id: id.into(),
        name: name.into(),
        engine,
        glyph,
        version: version.into(),
        port,
        shown,
        copied: false,
        dbeaver_driver: glyph == Glyph::Database,
        data_folder: folder.map(Into::into),
        client: client.into(),
    }
}

pub fn sample_tool(id: &str) -> Tool {
    match id {
        "php" => Tool {
            id: "php".into(),
            name: "PHP 8.4".into(),
            version: "8.4.28".into(),
            kind: ToolKind::Php {
                composer: Some("2.9.2".into()),
            },
        },
        _ => Tool {
            id: "dbeaver".into(),
            name: "DBeaver".into(),
            version: "26.3.0".into(),
            kind: ToolKind::DBeaver,
        },
    }
}

/// The Add list in catalog order, with UI-SPEC's names and descriptions.
pub fn sample_add() -> Vec<AddItem> {
    let item = |id: &str, name: &str, description: &str, glyph| AddItem {
        id: id.into(),
        name: name.into(),
        description: description.into(),
        glyph,
        installed: false,
        step: None,
        error: None,
    };
    vec![
        item(
            "postgresql",
            "PostgreSQL 18",
            "With pgvector. Port 5432.",
            Glyph::Database,
        ),
        item("mysql", "MySQL 8.4 LTS", "Port 3306.", Glyph::Database),
        item(
            "memurai",
            "Redis (Memurai)",
            "Redis-compatible. Port 6379. The free edition stops every 10 days; start it again here.",
            Glyph::Bolt,
        ),
        item(
            "php",
            "PHP 8.4",
            "With Composer and the common extensions.",
            Glyph::Code,
        ),
        item(
            "dbeaver",
            "DBeaver Community",
            "Database client for all of the above.",
            Glyph::Table,
        ),
    ]
}

fn db(name: &str, owner: Option<&str>, size: &str, changed: &str, login: Option<&str>) -> Db {
    Db {
        name: name.into(),
        owner: owner.map(Into::into),
        size: size.into(),
        changed: changed.into(),
        login: login.map(Into::into),
        ..Default::default()
    }
}

pub fn sample_dbs(service: &str) -> Vec<Db> {
    match service {
        "postgresql" => vec![
            db("chunker", Some("postgres"), "1.2 GB", "Changed just now", None),
            db(
                "chunker_eval_2026_embeddings_backup",
                Some("postgres"),
                "312 MB",
                "Changed 2026-10-02",
                None,
            ),
            db("dipgos_dev", Some("dipgos"), "84 MB", "Changed 2 h ago", Some("dipgos")),
            db(
                "dipgos_test",
                Some("dipgos"),
                "9 MB",
                "No changes seen yet",
                Some("dipgos"),
            ),
            Db {
                login_failed: true,
                ..db(
                    "legacy_crm",
                    Some("crm_app"),
                    "56 MB",
                    "Changed 14 d ago",
                    Some("crm_app"),
                )
            },
            db("postgres", Some("postgres"), "7 MB", "Changed 14 d ago", None),
        ],
        "mysql" => vec![
            db("laravel_app", None, "640 KB", "No changes seen yet", None),
            db("shop_local", None, "48 MB", "Changed 5 min ago", None),
            db("wordpress", None, "22 MB", "Changed 3 d ago", None),
        ],
        _ => vec![
            Db {
                name: "db0".into(),
                keys: Some(1284),
                ..Default::default()
            },
            Db {
                name: "db1".into(),
                keys: Some(1),
                ..Default::default()
            },
        ],
    }
}

pub fn server_user(service: &str) -> &'static str {
    match service {
        "mysql" => "root",
        "postgresql" => "postgres",
        _ => "",
    }
}

/// The model a sample state starts from.
pub fn sample(state: UiState) -> Model {
    use SvcShown::*;
    let svc = sample_service;
    let three = |a: SvcShown, b: SvcShown, c: SvcShown| vec![svc("postgresql", a), svc("mysql", b), svc("memurai", c)];
    let mut m = Model {
        services: three(Running, Stopped, Stopped),
        tools: vec![sample_tool("php"), sample_tool("dbeaver")],
        add: sample_add(),
        dbs: DbView {
            service: "postgresql".into(),
            rows: sample_dbs("postgresql"),
            server_user: "postgres".into(),
            ..Default::default()
        },
        update: updates::View {
            automatic: true,
            installed: true,
            ..Default::default()
        },
        ..Default::default()
    };
    match state {
        UiState::Off | UiState::Home => {}
        UiState::HomeEmpty => {
            m.services.clear();
            m.tools.clear();
        }
        UiState::HomeRunning => {
            // All three running; Copy connection URL was just used on PostgreSQL; DBeaver isn't installed, so its
            // menu shows `Open in DBeaver` disabled with `Install DBeaver from Add`.
            m.services = three(Running, Running, Running);
            m.services[0].copied = true;
            m.tools = vec![sample_tool("php")];
        }
        UiState::HomeBusy => m.services = three(Starting, Stopping, Error(SvcError::Os(0))),
        UiState::HomeSetup => {
            m.services = three(Running, NotSetUp, Helper(HelperStep::SettingUp));
            m.tools = vec![Tool {
                kind: ToolKind::Php { composer: None },
                ..sample_tool("php")
            }];
        }
        UiState::HomeError => {
            m.services = three(
                Error(SvcError::PortTaken(5432)),
                Error(SvcError::Timeout),
                Error(SvcError::AccessDenied),
            );
        }
        UiState::Dbs => {
            m.page = Page::Databases;
            m.dbs.rows[3].copied = true;
        }
        UiState::DbsStopped => {
            m.page = Page::Databases;
            m.services = three(Stopped, Running, Stopped);
            m.dbs.state = DbState::Stopped;
            m.dbs.rows.clear();
        }
        UiState::DbsEmpty => {
            m.page = Page::Databases;
            m.services = three(Stopped, Running, Stopped);
            m.dbs = DbView {
                service: "mysql".into(),
                server_user: "root".into(),
                ..Default::default()
            };
        }
        UiState::DbsLoginFailed => {
            m.page = Page::Databases;
            m.dbs.state = DbState::LoginFailed;
            m.dbs.rows.clear();
        }
        UiState::DbsRedis => {
            // Reading: the bar under the header, the previous list below.
            m.page = Page::Databases;
            m.services = three(Running, Stopped, Running);
            m.dbs = DbView {
                service: "memurai".into(),
                reading: true,
                rows: sample_dbs("memurai"),
                ..Default::default()
            };
        }
        // Add: PostgreSQL and DBeaver installed, the rest not (the mock's).
        UiState::Add => {
            m.page = Page::Add;
            m.services = vec![svc("postgresql", Running)];
            m.tools = vec![sample_tool("dbeaver")];
        }
        UiState::AddInstalling => {
            m.page = Page::Add;
            m.services.clear();
            m.tools = vec![sample_tool("dbeaver")];
            m.add[0].step = Some(AddStep::BuildTools);
        }
        UiState::AddError => {
            m.page = Page::Add;
            m.services = vec![svc("postgresql", Running)];
            m.tools = vec![sample_tool("dbeaver")];
            m.add[1].error = Some(AddError::Permission);
            m.add[2].error = Some(AddError::WingetMissing);
            m.add[3].error = Some(AddError::Failed(
                "MSI exited with code 1603 (fatal error during installation).".into(),
            ));
        }
        UiState::Settings => m.page = Page::Settings,
        UiState::UpdateReady => {
            m.page = Page::Settings;
            m.update.banner = Banner::Ready("0.0.2".into());
        }
        UiState::UpdateUpdated => {
            m.page = Page::Settings;
            m.update.banner = Banner::Updated(NOW.into());
        }
        UiState::UpdateFailed => {
            m.page = Page::Settings;
            m.update.banner = Banner::Failed("0.0.2".into());
        }
        UiState::DialogUninstall => {
            m.dialog = Some(DialogModel::Uninstall {
                id: "postgresql".into(),
            })
        }
        UiState::DialogLogin => {
            m.page = Page::Databases;
            m.dialog = Some(DialogModel::Login {
                service: "postgresql".into(),
                db: Some("dipgos_dev".into()),
                user: "dipgos".into(),
                password: "dipgos-dev-2026".into(),
                failed: true,
                bad_char: false,
                trying: false,
            });
        }
    }
    let present: Vec<String> = m
        .services
        .iter()
        .map(|s| s.id.clone())
        .chain(m.tools.iter().map(|t| t.id.clone()))
        .collect();
    for a in &mut m.add {
        a.installed = a.step.is_none() && present.contains(&a.id);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ui_state_name_resolves() {
        for name in UiState::NAMES {
            assert!(UiState::from_name(name).is_some(), "{name}");
        }
        assert!(UiState::from_name("nope").is_none());
    }

    #[test]
    fn count_line_words() {
        assert_eq!(count_line(0), "Nothing running");
        assert_eq!(count_line(1), "1 running");
        assert_eq!(count_line(3), "3 running");
    }

    #[test]
    fn stop_all_targets_running_and_starting_only() {
        let m = sample(UiState::HomeBusy);
        assert_eq!(m.stop_all_targets(), vec!["postgresql".to_string()]);
        let m = sample(UiState::HomeError);
        assert!(m.stop_all_targets().is_empty());
    }

    #[test]
    fn service_row_lines() {
        let r = service_row(&sample_service("postgresql", SvcShown::Running), true, false);
        assert_eq!(r.line.as_str(), "18.7 · port 5432");
        assert_eq!(r.status.as_str(), "Running");
        let r = service_row(&sample_service("mysql", SvcShown::NotSetUp), true, false);
        assert_eq!(r.line.as_str(), "Installed · not set up yet");
        assert!(r.setup);
        let r = service_row(
            &sample_service("memurai", SvcShown::Error(SvcError::AccessDenied)),
            true,
            false,
        );
        assert!(r.setup);
        assert_eq!(r.error.as_str(), "Khidmat can't control this service yet. Use Set up.");
        let r = service_row(
            &sample_service("postgresql", SvcShown::Error(SvcError::PortTaken(5432))),
            true,
            false,
        );
        assert_eq!(r.error.as_str(), "Port 5432 is in use by another program.");
    }

    #[test]
    fn redis_has_no_dbeaver_item() {
        let s = sample_service("memurai", SvcShown::Running);
        assert!(service_menu(&s, true, false)
            .iter()
            .all(|e| e.text != "Open in DBeaver"));
        let pg = sample_service("postgresql", SvcShown::Running);
        let open = service_menu(&pg, false, false).into_iter().next().unwrap();
        assert!(!open.enabled);
        assert_eq!(open.tip.as_str(), "Install DBeaver from Add");
    }

    #[test]
    fn db_lines() {
        let rows = sample_dbs("postgresql");
        let dev = db_row(&rows[2], false, true);
        assert_eq!(
            dev.line.as_str(),
            "Owner dipgos · 84 MB · Changed 2 h ago · Login dipgos"
        );
        let failed = db_row(&rows[4], false, true);
        assert_eq!(failed.line.as_str(), "Login failed for crm_app");
        assert_eq!(failed.line_tone, 3);
        let r = sample_dbs("memurai");
        assert_eq!(db_row(&r[0], true, false).line.as_str(), "1284 keys");
        assert_eq!(db_row(&r[1], true, false).line.as_str(), "1 key");
    }

    #[test]
    fn tray_menu_and_tip() {
        let (badge, tip, items, stop) = tray(&sample(UiState::Home));
        assert_eq!(badge, Badge::Check);
        assert_eq!(tip, "Khidmat · 1 running");
        assert_eq!(items[0].text.as_str(), "Stop PostgreSQL 18");
        assert_eq!(items[1].text.as_str(), "Start MySQL 8.4");
        assert!(stop);
        let (_, _, items, _) = tray(&sample(UiState::HomeSetup));
        // Not set up and helper rows are left out.
        assert_eq!(items.len(), 1);
        let (badge, tip, items, stop) = tray(&sample(UiState::HomeBusy));
        assert_eq!(badge, Badge::Off);
        assert_eq!(tip, "Khidmat · nothing running");
        assert_eq!(items[0].text.as_str(), "PostgreSQL 18 (starting…)");
        assert!(!items[0].enabled);
        assert_eq!(items[1].text.as_str(), "MySQL 8.4 (stopping…)");
        assert!(stop);
    }

    #[test]
    fn uninstall_texts() {
        let mut m = sample(UiState::Home);
        // The path's no-break spaces and word joiners (m8) aside, the words are UI-SPEC's.
        let text = |m: &Model| dialog(m).text.replace('\u{2060}', "").replace('\u{a0}', " ");
        m.dialog = Some(DialogModel::Uninstall {
            id: "postgresql".into(),
        });
        assert_eq!(
            text(&m),
            r"This removes the program. Your data stays in C:\Program Files\PostgreSQL\18\data."
        );
        m.dialog = Some(DialogModel::Uninstall { id: "memurai".into() });
        assert_eq!(text(&m), "This removes Redis (Memurai). Its data is removed too.");
        m.dialog = Some(DialogModel::Uninstall { id: "php".into() });
        assert_eq!(text(&m), "This removes PHP 8.4 from this PC.");
        assert_eq!(dialog(&m).title.as_str(), "Uninstall PHP 8.4?");
    }

    #[test]
    fn rows_showing_set_up_or_the_helper_do_not_open_databases() {
        let open = |shown| service_row(&sample_service("mysql", shown), true, false).opens;
        assert!(open(SvcShown::Stopped));
        assert!(open(SvcShown::Running));
        assert!(!open(SvcShown::NotSetUp));
        assert!(!open(SvcShown::Error(SvcError::AccessDenied)));
        assert!(!open(SvcShown::Helper(HelperStep::SettingUp)));
        let r = service_row(&sample_service("mysql", SvcShown::Stopped), true, false);
        assert_eq!(r.row_label.as_str(), "MySQL 8.4, open databases");
    }

    #[test]
    fn set_up_and_uninstall_wait_for_a_running_job() {
        let r = service_row(&sample_service("mysql", SvcShown::NotSetUp), true, true);
        assert!(!r.setup_enabled);
        let menu: Vec<MenuEntry> = r.menu.iter().collect();
        let un = menu.iter().find(|e| e.text == "Uninstall…").unwrap();
        assert!(!un.enabled && un.tip.is_empty());
        let t = tool_row(&sample_tool("php"), true);
        assert!(t.entries.iter().any(|e| e.text == "Uninstall…" && !e.enabled));
        let t = tool_row(&sample_tool("php"), false);
        assert!(t.entries.iter().all(|e| e.enabled));
        assert_eq!(t.entries.row_data(3).unwrap().arg.as_str(), "php:3");
    }

    /// If this breaks, the setup replaces the exe under a helper, or a job starts under the setup (U13).
    #[test]
    fn restart_now_and_jobs_exclude_each_other() {
        let mut m = sample(UiState::UpdateReady);
        assert!(update(&m).primary_enabled && tray_update(&m).1);
        m.job_running = true;
        assert!(!update(&m).primary_enabled && !tray_update(&m).1);
        m.job_running = false;
        m.restarting = true;
        assert!(m.job_busy() && !update(&m).primary_enabled);
        let ready = m.update.clone();
        // A check that was under way reports before the restart does: still restarting.
        m.set_update(updates::View {
            check: Check::Checking,
            ..ready.clone()
        });
        m.set_update(ready.clone());
        assert!(m.restarting);
        // The restart itself says "not now": jobs may run again.
        m.set_update(ready.clone());
        assert!(!m.restarting);
        m.restarting = true;
        m.set_update(updates::View {
            banner: Banner::Failed("0.0.2".into()),
            check: Check::Checking,
            ..ready
        });
        assert!(!m.restarting);
    }

    /// If this breaks, a click opens the wrong page or the panel says something UI-SPEC doesn't.
    #[test]
    fn update_words_follow_the_news() {
        let u = update(&sample(UiState::UpdateReady));
        assert_eq!((u.kind, u.title.as_str()), (1, "Khidmat 0.0.2 is ready"));
        let mut m = sample(UiState::UpdateFailed);
        let u = update(&m);
        assert_eq!(u.text.as_str(), format!("You still have Khidmat {NOW}."));
        assert_eq!((u.primary.as_str(), u.page.as_str()), ("Try again", "Download"));
        assert!(release_url(&m.update).ends_with("/releases/tag/v0.0.2"));
        m.update.check = Check::Failed;
        assert_eq!(update(&m).text.as_str(), NO_ANSWER);
        m.update.dismissed = true;
        assert_eq!(update(&m).kind, 0);
        m.update.installed = false;
        assert_eq!(update(&m).result.as_str(), "This copy doesn't update itself.");
    }

    #[test]
    fn a_starting_server_shows_the_bar_and_a_disabled_button() {
        let mut m = sample(UiState::DbsStopped);
        assert!(!db_page(&m).button_busy);
        m.service_mut("postgresql").unwrap().shown = SvcShown::Starting;
        let p = db_page(&m);
        assert!(p.button_busy && p.reading);
    }

    #[test]
    fn a_path_does_not_break_inside() {
        let p = unbroken_path(r"C:\Program Files\x");
        assert!(!p.contains(' '));
        assert_eq!(p.replace('\u{2060}', "").replace('\u{a0}', " "), r"C:\Program Files\x");
    }

    #[test]
    fn tool_menu_indices_map_to_actions() {
        let m = sample(UiState::Home);
        assert_eq!(tool_action(&m, "php:0"), Some(("open-php-ini", "php".into())));
        assert_eq!(tool_action(&m, "php:3"), Some(("uninstall", "php".into())));
        assert_eq!(tool_action(&m, "dbeaver:2"), Some(("uninstall", "dbeaver".into())));
        assert_eq!(tool_action(&m, "php:2"), None);
    }
}
