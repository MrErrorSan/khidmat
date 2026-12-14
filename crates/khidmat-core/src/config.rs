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
    pub fn set_login(&mut self, id: &str, db: Option<&str>, login: Login) {
        let s = self.services.entry(id.into()).or_default();
        match db {
            None => {
                s.user = Some(login.user);
                s.password = Some(login.password);
            }
            Some(db) => {
                s.databases.insert(db.into(), login);
            }
        }
    }

    /// "Use server login": removes only that database's table.
    pub fn clear_db_login(&mut self, id: &str, db: &str) {
        if let Some(s) = self.services.get_mut(id) {
            s.databases.remove(db);
        }
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("khidmat-core-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("file.toml")
    }

    fn login(u: &str, p: &str) -> Login {
        Login {
            user: u.into(),
            password: p.into(),
        }
    }

    #[test]
    fn a_missing_config_gives_the_defaults_with_stop_on_quit_on() {
        let c = Config::load(&tmp("missing"));
        assert_eq!(c, Config::default());
        assert!(c.stop_on_quit && !c.start_with_windows && !c.windows_accent);
    }

    #[test]
    fn config_round_trip_keeps_server_and_per_db_logins_a17() {
        let path = tmp("config");
        let mut c = Config {
            stop_on_quit: false,
            ..Config::default()
        };
        c.set_login("postgresql", None, login("postgres", "pg pass"));
        c.set_login("postgresql", Some("dipgos_dev"), login("dipgos", "dip@gos"));
        c.set_login("mysql", Some("shop"), login("shop", "shop"));
        c.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[services.postgresql.databases.dipgos_dev]"), "{text}");
        let back = Config::load(&path);
        assert_eq!(back, c);
        assert_eq!(
            back.db_login("postgresql", "dipgos_dev"),
            Some(&login("dipgos", "dip@gos"))
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_plans_config_example_loads() {
        let c: Config = toml::from_str(
            "stop_on_quit = true\nstart_with_windows = false\nwindows_accent = false\nfirst_close_seen = false\n\
             [services.postgresql]\nuser = \"postgres\"\npassword = \"postgres\"\n\
             [services.postgresql.databases.dipgos_dev]\nuser = \"dipgos\"\npassword = \"dipgos\"\n",
        )
        .unwrap();
        assert_eq!(c.services["postgresql"].user.as_deref(), Some("postgres"));
        assert_eq!(c.db_login("postgresql", "dipgos_dev"), Some(&login("dipgos", "dipgos")));
    }

    #[test]
    fn clear_removes_only_that_databases_login() {
        let mut c = Config::default();
        c.set_login("postgresql", None, login("admin", "pw"));
        c.set_login("postgresql", Some("a"), login("a", "a"));
        c.set_login("postgresql", Some("b"), login("b", "b"));
        c.set_login("mysql", Some("a"), login("m", "m"));
        c.clear_db_login("postgresql", "a");
        assert_eq!(c.db_login("postgresql", "a"), None);
        assert_eq!(c.db_login("postgresql", "b"), Some(&login("b", "b")));
        assert_eq!(c.db_login("mysql", "a"), Some(&login("m", "m")));
        assert_eq!(c.services["postgresql"].user.as_deref(), Some("admin"));
        // Clearing what isn't there changes nothing.
        let before = c.clone();
        c.clear_db_login("redis", "x");
        c.clear_db_login("postgresql", "zzz");
        assert_eq!(c, before);
    }

    #[test]
    fn state_round_trip_keeps_counters_and_change_times_a18() {
        let path = tmp("state");
        let mut s = State::default();
        s.set(
            "postgresql",
            "dipgos_dev",
            Entry {
                counter: "184467".into(),
                changed: Some(1_765_701_234),
            },
        );
        s.set(
            "postgresql",
            "fresh",
            Entry {
                counter: "1".into(),
                changed: None,
            },
        );
        s.set(
            "mysql",
            "shop",
            Entry {
                counter: "1765700000".into(),
                changed: Some(1_765_700_000),
            },
        );
        s.save(&path).unwrap();
        let back = State::load(&path);
        assert_eq!(back, s);
        assert_eq!(back.get("postgresql", "fresh").unwrap().changed, None);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_plans_state_example_loads() {
        let s: State = toml::from_str("[postgresql.dipgos_dev]\ncounter = \"184467\"\nchanged = 1765701234\n").unwrap();
        assert_eq!(s.get("postgresql", "dipgos_dev").unwrap().changed, Some(1_765_701_234));
    }
}
