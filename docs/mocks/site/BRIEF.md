# Khidmat website, round 1 (30 December 2026)

## The one idea

**Your databases are off until you switch one on.** Khidmat (خدمت, Urdu for "service") puts a switch on each local dev
service. You turn on the one today's work needs, and it stays off otherwise, like the lights in a house.

**Who:** a web developer on Windows who wants PostgreSQL, MySQL or Redis for local work, without Docker or WSL. Technical,
but skimming. **The moment:** you sit down to work on one project and need its database now, not all of them all day.

**The problem to show:** the usual installers set a database up as a Windows service that starts with the PC. Three
databases installed means three running all day, whether you work on their projects or not. Turning one off means opening
Windows' Services list as administrator, each time.

## The copy (facts are final; a variant may shorten, not add)

- **Title tag:** PostgreSQL, MySQL and Redis on Windows without Docker | Khidmat
- **H1 (default, b and c):** Turn on only the database you need. **a** tests a more specific one: Databases that don't start with
  Windows
- **Sub:** PostgreSQL, MySQL and Redis on Windows, each with a switch. No Docker, no WSL.
- **Button:** "Download for Windows" →
  `https://github.com/MrErrorSan/khidmat/releases/download/v0.0.1/Khidmat-Setup-0.0.1.exe`. Beside or under it, small: "Free.
  Version 0.0.1, a test release, 6 MB." (Released 30 December 2026. The link names the version, so it goes stale at 0.0.2 unless
  the release also attaches a version-free file: owner's call.)
- **Install section:** heading "Install Khidmat", the same button, "It installs for you only and needs no admin rights.", and
  what Windows shows because the setup isn't code-signed yet: "Windows protected your PC", More info, Run anyway (drawn as
  the real blue dialog, with the two places to click marked). Link: "All releases" →
  `https://github.com/MrErrorSan/khidmat/releases`.
- **Story facts:**
  - Problem: "Installed the usual way, they all start with Windows."
  - Khidmat: "With Khidmat, nothing starts by itself." Services are set to manual start; Khidmat never starts or stops one
    by itself.
  - One switch: "Need MySQL? Switch it on." No permission prompt for that after set-up. The rest stay off.
  - Databases: click the service to see its databases: name, size, when it last changed. Open one in DBeaver, or copy its URL:
    `mysql://root:root@127.0.0.1:3306/shop_local`
  - Done: "Switch it off when you're done." One at a time, or Stop all. From the tray too.
  - Install: one button per service. Windows asks for permission once for each install. PostgreSQL comes with pgvector built.
- **What it can install:** PostgreSQL 18 with pgvector (port 5432). MySQL 8.4 LTS (3306). Redis, as Memurai Developer,
  which is Redis-compatible (6379). Tools: PHP 8.4 with Composer, and DBeaver Community (opens the PostgreSQL and MySQL databases, not Redis).
- **Will it work for me?**
  - Yes: Windows 11, or Windows 10 version 1809 or later, 64-bit, with winget (it comes with "App Installer" from the
    Microsoft Store).
  - PostgreSQL's first install needs about 3 GB free: pgvector is built with Visual Studio Build Tools, installed once.
  - Not for: Mac (not planned), Linux (planned for 0.2), several versions of one database side by side, or anything others reach
    over a network.
- **Honest limits:** Every service listens on 127.0.0.1 only. The logins are dev defaults: PostgreSQL `postgres` /
  `postgres`, MySQL `root` / `root`, Redis has no password. Keep it to local work. Memurai's free edition stops every 10
  days; start it again from Khidmat. Quitting Khidmat leaves running services running. A test release, not code-signed yet:
  Windows may warn, choose More info, then Run anyway.
- **Light:** about 14 MB of memory in the tray. (0.0.1 notes. Use at most once, inside a sentence.)
- **From source** (folded `<details>`, "Build it from source"): Rust 1.100, then `cargo build --release`.
- **Footer:** "Free software under the GPL." "Khidmat (خدمت) is Urdu for service." "An independent project, not affiliated
  with PostgreSQL, Oracle, Redis, Memurai, DBeaver, PHP or Microsoft. Their names are their owners' trademarks."

## Same in every variant

- **Type: Golos Text** (`assets/fonts/golos-text.woff2`, variable 400 to 900, OFL). Paratype drew it for state and social
  *service* websites, and "service" is this app's name. Closed, sturdy shapes that stay clear at small sizes beside
  Segoe UI. Urdu: Noto Nastaliq Urdu (`noto-nastaliq-khidmat.woff2`, only the letters of خدمت). Code: `Consolas, monospace`.
- **Logo:** always `assets/logo.svg` through `<img>`, so that one file swaps it everywhere. It has no tile. Never
  redraw it inline.
- **App pictures:** `assets/app/<state>-light.webp` and `-dark.webp`, 878 x 1115, which is the 440 x 558 px window at 2x **without
  its title bar** (the capture has the old logo there). Draw the title bar in HTML: 32 px high, `#f3f3f3` (dark `#202020`),
  `logo.svg` 16 px, "Khidmat" in 12 px Segoe UI, minimise/maximise/close as thin Windows 11 glyphs, 8 px window corners.
  States: `all-off`, `home` (PostgreSQL on), `mysql-starting`, `mysql-on`, `mysql-redis-on`, `mysql-dbs`,
  `mysql-dbs-menu`, `mysql-dbs-copied`, `add`, `add-installing`, `settings`, `home-setup`, `home-error`, `home-empty`.
- Header with the install link in reach. a and b tell the story on a pinned picture, one change per step; c scrolls normally. Still pictures without JS or motion.

## The variants

| | The one idea it tests | One reference, and what is taken from it |
|---|---|---|
| **a. The window** (safe) | The real app window, large, is the whole story: the page scrolls and the window is used | postgresapp.com: says what it is and shows the thing, in plain words, on white. Not its tabs, mascot or numbered circles |
| **b. The switchboard** | Databases are like the lights at home. A real-looking Pakistani wall switchboard, three rockers, one per database | panic.com/transmit: one solid, well-made object carries the page. Not its lettering or its flat grey |
| **c. One working day** | Time. The page is one day, 9:00 to 18:00, read downwards by ordinary scrolling (nothing is pinned): three tracks show what runs | E. J. Marey's printed train timetables: time runs across, ink on white, each line is a real thing. Not its sepia |

**What each tests.** a: is the plain app enough to explain it? b: does an everyday object explain it faster and make the page
memorable? c: does seeing the wasted hours sell it better than seeing the switch?

## Round 2 (31 December 2026)

The owner chose B's look and rejected its demo; every demo must be simple and show one core aspect. Two new demos, same facts:

- **b2, lamps:** one switch, one lamp. The wall at dusk, rendered with the round 1 path tracer (`assets/lamps/src`), one picture for each of
  the 8 combinations so the light is always right. Then the same wall in daylight with all three left on: the waste.
- **b3, your project:** `localhost:8000` shows a connection error until MySQL is switched on in the app's window beside it.

Neither has a pinned scroll story. Why, and what stays: [FLAWS.md](../FLAWS.md).
