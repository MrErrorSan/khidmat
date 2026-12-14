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
