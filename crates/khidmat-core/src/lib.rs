//! Khidmat's shared types and pure logic: the catalog, connections, config and state files, service states, helper
//! jobs and database reads. No OS code (D19): the app's `platform/` does that, and this crate's tests run on Linux.

pub mod catalog;
pub mod config;
pub mod conn;
pub mod dbs;
pub mod job;
pub mod sddl;
pub mod svc;

use std::io;
use std::path::Path;

/// Writes `bytes` to a sibling temp file, then renames it over `path`, so a crash never leaves half a file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// Seconds since the Unix epoch.
pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
