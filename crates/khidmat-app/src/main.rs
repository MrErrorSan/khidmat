#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Khidmat: a tray app that installs, starts and stops local dev services.
//!
//! SKELETON: the shell-ui task writes the real entry point (flags, single instance, `--ui-state`, event loop) and
//! the helper task the `--elevated <job.toml>` branch.
slint::include_modules!();

mod platform;

fn main() -> Result<(), slint::PlatformError> {
    let _ = khidmat_core::catalog::Catalog::shipped();
    let _ = platform::dirs();
    MainWindow::new()?.run()
}
