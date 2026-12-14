//! D12: one connection type. URL, DBeaver arguments and database reads use only `Conn`.

use crate::catalog::{Engine, Item};
use crate::config::Config;

/// UI-SPEC-free error text for a `-con` value DBeaver can't take (plan, "Connection").
pub const DBEAVER_BAD_CHAR: &str = "That login has a | or = in it, which DBeaver can't take.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conn {
    pub engine: Engine,
    /// Always "127.0.0.1" (D3).
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub database: String,
}

impl Conn {
    /// Catalog defaults ← `[services.<id>]` override.
    pub fn for_server(item: &Item, _cfg: &Config) -> Conn {
        Conn {
            engine: item.engine,
            host: "127.0.0.1".into(),
            port: item.port,
            user: item.user.clone(),
            password: item.password.clone(),
            database: item.database.clone(),
        }
    }

    /// ← `[services.<id>.databases.<db>]` override; for Redis `db` is the number.
    pub fn for_db(item: &Item, cfg: &Config, db: &str) -> Conn {
        let mut c = Conn::for_server(item, cfg);
        c.database = db.into();
        c
    }

    /// `postgresql://u:p@h:port/db`, `mysql://u:p@h:port/db`, `redis://h:port/n`; userinfo percent-encoded.
    pub fn url(&self) -> String {
        String::new()
    }

    /// `["-con", "driver=…|host=…|port=…|user=…|password=…|database=…|name=…|save=true|connect=true"]`;
    /// a `|` or `=` in a value → `Err(DBEAVER_BAD_CHAR)`.
    pub fn dbeaver_args(&self, _driver: &str, _name: &str) -> Result<Vec<String>, &'static str> {
        Ok(Vec::new())
    }
}
