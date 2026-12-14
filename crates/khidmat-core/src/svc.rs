//! Service states and errors, as the platform layer reports them and UI-SPEC words them.

/// The SCM's seven states (`SERVICE_STOPPED` = 1 … `SERVICE_PAUSED` = 7); systemd maps onto them in v0.2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SvcState {
    Stopped,
    StartPending,
    StopPending,
    Running,
    ContinuePending,
    PausePending,
    Paused,
}

impl SvcState {
    /// From `SERVICE_STATUS.dwCurrentState`; an unknown number reads as Stopped.
    pub fn from_scm(n: u32) -> SvcState {
        match n {
            2 => SvcState::StartPending,
            3 => SvcState::StopPending,
            4 => SvcState::Running,
            5 => SvcState::ContinuePending,
            6 => SvcState::PausePending,
            7 => SvcState::Paused,
            _ => SvcState::Stopped,
        }
    }
}

/// What a row shows (UI-SPEC, Services: status dot + word).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Running,
    Stopped,
    Starting,
    Stopping,
    Error,
}

/// The row's word for an SCM state: pending states read as Starting… / Stopping…, Paused as Stopped.
pub fn shown(state: SvcState) -> Shown {
    match state {
        SvcState::Running => Shown::Running,
        SvcState::StartPending | SvcState::ContinuePending => Shown::Starting,
        SvcState::StopPending | SvcState::PausePending => Shown::Stopping,
        SvcState::Stopped | SvcState::Paused => Shown::Stopped,
    }
}

/// What `platform::svc_query` returns for an installed service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SvcInfo {
    pub state: SvcState,
    /// Opened as the user with start and stop rights (D5's ACE is there).
    pub controllable: bool,
    /// Start type is Manual (demand start).
    pub manual: bool,
    /// The service's process id while it runs (port-taken check).
    pub pid: Option<u32>,
}

impl SvcInfo {
    /// D9: shows Set up when the user can't control it or it isn't Manual.
    pub fn needs_setup(&self) -> bool {
        !self.controllable || !self.manual
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SvcError {
    /// The service doesn't exist (`ERROR_SERVICE_DOES_NOT_EXIST`, 1060).
    NotInstalled,
    /// `ERROR_ACCESS_DENIED` (5): not set up for this user.
    AccessDenied,
    /// It didn't reach the wanted state in 30 s.
    Timeout,
    /// Something else on its port (found by the controller's port check).
    PortTaken(u16),
    /// Any other OS error code.
    Os(i32),
    /// No implementation on this OS yet (D19 stubs).
    Unsupported,
}

impl SvcError {
    /// A Win32 error code → the error.
    pub fn from_code(code: i32) -> SvcError {
        match code {
            1060 => SvcError::NotInstalled,
            5 => SvcError::AccessDenied,
            // ERROR_SERVICE_REQUEST_TIMEOUT
            1053 => SvcError::Timeout,
            c => SvcError::Os(c),
        }
    }

    /// UI-SPEC's error line for a row.
    pub fn line(&self) -> String {
        match self {
            SvcError::PortTaken(p) => format!("Port {p} is in use by another program."),
            SvcError::Timeout => "It didn't start in time.".into(),
            SvcError::AccessDenied => "Khidmat can't control this service yet. Use Set up.".into(),
            _ => "It stopped with an error.".into(),
        }
    }
}

/// UI-SPEC Stop all: Running and Starting… rows, not Stopping…, Stopped or Error.
pub fn stop_all_targets(rows: &[(String, Shown)]) -> Vec<String> {
    rows.iter()
        .filter(|(_, s)| matches!(s, Shown::Running | Shown::Starting))
        .map(|(id, _)| id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seven_scm_states_map_in_order_and_unknown_is_stopped() {
        let want = [
            SvcState::Stopped,
            SvcState::StartPending,
            SvcState::StopPending,
            SvcState::Running,
            SvcState::ContinuePending,
            SvcState::PausePending,
            SvcState::Paused,
        ];
        for (n, s) in (1..=7).zip(want) {
            assert_eq!(SvcState::from_scm(n), s, "{n}");
        }
        assert_eq!(SvcState::from_scm(0), SvcState::Stopped);
        assert_eq!(SvcState::from_scm(99), SvcState::Stopped);
    }

    #[test]
    fn rows_show_pending_states_as_starting_or_stopping() {
        assert_eq!(shown(SvcState::Running), Shown::Running);
        assert_eq!(shown(SvcState::StartPending), Shown::Starting);
        assert_eq!(shown(SvcState::ContinuePending), Shown::Starting);
        assert_eq!(shown(SvcState::StopPending), Shown::Stopping);
        assert_eq!(shown(SvcState::PausePending), Shown::Stopping);
        assert_eq!(shown(SvcState::Paused), Shown::Stopped);
        assert_eq!(shown(SvcState::Stopped), Shown::Stopped);
    }

    #[test]
    fn win32_codes_map_to_errors() {
        assert_eq!(SvcError::from_code(1060), SvcError::NotInstalled);
        assert_eq!(SvcError::from_code(5), SvcError::AccessDenied);
        assert_eq!(SvcError::from_code(1053), SvcError::Timeout);
        assert_eq!(SvcError::from_code(1056), SvcError::Os(1056));
    }

    #[test]
    fn error_lines_are_ui_spec_word_for_word() {
        assert_eq!(
            SvcError::PortTaken(5432).line(),
            "Port 5432 is in use by another program."
        );
        assert_eq!(SvcError::Timeout.line(), "It didn't start in time.");
        assert_eq!(
            SvcError::AccessDenied.line(),
            "Khidmat can't control this service yet. Use Set up."
        );
        for e in [SvcError::Os(1056), SvcError::NotInstalled, SvcError::Unsupported] {
            assert_eq!(e.line(), "It stopped with an error.");
        }
        assert_eq!(
            SvcError::from_code(5).line(),
            "Khidmat can't control this service yet. Use Set up."
        );
    }

    #[test]
    fn stop_all_takes_running_and_starting_only_in_order() {
        let rows: Vec<(String, Shown)> = [
            ("a", Shown::Stopped),
            ("b", Shown::Running),
            ("c", Shown::Stopping),
            ("d", Shown::Starting),
            ("e", Shown::Error),
            ("f", Shown::Running),
        ]
        .iter()
        .map(|(i, s)| (i.to_string(), *s))
        .collect();
        assert_eq!(stop_all_targets(&rows), vec!["b", "d", "f"]);
        assert!(stop_all_targets(&rows[..1]).is_empty());
    }

    #[test]
    fn set_up_shows_unless_controllable_and_manual() {
        let i = |c, m| SvcInfo {
            state: SvcState::Stopped,
            controllable: c,
            manual: m,
            pid: None,
        };
        assert!(!i(true, true).needs_setup());
        assert!(i(false, true).needs_setup());
        assert!(i(true, false).needs_setup());
    }
}
