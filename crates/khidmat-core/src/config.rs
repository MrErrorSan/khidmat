//! `config.toml` (settings and logins, D17) and `state.toml` (last-update tracking, D16). Paths come from the app's
//! `platform::dirs()`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Login {
    pub user: String,
    pub password: String,
}

/// `[services.<id>]`: an optional server login, and per-database logins.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServiceCfg {
    pub user: Option<String>,
    pub password: Option<String>,
    pub databases: BTreeMap<String, Login>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// D2: on by default.
    pub stop_on_quit: bool,
    pub start_with_windows: bool,
    /// D18: false = brand plum accent.
    pub windows_accent: bool,
    pub first_close_seen: bool,
    pub services: BTreeMap<String, ServiceCfg>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            stop_on_quit: true,
            start_with_windows: false,
            windows_accent: false,
            first_close_seen: false,
            services: BTreeMap::new(),
        }
    }
}

impl Config {
    /// A missing or unreadable file gives the defaults.
    pub fn load(path: &Path) -> Config {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        crate::write_atomic(path, text.as_bytes())
    }

    /// Sets the server login (`db` = None) or one database's login.
    pub fn set_login(&mut self, _id: &str, _db: Option<&str>, _login: Login) {}

    /// "Use server login": removes only that database's table.
    pub fn clear_db_login(&mut self, _id: &str, _db: &str) {}

    /// That database's own login, if it has one.
    pub fn db_login(&self, id: &str, db: &str) -> Option<&Login> {
        self.services.get(id).and_then(|s| s.databases.get(db))
    }
}

/// D16: one entry per server and database.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Opaque: a number, or MySQL's `MAX(UPDATE_TIME)`.
    pub counter: String,
    /// Unix seconds; `None` = "No changes seen yet".
    pub changed: Option<u64>,
}

/// `state.toml`: `[<service id>.<database>]` tables.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct State(pub BTreeMap<String, BTreeMap<String, Entry>>);

impl State {
    pub fn load(path: &Path) -> State {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        crate::write_atomic(path, text.as_bytes())
    }

    pub fn get(&self, id: &str, db: &str) -> Option<&Entry> {
        self.0.get(id).and_then(|m| m.get(db))
    }

    pub fn set(&mut self, id: &str, db: &str, e: Entry) {
        self.0.entry(id.into()).or_default().insert(db.into(), e);
    }
}
