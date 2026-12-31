<p align="center">
  <img src="docs/superpowers/specs/brand/khidmat-logo.svg" width="96" alt="Khidmat logo: the letter خ with an on/off switch for its dot, on a plum tile">
</p>

<h1 align="center">Khidmat</h1>

<p align="center">
  Install, start and stop your local dev databases from the Windows tray.<br>
  <em>Khidmat</em> (خدمت) is Urdu for "service".
</p>

<p align="center">
  <a href="https://mrerrorsan.github.io/khidmat/">mrerrorsan.github.io/khidmat</a>
</p>

> **Status: in development.** The first test build, 0.0.1, is out. The design is final: see
> [the spec](docs/superpowers/specs/2026-12-14-khidmat.md) and [the UI spec](docs/superpowers/specs/ui/UI-SPEC.md).

## What it does

Khidmat runs the services a web developer needs natively on Windows, with no Docker or WSL, and only while you need
them:

- **PostgreSQL 18 with pgvector**, **MySQL 8.4 LTS** and **Redis** (as Memurai Developer, which is
  Redis-compatible), each with a switch. They are off until you turn them on, and never start with Windows.
- **PHP 8.4 with Composer** and **DBeaver Community** as tools.
- **One-click install and uninstall** through the Windows Package Manager (winget), with one Windows permission
  prompt each. PostgreSQL's install builds pgvector for you.
- **Your databases per server:** name, owner, size, when it last changed and which login it uses, with one click to
  open it in DBeaver or copy its connection URL.
- **From the tray:** start and stop each service, or stop them all. Quitting Khidmat leaves them
  running.
- **Updates itself:** once a week Khidmat checks GitHub for a new version, downloads it quietly and installs it the next
  time it starts. Updates are signed and never stop a service. You can turn this off in **Settings › About**.

Every service that Khidmat installs listens on 127.0.0.1 only. The logins are dev defaults: PostgreSQL `postgres` / `postgres`, MySQL
`root` / `root`, and Redis without a password. Don't use this setup for anything reachable from a network.

## How it gets by without admin rights

Khidmat runs as you. Installing, uninstalling or "setting up" a service runs one helper as administrator, which is
the one Windows prompt. Setting up makes the service start manually and lets your user account start and stop it.
After that, every switch works without a prompt.

## What it needs from your PC

- Windows 10 (1809 or later) or Windows 11, 64-bit.
- The Windows Package Manager (winget), which comes with "App Installer" from the Microsoft Store.
- About 3 GB free the first time you install PostgreSQL: building pgvector needs Visual Studio Build Tools, which
  Khidmat installs once.

## Install

Paste this into PowerShell. It installs the latest release and opens Khidmat:

```powershell
irm https://raw.githubusercontent.com/MrErrorSan/khidmat/main/install.ps1 | iex
```

Prefer to download it yourself? Releases are on the [Releases page](https://github.com/MrErrorSan/khidmat/releases) as
`Khidmat-Setup-<version>.exe`, with `SHA256SUMS.txt`. The setup installs for your user only
(`%LOCALAPPDATA%\Programs\Khidmat`) and asks for no admin rights.

## Build from source

You need Windows and Rust 1.100 (pinned in `rust-toolchain.toml`; rustup picks it up). CI builds on
`windows-latest` with the MSVC toolchain, and on `ubuntu-latest` to keep the code ready for Linux (planned for
v0.2).

```sh
cargo build --release
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

To see any screen with sample data: `target\release\khidmat.exe --ui-state home` (`--dark` or `--light` to force a
theme).

## Licence

GPL-3.0-or-later. Khidmat's shell comes from its sibling apps [Raasta](https://github.com/MrErrorSan/raasta) and
thinkvision-control; see [ATTRIBUTION.md](ATTRIBUTION.md).
