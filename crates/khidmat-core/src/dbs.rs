//! D15–D17: reading each server's databases through its own CLI client, the last-update tracker, and the size and
//! age text. The app runs the commands (`platform::run_hidden`); this file builds them and reads their output.

use crate::catalog::Engine;
use crate::config::Entry;
use crate::conn::Conn;

/// One database row's data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Db {
    pub name: String,
    /// PostgreSQL only.
    pub owner: Option<String>,
    /// Bytes (PostgreSQL, MySQL).
    pub size: Option<u64>,
    /// Redis key count.
    pub keys: Option<u64>,
    /// The tracker's counter (D16): PostgreSQL's write total, MySQL's row sum.
    pub counter: String,
    /// MySQL's own `UNIX_TIMESTAMP(MAX(UPDATE_TIME))`, used directly as "changed" when set.
    pub update_time: Option<u64>,
}

/// Why a read failed (plan, "Error mapping").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadError {
    LoginFailed,
    /// Can't connect: the server is stopped or unreachable.
    Unreachable,
    TimedOut,
    ClientMissing,
    /// Any other failure, with the client's first stderr line.
    Other(String),
}

/// A command to run: arguments for the engine's client and its environment (the password goes in the env).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// PostgreSQL's list query (plan, "Database reads"): name, owner, size, write counter; templates left out.
pub const PG_LIST: &str = "SELECT d.datname, pg_get_userbyid(d.datdba), pg_database_size(d.oid), \
s.tup_inserted+s.tup_updated+s.tup_deleted FROM pg_database d JOIN pg_stat_database s ON s.datid=d.oid \
WHERE NOT d.datistemplate ORDER BY 1";

/// MySQL's list query: name, size, `UNIX_TIMESTAMP(MAX(UPDATE_TIME))` or '', `TABLE_ROWS` sum; system schemas left
/// out. Every table is named with its schema, so no `--database` is needed. The `SET` first turns off MySQL's 24 h
/// cache of `information_schema.TABLES` statistics, which would hide a change for a day (A18); under `-B -N` it
/// prints nothing, so the output is the `SELECT`'s rows alone.
pub const MYSQL_LIST: &str = "SET SESSION information_schema_stats_expiry=0; SELECT s.SCHEMA_NAME, COALESCE(SUM(t.DATA_LENGTH+t.INDEX_LENGTH),0), \
COALESCE(UNIX_TIMESTAMP(MAX(t.UPDATE_TIME)),''), COALESCE(SUM(t.TABLE_ROWS),0) FROM information_schema.SCHEMATA s \
LEFT JOIN information_schema.TABLES t ON t.TABLE_SCHEMA=s.SCHEMA_NAME WHERE s.SCHEMA_NAME NOT IN \
('mysql','sys','information_schema','performance_schema') GROUP BY s.SCHEMA_NAME ORDER BY 1";

/// Hidden even if a query let them through (A15).
const PG_HIDDEN: [&str; 2] = ["template0", "template1"];
const MYSQL_HIDDEN: [&str; 4] = ["mysql", "sys", "information_schema", "performance_schema"];

fn s(v: &str) -> String {
    v.to_string()
}

fn pg_args(conn: &Conn, database: &str, query: &str) -> Command {
    Command {
        args: vec![
            s("-X"),
            s("-A"),
            s("-t"),
            s("-F"),
            s("\t"),
            s("-w"),
            s("-h"),
            conn.host.clone(),
            s("-p"),
            conn.port.to_string(),
            s("-U"),
            conn.user.clone(),
            s("-d"),
            database.to_string(),
            s("-c"),
            s(query),
        ],
        env: vec![
            (s("PGPASSWORD"), conn.password.clone()),
            (s("PGCLIENTENCODING"), s("UTF8")),
        ],
    }
}

fn mysql_args(conn: &Conn, query: &str) -> Command {
    Command {
        args: vec![
            s("-B"),
            s("-N"),
            s("--default-character-set=utf8mb4"),
            s("-h"),
            conn.host.clone(),
            s("-P"),
            conn.port.to_string(),
            s("-u"),
            conn.user.clone(),
            s("-e"),
            s(query),
        ],
        env: vec![(s("MYSQL_PWD"), conn.password.clone())],
    }
}

fn redis_args(conn: &Conn) -> Vec<String> {
    vec![s("-h"), conn.host.clone(), s("-p"), conn.port.to_string()]
}

/// The list query for `conn`'s server (plan, "Database reads").
pub fn list_command(conn: &Conn) -> Command {
    match conn.engine {
        Engine::Postgres => pg_args(conn, &conn.database, PG_LIST),
        Engine::Mysql => mysql_args(conn, MYSQL_LIST),
        Engine::Redis => {
            let mut args = redis_args(conn);
            args.extend([s("INFO"), s("keyspace")]);
            Command { args, env: Vec::new() }
        }
        Engine::None => Command {
            args: Vec::new(),
            env: Vec::new(),
        },
    }
}

/// The per-database login check (`SELECT 1` as that login on that database). Redis has no logins: a `PING`.
pub fn check_command(conn: &Conn) -> Command {
    match conn.engine {
        Engine::Postgres => pg_args(conn, &conn.database, "SELECT 1"),
        Engine::Mysql => {
            let mut c = mysql_args(conn, "SELECT 1");
            c.args.push(conn.database.clone());
            c
        }
        Engine::Redis => {
            let mut args = redis_args(conn);
            args.extend([s("-n"), conn.database.clone(), s("PING")]);
            Command { args, env: Vec::new() }
        }
        Engine::None => Command {
            args: Vec::new(),
            env: Vec::new(),
        },
    }
}

/// A number column: empty, `NULL` or unreadable → `None`; a decimal like `1765701234.000000` → its whole part.
fn num(v: &str) -> Option<u64> {
    let v = v.trim();
    let whole = v.split('.').next().unwrap_or("");
    whole.parse().ok()
}

/// The client's stdout → rows, system databases dropped (A15), sorted by name case-insensitively (Redis by number).
pub fn parse(engine: Engine, stdout: &str) -> Vec<Db> {
    let lines = stdout
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty());
    let mut out: Vec<Db> = match engine {
        Engine::Postgres => lines
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                let name = f[0].to_string();
                if name.is_empty() || PG_HIDDEN.contains(&name.as_str()) {
                    return None;
                }
                let col = |i: usize| f.get(i).copied().unwrap_or("");
                let owner = col(1);
                Some(Db {
                    name,
                    owner: (!owner.is_empty()).then(|| owner.to_string()),
                    size: num(col(2)),
                    keys: None,
                    counter: num(col(3)).map(|n| n.to_string()).unwrap_or_default(),
                    update_time: None,
                })
            })
            .collect(),
        Engine::Mysql => lines
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                let name = f[0].to_string();
                if name.is_empty() || MYSQL_HIDDEN.iter().any(|h| h.eq_ignore_ascii_case(&name)) {
                    return None;
                }
                let col = |i: usize| f.get(i).copied().unwrap_or("");
                Some(Db {
                    name,
                    owner: None,
                    size: num(col(1)),
                    keys: None,
                    counter: num(col(3)).map(|n| n.to_string()).unwrap_or_default(),
                    update_time: num(col(2)),
                })
            })
            .collect(),
        Engine::Redis => lines
            .filter_map(|l| {
                let (db, rest) = l.trim().split_once(':')?;
                let n: u32 = db.strip_prefix("db")?.parse().ok()?;
                let keys: u64 = rest
                    .split(',')
                    .find_map(|kv| kv.strip_prefix("keys="))?
                    .trim()
                    .parse()
                    .ok()?;
                (keys > 0).then(|| Db {
                    name: format!("db{n}"),
                    owner: None,
                    size: None,
                    keys: Some(keys),
                    counter: keys.to_string(),
                    update_time: None,
                })
            })
            .collect(),
        Engine::None => Vec::new(),
    };
    if engine == Engine::Redis {
        out.sort_by_key(|d| d.name[2..].parse::<u32>().unwrap_or(u32::MAX));
    } else {
        out.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name))
        });
    }
    out
}

/// A finished client run → `Ok` (exit 0) or the error: a missing exe is `ClientMissing`, a killed run `TimedOut`,
/// anything else `classify(stderr)`.
pub fn from_run(code: Option<i32>, timed_out: bool, missing: bool, stderr: &str) -> Result<(), ReadError> {
    if missing {
        Err(ReadError::ClientMissing)
    } else if timed_out {
        Err(ReadError::TimedOut)
    } else if code == Some(0) {
        Ok(())
    } else {
        Err(classify(stderr))
    }
}

/// A failed run's stderr → the error. Timeout and a missing client come from the run result (`from_run`). A sign-in
/// error (wrong password, or a login or database that does not exist) is `LoginFailed`.
pub fn classify(stderr: &str) -> ReadError {
    const LOGIN: [&str; 5] = [
        "password authentication failed",
        "Access denied",
        "Unknown database",
        "ERROR 1045 ",
        "ERROR 1049 ",
    ];
    const UNREACHABLE: [&str; 4] = [
        "could not connect",
        "Can't connect",
        "Connection refused",
        "Could not connect",
    ];
    let pg_missing =
        stderr.contains("does not exist") && (stderr.contains("role \"") || stderr.contains("database \""));
    if pg_missing || LOGIN.iter().any(|p| stderr.contains(p)) {
        return ReadError::LoginFailed;
    }
    if UNREACHABLE.iter().any(|p| stderr.contains(p)) {
        return ReadError::Unreachable;
    }
    let first = stderr.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    ReadError::Other(first.to_string())
}

/// D16: same counter keeps `changed`; a new one sets `changed = now`; first sight stores the counter with no
/// `changed`. A MySQL `update_time` is used as `changed` directly.
pub fn track(prev: Option<&Entry>, counter: &str, update_time: Option<u64>, now: u64) -> Entry {
    let changed = match (update_time, prev) {
        (Some(t), _) => Some(t),
        (None, None) => None,
        (None, Some(p)) if p.counter == counter => p.changed,
        (None, Some(_)) => Some(now),
    };
    Entry {
        counter: counter.to_string(),
        changed,
    }
}

/// UI-SPEC size: `{n} KB` / `{n} MB` / `{n.n} GB`, 1024-based, no decimals under GB.
pub fn size_text(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = KIB * 1024;
    const GIB: u64 = MIB * 1024;
    if bytes < MIB {
        format!("{} KB", bytes.div_ceil(KIB))
    } else if bytes < GIB {
        format!("{} MB", bytes / MIB)
    } else {
        format!("{:.1} GB", bytes as f64 / GIB as f64)
    }
}

/// UI-SPEC Redis row: `1 key` / `{n} keys`.
pub fn keys_text(n: u64) -> String {
    if n == 1 {
        "1 key".into()
    } else {
        format!("{n} keys")
    }
}

/// UI-SPEC last update: `Changed just now`, `Changed {n} min ago`, `Changed {n} h ago`, `Changed {n} d ago`,
/// `Changed {yyyy-mm-dd}` (≥ 30 d, in local time via `utc_offset_secs`), or `No changes seen yet`.
pub fn age_text(changed: Option<u64>, now: u64, utc_offset_secs: i64) -> String {
    let Some(t) = changed else {
        return "No changes seen yet".into();
    };
    let ago = now.saturating_sub(t);
    match ago {
        0..60 => "Changed just now".into(),
        60..3_600 => format!("Changed {} min ago", ago / 60),
        3_600..86_400 => format!("Changed {} h ago", ago / 3_600),
        86_400..2_592_000 => format!("Changed {} d ago", ago / 86_400),
        _ => {
            let (y, m, d) = civil(t as i64 + utc_offset_secs);
            format!("Changed {y:04}-{m:02}-{d:02}")
        }
    }
}

/// Unix seconds → (year, month, day), proleptic Gregorian (Howard Hinnant's `civil_from_days`).
fn civil(secs: i64) -> (i64, u32, u32) {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn(engine: Engine, port: u16, user: &str, password: &str, database: &str) -> Conn {
        Conn {
            engine,
            host: "127.0.0.1".into(),
            port,
            user: user.into(),
            password: password.into(),
            database: database.into(),
        }
    }

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn psql_list_command_is_unaligned_tuples_only_with_a_real_tab_and_env_password() {
        let c = list_command(&conn(Engine::Postgres, 5432, "postgres", "pw", "postgres"));
        assert_eq!(
            c.args,
            strs(&[
                "-X",
                "-A",
                "-t",
                "-F",
                "\t",
                "-w",
                "-h",
                "127.0.0.1",
                "-p",
                "5432",
                "-U",
                "postgres",
                "-d",
                "postgres",
                "-c",
                PG_LIST
            ])
        );
        assert_eq!(c.args[4].len(), 1);
        assert_eq!(
            c.env,
            vec![
                ("PGPASSWORD".to_string(), "pw".to_string()),
                ("PGCLIENTENCODING".to_string(), "UTF8".to_string())
            ]
        );
        assert!(
            !c.args.iter().any(|a| a == "pw"),
            "password must not be on the command line"
        );
    }

    #[test]
    fn mysql_list_command_is_batch_without_headers_and_env_password() {
        let c = list_command(&conn(Engine::Mysql, 3306, "root", "root", ""));
        assert_eq!(
            c.args,
            strs(&[
                "-B",
                "-N",
                "--default-character-set=utf8mb4",
                "-h",
                "127.0.0.1",
                "-P",
                "3306",
                "-u",
                "root",
                "-e",
                MYSQL_LIST
            ])
        );
        assert_eq!(c.env, vec![("MYSQL_PWD".to_string(), "root".to_string())]);
    }

    #[test]
    fn redis_list_command_reads_the_keyspace() {
        let c = list_command(&conn(Engine::Redis, 6379, "", "", "0"));
        assert_eq!(c.args, strs(&["-h", "127.0.0.1", "-p", "6379", "INFO", "keyspace"]));
        assert!(c.env.is_empty());
    }

    #[test]
    fn login_checks_select_1_as_that_login_on_that_database() {
        let pg = check_command(&conn(Engine::Postgres, 5432, "dipgos", "d", "dipgos_dev"));
        assert_eq!(
            pg.args,
            strs(&[
                "-X",
                "-A",
                "-t",
                "-F",
                "\t",
                "-w",
                "-h",
                "127.0.0.1",
                "-p",
                "5432",
                "-U",
                "dipgos",
                "-d",
                "dipgos_dev",
                "-c",
                "SELECT 1"
            ])
        );
        assert_eq!(
            pg.env,
            vec![
                ("PGPASSWORD".to_string(), "d".to_string()),
                ("PGCLIENTENCODING".to_string(), "UTF8".to_string())
            ]
        );
        let my = check_command(&conn(Engine::Mysql, 3306, "shop", "s", "shop"));
        assert_eq!(
            my.args,
            strs(&[
                "-B",
                "-N",
                "--default-character-set=utf8mb4",
                "-h",
                "127.0.0.1",
                "-P",
                "3306",
                "-u",
                "shop",
                "-e",
                "SELECT 1",
                "shop"
            ])
        );
        assert_eq!(my.env, vec![("MYSQL_PWD".to_string(), "s".to_string())]);
    }

    // As `psql -X -A -t -F "<tab>"` prints it: no header, no footer, tab-separated, CRLF on Windows.
    const PG_OUT: &str = "Chunker\tchunker\t9142831\t5521\r\ndipgos_dev\tdipgos\t88080384\t184467\r\npostgres\tpostgres\t7631663\t0\r\ntemplate1\tpostgres\t7586307\t12\r\nanalytics\tpostgres\t\t\r\n";

    #[test]
    fn postgres_rows_parse_with_owner_size_and_counter_a15() {
        let dbs = parse(Engine::Postgres, PG_OUT);
        let names: Vec<&str> = dbs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["analytics", "Chunker", "dipgos_dev", "postgres"]);
        let d = &dbs[2];
        assert_eq!(d.owner.as_deref(), Some("dipgos"));
        assert_eq!(d.size, Some(88_080_384));
        assert_eq!(d.counter, "184467");
        assert_eq!(d.update_time, None);
        // An empty size and counter don't drop the row.
        assert_eq!(dbs[0].size, None);
        assert_eq!(dbs[0].counter, "");
    }

    #[test]
    fn postgres_hides_templates_but_keeps_postgres() {
        let dbs = parse(
            Engine::Postgres,
            "template0\tpostgres\t7500000\t0\ntemplate1\tpostgres\t7500000\t0\npostgres\tpostgres\t7631663\t3\n",
        );
        assert_eq!(dbs.len(), 1);
        assert_eq!(dbs[0].name, "postgres");
    }

    // As `mysql -B -N` prints it: '' from COALESCE is an empty column; SUMs may print as decimals.
    const MY_OUT: &str = "Shop\t49152\t1765701234\t1200\nblog\t0\t\t0\nlegacy\t16384\tNULL\t7\nmysql\t2637824\t1765000000\t300\nsys\t16384\t\t6\ninformation_schema\t0\t\t0\nperformance_schema\t0\t\t0\n";

    #[test]
    fn mysql_rows_parse_hiding_system_schemas_a15() {
        let dbs = parse(Engine::Mysql, MY_OUT);
        let names: Vec<&str> = dbs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["blog", "legacy", "Shop"]);
        let shop = &dbs[2];
        assert_eq!(shop.size, Some(49_152));
        assert_eq!(shop.update_time, Some(1_765_701_234));
        assert_eq!(shop.counter, "1200");
        assert_eq!(shop.owner, None);
        assert_eq!(dbs[0].update_time, None);
        assert_eq!(dbs[1].update_time, None, "NULL is no update time");
    }

    #[test]
    fn mysql_decimal_columns_and_crlf_are_tolerated() {
        let dbs = parse(Engine::Mysql, "app\t32768.0000\t1765701234.000000\t42.0\r\n\r\n");
        assert_eq!(dbs[0].size, Some(32_768));
        assert_eq!(dbs[0].update_time, Some(1_765_701_234));
        assert_eq!(dbs[0].counter, "42");
    }

    // As `memurai-cli INFO keyspace` prints it.
    const REDIS_OUT: &str = "# Keyspace\r\ndb0:keys=12,expires=0,avg_ttl=0\r\ndb10:keys=1,expires=1,avg_ttl=3000\r\ndb2:keys=0,expires=0,avg_ttl=0\r\ndb3:keys=5,expires=0,avg_ttl=0\r\n";

    #[test]
    fn redis_keeps_dbs_with_keys_in_number_order() {
        let dbs = parse(Engine::Redis, REDIS_OUT);
        let got: Vec<(&str, Option<u64>)> = dbs.iter().map(|d| (d.name.as_str(), d.keys)).collect();
        assert_eq!(got, [("db0", Some(12)), ("db3", Some(5)), ("db10", Some(1))]);
        assert!(parse(Engine::Redis, "# Keyspace\r\n").is_empty());
    }

    #[test]
    fn stderr_classifies_login_failures_a17() {
        let pg = "psql: error: connection to server at \"127.0.0.1\", port 5432 failed: FATAL:  password authentication failed for user \"dipgos\"\n";
        assert_eq!(classify(pg), ReadError::LoginFailed);
        let my = "ERROR 1045 (28000): Access denied for user 'root'@'localhost' (using password: YES)\n";
        assert_eq!(classify(my), ReadError::LoginFailed);
    }

    #[test]
    fn stderr_classifies_a_missing_login_or_database_as_a_sign_in_error() {
        let role = "psql: error: connection to server at \"127.0.0.1\", port 5432 failed: FATAL:  role \"ghost\" does not exist\n";
        assert_eq!(classify(role), ReadError::LoginFailed);
        let db = "psql: error: connection to server at \"127.0.0.1\", port 5432 failed: FATAL:  database \"x\" does not exist\n";
        assert_eq!(classify(db), ReadError::LoginFailed);
        assert_eq!(
            classify("ERROR 1049 (42000): Unknown database 'shop'\n"),
            ReadError::LoginFailed
        );
        assert_eq!(
            classify("ERROR 1045 (28000): Access denied for user 'shop'@'localhost' (using password: YES)\n"),
            ReadError::LoginFailed
        );
    }

    #[test]
    fn stderr_classifies_a_stopped_server_as_unreachable() {
        let pg = "psql: error: connection to server at \"127.0.0.1\", port 5432 failed: Connection refused (0x0000274D/10061)\n\tIs the server running on that host and accepting TCP/IP connections?\n";
        assert_eq!(classify(pg), ReadError::Unreachable);
        assert_eq!(
            classify("psql: could not connect to server: Connection timed out\n"),
            ReadError::Unreachable
        );
        let my = "ERROR 2003 (HY000): Can't connect to MySQL server on '127.0.0.1:3306' (10061)\n";
        assert_eq!(classify(my), ReadError::Unreachable);
        assert_eq!(
            classify("Could not connect to Redis at 127.0.0.1:6379: Connection refused\n"),
            ReadError::Unreachable
        );
    }

    #[test]
    fn other_stderr_keeps_its_first_non_empty_line() {
        let e = "\r\npsql: error: FATAL:  the database system is starting up\r\nmore\n";
        assert_eq!(
            classify(e),
            ReadError::Other("psql: error: FATAL:  the database system is starting up".into())
        );
        assert_eq!(classify(""), ReadError::Other(String::new()));
    }

    #[test]
    fn run_results_map_to_the_databases_view_states() {
        // A missing client and a timeout win over whatever the exit code and stderr say (UI-SPEC: Client missing,
        // Timed out); exit 0 is a good read; anything else is classified from stderr.
        assert_eq!(from_run(None, false, true, ""), Err(ReadError::ClientMissing));
        assert_eq!(from_run(None, true, false, ""), Err(ReadError::TimedOut));
        assert_eq!(from_run(Some(0), false, false, "warning"), Ok(()));
        assert_eq!(
            from_run(
                Some(2),
                false,
                false,
                "psql: error: FATAL:  password authentication failed for user \"x\""
            ),
            Err(ReadError::LoginFailed)
        );
    }

    #[test]
    fn tracker_first_sight_stores_the_counter_with_no_change_time() {
        assert_eq!(
            track(None, "100", None, 5_000),
            Entry {
                counter: "100".into(),
                changed: None
            }
        );
    }

    #[test]
    fn tracker_same_counter_keeps_the_change_time() {
        let prev = Entry {
            counter: "100".into(),
            changed: Some(1_000),
        };
        assert_eq!(track(Some(&prev), "100", None, 5_000), prev);
        let never = Entry {
            counter: "100".into(),
            changed: None,
        };
        assert_eq!(track(Some(&never), "100", None, 5_000), never);
    }

    #[test]
    fn tracker_new_counter_means_changed_now_a18() {
        let prev = Entry {
            counter: "100".into(),
            changed: None,
        };
        assert_eq!(
            track(Some(&prev), "101", None, 5_000),
            Entry {
                counter: "101".into(),
                changed: Some(5_000)
            }
        );
    }

    #[test]
    fn tracker_uses_mysql_update_time_directly() {
        assert_eq!(track(None, "7", Some(1_234), 5_000).changed, Some(1_234));
        let prev = Entry {
            counter: "7".into(),
            changed: Some(4_000),
        };
        assert_eq!(track(Some(&prev), "7", Some(1_234), 5_000).changed, Some(1_234));
    }

    #[test]
    fn tracker_survives_a_state_save_and_load_a18() {
        let path = std::env::temp_dir()
            .join(format!("khidmat-core-test-{}-track", std::process::id()))
            .join("state.toml");
        let mut st = crate::config::State::default();
        st.set("postgresql", "d", track(None, "1", None, 10));
        st.save(&path).unwrap();
        let st = crate::config::State::load(&path);
        let e = track(st.get("postgresql", "d"), "2", None, 20);
        assert_eq!(e.changed, Some(20));
        let mut st2 = st.clone();
        st2.set("postgresql", "d", e.clone());
        st2.save(&path).unwrap();
        let back = crate::config::State::load(&path);
        assert_eq!(track(back.get("postgresql", "d"), "2", None, 99), e);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn size_text_follows_ui_spec() {
        assert_eq!(size_text(0), "0 KB");
        assert_eq!(size_text(1), "1 KB");
        assert_eq!(size_text(1024), "1 KB");
        assert_eq!(size_text(1025), "2 KB");
        assert_eq!(size_text(1024 * 1024 - 1), "1024 KB");
        assert_eq!(size_text(1024 * 1024), "1 MB");
        assert_eq!(size_text(88_080_384), "84 MB");
        assert_eq!(size_text(1024 * 1024 * 1024 - 1), "1023 MB");
        assert_eq!(size_text(1024 * 1024 * 1024), "1.0 GB");
        assert_eq!(size_text(1_288_490_189), "1.2 GB");
    }

    #[test]
    fn keys_text_is_singular_for_one() {
        assert_eq!(keys_text(1), "1 key");
        assert_eq!(keys_text(0), "0 keys");
        assert_eq!(keys_text(12), "12 keys");
    }

    #[test]
    fn age_text_follows_ui_spec() {
        let now = 1_765_701_234;
        assert_eq!(age_text(None, now, 0), "No changes seen yet");
        assert_eq!(age_text(Some(now), now, 0), "Changed just now");
        assert_eq!(age_text(Some(now - 59), now, 0), "Changed just now");
        assert_eq!(
            age_text(Some(now + 30), now, 0),
            "Changed just now",
            "a clock step back"
        );
        assert_eq!(age_text(Some(now - 60), now, 0), "Changed 1 min ago");
        assert_eq!(age_text(Some(now - 3_599), now, 0), "Changed 59 min ago");
        assert_eq!(age_text(Some(now - 7_200), now, 0), "Changed 2 h ago");
        assert_eq!(age_text(Some(now - 86_399), now, 0), "Changed 23 h ago");
        assert_eq!(age_text(Some(now - 86_400), now, 0), "Changed 1 d ago");
        assert_eq!(age_text(Some(now - 29 * 86_400), now, 0), "Changed 29 d ago");
    }

    #[test]
    fn age_text_after_30_days_is_a_local_date() {
        let now = 1_765_701_234;
        // 2025-01-01 00:00:00 UTC.
        let t = 1_735_689_600;
        assert_eq!(age_text(Some(t), now, 0), "Changed 2025-01-01");
        assert_eq!(age_text(Some(t), now, -3_600), "Changed 2024-12-31");
        assert_eq!(age_text(Some(t + 86_399), now, 5 * 3_600), "Changed 2025-01-02");
        assert_eq!(age_text(Some(0), now, 0), "Changed 1970-01-01");
        // 2024-02-29 (leap day) 12:00 UTC.
        assert_eq!(age_text(Some(1_709_208_000), now, 0), "Changed 2024-02-29");
        assert_eq!(age_text(Some(now - 30 * 86_400), now, 0), "Changed 2025-11-14");
    }
}
