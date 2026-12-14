# Attribution

Khidmat is free software under the [GNU General Public License v3.0 or later](LICENSE) (GPL-3.0-or-later). It is
built on other people's work, listed here with their licences. The Rust crates Khidmat links are listed with their
licences in `THIRD-PARTY-NOTICES.txt`, which comes with the installer.

## Inside Khidmat

| What | Where | From | Licence |
|---|---|---|---|
| The app shell: window handling, theme, controls, tray badge, Windows helpers, RAM script, installer shape | `crates/khidmat-app` (`main.rs`, `app.rs`, `tray.rs`, `ui/`, `platform/`), `scripts/`, `packaging/windows/Khidmat.iss` | [Raasta](https://github.com/MrErrorSan/raasta) by MrErrorSan | GPL-3.0-or-later |
| The cross-platform `platform/` layout, single instance, autostart, clipboard and data folder | `crates/khidmat-app/src/platform/` (`instance.rs`, `autostart.rs`, `clipboard.rs`, `mod.rs`) | [thinkvision-control](https://github.com/MrErrorSan/thinkvision-control) by MrErrorSan | GPL-2.0-or-later, used here under GPL-3.0-or-later |
| The UI toolkit | linked | [Slint](https://slint.dev) 1.18.1 by SixtyFPS GmbH | GPL-3.0-only (Slint's GPL option) |

## Installed on request, not shipped

Khidmat ships none of these. When you press Install, it asks the Windows Package Manager (winget) to download each one
from its publisher, under the publisher's own licence:

| What | winget id | Licence |
|---|---|---|
| PostgreSQL 18 (EDB's Windows installer) | `PostgreSQL.PostgreSQL.18` | PostgreSQL Licence |
| [pgvector](https://github.com/pgvector/pgvector), built from source on your PC | — | PostgreSQL Licence |
| MySQL 8.4 LTS | `Oracle.MySQL` | GPL-2.0 |
| Memurai Developer | `Memurai.MemuraiDeveloper` | Memurai's own licence (free for development) |
| PHP 8.4 | `PHP.PHP.NTS.8.4` | PHP Licence 3.01 |
| Composer, with the curl.se CA bundle | — | MIT; MPL-2.0 |
| DBeaver Community | `DBeaver.DBeaver.Community` | Apache-2.0 |
| Visual Studio Build Tools 2022 (to build pgvector) | `Microsoft.VisualStudio.2022.BuildTools` | Microsoft's licence terms |
