# Auto-update for Khidmat

**Status:** design approved by the owner on 2026-12-30. Checked against the code the same day, and corrected. Being built.
**Changed 2026-12-30, after a review:** when a new version counts as running, what the setup does when it fails itself, jobs
whose prompt outlives Khidmat, and U10. Each was a way to lose the old version or to show the wrong result.
**Mode:** normal change. Khidmat keeps its window, tray and setup, and gains the updater. The technical contract is in
`crates/updater/README.md`.

## In short

Once a week Khidmat checks GitHub, downloads an update in the background and verifies it. A small button beside **Check now**
says it is ready. **The next time Khidmat starts, it is updated.** **Restart now** is there for people who don't want to wait. If
the new version won't start, the old one comes back.

## Decisions

| # | Decision | Why |
|---|---|---|
| **D1** | Download quietly, install at the next start | It never interrupts |
| **D2** | A check once a week, on by default. A switch turns it off for good | |
| **D3** | GitHub signs releases after the owner's approval. Khidmat trusts two keys: a daily one and a backup | Signing works from any PC. The cost: whoever takes over the GitHub account can push an update. Changed 2026-12-30, see [Releasing](#releasing-an-update) |
| **D4** | GitHub builds the setup. The owner can try that file before approving it | |
| **D5** | Khidmat stays installed for one user | It updates with no administrator prompt |
| **D6** | [Quitting stops services](../../bugs/2026-12-30-quitting-stops-services.md) is fixed first | An update closes and reopens Khidmat, which must not stop a database |

## What the user sees

A small button beside **Check now** in Settings › About, only while there is news. A click opens a panel. The Services view shows
nothing. Every string, also the results of a check, is in [UI-SPEC](ui/UI-SPEC.md).

| When | Button | Panel | Tray menu |
|---|---|---|---|
| An update is downloaded | Download arrow | "Khidmat 0.0.2 is ready. It will be installed the next time Khidmat starts." **Restart now**, **What's new** | "Restart to update to 0.0.2" |
| After an update | Check mark | "Khidmat was updated to 0.0.2" **What's new** | |
| It didn't work | Exclamation mark | "Khidmat 0.0.2 didn't install. You still have Khidmat 0.0.1." **Try again**, **Download** | |

The first click never restarts Khidmat. The cross hides the button for that version. No Windows notification or question.

Settings › About gets **Update automatically** (On / Off), and its version row gains the result of the last check and **Check
now**. Off means Khidmat never checks by itself. A failed automatic check says nothing.

## Rules

- **An update never starts or stops a service.**
- **No update is installed while an elevated Khidmat job runs** (an install, uninstall or set up). The job runs from the same
  `khidmat.exe` and goes on after Quit, so it holds a named mutex that Khidmat checks before it installs. The update stays ready.
  Restart now is disabled during a job, and no job starts once Restart now is pressed. A job whose administrator prompt is
  answered while the setup runs ends without doing anything.
- The updater is Windows-only and is called through `platform/`, so the Linux build works without it.
- The setup never asks to close Khidmat (no `AppMutex`): in a silent update that question answers Cancel. It closes Khidmat the way
  Windows does at sign-out, and only one setup runs at a time.
- A version that failed isn't tried again by itself. Try again, or a newer version, is.
- Each version can read the settings of every earlier version that had the updater.
- The setup installs `khidmat.exe` last, and keeps the old program, `config.toml` and `state.toml` until the new version reports
  that it runs, two seconds after its windows are made, or when the user quits it before that. After 30 seconds without that, it puts them back.
- If the old program can't be kept, nothing is replaced. If the setup fails after it replaced the program, the old one comes back.
- An update, also one that fails, doesn't touch the shortcuts or "Start with Windows".
- After an update Khidmat starts in the tray, or with its window if that was open. After a setup that was run by hand while Khidmat
  was open, the window opens.
- Pre-releases are never offered, so the release workflow makes a normal draft.
- A copy the setup didn't install doesn't update itself. Neither does one built without keys in `update-keys.txt`.

## Releasing an update

*Changed 2026-12-30, at the owner's request:* GitHub signs, because the owner works on several PCs. Before, only the owner's PC could.

1. Push the tag. GitHub builds the setup and makes a draft, and the run then waits for the owner.
2. Try the draft's setup on any PC. `scripts/release.ps1 <version>` installs it the way the updater does.
3. Approve the run on GitHub, also from a phone. It checks that the draft still has the setup it built, signs it, uploads
   `update.json`, publishes, and checks that apps can read it.

A bad release is marked as a pre-release and replaced by a higher version.

**The keys.** The daily key and its password are secrets of the GitHub environment `release`, which only runs for version tags and
after the owner's approval. The owner keeps a copy of both keys. If the daily key is lost or stolen, the backup key takes its
place in the secrets; installed copies already trust it.

## Done when

- **U1** With a newer release, Khidmat downloads it in the background and shows the button and tray line.
- **U2** The next start installs it with no click and no administrator prompt. Started with Windows, it stays in the tray.
- **U3** Restart now does it at once, and the window comes back. Settings › About shows "Khidmat was updated".
- **U4** Settings and saved logins are kept, and running services keep running throughout.
- **U5** A changed `update.json`, a wrong key, another app's file, the same or an older version, or a changed setup is never
  installed.
- **U6** A lost connection, a damaged file or a setup that fails leaves the old version working, and it never says "updated".
- **U7** If the new version crashes or hangs at start, the old one and its settings are back within a minute, and the panel says so.
- **U8** With the switch off, Khidmat makes no update check except for Check now.
- **U9** With no internet, Khidmat starts and works as before and shows no error.
- **U10** Opening Khidmat while its setup runs, or right after an update started, doesn't break the update, and it says "updated".
- **U11** An update that skips versions works.
- **U12** The release run refuses a draft whose setup changed and a key that apps don't trust. `release.ps1` refuses a test
  build and a version that didn't start.
- **U13** During an elevated job nothing is installed, and the update is still ready afterwards.
