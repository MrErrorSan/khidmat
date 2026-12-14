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
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_suffix('\r').unwrap_or(line);
    let parsed = match line.split_once('\t') {
        Some(("step", key)) => step_of(key).map(Line::Step),
        Some(("log", text)) => Some(Line::Log(text.to_string())),
        Some(("error", rest)) => rest
            .split_once('\t')
            .and_then(|(k, text)| error_of(k).map(|k| Line::Error(k, text.to_string()))),
        _ => None,
    };
    parsed.unwrap_or_else(|| Line::Log(line.to_string()))
}

/// The line the helper writes for `l` (no trailing newline). Tabs and line breaks in text become spaces, so one
/// message stays one line.
pub fn format_line(l: &Line) -> String {
    let clean = |t: &str| t.replace(['\t', '\r', '\n'], " ");
    match l {
        Line::Step(s) => format!("step\t{}", step_key(*s)),
        Line::Log(t) => format!("log\t{}", clean(t)),
        Line::Error(k, t) => format!("error\t{}\t{}", error_key(*k), clean(t)),
    }
}

const STEPS: [(Step, &str); 6] = [
    (Step::Buildtools, "buildtools"),
    (Step::Install, "install"),
    (Step::Setup, "setup"),
    (Step::Pgvector, "pgvector"),
    (Step::Uninstall, "uninstall"),
    (Step::Done, "done"),
];

const ERRORS: [(ErrorKey, &str); 2] = [
    (ErrorKey::WingetMissing, "winget-missing"),
    (ErrorKey::Failed, "failed"),
];

fn step_of(key: &str) -> Option<Step> {
    STEPS.iter().find(|(_, k)| *k == key).map(|(s, _)| *s)
}

fn step_key(s: Step) -> &'static str {
    STEPS.iter().find(|(x, _)| *x == s).map_or("", |(_, k)| k)
}

fn error_of(key: &str) -> Option<ErrorKey> {
    ERRORS.iter().find(|(_, k)| *k == key).map(|(e, _)| *e)
}

fn error_key(e: ErrorKey) -> &'static str {
    ERRORS.iter().find(|(x, _)| *x == e).map_or("", |(_, k)| k)
}

/// `elevate` returns this when the user declined the UAC prompt (`ERROR_CANCELLED`).
pub const UAC_DECLINED: i32 = 1223;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_key_parses() {
        assert_eq!(parse_line("step\tbuildtools"), Line::Step(Step::Buildtools));
        assert_eq!(parse_line("step\tinstall"), Line::Step(Step::Install));
        assert_eq!(parse_line("step\tsetup"), Line::Step(Step::Setup));
        assert_eq!(parse_line("step\tpgvector"), Line::Step(Step::Pgvector));
        assert_eq!(parse_line("step\tuninstall"), Line::Step(Step::Uninstall));
        assert_eq!(parse_line("step\tdone"), Line::Step(Step::Done));
    }

    #[test]
    fn log_and_error_lines_parse_with_their_text() {
        assert_eq!(
            parse_line("log\tFound PHP [PHP.PHP.NTS.8.4]"),
            Line::Log("Found PHP [PHP.PHP.NTS.8.4]".into())
        );
        assert_eq!(parse_line("log\t"), Line::Log(String::new()));
        assert_eq!(
            parse_line("error\twinget-missing\twinget isn't installed"),
            Line::Error(ErrorKey::WingetMissing, "winget isn't installed".into())
        );
        assert_eq!(
            parse_line("error\tfailed\texit code 1603\twith a tab"),
            Line::Error(ErrorKey::Failed, "exit code 1603\twith a tab".into())
        );
    }

    #[test]
    fn crlf_from_a_windows_writer_is_trimmed() {
        assert_eq!(parse_line("step\tdone\r"), Line::Step(Step::Done));
        assert_eq!(parse_line("step\tdone\r\n"), Line::Step(Step::Done));
        assert_eq!(parse_line("log\tx\r"), Line::Log("x".into()));
    }

    #[test]
    fn unknown_or_malformed_lines_are_logged_whole_not_dropped() {
        for l in [
            "",
            "hello",
            "step\tnope",
            "step",
            "step done",
            "error\tfailed",
            "error\tbogus\ttext",
            "warn\tx",
        ] {
            assert_eq!(parse_line(l), Line::Log(l.to_string()), "{l:?}");
        }
    }

    #[test]
    fn format_then_parse_round_trips() {
        let lines = [
            Line::Step(Step::Buildtools),
            Line::Step(Step::Install),
            Line::Step(Step::Setup),
            Line::Step(Step::Pgvector),
            Line::Step(Step::Uninstall),
            Line::Step(Step::Done),
            Line::Log("Successfully installed".into()),
            Line::Error(ErrorKey::WingetMissing, "no winget".into()),
            Line::Error(ErrorKey::Failed, "exit 1".into()),
        ];
        for l in lines {
            assert_eq!(parse_line(&format_line(&l)), l);
        }
        assert_eq!(format_line(&Line::Step(Step::Done)), "step\tdone");
        assert_eq!(format_line(&Line::Log("a\r\nb".into())), "log\ta  b");
    }

    #[test]
    fn job_file_round_trips() {
        let dir = std::env::temp_dir().join(format!("khidmat-core-test-{}-job", std::process::id()));
        let path = dir.join("1-php.toml");
        let job = Job {
            action: Action::Install,
            id: "php".into(),
            user_sid: "S-1-5-21-1-2-3-1001".into(),
            progress: r"C:\Users\u\AppData\Local\Khidmat\jobs\1-php.log".into(),
        };
        job.save(&path).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("action = \"install\""));
        assert_eq!(Job::load(&path).unwrap(), job);
        let _ = std::fs::remove_dir_all(dir);
    }
}
