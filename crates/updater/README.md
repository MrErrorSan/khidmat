# updater

Signed updates from GitHub releases, for a Windows app installed by an Inno Setup installer. Once a week it checks the latest
release, downloads the setup quietly and verifies it. The app and its setup do the rest, as described here.

The crate knows nothing about the app. It takes nothing from the workspace, and is empty on anything but Windows, so it can be
copied into another repository as it is.

## Three kinds of install

The crate looks for the setup's uninstall record (`<app_id>_is1`) in HKLM (64-bit) and then HKCU, and compares its folder with
the running exe. `installed(app_id)` gives the answer: `PerUser`, `SystemWide` or `NotInstalled`. A copy that isn't installed
never updates.

| Install | The app runs | Who installs, and when |
|---|---|---|
| Per user | as the user | The app, at its next start or on `restart()` |
| System-wide | as the user | Only `restart()`, after Windows' administrator prompt. `View::needs_admin` is true: show **Update now** |
| System-wide | as administrator | As per user. Its folders must be [protected](#protected-folders) |
| System-wide | as a service | Only `restart()`, called by the service. Its folders must be protected |

## In the app

```rust
fn main() {
    updater::handle_flags(&config());      // only if it can be system-wide without administrator rights
    // the command line, then the single-instance check
    let Some(started) = updater::start(config(), open_window) else { return };
    // settings, windows, tray
    let updater = started.run(|view| { /* show it; this is another thread */ });
}
```

- **`handle_flags` must come before anything that reads the command line** or looks for another copy. It handles
  `--updater-install`, `--updater-start` and `--updater-start-here`, each as the first argument, and then never returns.
- **`start`** returns `None` when a setup is at work. Exit then: the setup starts the app. It can take a second or two,
  because it waits until the setup is really at work. Keep holding the single-instance lock until this process ends.
- **`run`** says that this version works, and the setup then deletes the old one. Call it about two seconds after the event loop
  starts, when the windows exist. A timer that is due at once can fire before that; with Slint it does. If the event loop ends
  normally before then, because the user quits, call it there and wait 300 ms before the process ends. Otherwise the setup
  takes it for a version that didn't work.
- Until then, show `started.view()`.
- **`--updated` and `--update-failed`** reach the app as ordinary arguments. Its own parser must accept them.

**`Config::may_install`** is asked right before each install, and before the administrator prompt. `false` means not now: the
update stays ready, nothing counts as failed, and the app goes on. For example, while a helper process still runs from the same
exe: `may_install: || !updater::mutex_exists("<app>.Helper")`. `mutex_exists` also sees a mutex made with administrator rights.

It is also "not now", without asking the app, while another setup of the app runs, or when `state` can't be written.

**An app that keeps its own copy of its settings** makes the copy in `may_install`, just before it answers `true`. It puts
the copy back if `started.view().banner` is `Banner::Failed`, before it reads its settings. The user can still refuse the prompt
after the copy was made, which does no harm.

**After a failed version,** `check()` downloads it again (Check now, Try again). `check_without_retry()` leaves it alone until
there is a newer one.

### A service

```rust
let started = updater::start_service(config());   // never installs and never says "exit"
// put everything in place and answer requests
let updater = started.run(|view| { /* Banner::Ready: call updater.restart() when it suits */ });
```

- A service gets no flags. How the last update ended comes from the saved state and the running version.
- `restart()` runs the setup, which must stop the service.
- The setup asks the service itself whether it runs. `<app>.Running.<version>` proves nothing here: any user can make a
  mutex with that name, and services have their own set of names.

## Protected folders

System-wide and with administrator rights, `state` and `downloads` must be in a folder that already exists, belongs to
Administrators or SYSTEM, can't be written to by anyone else, and isn't a link. The same goes for the way to it. Make that
folder before `start`. Otherwise `View::installed` is false, and nothing is read, downloaded or installed.

The setup's `TEMP` is then the folder it runs from, because others can write to the usual one. `start` puts the usual one back.

## Update now, step by step

1. The app starts its own exe with `--updater-install <state> <downloads>`, and Windows asks for an administrator. If the user
   refuses, nothing changes.
2. That process believes nothing it is given. It checks the signature, that the version is newer, and the setup's size and
   SHA-256. Only then it copies the setup to `{app}\update`, checks the copy, runs it and ends. `{app}` must be protected.
   The setup gets only the variables that are set for the whole PC, plus `USERPROFILE`, `TEMP` and `TMP`. There is no `APPDATA`.
3. The setup replaces the app and starts it with `--updater-start`. It then runs as the signed-in user, without administrator
   rights and with that user's environment, also when the prompt was answered with another account.

## In the setup

It is started with `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /UPDATE=1`, and `/CURRENTUSER` or `/ALLUSERS`. Without
`PrivilegesRequiredOverridesAllowed` Inno Setup ignores the last two. A setup that allows both kinds needs
`PrivilegesRequiredOverridesAllowed=commandline`.

| Name | Meaning |
|---|---|
| `SetupMutex=<app>.Setup` | The setup is running. For a service: `<app>.Setup,Global\<app>.Setup` |
| `<app>.Running.<version>` | The new version works. The setup waits 30 seconds for it, or else puts the old version back |
| `--updated`, `--update-failed` | How the setup starts the app after an update |
| `--updater-start` | First argument, before the app's own, when the setup has administrator rights and the app must not. Exit code 0: started. 3: it couldn't be started as the user |

The setup must:

- install the exe last, because Inno Setup doesn't undo replaced files;
- keep the old exe before it replaces it, and stop before anything is replaced if that fails (`RaiseException` in
  `CurStepChanged(ssInstall)`);
- put the old exe back if the new version doesn't say that it runs, or if the setup itself fails after it replaced the exe;
- end with an exit code other than 0 when the new version didn't run (`GetCustomSetupExitCode`), for `release.ps1`;
- put it back by renaming, not copying: that works while the new exe is still ending, and never leaves half a file. Then wait
  until the new one can be deleted, or the old one may think that it already runs;
- only if that worked, restore the settings, write the old version into the uninstall record (`HKA`), delete what was kept and
  start with `--update-failed`. Otherwise leave all of that, and start the new exe with `--updated`;
- before keeping an exe, delete one that an earlier update left;
- leave shortcuts and the login entry alone in an update (`Check:` on `[Icons]`, and no `[Registry]` line for the login entry).
  Inno Setup would bring back a shortcut that the user deleted, and a setup that fails would remove them all;
- start the app again if it fails after closing it;
- system-wide, delete `{app}\update` on uninstall:

```ini
[UninstallDelete]
Type: filesandordirs; Name: "{app}\update"
```

Starting the app, for a setup that can be per user or system-wide:

```pascal
// False: the app couldn't be started as the user. The new version is in place, so don't go back.
function StartApp(Told: String): Boolean;
var
  Code: Integer;
begin
  Code := 0;
  if not IsAdminInstallMode() then
    Exec(AppFile(), '--startup ' + Told, '', SW_SHOWNORMAL, ewNoWait, Code)
  else if ExpandConstant('{param:UPDATE|0}') = '1' then
    Exec(AppFile(), '--updater-start --startup ' + Told, '', SW_SHOWNORMAL, ewWaitUntilTerminated, Code)
  else
    // Someone ran this setup by hand, and Windows knows who.
    ExecAsOriginalUser(AppFile(), '--startup ' + Told, '', SW_SHOWNORMAL, ewNoWait, Code);
  Result := Code <> 3;
end;
```

An app that runs as administrator is started with a plain `Exec` instead. With administrator rights, a setup must not copy or
write files in the user's own folders: `{userappdata}` can be another account's, and the user can put links there.
