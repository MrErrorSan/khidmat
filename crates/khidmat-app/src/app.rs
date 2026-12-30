//! The shell: the tray, the window (created on open and dropped on close, so a closed window costs no memory, D13),
//! and the one seam for every user action: [`App::dispatch`]. On the `--ui-state` path, actions the shell doesn't
//! own move the sample model instead, so every screen can be reached.

use std::cell::{Cell, OnceCell, RefCell};
use std::io::Write;
use std::rc::Rc;
use std::time::Duration;

use slint::winit_030::winit::event::{ElementState, WindowEvent};
use slint::winit_030::winit::keyboard::{Key, NamedKey};
use slint::winit_030::{EventResult, WinitWindowAccessor};
use slint::{ComponentHandle, LogicalSize, ModelRc, PhysicalPosition, VecModel};

use crate::controller::Controller;
use crate::platform::updates::{self, Updater};
use crate::view::{self, AddStep, DbState, DialogModel, HelperStep, Model, Page, SvcShown};
use crate::{platform, MainWindow, Tray, Win};

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

/// Runs `f` with the app, if it exists (callbacks can arrive during shutdown).
pub fn with(f: impl FnOnce(&Rc<App>)) {
    if let Some(app) = APP.with(|a| a.borrow().clone()) {
        f(&app);
    }
}

pub fn install(app: Rc<App>) {
    APP.with(|a| *a.borrow_mut() = Some(app));
}

pub fn uninstall() {
    APP.with(|a| a.borrow_mut().take());
}

/// Window size at first open, logical px (UI-SPEC).
const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 560.0;

pub struct App {
    pub model: RefCell<Model>,
    main: RefCell<Option<MainWindow>>,
    tray: RefCell<Option<Tray>>,
    /// 0 = follow Windows, 1 = dark, 2 = light (developer flags).
    scheme: i32,
    /// The `--ui-state` path: actions move the sample model; nothing on disk is touched.
    sample: bool,
    /// The first close's tray notification was shown (config `first_close_seen`).
    first_close_seen: Cell<bool>,
    /// The dialog the window last showed, to fill the login fields once when one opens.
    shown_dialog: RefCell<Option<DialogModel>>,
    /// The real app's controller (absent on the `--ui-state` path).
    ctl: RefCell<Option<Rc<Controller>>>,
    /// Set once the event loop runs (absent on the `--ui-state` path).
    updater: OnceCell<Updater>,
}

impl App {
    pub fn new(model: Model, scheme: i32, sample: bool) -> Rc<App> {
        // The sample path never shows the first-close notification (UI audit n8): it isn't the real first close.
        let seen = sample || khidmat_core::config::Config::load(&platform::dirs().config_file).first_close_seen;
        Rc::new(App {
            model: RefCell::new(model),
            main: RefCell::new(None),
            tray: RefCell::new(None),
            scheme,
            sample,
            first_close_seen: Cell::new(seen),
            shown_dialog: RefCell::new(None),
            ctl: RefCell::new(None),
            updater: OnceCell::new(),
        })
    }

    pub fn set_controller(&self, ctl: Rc<Controller>) {
        *self.ctl.borrow_mut() = Some(ctl);
    }

    pub fn ctl(&self) -> Option<Rc<Controller>> {
        self.ctl.borrow().clone()
    }

    pub fn set_updater(&self, updater: Updater) {
        let _ = self.updater.set(updater);
    }

    pub fn update_changed(&self, news: updates::View) {
        self.model.borrow_mut().set_update(news);
        self.render();
    }

    /// Whether the window exists (open).
    pub fn window_open(&self) -> bool {
        self.main.borrow().is_some()
    }

    /// Pushes the model into the window (if open) and the tray.
    pub fn render(&self) {
        let m = self.model.borrow();
        if let Some(ui) = self.main.borrow().as_ref() {
            view::render(ui, &m);
            // A login dialog that just opened: its fields start from the model; after that the window owns them.
            let mut shown = self.shown_dialog.borrow_mut();
            if *shown != m.dialog {
                if let Some(DialogModel::Login { user, password, .. }) = &m.dialog {
                    let same_target = matches!((&*shown, &m.dialog),
                        (Some(DialogModel::Login { service: a, db: x, .. }), Some(DialogModel::Login { service: b, db: y, .. }))
                            if a == b && x == y);
                    if !same_target {
                        ui.set_login_user(user.as_str().into());
                        ui.set_login_password(password.as_str().into());
                    }
                }
                *shown = m.dialog.clone();
            }
        }
        if let Some(tray) = self.tray.borrow().as_ref() {
            let (badge, tip, items, stop_all) = view::tray(&m);
            tray.set_image(crate::tray::icon(tray, badge, platform::taskbar_light()));
            tray.set_tip(tip.into());
            tray.set_items(ModelRc::new(VecModel::from(items)));
            tray.set_stop_all_enabled(stop_all);
            let (update, enabled) = view::tray_update(&m);
            tray.set_update_text(update.into());
            tray.set_update_enabled(enabled);
        }
    }

    pub fn start_tray(self: &Rc<Self>) {
        let Ok(tray) = Tray::new() else {
            log("Tray: could not create the icon");
            return;
        };
        tray.set_stop_all_text(view::TRAY_STOP_ALL.into());
        tray.set_open_text(view::TRAY_OPEN.into());
        tray.set_quit_text(view::TRAY_QUIT.into());
        tray.on_open(|| with(|a| a.show_main()));
        tray.on_toggle(|id| with(|a| a.dispatch("toggle", id.as_str())));
        tray.on_stop_all(|| with(|a| a.dispatch("stop-all", "")));
        tray.on_update_restart(|| with(|a| a.dispatch("update-restart", "")));
        tray.on_quit(|| with(|a| a.dispatch("quit", "")));
        *self.tray.borrow_mut() = Some(tray);
        self.render();
    }

    // -----------------------------------------------------------------------------------------------------------------
    // The window

    pub fn show_main(self: &Rc<Self>) {
        if self.main.borrow().is_none() {
            let Ok(ui) = MainWindow::new() else {
                log("Could not create the main window");
                return;
            };
            ui.set_forced_scheme(self.scheme);
            ui.set_labels(view::labels());
            // 440 × 560 at first open, centred on the work area (UI-SPEC); never larger than the work area.
            let ((x, y, w, h), dpi) = platform::work_area();
            let (lw, lh) = (WIDTH.min(w as f32 / dpi), HEIGHT.min(h as f32 / dpi - 40.0).max(420.0));
            ui.window().set_size(LogicalSize::new(lw, lh));
            ui.window().set_position(PhysicalPosition::new(
                x + ((w as f32 - lw * dpi) / 2.0) as i32,
                (y + ((h as f32 - lh * dpi) / 2.0) as i32).max(y),
            ));
            // Actions run on the next loop turn, not inside the Slint callback: a render can then drop the element
            // that sent the action (a menu row, a dialog button) without cutting its handler short.
            ui.on_action(|id, arg| {
                slint::Timer::single_shot(Duration::ZERO, move || with(|a| a.dispatch(id.as_str(), arg.as_str())));
            });
            // Esc always goes back (UI-SPEC), even when the focused element has gone and no Slint handler sees the
            // key (UI audit m1): if no handler took it, it is sent from here.
            let weak = ui.as_weak();
            ui.window().on_winit_window_event(move |_, event| {
                if let WindowEvent::KeyboardInput { event, .. } = event {
                    if event.state == ElementState::Pressed
                        && !event.repeat
                        && event.logical_key == Key::Named(NamedKey::Escape)
                    {
                        if let Some(ui) = weak.upgrade() {
                            ui.global::<Win>().set_esc_handled(false);
                        }
                        let weak = weak.clone();
                        slint::Timer::single_shot(Duration::ZERO, move || {
                            let Some(ui) = weak.upgrade() else { return };
                            if !ui.global::<Win>().get_esc_handled() {
                                with(|a| a.dispatch("escape", ""));
                            }
                        });
                    }
                }
                EventResult::Propagate
            });
            ui.window().on_close_requested(|| {
                with(|a| a.close_main());
                slint::CloseRequestResponse::HideWindow
            });
            *self.main.borrow_mut() = Some(ui);
            *self.shown_dialog.borrow_mut() = None;
        }
        self.render();
        if let Some(ui) = self.main.borrow().as_ref() {
            let _ = ui.show();
            ui.window().set_minimized(false);
            // The winit window exists only from a later event-loop turn: wait for it, then bring it forward.
            let weak = ui.as_weak();
            let _ = slint::spawn_local(async move {
                let Some(ui) = weak.upgrade() else { return };
                let Ok(w) = ui.window().winit_window().await else {
                    return;
                };
                w.focus_window();
            });
        }
        platform::efficiency::set_window_visible(true);
        if let Some(ctl) = self.ctl() {
            ctl.window_shown(self);
        }
    }

    /// The window is dropped, not hidden (D13): detached now so nothing renders into it, freed on the next loop turn
    /// (not inside its own callback). The first close ever tells the user Khidmat is still in the tray.
    fn close_main(self: &Rc<Self>) {
        let window = self.main.borrow_mut().take();
        if let Some(w) = &window {
            let _ = w.hide();
        }
        slint::Timer::single_shot(Duration::ZERO, move || drop(window));
        platform::efficiency::set_window_visible(false);
        let ctl = self.ctl();
        if let Some(ctl) = &ctl {
            ctl.window_closed(self);
        }
        if !self.first_close_seen.replace(true) {
            platform::notify(view::FIRST_CLOSE_TITLE, view::FIRST_CLOSE_TEXT);
            if let Some(ctl) = &ctl {
                ctl.first_close_seen();
            }
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // Actions

    /// Every user action — window, dialogs and tray — arrives here as `(id, arg)` (`ui/types.slint`). The shell
    /// handles navigation and opening and closing dialogs; everything else goes to [`App::act`], which hands it to
    /// the controller (on the `--ui-state` path it moves the sample model). Ids:
    ///
    /// - Navigation: `nav` (`add` | `settings`), `back`, `escape`, `open-dbs` (service id).
    /// - Dialogs: `uninstall` (id) opens the uninstall dialog; `db-login` (database), `edit-server-login` (service)
    ///   open the login dialog; `dialog-ok` / `dialog-cancel` / `dialog-clear` with the dialog's `action`
    ///   (`uninstall:<id>`, `login:<service>[:<db>]`; the fields are in the window's `login-user` / `login-password`,
    ///   read with [`App::login_fields`]).
    /// - Services: `toggle`, `set-up`, `copy-url`, `open-dbeaver`, `open-logs`, `details` (service or add id),
    ///   `stop-all`. Tools: `tool-menu` (`<id>:<index>`) → `open-php-ini`, `open-php-folder`, `open-dbeaver-app`,
    ///   `uninstall`.
    /// - Databases: `refresh`, `start-server`, `db-dbeaver`, `db-copy`, `db-clear-login` (database).
    /// - Add: `install` (id). Settings: `start-with-windows`, `windows-accent` (`1` | `0`),
    ///   `open-log-folder`, `source`. Tray: `toggle`, `stop-all`, `update-restart`, `quit`.
    /// - Updates: `update-restart`, `update-check`, `update-dismiss`, `update-page`, `update-automatic` (`1` | `0`).
    pub fn dispatch(self: &Rc<Self>, id: &str, arg: &str) {
        log(&format!("Action: {id} {arg}"));
        {
            let mut m = self.model.borrow_mut();
            match id {
                "nav" => {
                    m.page = match arg {
                        "add" => Page::Add,
                        "settings" => Page::Settings,
                        _ => Page::Services,
                    };
                    m.dialog = None;
                }
                "back" => {
                    m.page = Page::Services;
                    m.dialog = None;
                }
                "escape" => {
                    if m.dialog.is_some() {
                        m.dialog = None;
                    } else if m.page != Page::Services {
                        m.page = Page::Services;
                    }
                }
                "open-dbs" => {
                    // Not from a row that shows `Set up` or the helper's progress (UI-SPEC, UI audit M2).
                    let job = m.job_busy();
                    if !m.service(arg).is_some_and(|s| view::service_row(s, false, job).opens) {
                        return;
                    }
                    m.page = Page::Databases;
                    if m.dbs.service != arg {
                        m.dbs = view::DbView {
                            service: arg.into(),
                            // The real path: `read-dbs` below sets it from the saved login (`Conn::for_server`).
                            server_user: if self.sample {
                                view::server_user(arg).into()
                            } else {
                                String::new()
                            },
                            ..Default::default()
                        };
                    }
                    drop(m);
                    self.act("read-dbs", arg);
                    return self.render();
                }
                // Not while a helper job runs (`Uninstall…` is disabled then; UI audit m7).
                "uninstall" if m.job_busy() => return,
                "uninstall" => m.dialog = Some(DialogModel::Uninstall { id: arg.into() }),
                // The dialog starts with the login in use, password masked (UI audit m6).
                "db-login" | "edit-server-login" => {
                    let service = m.dbs.service.clone();
                    let db = (id == "db-login").then(|| arg.to_string());
                    let (user, password) = self.login_in_use(&m, &service, db.as_deref());
                    m.dialog = Some(DialogModel::Login {
                        user,
                        password,
                        service,
                        db,
                        failed: false,
                        bad_char: false,
                        trying: false,
                    });
                }
                "dialog-cancel" => m.dialog = None,
                "tool-menu" => {
                    let Some((action, tool)) = view::tool_action(&m, arg) else {
                        return;
                    };
                    drop(m);
                    return self.dispatch(action, &tool);
                }
                "open-log-folder" => {
                    if let Some(dir) = platform::dirs().log_file.parent() {
                        platform::open_path(dir);
                    }
                }
                "source" => {
                    platform::open_url(view::SOURCE_URL);
                }
                _ => {
                    drop(m);
                    self.act(id, arg);
                    return self.render();
                }
            }
        }
        self.render();
    }

    /// The login a database (`db`) or the server uses now: a database's own, else the server's. On the sample path,
    /// the sample's user and a stand-in password.
    fn login_in_use(&self, m: &Model, service: &str, db: Option<&str>) -> (String, String) {
        if self.sample {
            let own = db
                .and_then(|d| m.dbs.rows.iter().find(|r| r.name == d))
                .and_then(|r| r.login.clone());
            return match own {
                Some(user) => (user, "sample-password".into()),
                None => (m.dbs.server_user.clone(), "sample-password".into()),
            };
        }
        self.ctl().map(|c| c.login_in_use(service, db)).unwrap_or_default()
    }

    /// The login dialog's fields as the user left them.
    pub fn login_fields(&self) -> (String, String) {
        match self.main.borrow().as_ref() {
            Some(ui) => (ui.get_login_user().into(), ui.get_login_password().into()),
            None => Default::default(),
        }
    }

    /// The actions with real effects: the controller's ([`Controller::act`]); on the `--ui-state` path the sample.
    fn act(self: &Rc<Self>, id: &str, arg: &str) {
        if self.sample {
            self.sample_act(id, arg);
            return;
        }
        if id.starts_with("update-") {
            return self.update_act(id, arg);
        }
        if let Some(ctl) = self.ctl() {
            ctl.act(self, id, arg);
        }
    }

    fn update_act(&self, id: &str, arg: &str) {
        let Some(updater) = self.updater.get() else { return };
        let mut m = self.model.borrow_mut();
        match id {
            "update-restart" if !m.job_busy() => {
                m.restarting = true;
                updater.restart();
            }
            "update-check" => updater.check(),
            "update-dismiss" => updater.dismiss(),
            "update-automatic" => updater.set_automatic(arg == "1"),
            "update-page" => {
                platform::open_url(&view::release_url(&m.update));
            }
            _ => {}
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // The `--ui-state` sample path: the mock's behaviour, with timers instead of services.

    fn later(ms: u64, f: impl FnOnce(&mut Model) + 'static) {
        slint::Timer::single_shot(Duration::from_millis(ms), move || {
            with(|a| {
                f(&mut a.model.borrow_mut());
                a.render();
            })
        });
    }

    /// Sample: the tried login is saved and the dialog closes.
    fn sample_login_saved(m: &mut Model, user: String) {
        let db = match &m.dialog {
            Some(DialogModel::Login { db, .. }) => db.clone(),
            _ => return,
        };
        m.dialog = None;
        match db {
            Some(db) => {
                if let Some(d) = m.dbs.rows.iter_mut().find(|d| d.name == db) {
                    d.login = (!user.is_empty()).then_some(user);
                    d.login_failed = false;
                }
            }
            None => {
                m.dbs.server_user = user;
                if m.dbs.state == DbState::LoginFailed {
                    m.dbs.state = DbState::List;
                    m.dbs.reading = true;
                    let service = m.dbs.service.clone();
                    Self::later(1200, move |m| {
                        m.dbs.reading = false;
                        m.dbs.rows = view::sample_dbs(&service);
                    });
                }
            }
        }
    }

    fn sample_act(self: &Rc<Self>, id: &str, arg: &str) {
        let mut m = self.model.borrow_mut();
        let key = arg.to_string();
        match id {
            "toggle" => {
                let Some(s) = m.service_mut(arg) else { return };
                let (now, then) = if matches!(s.shown, SvcShown::Running) {
                    (SvcShown::Stopping, SvcShown::Stopped)
                } else {
                    (SvcShown::Starting, SvcShown::Running)
                };
                s.shown = now;
                Self::later(1000, move |m| {
                    if let Some(s) = m.service_mut(&key) {
                        s.shown = then;
                    }
                });
            }
            "stop-all" => {
                for id in m.stop_all_targets() {
                    if let Some(s) = m.service_mut(&id) {
                        s.shown = SvcShown::Stopping;
                    }
                    Self::later(1000, move |m| {
                        if let Some(s) = m.service_mut(&id) {
                            s.shown = SvcShown::Stopped;
                        }
                    });
                }
            }
            "set-up" => {
                let Some(s) = m.service_mut(arg) else { return };
                s.shown = SvcShown::Helper(HelperStep::Waiting);
                let k = key.clone();
                Self::later(1200, move |m| {
                    if let Some(s) = m.service_mut(&k) {
                        s.shown = SvcShown::Helper(HelperStep::SettingUp);
                    }
                });
                Self::later(2600, move |m| {
                    if let Some(s) = m.service_mut(&key) {
                        s.shown = SvcShown::Stopped;
                    }
                });
            }
            "copy-url" => {
                let Some(s) = m.service_mut(arg) else { return };
                s.copied = true;
                Self::later(view::FLASH.as_millis() as u64, move |m| {
                    if let Some(s) = m.service_mut(&key) {
                        s.copied = false;
                    }
                });
            }
            "db-copy" => {
                let Some(d) = m.dbs.rows.iter_mut().find(|d| d.name == arg) else {
                    return;
                };
                d.copied = true;
                Self::later(view::FLASH.as_millis() as u64, move |m| {
                    if let Some(d) = m.dbs.rows.iter_mut().find(|d| d.name == key) {
                        d.copied = false;
                    }
                });
            }
            "db-clear-login" => {
                if let Some(d) = m.dbs.rows.iter_mut().find(|d| d.name == arg) {
                    d.login = None;
                    d.login_failed = false;
                }
            }
            "read-dbs" => {
                let running = m.service(arg).is_some_and(|s| s.shown == SvcShown::Running);
                if !running {
                    m.dbs.state = DbState::Stopped;
                    m.dbs.rows.clear();
                } else if m.dbs.rows.is_empty() || m.dbs.state != DbState::List {
                    m.dbs.state = DbState::List;
                    m.dbs.reading = true;
                    Self::later(1200, move |m| {
                        m.dbs.reading = false;
                        m.dbs.rows = view::sample_dbs(&key);
                    });
                }
            }
            // Sample: Refresh walks the states no sample name starts in: list → Timed out → Client missing → list.
            "refresh" => {
                let next = match m.dbs.state {
                    DbState::List if !m.dbs.rows.is_empty() => DbState::TimedOut,
                    DbState::TimedOut => DbState::ClientMissing,
                    _ => DbState::List,
                };
                m.dbs.reading = true;
                Self::later(1200, move |m| {
                    m.dbs.reading = false;
                    m.dbs.state = next;
                    if next == DbState::List {
                        m.dbs.rows = view::sample_dbs(&m.dbs.service.clone());
                    }
                });
            }
            "start-server" => {
                if let Some(s) = m.service_mut(arg) {
                    s.shown = SvcShown::Starting;
                }
                Self::later(1000, move |m| {
                    if let Some(s) = m.service_mut(&key) {
                        s.shown = SvcShown::Running;
                    }
                    m.dbs.state = DbState::List;
                    m.dbs.reading = true;
                });
                let k = arg.to_string();
                Self::later(2200, move |m| {
                    m.dbs.reading = false;
                    m.dbs.rows = view::sample_dbs(&k);
                });
            }
            "dialog-ok" => {
                if let Some(target) = arg.strip_prefix("uninstall:") {
                    m.dialog = None;
                    if let Some(a) = m.add.iter_mut().find(|a| a.id == target) {
                        a.installed = false;
                    }
                    let target = target.to_string();
                    if let Some(s) = m.service_mut(&target) {
                        s.shown = SvcShown::Helper(HelperStep::Uninstalling);
                        Self::later(1500, move |m| m.services.retain(|s| s.id != target));
                    } else {
                        m.tools.retain(|t| t.id != target);
                    }
                } else if arg.starts_with("login:") {
                    // Sample: Save "tries" the login for a moment (Save disabled), then saves it.
                    let trying = match &mut m.dialog {
                        Some(DialogModel::Login { trying, .. }) => trying,
                        _ => return,
                    };
                    if *trying {
                        return;
                    }
                    *trying = true;
                    let (user, _password) = self.login_fields();
                    Self::later(900, move |m| Self::sample_login_saved(m, user));
                }
            }
            "dialog-clear" => {
                if let Some(DialogModel::Login { db: Some(db), .. }) = m.dialog.clone() {
                    if let Some(d) = m.dbs.rows.iter_mut().find(|d| d.name == db) {
                        d.login = None;
                        d.login_failed = false;
                    }
                }
                m.dialog = None;
            }
            "install" => {
                let Some(a) = m.add.iter_mut().find(|a| a.id == arg) else {
                    return;
                };
                a.error = None;
                let steps: &[AddStep] = if arg == "postgresql" {
                    &[
                        AddStep::Waiting,
                        AddStep::BuildTools,
                        AddStep::Installing,
                        AddStep::SettingUp,
                        AddStep::Pgvector,
                        AddStep::Done,
                    ]
                } else {
                    &[AddStep::Waiting, AddStep::Installing, AddStep::SettingUp, AddStep::Done]
                };
                a.step = Some(steps[0]);
                for (i, &step) in steps.iter().enumerate().skip(1) {
                    let k = key.clone();
                    Self::later(1100 * i as u64, move |m| {
                        if let Some(a) = m.add.iter_mut().find(|a| a.id == k) {
                            a.step = Some(step);
                        }
                    });
                }
                let done = 1100 * (steps.len() as u64 - 1) + view::FLASH.as_millis() as u64;
                Self::later(done, move |m| {
                    if let Some(a) = m.add.iter_mut().find(|a| a.id == key) {
                        a.step = None;
                        a.installed = true;
                    }
                    if m.service(&key).is_none() && matches!(key.as_str(), "postgresql" | "mysql" | "memurai") {
                        m.services.push(view::sample_service(&key, SvcShown::Stopped));
                        let order = ["postgresql", "mysql", "memurai"];
                        m.services.sort_by_key(|s| order.iter().position(|o| *o == s.id));
                    }
                    if !m.tools.iter().any(|t| t.id == key) && matches!(key.as_str(), "php" | "dbeaver") {
                        m.tools.push(view::sample_tool(&key));
                        m.tools.sort_by_key(|t| t.id != "php");
                    }
                });
            }
            "start-with-windows" => m.settings.start_with_windows = arg == "1",
            "windows-accent" => m.settings.windows_accent = arg == "1",
            "update-dismiss" => m.update.dismissed = true,
            "update-automatic" => m.update.automatic = arg == "1",
            "update-check" => {
                m.update.check = updates::Check::Checking;
                Self::later(1200, |m| {
                    m.update.check = match m.update.banner {
                        updates::Banner::None => updates::Check::UpToDate,
                        updates::Banner::Failed(_) => updates::Check::Failed,
                        _ => updates::Check::Idle,
                    }
                });
            }
            "quit" => {
                let _ = slint::quit_event_loop();
            }
            // Opening files, logs and DBeaver: nothing on the sample path.
            _ => {}
        }
    }
}

/// The log is rotated when it reaches this size; one `.old` is kept (spec, "Files on disk").
const LOG_MAX: u64 = 1024 * 1024;

/// Appends a line to Khidmat's log file (`platform::dirs().log_file`, rotated at 1 MB); also to stderr in debug
/// builds.
pub fn log(text: &str) {
    #[cfg(debug_assertions)]
    eprintln!("{text}");
    let path = platform::dirs().log_file;
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(&path).is_ok_and(|m| m.len() >= LOG_MAX) {
        let _ = std::fs::rename(&path, path.with_extension("log.old"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{} {text}", khidmat_core::now_unix());
    }
}
