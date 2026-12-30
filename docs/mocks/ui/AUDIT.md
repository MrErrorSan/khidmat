# Khidmat UI audit and two proposals, 30 December 2026

**Pictures:** [index.html](index.html) shows the app today beside both proposals. [a.html](a.html) and [b.html](b.html) are
working mocks with every state, in light and dark, at 440 × 560 and 400 × 420.

**My recommendation: B, by a small margin.** Fix problems 1 to 5 below first, whichever design you pick. The two worst are not
about looks: Khidmat can say "Nothing running" while a database runs, and Set up then stops that database without saying so.

| | Idea | Weak spot |
|---|---|---|
| **A** (safe) | Your approved window. What runs is bold and plum, the status word moves under the name, and a small arrow beside the name shows that a row opens | The arrow is a quiet hint: nothing says that it leads to databases |
| **B** (recommended) | The title counts what runs. Each running service has a **Databases** button. Every service is a card of one height | It changes more of UI-SPEC, and the row no longer shows the exact version (18.7) |

**What a click gives you**

| You want | Today | A | B |
|---|---|---|---|
| A running server's databases | 1 click, on a row that doesn't show it opens | 1 click on the row, with an arrow | 1 click on **Databases** |
| One database's URL (`…/shop_local`) | 3 clicks | 2 clicks: the row, then copy | 2 clicks: **Databases**, then copy |
| The server's URL | 2 clicks | 2 clicks | 2 clicks |

The server's URL ends in `/postgres` for PostgreSQL and has no database name for MySQL, so it isn't what a project needs. Both mocks
call it `Copy server URL`.

**Why still B:** the first round of B had a one-click Copy URL on the card and I recommended it for that. It copied the server's
URL, so that reason was wrong and the button is gone. A and B now take the same number of clicks. What is left for B: the button
says where it leads, the title answers "what is running", errors take less room (at 400 × 420 three of them nearly fit, where A needs
scrolling), and Restart now is in the update's row. Both designs keep the rows still when you flip a switch, and both show three
running services and the tools at 400 × 420. If you want the fewest changes to what you approved, take A.

## What was checked

- The `.slint` files, `view.rs`, and the parts of `controller.rs` and `helper.rs` behind each finding.
- The current build in its sample states, light and dark, at 440 × 560 and 400 × 420, at 2× scale.
- Slint 1.18.1's own source, for what its software renderer and tray can draw.
- **Not checked:** real services, 150 % scaling on a real screen, a screen reader, the real tray menu, High Contrast.
  Findings marked *(code)* come from reading, not from seeing them happen.

## Problems, worst first

Line numbers are for the working tree of 30 December 2026. `ui/` and `src/` are in `crates/khidmat-app/`.

### 1. "Nothing running" while a database is running *(code)*

- **Where:** `src/controller.rs:68` turns any service that needs Set up into `NotSetUp` and drops its state.
  `src/view.rs:565` then always writes `Installed · not set up yet`. `src/view.rs:279` doesn't count it.
- **What happens:** PostgreSQL was installed by its own setup and starts with Windows. Khidmat shows "Nothing running", the tray
  badge is grey, and the port is in use.
- **Fix:** keep the state. Show `Running · not set up yet` and count it. In both mocks.

### 2. Set up stops a running database without saying so *(code)*

- **Where:** `src/helper.rs`, `service_setup()` calls `stop_service`. The button is at `ui/main.slint:166`. It is the open question in
  [docs/bugs](../../bugs/2026-12-30-quitting-stops-services.md).
- **What happens:** you press Set up, accept the Windows prompt, and programs that use the database lose it. Because of problem 1
  you had no sign that it was running.
- **Fix:** leave it running, as the bug note suggests, and ask first with the app's own dialog. The mocks assume this. If
  setup really has to stop it, the last sentence must become "It is running and will be stopped."

### 3. The ⋯ menu can't be used from the keyboard *(code)*

- **Where:** `ui/controls.slint:359` (`MenuRow` has a `TouchArea` and no `FocusScope`) and `:426` (the menu handles only Esc).
- **What happens:** Enter opens the menu, then no key can choose anything. Copy connection URL, Open in DBeaver, Open logs, Edit
  login and Uninstall can't be reached.
- **Fix:** Up, Down, Home, End and Enter, with the first item focused on opening. Try it in the mocks. B also takes the three common
  actions out of the menu.

### 4. The first screen has no button

- **Where:** `ui/main.slint:554`.
- **What happens:** a new user reads "Add PostgreSQL, MySQL or Redis to get started." and has to guess that it means the small +.
- **Fix:** an accent button in that card, with the + button's own words: `Add services and tools`.

### 5. "Port 5432 is in use by another program" doesn't say which

- **Where:** `khidmat-core/src/svc.rs:100`. `src/controller.rs:125` already has the program's process id and throws it away.
- **What happens:** the user needs a terminal to find it, which the app promises they won't. `Details` opens a log that doesn't
  say either.
- **Fix:** `Another program (postgres.exe) is using port 5432. Stop it, then try again.` Without the name when
  Windows won't give it. The timeout line gets `Try again.` too.

### 6. The most wanted action is hidden, and so is the way to the databases

- **Where:** `src/view.rs:528` (URL in the ⋯ menu); `ui/main.slint:109` (the whole row is a click target, with only a faint hover).
- **What happens:** a database's URL takes three clicks. The two-click one on the service's menu has the same name but leads to
  the server only. That a row opens anything is found by accident.
- **Fix:** A adds an arrow beside the name. B replaces the hidden click with a Databases button; for a stopped server, Databases is in
  ⋯. Both put a copy button on every database row.

### 7. Which service runs can't be seen at a glance

- **Where:** `ui/main.slint:146` (every name has the same weight), `:162` (`Status`), `:178` (switch).
- **What happens:** the dot, the word and the switch say the same thing at the right edge, while the names, which are what you scan,
  all look alike.
- **Fix:** bold name and plum icon when it runs. One status word, under the name. The dot goes.

### 8. "Nothing running" while one is starting

- **Where:** `src/view.rs:430`; seen in the `home-busy` state, where Stop all is enabled at the same time.
- **Fix:** the header says `Starting…` until something runs.

### 9. Grey Install and Set up buttons are hard to read

- **Where:** `ui/controls.slint:180` and `:194`. Contrast is 2.5:1 in light and 3.2:1 in dark. WCAG exempts disabled buttons, but
  here they stay that way for minutes. A disabled Set up also gives no reason (`ui/main.slint:168` passes no `tip`).
- **Fix:** secondary text on the light "pressed" fill (5.2:1 and 6.0:1), and the existing tip `One install at a time`.

### 10. An update takes three steps to act on

- **Where:** `ui/controls.slint:494`. The row says that 0.0.2 is ready, then an unlabelled arrow opens a panel that says it again and
  covers the first text. Check now stays beside it with nothing left to check.
- **Fix:** B puts Restart now and What's new in the row. A keeps your approved button and panel.

### 11. Open in DBeaver is offered while the server is off *(code)*

- **Where:** `src/view.rs:520`. It is disabled only when DBeaver is missing.
- **What happens:** DBeaver opens with a connection that can't work.
- **Fix:** disabled, with the reason `Start MySQL 8.4 first`.

### 12. Add promises something DBeaver can't do

- **Where:** `data/catalog.toml:94`, the sample at `src/view.rs:1178`, and UI-SPEC line 185: `Database client for all of the above.`
- **What happens:** Redis is above it in the list, and DBeaver Community has no Redis driver. UI-SPEC says so itself, under Redis rows. PHP
  isn't a database either.
- **Fix:** `Database client for PostgreSQL and MySQL.`

### 13. Small things that look unfinished

| What | Where | Fix |
|---|---|---|
| `Edit` sits 1 to 2 px higher than "Signed in as root" | `ui/main.slint:619` | Same baseline |
| Install buttons end 8 px further right than the word Installed | `ui/main.slint:298` and `:349` | One right edge |
| The dialog's bottom corners are square inside a rounded border. The renderer can't clip to a rounded shape | `ui/controls.slint:765` | Give the footer its own bottom radius |
| The reading bar nearly touches the first card for Redis | `ui/main.slint:60` | Move it up 6 px |
| Beside Set up, the status dot is out of line with the other rows | `ui/main.slint:162` | Gone in both mocks |
| `Details` is far from the end of a two-line error | `ui/main.slint:84` | Put it under the text when it wraps |
| PostgreSQL and MySQL have the same icon | `src/view.rs:1094` | A second plain outline for MySQL, no logos |
| Tools take as much room as services, and most of their menu is Uninstall | `ui/main.slint:210` | One line, 44 px |
| Text at 13 px and card corners at 6 px, which Windows 11 doesn't use | `ui/controls.slint:113`, `:193`, `:586`, `:759`; `ui/theme.slint:38` | 12 or 14 px text, 4 px corners |
| "Khidmat" is written twice, in the title bar and right under it | `ui/main.slint:523` | B uses the line for the count |

### Looked at, and left alone

- **The half-empty window.** True with five rows, but the error state fills 541 of 560 px today. The room is needed.
- **Only Uninstall in most menus.** It is rarely used, so behind ⋯ is right.
- **Redis stopping after 10 days shows as Stopped.** You decided this (D4), and Add explains it.

## The audit of 14 December: what is fixed now

| Item | Now |
|---|---|
| B1 ⋯ items did nothing | Fixed for the mouse (`ui/controls.slint:458`); a copy worked in the current build. The keyboard is problem 3 |
| M1 reason hidden behind the menu | Fixed (`ui/controls.slint:465`) |
| M2 not-set-up row opened Databases | Fixed (`ui/main.slint:110`) |
| M3 tooltips stayed | Fixed *(code)* (`ui/controls.slint:70`, `ui/main.slint:479`) |
| m1 Esc, m2 focus in dialogs, m3 rows by keyboard | Fixed *(code)* |
| m4 no sign while starting from Databases | Fixed *(code)* (`src/view.rs:733`) |
| m5 silent Save, m6 empty password, m7 dead buttons | Fixed *(code)*. m7's Set up still gives no reason, see problem 9 |
| m8 broken folder path | Fixed, seen in the dialog |
| n1 status dots out of line | Partly: still out of line beside Set up |
| n2 wide window | Not changed, and not judged again |
| n3 disabled buttons, n4 Details | Not changed. Problems 9 and 11 |
| n5 to n8 | Fixed or settled in the documents *(code)* |

## Conflicts with the spec: yours to decide

Nothing here is in UI-SPEC yet. Each needs your yes before it is built.

| # | UI-SPEC says | Proposed | In |
|---|---|---|---|
| 1 | `Installed · not set up yet` always | `Running · not set up yet` when it runs | A, B |
| 2 | The count is Running services only, and those are set up | Also count one that isn't set up. Stop all can't stop it, so when it is the only one the disabled button says `Set up MySQL 8.4 to stop it here` | A, B |
| 3 | Set up goes straight to the Windows prompt | A dialog first: `Set up {name}?` / `You'll be able to start and stop it here. Windows won't start it by itself any more.` and, when it runs, `It keeps running.` One more click. D9 says "stopped", so D9 changes too | A, B |
| 4 | `Port {port} is in use by another program.` | `Another program ({program}) is using port {port}. Stop it, then try again.` And `It didn't start in time. Try again.` | A, B |
| 5 | `Nothing running` until one runs | `Starting…` when nothing runs yet and one is starting | A, B |
| 6 | Dot and word right of the name | The word starts the second line, and there is no dot | A, B |
| 7 | The dot pulses while starting | The thin bar that installs already use | A, B |
| 8 | Empty state is text only | Plus the button `Add services and tools` | A, B |
| 9 | Copy connection URL is in the database ⋯ menu | Also a copy button on the row, with that name as its tooltip | A, B |
| 10 | No reason on a disabled Set up | `One install at a time` | A, B |
| 11 | `database` icon for MySQL | A new `server` outline | A, B |
| 12 | Tool rows have two lines | One line, same words | A, B |
| 13 | Tray tooltip `Khidmat · {n} running` | `Khidmat · PostgreSQL 18, MySQL 8.4 running` | A, B |
| 14 | `Copy connection URL` on a service | `Copy server URL`. A database keeps `Copy connection URL` | A, B |
| 15 | `Open in DBeaver` on a stopped service works | Disabled, with `Start {name} first` | A, B |
| 16 | `Database client for all of the above.` | `Database client for PostgreSQL and MySQL.` | A, B |
| 17 | 13 px text in links, small buttons and dialogs; 6 px card corners in `theme.slint` | 12 or 14 px; 4 px corners | A, B |
| 18 | Nothing marks a row that opens | An arrow beside the name | A |
| 19 | Title `Khidmat`, section `Services` | The count is the title. No `Services` heading | B |
| 20 | One card per section | One card per service, 4 px apart. This replaces the variant you approved on 14 December | B |
| 21 | Clicking a row opens Databases | A `Databases` button while it runs, and `Databases` first in ⋯ while it doesn't | B |
| 22 | `{version} · port {port}` | `Running · port 5432`. The exact version makes the line too long beside the button | B |
| 23 | `Error` is written out | The error line replaces the second line. Screen readers still get the word | B |
| 24 | Update button and panel, also in the auto-update design | `Restart now` and `What's new`, or `Try again` and `Download`, in the row. No panel, no Dismiss, no Check now while there is news | B |

**Calls that both keep:** one window, no tabs or charts, plum or the Windows accent (D18), databases read only when opened (D15), RAM
(D13), and the "Not in the app" list. Showing databases on the main window was left out because it would read the servers
each time the window opens, which breaks D15.

## Can Slint build it?

Yes, from what the app already uses: rectangles, borders, text, paths and the switch's `animate`. Three limits found in Slint 1.18.1:

- **No shadows.** The software renderer's shadow function is empty, so the app's `drop-shadow` lines draw nothing. The mocks have none.
- **No rounded clipping.** A coloured part at a card's corner needs its own radius.
- **No check marks in the tray menu.** On Windows the menu ignores `checked`, so the tray keeps `Start` and `Stop`. Windows draws that menu,
  and the mock is only a likeness of it.

The starting bar animates only while a service changes, as the pulsing dot does today. RAM wasn't measured; B adds up to three
buttons to the window, so run `scripts/measure-ram.ps1` after building it.

## Notes on the mocks

- Colours are from `theme.slint`. Corners are 4 px on controls and cards, 8 px on the window, dialogs and menus. `theme.slint` has 6 px for
  cards with no reason given, so I took the Windows value. Text is 12, 14 or 20 px. The title bar is Windows' own. The logo comes from `../site/assets/logo.svg`, so a new one shows
  up by itself.
- Database names are made up. Some of today's pictures have other services on than the mocks, because they are real captures.
- The switch's knob is 12 px in both positions, as in Windows. Today it grows to 14 px when on (`ui/controls.slint:280`).
