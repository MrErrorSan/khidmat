//! D15–D17: reading each server's databases through its own CLI client, the last-update tracker, and the size and
//! age text. The app runs the commands (`platform::run_hidden`); this file builds them and reads their output.

use crate::catalog::Engine;
use crate::config::Entry;
use crate::conn::Conn;

/// One database row's data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Db {
    pub name: String,
    /// PostgreSQL only.
    pub owner: Option<String>,
    /// Bytes (PostgreSQL, MySQL).
    pub size: Option<u64>,
    /// Redis key count.
    pub keys: Option<u64>,
    /// The tracker's counter (D16): PostgreSQL's write total, MySQL's row sum.
    pub counter: String,
    /// MySQL's own `UNIX_TIMESTAMP(MAX(UPDATE_TIME))`, used directly as "changed" when set.
    pub update_time: Option<u64>,
}

/// Why a read failed (plan, "Error mapping").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadError {
    LoginFailed,
    /// Can't connect: the server is stopped or unreachable.
    Unreachable,
    TimedOut,
    ClientMissing,
    /// Any other failure, with the client's first stderr line.
    Other(String),
}

/// A command to run: arguments for the engine's client and its environment (the password goes in the env).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// The list query for `conn`'s server (plan, "Database reads").
pub fn list_command(_conn: &Conn) -> Command {
    Command {
        args: Vec::new(),
        env: Vec::new(),
    }
}

/// The per-database login check (`SELECT 1` as that login on that database).
pub fn check_command(_conn: &Conn) -> Command {
    Command {
        args: Vec::new(),
        env: Vec::new(),
    }
}

/// The client's stdout → rows, system databases dropped (A15), sorted by name case-insensitively.
pub fn parse(_engine: Engine, _stdout: &str) -> Vec<Db> {
    Vec::new()
}

/// A failed run's stderr → the error.
pub fn classify(_stderr: &str) -> ReadError {
    ReadError::Other(String::new())
}

/// D16: same counter keeps `changed`; a new one sets `changed = now`; first sight stores the counter with no
/// `changed`. A MySQL `update_time` is used as `changed` directly.
pub fn track(prev: Option<&Entry>, _counter: &str, _update_time: Option<u64>, _now: u64) -> Entry {
    prev.cloned().unwrap_or_default()
}

/// UI-SPEC size: `{n} KB` / `{n} MB` / `{n.n} GB`, 1024-based, no decimals under GB.
pub fn size_text(_bytes: u64) -> String {
    String::new()
}

/// UI-SPEC last update: `Changed just now`, `Changed {n} min ago`, `Changed {n} h ago`, `Changed {n} d ago`,
/// `Changed {yyyy-mm-dd}` (≥ 30 d, in local time via `utc_offset_secs`), or `No changes seen yet`.
pub fn age_text(_changed: Option<u64>, _now: u64, _utc_offset_secs: i64) -> String {
    String::new()
}
