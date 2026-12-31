# Khidmat: notes for coding agents

Khidmat is a Rust + Slint Windows tray app (Linux in v0.2, D19: keep OS code in `platform/`) that installs, starts and stops local dev services (PostgreSQL 18 +
pgvector, MySQL 8.4, Redis via Memurai) and tools (PHP 8.4 + Composer, DBeaver), and lists each server's databases
with login and last update. It runs as the user; one elevated helper mode does installs. RAM is a top constraint
(D13 in the spec), like its sibling Raasta (`../raasta`), whose shell it reuses.

## Read first, in this order

1. [Spec](docs/superpowers/specs/2026-12-14-khidmat.md): the calls (D0–D19) and the acceptance lines (A1–A19).
2. [UI-SPEC](docs/superpowers/specs/ui/UI-SPEC.md): every view, state and string, word for word.
3. [Plan](docs/superpowers/plans/2026-12-14-khidmat.md): tasks, waves, sources to copy, pinned contracts, tests and
   verification. Keep each todo's `status` current.
4. Raasta's code is the reference for the shell: `../raasta/crates/raasta-app` (read the files the plan's
   "Sources to copy from" table names; don't copy zapret code).

**Open bugs** are in [docs/bugs](docs/bugs/). Check them before you change the area they name.

## Rules

- **Branches:**
  - Work on `dev`.
  - `main` is releases only. It changes by PR from `dev`, and the tags go on `main`.
- **Commits:** no Claude or Anthropic co-author trailer, and no "Generated with" footer.
- **Versions:**
  - One version, `[workspace.package] version` in `Cargo.toml`. A tag `vX.Y.Z` must match it.
  - Each release gets `docs/releases/<version>.md` and a `CHANGELOG.md` line.
- **Privileges:** the app is `asInvoker`. Only `--elevated <job>` does admin work. Never set a service to
  Automatic (A11).
- **UI:**
  - Strings come from UI-SPEC exactly.
  - Don't add features, text or panels that UI-SPEC doesn't have.
- **When the build has to differ from the spec:** edit the spec line first (with the date and the reason), then the
  code.
- **Documents and reports:** Markdown under `docs/`.
- **The owner's machine:** PostgreSQL 18, MySQL 8.4 and Memurai are the owner's real services (2026-12-14: the
  build found only MySQL's binaries; Khidmat installs the rest in verification). Once installed, don't uninstall
  them while testing; use PHP 8.4 for install/uninstall cycles (plan, Verification 4).

## Design work

- Before any website, mock, app-window mock or logo work, read [web-design.md](.claude/rules/web-design.md) or
  [logo.md](.claude/rules/logo.md) in full, before the first draft. When you hand the work to a subagent, tell it to read them too.
- New looks are shown as mocks in `docs/mocks/` first. Nothing is built or published until the owner says the look is final.

## Verify

- `cargo fmt --check`
- `cargo test --workspace --locked`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo build --release`
- Then the plan's Verification list on this PC. The UI is audited with
  [AUDIT-PROMPT.md](docs/superpowers/specs/ui/AUDIT-PROMPT.md) by a fresh agent, not the one that built it.
