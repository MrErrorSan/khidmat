//! One copy per user (A10): the first launch owns a lock and listens; a later one forwards its arguments and exits.
//! thinkvision-control's `instance.rs` (Windows mutex + pipe, Linux `flock` + socket).
//!
//! SKELETON: stub; the `platform` task copies thinkvision-control's.

pub enum Start {
    /// Another copy is running and was asked to show its window.
    Forwarded,
    Primary(Listener),
}

pub struct Listener;

impl Listener {
    /// Calls `on_args` (on a background thread) each time a later launch forwards its arguments.
    pub fn listen(self, _on_args: impl Fn(Vec<String>) + Send + 'static) {}
}

pub fn start(_args: &[String]) -> Start {
    Start::Primary(Listener)
}
