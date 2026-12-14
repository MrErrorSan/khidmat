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
    pub fn for_server(item: &Item, cfg: &Config) -> Conn {
        let mut c = Conn {
            engine: item.engine,
            host: "127.0.0.1".into(),
            port: item.port,
            user: item.user.clone(),
            password: item.password.clone(),
            database: item.database.clone(),
        };
        if let Some(s) = cfg.services.get(&item.id) {
            if let Some(u) = &s.user {
                c.user = u.clone();
            }
            if let Some(p) = &s.password {
                c.password = p.clone();
            }
        }
        c
    }

    /// ← `[services.<id>.databases.<db>]` override; for Redis `db` is the number.
    pub fn for_db(item: &Item, cfg: &Config, db: &str) -> Conn {
        let mut c = Conn::for_server(item, cfg);
        c.database = db.into();
        if let Some(l) = cfg.db_login(&item.id, db) {
            c.user = l.user.clone();
            c.password = l.password.clone();
        }
        c
    }

    /// `postgresql://u:p@h:port/db`, `mysql://u:p@h:port/db`, `redis://h:port/n`; userinfo percent-encoded.
    pub fn url(&self) -> String {
        let scheme = match self.engine {
            Engine::Postgres => "postgresql",
            Engine::Mysql => "mysql",
            Engine::Redis => {
                let n = if self.database.is_empty() { "0" } else { &self.database };
                return format!("redis://{}:{}/{}", self.host, self.port, encode(n));
            }
            Engine::None => return String::new(),
        };
        format!(
            "{scheme}://{}:{}@{}:{}/{}",
            encode(&self.user),
            encode(&self.password),
            self.host,
            self.port,
            encode(&self.database)
        )
    }

    /// `["-con", "driver=…|host=…|port=…|user=…|password=…|database=…|name=…|save=true|connect=true"]`;
    /// a `|` or `=` in a value → `Err(DBEAVER_BAD_CHAR)`.
    pub fn dbeaver_args(&self, driver: &str, name: &str) -> Result<Vec<String>, &'static str> {
        let port = self.port.to_string();
        let pairs = [
            ("driver", driver),
            ("host", self.host.as_str()),
            ("port", port.as_str()),
            ("user", self.user.as_str()),
            ("password", self.password.as_str()),
            ("database", self.database.as_str()),
            ("name", name),
        ];
        let mut con = String::new();
        for (k, v) in pairs {
            if v.contains(['|', '=']) {
                return Err(DBEAVER_BAD_CHAR);
            }
            con.push_str(k);
            con.push('=');
            con.push_str(v);
            con.push('|');
        }
        con.push_str("save=true|connect=true");
        Ok(vec!["-con".into(), con])
    }
}

/// RFC 3986 percent-encoding: everything but the unreserved set (`A–Z a–z 0–9 - . _ ~`), as UTF-8 bytes.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;
    use crate::config::Login;

    const CAT: &str = r#"
[[item]]
id = "postgresql"
name = "PostgreSQL 18"
kind = "service"
port = 5432
engine = "postgres"
user = "postgres"
password = "postgres"
database = "postgres"
[[item]]
id = "mysql"
name = "MySQL 8.4"
kind = "service"
port = 3306
engine = "mysql"
user = "root"
password = "root"
[[item]]
id = "memurai"
name = "Memurai"
kind = "service"
port = 6379
engine = "redis"
"#;

    fn item(id: &str) -> Item {
        Catalog::parse(CAT).unwrap().get(id).unwrap().clone()
    }

    fn login(u: &str, p: &str) -> Login {
        Login {
            user: u.into(),
            password: p.into(),
        }
    }

    #[test]
    fn postgres_url_uses_catalog_defaults_as_a7_shows() {
        let c = Conn::for_server(&item("postgresql"), &Config::default());
        assert_eq!(c.url(), "postgresql://postgres:postgres@127.0.0.1:5432/postgres");
    }

    #[test]
    fn mysql_url_names_the_database_row() {
        let c = Conn::for_db(&item("mysql"), &Config::default(), "shop");
        assert_eq!(c.url(), "mysql://root:root@127.0.0.1:3306/shop");
    }

    #[test]
    fn redis_url_has_no_userinfo_and_the_db_number() {
        let it = item("memurai");
        assert_eq!(
            Conn::for_db(&it, &Config::default(), "3").url(),
            "redis://127.0.0.1:6379/3"
        );
        assert_eq!(
            Conn::for_server(&it, &Config::default()).url(),
            "redis://127.0.0.1:6379/0"
        );
    }

    #[test]
    fn server_override_beats_catalog_and_db_login_beats_both_a16() {
        let it = item("postgresql");
        let mut cfg = Config::default();
        cfg.set_login("postgresql", None, login("admin", "pw"));
        assert_eq!(
            Conn::for_server(&it, &cfg).url(),
            "postgresql://admin:pw@127.0.0.1:5432/postgres"
        );
        assert_eq!(
            Conn::for_db(&it, &cfg, "other").url(),
            "postgresql://admin:pw@127.0.0.1:5432/other"
        );
        cfg.set_login("postgresql", Some("dipgos_dev"), login("dipgos", "dipgos"));
        assert_eq!(
            Conn::for_db(&it, &cfg, "dipgos_dev").url(),
            "postgresql://dipgos:dipgos@127.0.0.1:5432/dipgos_dev"
        );
        // Another database still uses the server login.
        assert_eq!(Conn::for_db(&it, &cfg, "other").user, "admin");
    }

    #[test]
    fn at_and_colon_in_a_password_are_percent_encoded_or_the_url_breaks() {
        let it = item("postgresql");
        let mut cfg = Config::default();
        cfg.set_login("postgresql", Some("db"), login("us:er", "p@ss:w/rd é"));
        assert_eq!(
            Conn::for_db(&it, &cfg, "db").url(),
            "postgresql://us%3Aer:p%40ss%3Aw%2Frd%20%C3%A9@127.0.0.1:5432/db"
        );
    }

    #[test]
    fn dbeaver_args_are_exactly_the_con_string() {
        let c = Conn::for_db(&item("postgresql"), &Config::default(), "dipgos_dev");
        assert_eq!(
            c.dbeaver_args("postgresql", "dipgos_dev").unwrap(),
            vec![
                "-con".to_string(),
                "driver=postgresql|host=127.0.0.1|port=5432|user=postgres|password=postgres|database=dipgos_dev|name=dipgos_dev|save=true|connect=true".to_string()
            ]
        );
    }

    #[test]
    fn dbeaver_args_keep_values_with_spaces() {
        let mut cfg = Config::default();
        cfg.set_login("mysql", Some("my db"), login("a user", "a pass"));
        let c = Conn::for_db(&item("mysql"), &cfg, "my db");
        let args = c.dbeaver_args("mysql8", "MySQL 8.4 my db").unwrap();
        assert_eq!(
            args[1],
            "driver=mysql8|host=127.0.0.1|port=3306|user=a user|password=a pass|database=my db|name=MySQL 8.4 my db|save=true|connect=true"
        );
    }

    #[test]
    fn dbeaver_refuses_pipe_or_equals_with_the_plan_error() {
        let it = item("postgresql");
        for bad in ["a|b", "a=b"] {
            let mut cfg = Config::default();
            cfg.set_login("postgresql", Some("db"), login("u", bad));
            assert_eq!(
                Conn::for_db(&it, &cfg, "db").dbeaver_args("postgresql", "n"),
                Err(DBEAVER_BAD_CHAR)
            );
            cfg.set_login("postgresql", Some("db"), login(bad, "p"));
            assert_eq!(
                Conn::for_db(&it, &cfg, "db").dbeaver_args("postgresql", "n"),
                Err(DBEAVER_BAD_CHAR)
            );
        }
        let c = Conn::for_server(&it, &Config::default());
        assert_eq!(c.dbeaver_args("postgresql", "x=y"), Err(DBEAVER_BAD_CHAR));
    }
}
