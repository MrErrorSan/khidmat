# Handoff: build Khidmat v1 (0.0.1)

For the session that builds Khidmat from the approved spec and plan. Nothing is built yet; the repo holds only
`CLAUDE.md` and `docs/`. Branch `dev`.

## What it is

A Rust + Slint tray app that installs, starts and stops local dev services (PostgreSQL 18 + pgvector, MySQL 8.4,
Redis via Memurai) and tools (PHP 8.4 + Composer, DBeaver), and lists each server's databases with login and last
update. v1 is Windows only; Linux follows in v0.2, so v1 keeps all OS code in `platform/` (D19).

## Read in this order

1. [CLAUDE.md](../../CLAUDE.md): the project rules (branches, commits, versions, privileges, UI, verify).
2. [Spec](specs/2026-12-14-khidmat.md): calls D0–D19, acceptance lines A1–A19, assumptions Q1–Q7, decision log.
3. [UI-SPEC](specs/ui/UI-SPEC.md): every view, state and string, word for word.
4. [Approved mock](specs/ui/khidmat-ui.html): the visual reference (open in a browser; View/State switcher). Where
   it and UI-SPEC differ in a string, UI-SPEC wins.
5. [BRAND.md](specs/brand/BRAND.md) and the two logo SVGs: logo, plum colours, tray icon rule.
6. [Plan](plans/2026-12-14-khidmat.md): todos and waves, sources to copy, pinned contracts, tests, verification.
   Keep each todo's `status` current.

## Decided late in the design session (already in the documents; don't reopen)

- **UI:** variant A (one card per section, hairline rows). The Add button is a `plus` icon in the Services header,
  between `Stop all` and the gear; there is no footer.
- **Accent (D18):** plum by default (`#7d3c8f` light / `#d2a4e2` dark), Settings switch
  `Use the Windows accent colour` (off) switches to the Windows accent. Every control takes the accent from
  `Theme`, never from Slint's `Palette` directly.
- **Logo:** خ with its dot drawn as a switch (BRAND.md). Since 2026-12-30 in nastaliq, plum, without a tile.
- **Shell (D11):** copy from **both** sibling apps. Raasta (`../raasta`): look, controls, theme, tray badge, window
  handling, Windows helpers. thinkvision-control (`../thinkvision-control`): the cross-platform `platform/` layout
  (one module per concern, `#[cfg(target_os)]` inside), `instance.rs`, `autostart.rs`, `data_dir()`,
  `clipboard.rs` with their Linux branches kept (macOS dropped), and the Linux Slint features. The plan's
  "Sources to copy from" table lists each file.
- **Linux-ready v1 (D19, A19):** catalog OS fields in `[item.windows]`; `khidmat-core` has no OS code; CI on
  `ubuntu-latest` runs core's tests **and** builds `khidmat-app` (non-Windows branches are stubs returning
  `Unsupported`). Linux itself is v0.2 (test it in WSL Ubuntu with `systemd=true`; WSLg has no tray).
- **UI-SPEC gap fixes:** Stop all covers Starting…; access denied shows `Set up`; helper progress lines; uninstall
  texts; database order.

## Open items the build settles

- **Q1 / "Settled on this PC":** winget switches for PostgreSQL, MySQL and Memurai were never recorded.
  `catalog-data` reads them from the owner's existing installs (`winget list`, uninstall registry, `sc qc`) and
  asks the owner when a switch can't be confirmed without reinstalling.
- **Q2–Q4:** settled by trying in `platform` / `shell-ui`; record outcomes in the spec's decision log.
- **Q6:** EDB's uninstaller keeps `data\`. Check in `package` (EDB docs / uninstall log); if not, change
  UI-SPEC's uninstall text first, then the code.

## How to run it

- Follow the plan's waves (`todos`, "Execution"): `skeleton` alone first, then wave 2 in parallel (disjoint write
  sets), a spec check against the acceptance lines after waves 2 and 3, then package, verify, a fresh-agent UI
  audit (AUDIT-PROMPT, written in `package`), release 0.0.1 as a draft pre-release.
- Commit points as in the plan. No Claude/Anthropic co-author trailer and no "Generated with" footer. Don't push
  or create the GitHub repo until the owner says so.
- When the build has to differ from the spec: edit the spec line first (date + reason), then the code.

## Don't

- Uninstall PostgreSQL, MySQL or Memurai on the owner's PC; use PHP 8.4 for install/uninstall cycles.
- Set any service to Automatic (A11), or elevate the app itself (only `--elevated <job>` runs as admin).
- Add text, panels or features that UI-SPEC doesn't have.
- Copy zapret code from Raasta.

## Done when

The plan's Verification list passes on this PC, A1–A19 are ticked in the plan with evidence, the UI audit's fixes
are re-checked, and 0.0.1 exists as a draft pre-release on `main` via a PR from `dev`.
