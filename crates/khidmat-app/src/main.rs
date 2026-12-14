#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Khidmat: a tray app that installs, starts and stops local dev services.
//!
//! Flags: `--elevated <job.toml>` runs one helper job as admin and exits (no window); `--tray` starts without the
//! window (Start with Windows); `--ui-state <name>` starts in a UI-SPEC state with sample data
//! (`view::UiState::NAMES`; for the UI audit, in every build); `--dark` / `--light` force a theme; `--screen-at X,Y`
//! opens on the screen holding that point (physical pixels; for testing on a second screen).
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

    // ---- HOOK: the elevated helper (wave 3, `helper.rs`). First, before any Slint: it never opens a window. ----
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
    select_backend(scheme)?;

    // The real app: the controller probes the services and tools first, so the window opens on real rows.
    let ctl = ui_state.is_none().then(controller::Controller::new);
    let model = match &ctl {
        Some(ctl) => ctl.initial_model(),
        None => view::sample(state),
    };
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
    }
    app.start_tray();
    if has("--tray") {
        platform::efficiency::set_window_visible(false);
    } else {
        app.show_main();
    }
    drop(app);

    slint::run_event_loop_until_quit()?;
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
