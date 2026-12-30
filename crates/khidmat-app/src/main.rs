#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Khidmat: a tray app that installs, starts and stops local dev services.
//!
//! Flags: `--elevated <job.toml>` runs one helper job as admin and exits (no window); `--tray` starts without the
//! window (Start with Windows); `--ui-state <name>` starts in a UI-SPEC state with sample data
//! (`view::UiState::NAMES`; for the UI audit, in every build); `--dark` / `--light` force a theme; `--screen-at X,Y`
//! opens on the screen holding that point (physical pixels; for testing on a second screen). The setup adds `--updated`
//! or `--update-failed` when it starts Khidmat after an update (`crates/updater` reads them).
slint::include_modules!();

mod app;
mod controller;
mod helper;
mod platform;
mod tray;
mod view;

use slint::winit_030::winit::window::{Theme, WindowAttributes};

fn main() -> Result<(), slint::PlatformError> {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // The elevated helper (`helper.rs`). First, before any Slint: it never opens a window.
    if let Some(i) = args.iter().position(|a| a == "--elevated") {
        let code = match args.get(i + 1) {
            Some(job) => helper::run(std::path::Path::new(job)),
            None => 2,
        };
        std::process::exit(code);
    }

    let has = |f: &str| args.iter().any(|a| a == f);
    let scheme = if has("--dark") {
        1
    } else if has("--light") {
        2
    } else {
        0
    };
    let ui_state = args
        .iter()
        .position(|a| a == "--ui-state")
        .and_then(|i| args.get(i + 1));
    let state = match ui_state {
        Some(name) => match view::UiState::from_name(name) {
            Some(s) => s,
            None => {
                app::log(&format!("--ui-state: one of {}", view::UiState::NAMES.join(", ")));
                std::process::exit(2);
            }
        },
        None => view::UiState::Off,
    };

    platform::dpi_aware();
    let screen_at = args
        .iter()
        .position(|a| a == "--screen-at")
        .and_then(|i| args.get(i + 1));
    if let Some((x, y)) = screen_at.and_then(|s| s.split_once(',')) {
        if let (Ok(x), Ok(y)) = (x.trim().parse(), y.trim().parse()) {
            let _ = platform::SCREEN_AT.set((x, y));
        }
    }
    // `--ui-state` is a preview harness: it never joins the single instance, so it runs next to a real Khidmat.
    let listener = if ui_state.is_some() {
        None
    } else {
        match platform::instance::start(&args) {
            platform::instance::Start::Forwarded => return Ok(()),
            platform::instance::Start::Primary(l) => Some(l),
        }
    };
    // The preview harness never updates. For the real app the setup may be about to replace this copy: it starts the new
    // one, so exit.
    let updates = if ui_state.is_some() {
        None
    } else {
        match platform::updates::start(!has("--tray")) {
            Some(started) => Some(started),
            None => return Ok(()),
        }
    };
    let open_window = updates.as_ref().map_or(!has("--tray"), |u| u.open_window);
    select_backend(scheme)?;

    // The real app: the controller probes the services and tools first, so the window opens on real rows.
    let ctl = ui_state.is_none().then(controller::Controller::new);
    let mut model = match &ctl {
        Some(ctl) => ctl.initial_model(),
        None => view::sample(state),
    };
    if let Some(updates) = &updates {
        model.update = updates.view().clone();
    }
    let app = app::App::new(model, scheme, ui_state.is_some());
    app::install(app.clone());
    if let Some(ctl) = ctl {
        app.set_controller(ctl.clone());
        ctl.start(&app);
    }
    if let Some(listener) = listener {
        listener.listen(|_args| {
            let _ = slint::invoke_from_event_loop(|| app::with(|a| a.show_main()));
        });
        platform::events::on_close_request(|| {
            let _ = slint::quit_event_loop();
        });
    }
    app.start_tray();
    if open_window {
        app.show_main();
    } else {
        platform::efficiency::set_window_visible(false);
    }
    // This tells the setup that this version works, and the old one is deleted. Not at once: a timer without a delay
    // fires before Slint makes the windows.
    let waiting = std::rc::Rc::new(std::cell::RefCell::new(updates));
    if waiting.borrow().is_some() {
        let updates = waiting.clone();
        slint::Timer::single_shot(std::time::Duration::from_secs(2), move || {
            let Some(updates) = updates.take() else { return };
            let updater = updates.run(|news| {
                let _ = slint::invoke_from_event_loop(move || app::with(|a| a.update_changed(news)));
            });
            app::with(|a| a.set_updater(updater));
        });
    }
    drop(app);

    slint::run_event_loop_until_quit()?;
    // Shown until now, so it works: someone who quits within those 2 seconds must not get the old version back. The setup
    // looks every 100 ms.
    if let Some(updates) = waiting.take() {
        updates.run(|_| ());
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    app::uninstall();
    Ok(())
}

/// The forced theme (developer flags) for the window.
fn select_backend(scheme: i32) -> Result<(), slint::PlatformError> {
    let theme = match scheme {
        1 => Some(Theme::Dark),
        2 => Some(Theme::Light),
        _ => None,
    };
    slint::BackendSelector::new()
        .with_winit_window_attributes_hook(move |attrs: WindowAttributes| {
            if theme.is_some() {
                attrs.with_theme(theme)
            } else {
                attrs
            }
        })
        .select()
}
