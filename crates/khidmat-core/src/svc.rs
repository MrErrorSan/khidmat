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
    pub fn from_scm(_n: u32) -> SvcState {
        SvcState::Stopped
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

#[derive(Clone, Debug, PartialEq, Eq)]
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
    pub fn from_code(_code: i32) -> SvcError {
        SvcError::Unsupported
    }

    /// UI-SPEC's error line for a row.
    pub fn line(&self) -> String {
        String::new()
    }
}

/// UI-SPEC Stop all: Running and Starting… rows, not Stopping…, Stopped or Error.
pub fn stop_all_targets(_rows: &[(String, Shown)]) -> Vec<String> {
    Vec::new()
}
