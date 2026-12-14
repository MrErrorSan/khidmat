# Catalog findings (catalog-data, 2026-12-14)

This file backs `data/catalog.toml`. Each switch is listed with its source. **UNCONFIRMED** means it couldn't be
confirmed from vendor documentation. The owner confirms it in Verification 3, by installing through Khidmat.

Note: winget's `--override` replaces the package's own silent switches. So every `install_args` value carries
the installer's full unattended command line.

## What winget reports here (`winget show --id <id> -e`)

| Id | Version | Installer |
|---|---|---|
| `PostgreSQL.PostgreSQL.18` | 18.7-4 | exe (EDB), `get.enterprisedb.com/postgresql/postgresql-18.7-4-windows-x64.exe` |
| `Oracle.MySQL` | 8.4.9 | wix (MSI), `cdn.mysql.com/Downloads/MySQL-8.4/mysql-8.4.9-winx64.msi` |
| `Memurai.MemuraiDeveloper` | 4.1.2 | msi, `dist.memurai.com/releases/Memurai-Developer/4.1.2/Memurai-Developer-v4.1.2.msi` |

Uninstall registry on this PC (HKLM/HKCU `…\Uninstall`). The catalog's `display_name` values are prefixes of these:

| DisplayName | DisplayVersion | InstallLocation |
|---|---|---|
| `MySQL Server 8.4` | 8.4.9 | `C:\Program Files\MySQL\MySQL Server 8.4\` |
| `PHP 8.4 - Non-thread safe` | 8.4.28 | `%LOCALAPPDATA%\Microsoft\WinGet\Packages\PHP.PHP.NTS.8.4_Microsoft.Winget.Source_8wekyb3d8bbwe` |
| `DBeaver 26.3.0 (current user)` | 26.3.0 | (empty; the folder is `%LOCALAPPDATA%\DBeaver`, which holds `dbeaver.exe`) |
| `Visual Studio Build Tools 2022` | 17.14.46 | `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools` |

## PostgreSQL 18 (EDB installer)

- **Switches:** `--mode unattended --unattendedmodeui none --superpassword postgres --serverport 5432
  --disable-components stackbuilder`. Confirmed: each option and its allowed values are on EDB's list, including
  `--mode unattended`, `--unattendedmodeui none`, and `stackbuilder` as a `--disable-components` value. Source:
  <https://www.enterprisedb.com/docs/supported-open-source/postgresql/installing/command_line_parameters/>
- **Other documented options** that might be useful later: `--servicename`, `--datadir`, `--prefix`,
  `--install_runtimes` (default 1), `--create_shortcuts` (default 1), `--enable_acledit` (default 0), `--superaccount`.
- **Service start type:** EDB documents no option for it, and the installer registers the service as Automatic
  (UNCONFIRMED). Khidmat's set-up step makes it Manual afterwards (A11), so nothing in the catalog depends on this.
- **Service name:** `postgresql-x64-18`. This is the installer's default pattern `postgresql-x64-<major>`. EDB's
  parameter page gives no default for `--servicename`. Third-party PG 18 sources (the Fleet issue below and the
  `sc.exe delete postgresql-x64-18` advice in uninstall guides) use this name. UNCONFIRMED from EDB docs; passing
  `--servicename postgresql-x64-18` would pin it if verification shows otherwise.
- **Data and logs:** data is `C:\Program Files\PostgreSQL\18\data` (EDB's parameter page gives
  `C:\Program Files\PostgreSQL\<ver>\data` as the `--datadir` default). Logs go to `data\log`, from the installer's
  `logging_collector = on`, `log_directory = 'log'` (UNCONFIRMED; it matches the spec's "Files on disk").
- **listen_addresses (D3):** the EDB installer writes `listen_addresses = '*'` into `postgresql.conf`, not the
  upstream default `localhost`. Source: Prisma Data Guide,
  <https://www.prisma.io/dataguide/postgresql/setting-up-a-local-postgresql-database>; no EDB doc says either way.
  There is no installer switch for it. To meet D3, the helper (wave 3, `setup` or the `pgvector` init step) has to
  run `ALTER SYSTEM SET listen_addresses = '127.0.0.1'` (written to `postgresql.auto.conf`) and restart the service.
  **This needs a helper step that the plan doesn't list yet.** Flagged for the helper task.
- **Q6 (does the uninstaller keep `data\`?):** yes, on the evidence. EDB's uninstaller ends with a notice like "The
  data directory (C:\Program Files\PostgreSQL\NN\data) has not been removed".
  - Fleet issue #57138 (PG 18 on Windows): after an uninstall, `C:\Program Files\PostgreSQL\18\data` is still
    there, and a reinstall then switches to upgrade mode and fails on an ACL step.
    <https://github.com/fleetdm/fleet/issues/57138>, fix: <https://github.com/fleetdm/fleet/pull/57356> (the fix
    moves the orphaned data folder aside before reinstalling).
  - Mole.fit's PG 17 test: the uninstaller warns that the data directory was not removed.
    <https://mole.fit/windows/tested-apps/postgresql-17>
  - No EDB doc states it. UI-SPEC's uninstall text stands.
  - **Side finding for the helper and package tasks:** reinstalling PG 18 over a kept `data\` can fail (the Fleet
    issue). A reinstall after an uninstall may need the old `data\` moved or reused. Not handled in v1.
- **Q5 (silent uninstall):** the uninstaller is `C:\Program Files\PostgreSQL\18\uninstall-postgresql.exe`. Fleet runs
  it with `--mode unattended`. `winget uninstall --silent` uses the manifest's silent switch for the exe, and the
  manifest wasn't inspected here (UNCONFIRMED). Fleet measured about 6.5 minutes for the uninstall, so the
  helper's timeout must allow that.

## MySQL 8.4 (Oracle MSI)

- **Install:** no override; winget's default for a wix/MSI package is `/quiet /norestart`. Oracle's manual says to
  use standard msiexec options for a silent install (`msiexec /i … /qn`). The MSI installs the server binaries and
  MySQL Configurator but doesn't configure the server: "The MySQL server won't start until it's configured". So a
  silent install gives binaries only: no service, no option file, no data. This PC shows exactly that
  (`C:\Program Files\MySQL\MySQL Server 8.4\`, no service, no data). Sources:
  <https://dev.mysql.com/doc/refman/8.4/en/windows-installation.html>,
  <https://dev.mysql.com/doc/refman/8.4/en/windows-install-archive.html> (the manual set-up steps, which the `mysql`
  init step follows).
- **Service, config and data:** Khidmat's `mysql` init step creates them: `C:\ProgramData\Khidmat\mysql\my.ini`,
  `…\data\`, and the service `MySQL84`. The catalog's `logs` is the data folder, where `mysqld` writes
  `<host>.err` by default.
- **Q5 (silent uninstall):** `winget uninstall --id Oracle.MySQL -e --silent` runs the MSI's registered uninstall
  quietly (`msiexec /x {ProductCode} /qn`). That is standard MSI behaviour (UNCONFIRMED by running it). The
  `MySQL84` service and `C:\ProgramData\Khidmat\mysql\` are not the MSI's, so the uninstall leaves them. That's why
  the plan's uninstall step runs `mysqld --remove MySQL84` first.
- `database` is left empty, so the server-level URL has no database path. Assumption: core's `Conn` takes an empty
  value to mean no default database.

## Redis (Memurai Developer MSI)

- **MSI properties** (documented, with defaults): `INSTALLFOLDER` = `C:\Program Files\Memurai`,
  `ADD_INSTALLFOLDER_TO_PATH` = 1, `INSTALL_SERVICE` = 1, `PORT` = 6379, `ADD_FIREWALL_RULE` = 1. Source:
  <https://docs.memurai.com/en/installation>
- **Switches:** `install_args = "/quiet /norestart ADD_FIREWALL_RULE=0"`. The firewall rule isn't needed for a
  loopback-only server (D3). The other properties keep their defaults (port 6379 = D1; service installed). The
  property names are documented; the exact override string is UNCONFIRMED until the first install through Khidmat.
- **Service name:** `Memurai`. Source: "If `--service-name` is not specified, the default service name is
  `Memurai`." <https://docs.memurai.com/en/windows-service>. It starts with Windows by default; set-up makes it
  Manual (A11).
- **Bind (D3):** "By default, Memurai binds to the loopback interface only."
  <https://docs.memurai.com/en/config-network>
- **Config and log:** the config is `C:\Program Files\Memurai\memurai.conf`
  (<https://docs.memurai.com/en/windows-service>). The shipped `memurai.conf` sets `logfile "memurai-log.txt"`,
  according to copies in Chocolatey's memurai-developer.portable packages
  (<https://community.chocolatey.org/packages/memurai-developer.portable>) and
  <https://github.com/wo1fsea/PyEasyRPC/blob/master/memurai/memurai.conf>. A relative path resolves against the
  working directory (<https://docs.memurai.com/en/config-logging>), which for the service should be the install
  folder (UNCONFIRMED). The catalog therefore has `logs = 'memurai-log.txt'`, relative to `home`. This is a file,
  not a folder, so "Open logs" opens it in the default editor. If verification finds it elsewhere, change `logs`.
- **Client:** `memurai-cli.exe` in the install folder, which the MSI adds to PATH (`ADD_INSTALLFOLDER_TO_PATH`).
  The location is UNCONFIRMED, by inference from the installation page.
- **10-day stop:** the Developer edition shuts itself down after 10 days of uptime ("Requires a restart after 10
  days"). It also limits connections to 10 unique IPs and RAM to 50% of the system. The service then just stops,
  so the SCM shows Stopped (D4), and starting it again resets the clock. Source: <https://www.memurai.com/get-memurai>
- `database = "0"`, for the server-level `redis://127.0.0.1:6379/0` URL. There's no `data` field: UI-SPEC's
  uninstall text says Memurai's data goes with it.

## PHP 8.4, DBeaver and Build Tools

- `PHP.PHP.NTS.8.4`: `--silent` works (plan, "Settled on this PC"). `home` is the winget package folder.
- `DBeaver.DBeaver.Community`: `--silent` works. This is a per-user install, so `home = '%LOCALAPPDATA%\DBeaver'`,
  `client = 'dbeaver.exe'` (present there), and `display_name = "DBeaver"`.
- `Microsoft.VisualStudio.2022.BuildTools`: the plan's override is kept as is. `home` is the registry's
  InstallLocation.

## pgvector

- **Tag:** `v1.0.0`, the newest tag (released 2026-12-08). Source: <https://github.com/pgvector/pgvector/tags>
- **PG 18 support:** the v1.0.0 README says "Compile and install the extension (supports Postgres 15+)". The
  changelog shows PG 18 support since 0.8.1, and 1.0.0 drops only Postgres 13 and 14. The Windows build is still
  `nmake /F Makefile.win` and `nmake /F Makefile.win install` from an x64 Native Tools prompt. Sources:
  <https://github.com/pgvector/pgvector/blob/v1.0.0/README.md>,
  <https://github.com/pgvector/pgvector/blob/v1.0.0/CHANGELOG.md>
- `https://github.com/pgvector/pgvector/archive/refs/tags/v1.0.0.zip` answers 200. The build against PG 18 with
  VS 2022 isn't run here, because PostgreSQL isn't installed. It's confirmed in Verification 3 (A6).
- Upgrade note from the changelog: 1.0.0 enables iterative HNSW scans by default and changes IVFFlat's default
  `probes`. That's irrelevant for a fresh install.

## For the helper's `php` init step (wave 3)

- **Extensions:** all 13 named ones have a DLL in the installed `ext\` folder: `curl`, `fileinfo`, `mbstring`,
  `openssl`, `pdo_mysql`, `pdo_pgsql`, `pgsql`, `mysqli`, `zip`, `intl`, `sodium`, `gd`, `exif`.
  - Write each one as `extension=<name>`, with `extension_dir = "ext"`.
  - Order: `exif` must come after `mbstring`, per `php.ini-development`'s own comment.
  - The php.ini already on this PC (made by hand on 2026-12-14) also enables `bz2`, `gettext`, `gmp`, `pdo_sqlite`,
    `soap`, `sockets`, `sqlite3` and `xsl`, but not `exif`. Laravel's own requirements don't need those extra
    ones. `pdo_sqlite` and `sqlite3` are worth adding, because Laravel's default `.env` uses SQLite.
  - `opcache` is a `zend_extension` and is already loaded on this PC.
  - The full list proposed for the step: `curl, fileinfo, gd, intl, mbstring, exif, mysqli, openssl, pdo_mysql,
    pdo_pgsql, pdo_sqlite, pgsql, sodium, sqlite3, zip`.
- **CA bundle:** <https://curl.se/ca/cacert.pem>, checked against <https://curl.se/ca/cacert.pem.sha256>; both
  answer 200. The `.sha256` file is `<hex>  cacert.pem`. Set `curl.cainfo` and `openssl.cafile` to its path. This
  PC uses `<php home>\extras\ssl\cacert.pem`.
- **Composer:** installer <https://getcomposer.org/installer>, signature <https://composer.github.io/installer.sig>
  (a SHA-384 hex digest of the installer); both answer 200. Source:
  <https://getcomposer.org/doc/faqs/how-to-install-composer-programmatically.md>. On this PC, `composer.phar` and
  `composer.bat` are in `%LOCALAPPDATA%\Programs\composer`, as the plan says.

## Icons

`crates/khidmat-app/assets/`: `khidmat-logo.svg` (a copy), `logo-32.png`, `logo-64.png`, and `khidmat.ico`. The
.ico has 16, 20, 24, 32, 40, 48, 64 and 128 px frames as 32-bit BMP, and a 256 px frame as PNG.

- This machine has no SVG renderer (no magick, inkscape, rsvg-convert, resvg or cairosvg, and no PIL). The images
  come from a small dependency-free Python rasterizer: `C:\Users\User\AppData\Local\Temp\claude\make-icons.py`.
  - It hard-codes the logo's four shapes and anti-aliases with signed-distance coverage, plus 4×4 supersampling
    at 64 px and below.
  - It's kept outside the repo; if the logo changes, regenerate with
    `python -I make-icons.py <assets dir> <preview dir>`.
- At 16 px the mark still reads as خ with a short bar above it (BRAND.md, "Small sizes").
