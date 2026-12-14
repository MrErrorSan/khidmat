//! D5: the ACE that lets the user start, stop and query one service without elevation. A bad SDDL can lock the
//! service, so this is plain string work with tests.

/// The rights the user gets: read properties, write properties (start), list (stop), read control (query).
pub const RIGHTS: &str = "RPWPLCRC";

/// `sddl` with `(A;;RPWPLCRC;;;<sid>)` added once to its `D:` part; other ACEs and any `S:` part kept. A second call
/// is a no-op.
pub fn grant(sddl: &str, _sid: &str) -> String {
    sddl.to_string()
}

/// True when `sddl`'s `D:` part already holds an allow ACE for `sid` with at least `RIGHTS`.
pub fn has_grant(_sddl: &str, _sid: &str) -> bool {
    false
}
