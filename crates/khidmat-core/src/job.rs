//! D6: the helper's job file and progress lines. The app writes the job, runs `khidmat --elevated <job.toml>`, and
//! tails the progress file; the helper appends `step\t<key>`, `log\t<text>` and `error\t<key>\t<text>` lines and
//! ends with `step\tdone` or an `error` line.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Install,
    Uninstall,
    Setup,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub action: Action,
    /// Catalog item id.
    pub id: String,
    /// The app's user, for the ACE (D5).
    pub user_sid: String,
    /// The progress file the helper appends to.
    pub progress: String,
}

impl Job {
    pub fn load(path: &Path) -> std::io::Result<Job> {
        let text = std::fs::read_to_string(path)?;
        toml::from_str(&text).map_err(std::io::Error::other)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        crate::write_atomic(path, text.as_bytes())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Buildtools,
    Install,
    Setup,
    Pgvector,
    /// Uninstalling (added 2026-12-14: UI-SPEC's `Uninstalling…` progress line needs a key).
    Uninstall,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKey {
    WingetMissing,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Step(Step),
    /// Raw output, shown only through Details. Also any line that isn't one of the others.
    Log(String),
    Error(ErrorKey, String),
}

/// One progress line → `Line`; unknown lines are `Log`.
pub fn parse_line(line: &str) -> Line {
    Line::Log(line.to_string())
}

/// The line the helper writes for `l` (no trailing newline).
pub fn format_line(_l: &Line) -> String {
    String::new()
}

/// `elevate` returns this when the user declined the UAC prompt (`ERROR_CANCELLED`).
pub const UAC_DECLINED: i32 = 1223;
