//! The catalog (`data/catalog.toml`, embedded): every service and tool Khidmat can install. OS-neutral fields on the
//! item; everything OS-specific in `[item.windows]` (D19; v0.2 adds `[item.linux]`).

use serde::Deserialize;

/// The shipped catalog's text.
pub const CATALOG_TOML: &str = include_str!("../../../data/catalog.toml");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Service,
    Tool,
    /// A dependency only (Build Tools): installed through `requires`, never listed.
    Hidden,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Postgres,
    Mysql,
    Redis,
    #[default]
    None,
}

/// One OS's fields of an item. Paths may be relative to `home`; `%NAME%` is an environment variable.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct OsItem {
    pub winget: String,
    /// Passed as winget `--override`; absent = `--silent`.
    pub install_args: Option<String>,
    pub service: Option<String>,
    pub home: Option<String>,
    pub client: Option<String>,
    pub logs: Option<String>,
    pub data: Option<String>,
    /// Hidden items installed first when missing.
    pub requires: Vec<String>,
    /// Uninstall-registry `DisplayName` prefix: the installed probe and the version.
    pub display_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Item {
    /// Stable key: config, state, jobs.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub engine: Engine,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub database: String,
    /// Init steps the helper runs in order after the install: `pgvector`, `mysql`, `php`.
    #[serde(default)]
    pub init: Vec<String>,
    pub pgvector_tag: Option<String>,
    /// DBeaver `-con` driver id; absent = no "Open in DBeaver" (Redis).
    pub dbeaver_driver: Option<String>,
    /// Add's title when it differs from `name` (UI-SPEC, Add: `MySQL 8.4 LTS`, `DBeaver Community`).
    pub add_name: Option<String>,
    /// Add's description line (UI-SPEC, Add).
    #[serde(default)]
    pub description: String,
    pub windows: Option<OsItem>,
}

/// A Windows-absolute path string: `C:\…`, `\\…` (UNC) or `%VAR%\…`; also `/…`. String logic only (D19).
pub fn is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
        || p.starts_with('\\')
        || p.starts_with('/')
        || (p.starts_with('%') && p[1..].contains('%'))
}

/// `%NAME%` replaced by `env(NAME)`; an unknown or unclosed one is left as it is.
pub fn expand_env(p: &str, env: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(p.len());
    let mut rest = p;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => match env(&after[..end]) {
                Some(v) => {
                    out.push_str(&v);
                    rest = &after[end + 1..];
                }
                None => {
                    out.push_str(&rest[start..start + end + 2]);
                    rest = &after[end + 1..];
                }
            },
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A catalog path: kept when absolute, else joined to `home`; `%NAME%` expanded in both. No `home` = `p` as is.
pub fn resolve_path(home: Option<&str>, p: &str, env: &dyn Fn(&str) -> Option<String>) -> String {
    let home = match home {
        Some(h) if !h.is_empty() && !is_absolute(p) => h,
        _ => return expand_env(p, env),
    };
    let home = expand_env(home, env);
    let p = expand_env(p, env);
    if home.ends_with('\\') || home.ends_with('/') {
        format!("{home}{p}")
    } else if home.contains('\\') || !home.contains('/') {
        format!("{home}\\{p}")
    } else {
        format!("{home}/{p}")
    }
}

/// Where an item is installed: the uninstall entry's folder (`location`) with `%NAME%` expanded when `is_dir` finds
/// it, else the catalog's `home` expanded; `None` when there is neither. The app passes the existence check.
pub fn install_dir(
    location: Option<&str>,
    home: Option<&str>,
    env: &dyn Fn(&str) -> Option<String>,
    is_dir: &dyn Fn(&str) -> bool,
) -> Option<String> {
    location
        .map(|l| expand_env(l, env))
        .filter(|l| is_dir(l))
        .or_else(|| home.map(|h| expand_env(h, env)))
}

/// Where the PHP init step puts Composer (`composer.phar`, `composer.bat`); `%NAME%` is an environment variable.
pub const COMPOSER_DIR: &str = r"%LOCALAPPDATA%\Programs\composer";

impl Item {
    /// The table for the OS this runs on (`std::env::consts::OS`); `None` = not listed on this OS.
    pub fn os(&self) -> Option<&OsItem> {
        match std::env::consts::OS {
            "windows" => self.windows.as_ref(),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Catalog {
    #[serde(rename = "item")]
    pub items: Vec<Item>,
}

impl Catalog {
    /// The shipped catalog. Panics only if `data/catalog.toml` is broken, which the tests catch.
    pub fn shipped() -> Catalog {
        Catalog::parse(CATALOG_TOML).expect("data/catalog.toml")
    }

    pub fn parse(text: &str) -> Result<Catalog, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    /// Every rule the plan names: ids unique, services complete, `requires` resolve.
    pub fn validate(&self) -> Result<(), String> {
        let mut seen = std::collections::BTreeSet::new();
        for item in &self.items {
            if item.id.is_empty() {
                return Err(format!("{}: empty id", item.name));
            }
            if !seen.insert(item.id.as_str()) {
                return Err(format!("{}: id used twice", item.id));
            }
        }
        for item in &self.items {
            let id = &item.id;
            let tables: Vec<&OsItem> = item.windows.iter().collect();
            if tables.is_empty() && item.kind != Kind::Hidden {
                return Err(format!("{id}: no OS table"));
            }
            if item.kind == Kind::Service {
                if item.port == 0 {
                    return Err(format!("{id}: service without a port"));
                }
                if item.engine == Engine::None {
                    return Err(format!("{id}: service without an engine"));
                }
            }
            for os in tables {
                if os.winget.is_empty() {
                    return Err(format!("{id}: no winget id"));
                }
                if os.display_name.as_deref().unwrap_or("").is_empty() && item.kind != Kind::Hidden {
                    return Err(format!("{id}: no display_name"));
                }
                if item.kind == Kind::Service {
                    if os.service.as_deref().unwrap_or("").is_empty() {
                        return Err(format!("{id}: service without a service name"));
                    }
                    if os.client.as_deref().unwrap_or("").is_empty() {
                        return Err(format!("{id}: service without a client"));
                    }
                }
                for r in &os.requires {
                    match self.get(r) {
                        Some(dep) if dep.kind == Kind::Hidden => {}
                        Some(_) => return Err(format!("{id}: requires {r}, which isn't hidden")),
                        None => return Err(format!("{id}: requires {r}, which isn't in the catalog")),
                    }
                }
            }
        }
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    /// Items of `kind` that have a table for this OS, in catalog order.
    pub fn listed(&self, kind: Kind) -> Vec<&Item> {
        self.items
            .iter()
            .filter(|i| i.kind == kind && i.os().is_some())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat(text: &str) -> Catalog {
        Catalog::parse(text).expect("parses")
    }

    const GOOD: &str = r#"
[[item]]
id = "pg"
name = "PG"
kind = "service"
port = 5432
engine = "postgres"
[item.windows]
winget = "PG.PG"
service = "pg-svc"
client = 'bin\psql.exe'
display_name = "PG"
requires = ["bt"]

[[item]]
id = "php"
name = "PHP"
kind = "tool"
[item.windows]
winget = "PHP.PHP"
display_name = "PHP"

[[item]]
id = "bt"
name = "Build Tools"
kind = "hidden"
[item.windows]
winget = "MS.BT"
"#;

    #[test]
    fn shipped_catalog_parses_and_validates_so_the_app_can_start() {
        let c = Catalog::shipped();
        c.validate().unwrap();
        let ids: Vec<&str> = c.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["postgresql", "mysql", "memurai", "php", "dbeaver", "buildtools"]);
    }

    #[test]
    fn shipped_build_tools_is_hidden_so_it_is_never_listed() {
        assert_eq!(Catalog::shipped().get("buildtools").unwrap().kind, Kind::Hidden);
    }

    #[test]
    fn shipped_services_have_everything_a_row_and_install_need() {
        let c = Catalog::shipped();
        for i in c.items.iter().filter(|i| i.kind == Kind::Service) {
            let w = i.windows.as_ref().expect("windows table");
            assert!(i.port != 0 && i.engine != Engine::None, "{}", i.id);
            assert!(!w.winget.is_empty(), "{}", i.id);
            assert!(w.service.is_some() && w.client.is_some(), "{}", i.id);
        }
    }

    #[test]
    fn every_shipped_item_has_a_windows_table_so_v1_lists_it() {
        for i in &Catalog::shipped().items {
            assert!(i.windows.is_some(), "{}", i.id);
        }
    }

    #[test]
    fn a_well_formed_catalog_validates() {
        cat(GOOD).validate().unwrap();
    }

    #[test]
    fn duplicate_ids_are_refused_so_config_keys_stay_unique() {
        let text = format!("{GOOD}\n[[item]]\nid = \"php\"\nname = \"x\"\nkind = \"tool\"\n[item.windows]\nwinget = \"x\"\ndisplay_name = \"x\"\n");
        assert!(cat(&text).validate().unwrap_err().contains("twice"));
    }

    #[test]
    fn a_service_missing_service_client_winget_or_display_name_is_refused() {
        for field in [
            "service = \"pg-svc\"",
            "client = 'bin\\psql.exe'",
            "winget = \"PG.PG\"",
            "display_name = \"PG\"",
        ] {
            let text = GOOD.replacen(field, "", 1);
            assert!(cat(&text).validate().is_err(), "without {field}");
        }
    }

    #[test]
    fn a_service_without_port_or_engine_is_refused() {
        assert!(cat(&GOOD.replacen("port = 5432", "", 1)).validate().is_err());
        assert!(cat(&GOOD.replacen("engine = \"postgres\"", "", 1)).validate().is_err());
    }

    #[test]
    fn a_tool_without_winget_or_display_name_is_refused() {
        assert!(cat(&GOOD.replacen("winget = \"PHP.PHP\"", "", 1)).validate().is_err());
        assert!(cat(&GOOD.replacen("display_name = \"PHP\"", "", 1)).validate().is_err());
    }

    #[test]
    fn requires_must_name_a_hidden_item_or_the_install_breaks() {
        assert!(cat(&GOOD.replacen("[\"bt\"]", "[\"nope\"]", 1)).validate().is_err());
        assert!(cat(&GOOD.replacen("[\"bt\"]", "[\"php\"]", 1)).validate().is_err());
    }

    #[test]
    fn an_item_without_a_table_for_this_os_is_not_listed() {
        let text = format!("{GOOD}\n[[item]]\nid = \"lin\"\nname = \"L\"\nkind = \"tool\"\n");
        let c = cat(&text);
        assert!(c.get("lin").unwrap().os().is_none());
        assert!(c.listed(Kind::Tool).iter().all(|i| i.id != "lin"));
        // The listed set is exactly the items with a table for this OS.
        let on_windows = std::env::consts::OS == "windows";
        assert_eq!(c.listed(Kind::Tool).len(), usize::from(on_windows));
        assert_eq!(c.listed(Kind::Service).len(), usize::from(on_windows));
        assert!(c.listed(Kind::Hidden).iter().all(|i| i.id == "bt"));
    }

    fn env(name: &str) -> Option<String> {
        match name {
            "ProgramData" => Some(r"C:\ProgramData".into()),
            "LOCALAPPDATA" => Some(r"C:\Users\u\AppData\Local".into()),
            _ => None,
        }
    }

    #[test]
    fn relative_paths_join_home_so_the_client_is_found() {
        let home = Some(r"C:\Program Files\PostgreSQL\18");
        assert_eq!(
            resolve_path(home, r"bin\psql.exe", &env),
            r"C:\Program Files\PostgreSQL\18\bin\psql.exe"
        );
        assert_eq!(resolve_path(Some(r"C:\x\"), "a", &env), r"C:\x\a");
        assert_eq!(resolve_path(Some("/opt/pg"), "bin/psql", &env), "/opt/pg/bin/psql");
        assert_eq!(resolve_path(None, "memurai-cli.exe", &env), "memurai-cli.exe");
    }

    #[test]
    fn absolute_paths_are_kept_and_env_vars_expanded() {
        let home = Some(r"C:\Program Files\MySQL\MySQL Server 8.4");
        let data = r"C:\ProgramData\Khidmat\mysql\data";
        assert_eq!(resolve_path(home, data, &env), data);
        assert_eq!(resolve_path(home, r"\\srv\share\x", &env), r"\\srv\share\x");
        assert_eq!(
            resolve_path(home, r"%ProgramData%\Khidmat", &env),
            r"C:\ProgramData\Khidmat"
        );
        assert_eq!(
            resolve_path(Some(r"%LOCALAPPDATA%\Programs\X"), "x.exe", &env),
            r"C:\Users\u\AppData\Local\Programs\X\x.exe"
        );
    }

    #[test]
    fn the_install_dir_is_the_uninstall_entrys_folder_when_it_exists_else_home() {
        let home = Some(r"%LOCALAPPDATA%\Programs\X");
        let yes = |_: &str| true;
        let no = |_: &str| false;
        assert_eq!(
            install_dir(Some(r"%LOCALAPPDATA%\DBeaver"), home, &env, &yes).as_deref(),
            Some(r"C:\Users\u\AppData\Local\DBeaver")
        );
        assert_eq!(
            install_dir(Some(r"D:\gone"), home, &env, &no).as_deref(),
            Some(r"C:\Users\u\AppData\Local\Programs\X")
        );
        // The check sees the expanded folder.
        let only = |p: &str| p == r"C:\Users\u\AppData\Local\DBeaver";
        assert!(install_dir(Some(r"%LOCALAPPDATA%\DBeaver"), None, &env, &only).is_some());
        assert_eq!(
            install_dir(None, home, &env, &yes).as_deref(),
            Some(r"C:\Users\u\AppData\Local\Programs\X")
        );
        assert_eq!(install_dir(Some(r"D:\gone"), None, &env, &no), None);
    }

    #[test]
    fn unknown_or_unclosed_env_vars_are_left_alone() {
        assert_eq!(expand_env("%NOPE%\\a", &env), "%NOPE%\\a");
        assert_eq!(expand_env("50%", &env), "50%");
        assert_eq!(expand_env("a%%b", &env), "a%%b");
    }
}
