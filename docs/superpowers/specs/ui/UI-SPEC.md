# Khidmat UI spec

Every window, state and string, word for word. The build uses these strings exactly. Where the build has to differ,
edit this file first (with the date and the reason), then the code.

**Visual reference** (2026-12-14, owner chose variant A of round 1): [khidmat-ui.html](khidmat-ui.html), the
approved mock: one card per section with hairline-divided rows, `⋯` always visible. The round's brief is in
[history/BRIEF.md](history/BRIEF.md) (the variant files were removed once A was chosen). Logo and brand colour: [../brand/BRAND.md](../brand/BRAND.md). Where the mock and this file
differ in a string, this file wins.

## Principles (the owner's, binding)

- Simple and clean: one window, no tabs, no dashboards, no charts.
- No terminal, no commands to remember: every action is a button or a switch.
- Services are off unless the owner turned them on.
- Small: nothing on screen that needs a timer while the window is hidden.

## Windows and sizes

- **One window**, `Khidmat`, 440 × 560 logical px at first open, min 400 × 420, resizable, remembers nothing.
  Opens centred on the primary screen's work area. Light or dark follows Windows. Fluent tokens from
  `ui/theme.slint` (Raasta's).
- **Accent** (2026-12-14, owner: "by default use the purple brand color as accent and user can … say use system
  colors"): plum from [BRAND.md](../brand/BRAND.md) by default (`#7d3c8f` with white text in light, `#d2a4e2` with
  black text in dark); the Windows accent when Settings › `Use the Windows accent colour` is on (D18). Every
  "accent" in this file means this colour.
- Four **views** in that window: Services (home), Databases, Add, Settings. Databases, Add and Settings have a
  back button (`chev-left` icon, accessible name "Back") left of their title; Esc also goes back.
- **Closing** the window hides it and drops it (RAM); Khidmat stays in the tray. The first close ever shows a tray
  notification, once:
  - Title: `Khidmat is still running`
  - Text: `It's in the tray. Right-click the icon to start or stop services, or to quit.`
- One **dialog** style (modal card over the view, Raasta's `Dialog`): title, text, primary button, `Cancel`.

## Services (home)

**Header:** `Khidmat` (title), then the count line under it, then on the right `Stop all` (secondary button), a
`plus` icon button (accessible name and tooltip `Add services and tools`) that opens **Add**, and a gear icon button
(accessible name `Settings`). (2026-12-14, owner: the full-width footer button moved here as an icon.)

- Count line: `Nothing running` · `1 running` · `{n} running`.
- The count line counts Running services only.
- `Stop all` stops every Running and Starting… service; it is disabled when none is Running or Starting… (2026-12-14, owner accepted the mock round's gap fixes).

**Section `Services`** — one row per installed catalog service, in catalog order:

```
[icon]  PostgreSQL 18                         ● Running   [switch]   ⋯
        18.7 · port 5432
```

- Left: service icon (`database` for PostgreSQL / MySQL, `bolt` for Redis), name, and the secondary line
  `{version} · port {port}`.
- Status, right of the name, dot + word: `Running` (success colour), `Stopped` (secondary), `Starting…` and
  `Stopping…` (accent, dot pulses), `Error` (error colour).
- Switch: on = Running/Starting…, off = Stopped/Stopping…. Disabled while Starting…/Stopping….
- Clicking the row (not the switch or `⋯`) opens **Databases** for that service. A row that shows `Set up` or the
  helper's progress doesn't open it (2026-12-14, UI audit M2: its `Start {name}` can't work until it's set up).
  The row takes keyboard focus (Enter or Space opens it); its accessible name is `{name}, open databases`, as in the
  approved mock, and the switch's is `{name}` (2026-12-14, UI audit m3: the row and the switch had the same name).
- `⋯` menu (accessible name `More for {name}`):
  - `Open in DBeaver` (disabled with tooltip `Install DBeaver from Add` when DBeaver is missing)
  - `Copy connection URL`
  - `Open logs`
  - separator
  - `Uninstall…`

**Row states**

| State | Secondary line | Right side |
|---|---|---|
| Set up, stopped | `{version} · port {port}` | `● Stopped`, switch off |
| Set up, running | `{version} · port {port}` | `● Running`, switch on |
| Starting / stopping | same | `● Starting…` / `● Stopping…`, switch disabled |
| Installed, not set up (D9) | `Installed · not set up yet` | `Set up` (accent button), no switch |
| Error after an action | same + error line below the row | `● Error`, switch off (access denied: `Set up` instead of the switch) |
| Helper running for it | the helper's current progress line: `Waiting for permission…`, then `Setting up…` or `Uninstalling…` | indeterminate bar under the row, no switch |

A not-set-up row's `⋯` menu has only `Open logs`, separator, `Uninstall…`. A row whose helper is running has no `⋯`. (2026-12-14, owner accepted the mock round's gap fixes).

**Error lines** (under the row, error colour, then a `Details` link that opens the newest job or service log):

- Port taken: `Port {port} is in use by another program.`
- Didn't start in time: `It didn't start in time.`
- Not set up (access denied): `Khidmat can't control this service yet. Use Set up.`
- Anything else: `It stopped with an error.`

When the helper fails for a row (2026-12-14, build: this file had no line for it): a failed Set up shows the
not-set-up line `Khidmat can't control this service yet. Use Set up.` with `Set up`; a failed uninstall shows
`It stopped with an error.`; both with `Details` opening the job log. A declined UAC prompt puts the row back as it
was, with no error line. A tool's uninstall shows no progress (tool rows have no busy state); the row goes when it's
gone.

After `Copy connection URL`, the secondary line shows `Copied` for 2 s.

**Section `Tools`** — PHP and DBeaver when installed:

| Tool | Secondary line | `⋯` menu |
|---|---|---|
| `PHP 8.4` | `{php version} · Composer {composer version}` (or `{php version}` without Composer) | `Open php.ini`, `Open PHP folder`, separator, `Uninstall…` |
| `DBeaver` | `{version}` | `Open DBeaver`, separator, `Uninstall…` |

**Empty states**

- No service installed: in the Services section, `No services yet.` and under it
  `Add PostgreSQL, MySQL or Redis to get started.`
- No tool installed: the Tools section is hidden.

**Uninstall dialog**

- Title: `Uninstall {name}?`
- Text (PostgreSQL, MySQL): `This removes the program. Your data stays in {data folder}.` — the catalog's `data`
  folder: `C:\Program Files\PostgreSQL\18\data` (EDB's uninstaller leaves it; spec Q6),
  `C:\ProgramData\Khidmat\mysql\data`.
- Text (Redis): `This removes Redis (Memurai). Its data is removed too.` (2026-12-14, owner accepted the mock round's gap fixes).
- Text (tools): `This removes {name} from this PC.`
- Buttons: `Uninstall` (primary), `Cancel`.

## Databases

**Header:** back, title `{service name}`, secondary line `Databases · 127.0.0.1:{port}`; on the right a `Refresh`
icon button (accessible name `Refresh`).

**Server login line** (above the list, secondary text): `Signed in as {user}` and an `Edit` link that opens the
login dialog for the server (all databases without their own login use it).

Rows are sorted by name, case-insensitive (2026-12-14); Redis rows by number, so `db2` comes before `db10`
(2026-12-14, build: text order would put `db10` first).

**PostgreSQL and MySQL rows:**

```
dipgos_dev                                          ⋯
Owner dipgos · 84 MB · Changed 2 h ago · Login dipgos
```

- Name (body), then the secondary line made of these parts joined by ` · `:
  - `Owner {owner}` (PostgreSQL only)
  - size: `{n} KB` / `{n} MB` / `{n.n} GB` (1024-based, no decimals under GB)
  - last update (D16): `Changed just now` (< 1 min), `Changed {n} min ago`, `Changed {n} h ago`,
    `Changed {n} d ago`, `Changed {yyyy-mm-dd}` (≥ 30 d), or `No changes seen yet`
  - `Login {user}` only when the database has its own login (D17)
- `⋯` menu (accessible name `More for {database}`): `Open in DBeaver`, `Copy connection URL`, `Edit login…`, and
  `Use server login` when it has its own.
- A row whose login failed: secondary line `Login failed for {user}` in error colour, menu unchanged.
- After `Copy connection URL`: secondary line shows `Copied` for 2 s.

**Redis rows:** `db{n}` and `{keys} keys` (`1 key`); `⋯` menu: `Copy connection URL`
(`redis://127.0.0.1:6379/{n}`) only — DBeaver Community has no Redis driver, so Redis never shows `Open in DBeaver`
(here or on its service row). Redis has no server login line. Only databases that hold keys; none → the empty state.

**States**

| State | Shows |
|---|---|
| Reading | indeterminate bar under the header, the previous list (or nothing) below |
| Server stopped | `{name} is stopped.` and an accent button `Start {name}`; after it starts, the list is read |
| Empty | `No databases yet.` and `Create one in DBeaver, then press Refresh.` |
| Client missing | `Can't find {psql.exe / mysql.exe / memurai-cli.exe}. Reinstall {name} from Add.` |
| Server login failed | `Khidmat couldn't sign in as {user}.` and an `Edit login` button |
| Timed out | `{name} didn't answer in 5 seconds.` and a `Try again` button (2026-12-14, final review: also shown for a read error that is neither a refused login nor a stopped server, e.g. a dropped connection; Redis never shows Server login failed) |

**Login dialog** (`Edit login…` on a database, or `Edit` on the server line)

- Title: `Login for {database}` / `Login for {service name}`
- Fields: `User`, `Password` (masked, with a show toggle, accessible name `Show password`).
- Buttons: `Save` (primary), `Cancel`; for a database that has its own login also `Use server login` (left).
- `Save` tries the login once; on failure the dialog stays open with `That login didn't work.` under the fields.
- A user or password with `|` or `=` in it isn't saved: the dialog stays open with
  `That login has a | or = in it, which DBeaver can't take.` under the fields (2026-12-14, build: the plan's
  `Conn` error had no place in this file; DBeaver's `-con` can't escape them).

## Add

**Header:** back, title `Add services and tools`.

One row per catalog item, in this order and with these descriptions:

| Name | Description |
|---|---|
| `PostgreSQL 18` | `With pgvector. Port 5432.` |
| `MySQL 8.4 LTS` | `Port 3306.` |
| `Redis (Memurai)` | `Redis-compatible. Port 6379. The free edition stops every 10 days; start it again here.` |
| `PHP 8.4` | `With Composer and the common extensions.` |
| `DBeaver Community` | `Database client for all of the above.` |

Right side: `Install` (accent button), or `Installed` (secondary text, no button).

**While installing** (one at a time; other `Install` buttons disabled with tooltip `One install at a time`): an
indeterminate bar under the row and the current step:

- `Waiting for permission…` (before the UAC prompt is answered)
- `Installing Visual Studio Build Tools (once, about 3 GB)…` (PostgreSQL only, when missing)
- `Downloading and installing…`
- `Setting up…`
- `Building pgvector…`
- `Done` (2 s, then the row shows `Installed`)

**Install errors** (under the row, error colour, `Details` link opens the job log):

- UAC declined: `Permission wasn't given.`
- winget missing: `Windows Package Manager (winget) is missing. Install "App Installer" from the Microsoft Store.`
- Anything else: `Couldn't install. {last line from the job log}`; when the log has no line, the last part is
  `The helper ended with code {n}.` or `Windows error {n}.` (2026-12-14, build: the helper can end before writing)

## Settings

**Header:** back, title `Settings`.

- Switch `Start Khidmat with Windows, in the tray` — off by default. (2026-12-30: the switch above it, for stopping the
  services on quit, is gone; D2.)
- Switch `Use the Windows accent colour` — off by default (D18; added 2026-12-14). Takes effect at once.
- Section `About` (2026-12-30: rows 1 and 2 changed for [auto-update](../2026-12-30-auto-update.md); the mock doesn't show
  them):
  1. `Khidmat {version}` with the check's result under it (secondary text, none when there is nothing to say). On the right,
     the **update button** while there is news, then `Check now` (secondary button, disabled during a check).
  2. Switch `Update automatically`, on by default.
  3. Links `Open log folder`, `Source on GitHub`.

  A copy that can't update itself (not installed by the setup, or built without keys) has no `Check now` and no row 2.

**The check's result**

| When | Text |
|---|---|
| Checking | `Checking for updates…` |
| Nothing newer | `You have the latest version.` |
| Check now or Try again failed | `Couldn't check for updates on GitHub.` (a failed automatic check says nothing) |
| An update is ready | `{new} is ready and will be installed the next time Khidmat starts.` |
| It didn't install | `The update to {new} didn't install.` |
| This copy can't update itself | `This copy doesn't update itself.` |

**The update button** is an icon button; its accessible name and tooltip are the panel's title. A click opens the
**panel**, drawn like the `⋯` menu's popup, under the button (above it when there is no room). Esc or a click outside only
closes the panel. Its cross (accessible name and tooltip `Dismiss`) also hides the button for that version.

| News | Icon | Title | Text | Buttons |
|---|---|---|---|---|
| Ready | down arrow, accent | `Khidmat {new} is ready` | `It will be installed the next time Khidmat starts.` | `Restart now` (accent), `What's new` |
| Updated | check mark, success colour | `Khidmat was updated to {version}` | none | `What's new` |
| Failed | exclamation mark in a circle, error colour | `Khidmat {new} didn't install` | `You still have Khidmat {version}.`, or `Couldn't check for updates on GitHub.` after a failed Try again | `Try again` (accent; `Checking…`, disabled, during a check), `Download` |

- `What's new` and `Download` open that version's release page.
- `Restart now` is disabled while a helper job runs. Once it is pressed, `Install`, `Set up` and `Uninstall…` are disabled
  as during a job, until Khidmat closes or the update turns out not to start.

## Tray

- Icon: the Khidmat logo ([BRAND.md](../brand/BRAND.md)); badge (Raasta's `tray.rs`) **Check on green** when ≥ 1 service runs, **Off on grey** when none.
- Tooltip: `Khidmat · nothing running` / `Khidmat · {n} running`.
- Left click: open the window.
- Menu:
  - only when an update is ready: `Restart to update to {new}`, then a separator; disabled as `Restart now` is (2026-12-30)
  - one item per set-up service: `Start {name}` / `Stop {name}`; `{name} (starting…)` / `{name} (stopping…)` disabled
    while it changes; not-set-up services are left out
  - separator (only when at least one service is listed above; 2026-12-14, UI audit n5)
  - `Stop all` (as the window's: Running and Starting…; disabled when none)
  - `Open Khidmat`
  - separator
  - `Quit`
- Quit: no dialog; Khidmat exits at once and running services keep running (A9; 2026-12-30: was a "stopping services"
  tooltip while they stopped; D2).

## Not in the app (decided; don't add)

- Creating/dropping databases or users, SQL console, table browsing.
- Port or version pickers, several versions of one service.
- Notifications other than the first-close one.
- Virtual hosts, web server controls.
