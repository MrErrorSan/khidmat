# Khidmat mocks: brief (round 1)

> **Outcome (2026-12-14):** the owner chose Variant A; it became [../khidmat-ui.html](../khidmat-ui.html) (plum
> accent, the Add button moved to the header as an icon). Variants B and C were deleted.

Shared facts for every variant. Each variant is one self-contained HTML file in this folder.

## Intent

Khidmat is a small Windows 11 tray app. One window (440 × 560 logical px at first open, min 400 × 420) with four
views: **Services** (home), **Databases**, **Add**, **Settings**, plus a tray menu. The one user is a developer who
wants to turn local PostgreSQL / MySQL / Redis on and off without commands, and copy or open a database in DBeaver.
Primary action on the home view: the **switch** on each service row.

## Sources of truth (read these before writing)

- `docs/superpowers/specs/ui/UI-SPEC.md`: every view, state and string, **word for word**. Use its strings exactly;
  add no text, panel or feature it doesn't have. No tabs, dashboards or charts.
- `docs/superpowers/specs/2026-12-14-khidmat.md`: the spec (context only).
- `../raasta/docs/superpowers/specs/ui/raasta-ui.html`: the sibling app's approved mock. Reuse its **tokens** (the
  `:root` CSS variable block, light + dark + `[data-theme]`), its window frame/caption style, buttons, switch,
  menu, dialog card and 20-unit outline SVG icons. Khidmat must look like Raasta's sibling.
- `../raasta/crates/raasta-app/ui/theme.slint`: the same tokens as Slint (radius 6 px, text 14 px body, 12–13 px
  secondary, Segoe UI Variable / Segoe UI).

## Design rules

- Tokens from Raasta only (no new colours). Accent = Windows accent (`#0067c0` light, `#4cc2ff` dark). Status
  colours: success, error, accent (for Starting…/Stopping…, dot pulses), secondary (Stopped).
- Font: `"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif`. Body 14 px, secondary 12 px, title 20 px
  semibold, section labels 14 px semibold. Tabular figures for sizes, ports and counts.
- Spacing on a 4 px grid. Radius 6 px (cards 8 px max). At most two shadow levels (cards none or hairline; menus and
  dialogs one).
- Icons: inline SVG 20-unit outline paths, Raasta style. Needed: `database`, `bolt`, `chev-left`, `gear`, `plus`,
  `more` (⋯), `refresh`, `eye`, `php`/`code`, `dbeaver` (use a generic `table` or `app` glyph), `check`.
- Light and dark from the same variables, following the system, with a toggle in the mock's toolbar (outside the
  window).
- No phone width: this is a desktop window. Instead show the window at **440 × 560** and at its **min 400 × 420**
  (a width toggle in the toolbar), and make sure the longest strings don't break the row (the Memurai description,
  the winget error, `Installing Visual Studio Build Tools (once, about 3 GB)…`).

## Mock harness (same in every variant)

- A page around the window (Raasta mock's `--page` colour) with a toolbar: **View** (Services, Databases,
  Add, Settings, Tray menu), **State** (switcher for the selected view's states, list below), **Theme**
  (System/Light/Dark), **Size** (440 × 560 / 400 × 420).
- The window is interactive where cheap: switches toggle with Starting…/Stopping… for ~1 s then result; clicking a
  service row opens Databases; back / Esc returns; `⋯` opens its menu; `Uninstall…` and `Edit login…` open
  dialogs; `Copy connection URL` shows `Copied` for 2 s; Install runs through the install steps.

## Content (realistic, use these)

Services (catalog order): `PostgreSQL 18` — `18.1 · port 5432`; `MySQL 8.4 LTS` row name `MySQL 8.4` — `8.4.7 · port
3306`; `Redis (Memurai)` row name `Redis (Memurai)` — `4.1.2 · port 6379`.
Tools: `PHP 8.4` — `8.4.15 · Composer 2.9.2`; `DBeaver` — `25.3.0`.

PostgreSQL databases (signed in as `postgres`):
- `dipgos_dev` — `Owner dipgos · 84 MB · Changed 2 h ago · Login dipgos`
- `dipgos_test` — `Owner dipgos · 9 MB · No changes seen yet · Login dipgos`
- `chunker` — `Owner postgres · 1.2 GB · Changed just now`
- `chunker_eval_2026_embeddings_backup` (long name) — `Owner postgres · 312 MB · Changed 2026-10-02`
- `postgres` — `Owner postgres · 7 MB · Changed 14 d ago`
- one row in the "login failed" state: `legacy_crm` — `Login failed for crm_app` (error colour)

MySQL databases (signed in as `root`): `shop_local` (`48 MB · Changed 5 min ago`), `wordpress` (`22 MB · Changed 3 d
ago`), `laravel_app` (`640 KB · No changes seen yet`).
Redis: `db0` `1,284 keys`, `db1` `1 key`.

## States each variant must show (State switcher)

- **Services:** populated mix (PostgreSQL Running, MySQL Stopped, Redis Starting…); all stopped (`Nothing running`,
  `Stop all` disabled); one row per error line (port taken, didn't start in time, access denied, other) with
  `Details`; Installed, not set up (`Set up` button); helper running (progress line + indeterminate bar); `Copied`;
  no services (empty state, Tools hidden if none); `⋯` menu open (with DBeaver missing → disabled item and tooltip);
  Uninstall dialog (service text and tool text).
- **Databases:** PostgreSQL populated; MySQL populated; Redis populated; Reading (bar + previous list); Server
  stopped; Empty; Client missing; Server login failed; Timed out; row `⋯` menu; Login dialog (server, database with
  own login showing `Use server login` on the left, and the failed `That login didn't work.` state, password shown
  and masked).
- **Add:** default (PostgreSQL + DBeaver `Installed`, others `Install`); installing (each step selectable; other
  Install buttons disabled with tooltip `One install at a time`); `Done`; the three errors.
- **Settings:** default (two switches, About: `Khidmat 0.1.0`, the two links).
- **Tray menu:** a Windows 11 context menu with the UI-SPEC items for the populated state, plus the
  starting/stopping disabled variant, and the tooltip strings.

## What stays the same in every variant

Tokens, fonts, icons, strings, content, states, header layout (title + count line left; `Stop all` + gear right),
the full-width `Add services and tools` accent footer, the dialog style, the tray menu.

## The one idea each variant tests

- **Variant A — Grouped list (safe, closest to Raasta and Windows 11 Settings).** Each section (`Services`,
  `Tools`, database list, Add list, Settings) is **one card** with rows divided by hairlines. Comfortable rows
  (~60 px). `⋯` always visible. Status as dot + word right of the name block, before the switch.
- **Variant B — Card per row.** Each row is **its own card** (Fluent "settings card" stack, 4 px gaps), slightly
  taller (~68 px), status as a small tinted pill (dot + word on `success-bg` / `error-bg` etc.), error lines inside
  the card on an `error-bg` band. Tests whether per-row cards read clearer for few rows.
- **Variant C — Flat and compact.** **No cards**: rows sit straight on the window background, section labels as
  small caps-free 12 px secondary headers with a hairline, rows ~44 px, the version/port line beside the name where
  it fits, `⋯` revealed on hover/focus (always visible on the selected row). Tests whether a denser list fits more
  without the window growing.
