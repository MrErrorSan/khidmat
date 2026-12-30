# Bug: quitting Khidmat stops the user's databases

- **Reported:** 2026-12-30, by the owner
- **Status:** fixed 2026-12-30, not committed yet. The "To decide" question at the end is still open.
  - **Checked by a test:** with an old config file (`stop_on_quit = true`), Quit asks for no service to stop. It failed before
    the fix and passes after. It uses a made-up running service, not a real one. `cargo fmt --check`, the workspace tests and
    clippy pass.
  - **Checked by reading only:** closing the window and opening Khidmat start and stop nothing; the uninstaller only ends
    `khidmat.exe`.
  - **Not checked:** the app itself wasn't run, so the "Done when" list with a real service running, how long Quit takes and
    how Settings looks are still to be tried. Updating can't be checked until the updater exists.
- **Found in:** 0.0.1 in development, `dev` at `6c6a07b`. Found by reading the code; not reproduced by running it
- **Impact:** quitting Khidmat stops every running database it manages, while other programs may be using them. It is on by
  default

## The rule

Khidmat is a graphical interface only. It shows what is installed and running, and does what the user presses.

**Khidmat never starts or stops a service by itself:** not when it opens, quits, updates, crashes or is uninstalled. A
service starts or stops only because the user pressed Start, Stop or Stop all, or asked to install or uninstall it.

This replaces decision D2 and acceptance line A9 in the [spec](../superpowers/specs/2026-12-14-khidmat.md).

## What happens now

1. PostgreSQL is running.
2. The user chooses Quit in the tray.
3. Khidmat stops PostgreSQL, waits up to 15 seconds, and exits.

**Expected:** Khidmat exits at once and PostgreSQL keeps running.

## Cause

It was built this way on purpose. The setting "Stop all services when Khidmat quits" is on by default
(`crates/khidmat-core/src/config.rs:38`), and `quit()` in `crates/khidmat-app/src/controller.rs:1075` acts on it.

## Fix

Remove the setting and the behaviour, not just the default. Change the spec lines first, as `CLAUDE.md` asks.

| Where | Change |
|---|---|
| `docs/superpowers/specs/2026-12-14-khidmat.md` | D2 (line 30), the goal on line 58, A9 (line 86): state the rule above |
| `docs/superpowers/specs/ui/UI-SPEC.md` | Remove the switch (line 210) and the "stopping services…" tooltip (line 228) |
| `docs/superpowers/specs/ui/khidmat-ui.html` | Remove the switch (line 480) |
| `crates/khidmat-app/src/controller.rs` | `quit()` only ends the app. Remove `QUIT_CAP`, `quitting` and the `stop-on-quit` action |
| `crates/khidmat-app/src/view.rs`, `app.rs`, `ui/main.slint`, `ui/types.slint` | Remove the setting, its text and the tooltip |
| `crates/khidmat-core/src/config.rs` | Remove `stop_on_quit` and change its tests. A config file that still has the line must load |
| `README.md` line 27, `docs/releases/0.0.1.md` line 8 | They say quitting stops the services |

**Keep:** Stop all in the tray, because the user presses it. Services also stay on Manual start, so Windows doesn't start
them either.

## Done when

- With a service running, each of these leaves it running: Quit, closing the window, ending Khidmat in Task Manager, updating
  Khidmat, and uninstalling Khidmat.
- Opening Khidmat starts nothing.
- The setting is gone from the window, and an old config file with `stop_on_quit = true` loads and has no effect.
- Quit takes no noticeable time.

## Why it matters for auto-update

The planned updater closes and reopens Khidmat. With this fixed, an update can't interrupt a database. Fix this before the
updater is added.

## To decide: Set up also stops a running service

When the user presses **Set up** on a database that is already running, Khidmat stops it and changes it to Manual start
(`service_setup()` in `crates/khidmat-app/src/helper.rs:801`). The user did press a button, but the button doesn't say so.

**Suggested:** leave a running service running, and say on the button's prompt that Windows will no longer start it by itself.
Check first whether anything in setup needs it stopped.
