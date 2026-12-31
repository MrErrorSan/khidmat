<p align="center"><img src="docs/superpowers/specs/brand/khidmat-logo.svg" width="96" alt="Khidmat logo: the Urdu letter خ with an on/off switch for its dot"></p>

<h1 align="center">Khidmat</h1>

<p align="center">
  <b>PostgreSQL, MySQL and Redis on Windows, each with a switch.</b><br>
  Turn on only the database you need. No Docker, no WSL.<br>
  <em>Khidmat</em> (خدمت) is Urdu for "service".
</p>

<p align="center">
  <a href="https://mrerrorsan.github.io/khidmat/"><img src="https://img.shields.io/badge/website-visit-blue" alt="Visit the website"></a>
  <a href="../../releases/latest"><img src="https://img.shields.io/github/v/release/MrErrorSan/khidmat?label=download" alt="Download the latest release"></a>
  <a href="../../actions/workflows/ci.yml"><img src="https://github.com/MrErrorSan/khidmat/actions/workflows/ci.yml/badge.svg?branch=dev" alt="Build status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-blue" alt="Licence: GPL 3.0 or later"></a>
</p>

<p align="center">
  <img src="docs/screenshots/home.png" width="440" alt="Khidmat's window. PostgreSQL 18 is running, MySQL 8.4 and Redis are stopped, and each has a switch. PHP and DBeaver are listed under Tools">
</p>

Installed the usual way, a database starts with Windows and runs all day, whether you work on its project or not. Turning
it off means opening Windows' Services list as administrator, every time.

Khidmat sets each one to start by hand and gives it a switch. You turn on what today's project needs, and turn it off when
you're done.

## Install

1. **[Download the setup](../../releases/latest)** (`Khidmat-Setup-<version>.exe`, 6 MB) and open it. It installs for you
   only and doesn't need administrator rights.
2. If Windows says it "protected your PC", choose **More info → Run anyway**. It says that because the setup isn't
   code-signed yet.
3. Open **Khidmat**, press **+**, and choose **Install** beside the database you want. Windows asks for permission once for
   each.

Then flip its switch.

Prefer a command? Paste this into PowerShell. It installs the latest release and opens Khidmat:

```powershell
irm https://raw.githubusercontent.com/MrErrorSan/khidmat/main/install.ps1 | iex
```

**Updates:** Khidmat updates itself. It downloads a new version quietly and installs it the next time it starts. To remove
Khidmat, uninstall it from **Settings → Apps**.

Version 0.0.1 is a test release. If something doesn't work, please [open an issue](../../issues).

## Will it work on my PC?

- **Windows 11, or Windows 10 version 1809 or later**, 64-bit.
- **winget**, the Windows Package Manager. It comes with "App Installer" from the Microsoft Store.
- **About 3 GB free for PostgreSQL.** Its pgvector extension is built on your PC, which needs Visual Studio Build Tools.
  Khidmat installs them once.

Linux is planned for version 0.2.

## What you can switch on

| | Port | Good to know |
|---|---|---|
| **PostgreSQL 18** | 5432 | With pgvector |
| **MySQL 8.4 LTS** | 3306 | |
| **Redis** | 6379 | As Memurai Developer, which is Redis-compatible. The free edition stops every 10 days; start it again in Khidmat |

Khidmat also installs **PHP 8.4 with Composer** and **DBeaver Community**, an app for looking inside your PostgreSQL and MySQL
databases.

Already have one of these? Khidmat finds it and shows **Set up**. That changes it to start only by hand and lets you switch it
without a permission prompt. If the database is running, Set up stops it.

## What it does

- **Shows your databases.** Click a running service to see each one's name, size and when it last changed.
- **Gets you connected.** Copy a database's connection URL, or open it in DBeaver.
- **Works from the tray.** Start or stop each service there, or stop them all.
- **Leaves your services alone.** It never starts or stops one by itself. If you quit Khidmat, what is running keeps running.
- **Private.** No account and no ads. It checks GitHub for an update once a week, and you can turn that off in
  **Settings → About**.

<p align="center">
  <img src="docs/screenshots/databases.png" width="440" alt="The databases on a MySQL server: laravel_app, shop_local and wordpress, each with its size and when it last changed">
</p>

## For local work only

Every service that Khidmat installs listens on 127.0.0.1, so only your own PC can reach it. The logins are the well-known
development ones:

| | User | Password |
|---|---|---|
| **PostgreSQL** | `postgres` | `postgres` |
| **MySQL** | `root` | `root` |
| **Redis** | none | none |

Don't use this setup for anything others reach over a network. If you give a database its own login in Khidmat, its password is
saved as plain text in `%APPDATA%\Khidmat\config.toml`.

## Questions

**Does Khidmat need administrator rights?**
Not to run. Installing, setting up or uninstalling a service asks once. After that, the switches don't ask.

**What happens to my data if I uninstall a database?**
PostgreSQL and MySQL data stays in its folder; Khidmat shows you where before it uninstalls. Redis data is removed.

**Can I run two versions of PostgreSQL, or change a port?**
No. There is one version of each, on its usual port.

**It says the port is in use.**
Another program, often another copy of the same database, is already using it. Stop that one first.

Something else? [Open an issue](../../issues).

---

## For developers

### Build from source

With [Rust](https://rustup.rs) installed, on Windows:

```powershell
cargo build --release
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

To see any screen with sample data and no real services: `target\release\khidmat.exe --ui-state home` (add `--dark` or
`--light` to choose the theme).

Open pull requests against `dev`. The design is in [the spec](docs/superpowers/specs/2026-12-14-khidmat.md) and
[the UI spec](docs/superpowers/specs/ui/UI-SPEC.md).

## Licence

[GPL-3.0-or-later](LICENSE). Made with [Slint](https://slint.dev). Parts of the app's shell come from
[Raasta](https://github.com/MrErrorSan/raasta) and [ThinkVision Control](https://github.com/MrErrorSan/thinkvision-control).
[Full credits](ATTRIBUTION.md)

An independent project, not affiliated with PostgreSQL, Oracle, Redis, Memurai, DBeaver, PHP or Microsoft. Their names are
trademarks of their owners.
