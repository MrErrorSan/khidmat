//! Runs a downloaded setup, and what the app and its setup tell each other through named mutexes.
use crate::manifest::File;
use sha2::{Digest, Sha256};
use std::ffi::{OsStr, OsString};
use std::io::Seek;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use std::{fs, io, ptr};
use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, LocalFree, ERROR_ACCESS_DENIED};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Registry::{
    RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY,
};
use windows_sys::Win32::System::SystemInformation::{GetSystemDirectoryW, OSVERSIONINFOW};
use windows_sys::Win32::System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};

const FILE_SHARE_READ: u32 = 1;
const USUAL_TEMP: &str = "UPDATER_USUAL_TEMP";

pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

/// The file, held open so that nobody can change it, if it is exactly what the release says.
pub fn verified(path: &Path, expected: &File) -> Option<fs::File> {
    let mut file = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path).ok()?;
    let mut hash = Sha256::new();
    let size = io::copy(&mut file, &mut HashWriter(&mut hash)).ok()?;
    let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    (size == expected.size && hex == expected.sha256).then_some(file)
}

struct HashWriter<'a>(&'a mut Sha256);
impl io::Write for HashWriter<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.update(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// How the setup installed this copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Install {
    PerUser,
    SystemWide,
    /// Some other copy, such as one in a build folder. It doesn't update.
    NotInstalled,
}

/// `/UPDATE=1` tells the setup to start the app again, or to go back to the old version. The other one keeps the kind
/// of install; a setup that allows only one kind ignores it. `vars`: its whole environment, instead of ours.
pub fn run(setup: &Path, install: Install, vars: Option<Vec<(OsString, OsString)>>) -> io::Result<Child> {
    let args = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", "/UPDATE=1"];
    let mut command = Command::new(setup);
    let temp = std::env::temp_dir();
    // Never started in the app's own folder: the setup would keep it in use.
    match (install, setup.parent()) {
        (Install::SystemWide, Some(protected)) => {
            command.arg("/ALLUSERS").current_dir(system32());
            match vars {
                Some(vars) => command.env_clear().envs(vars),
                None => command.env(USUAL_TEMP, temp),
            };
            // The setup unpacks itself into TEMP and runs from there. Others can write to the usual one.
            command.env("TEMP", protected).env("TMP", protected);
        }
        _ => {
            command.arg("/CURRENTUSER").current_dir(temp);
        }
    }
    command.args(args).spawn()
}

/// The setup hands its TEMP on to the app that it starts, but that folder is about to be deleted.
pub fn restore_temp() {
    if let Some(temp) = std::env::var_os(USUAL_TEMP) {
        std::env::set_var("TEMP", &temp);
        std::env::set_var("TMP", &temp);
        std::env::remove_var(USUAL_TEMP);
    }
}

/// Where this exe's own setup, `app_id`, says it put it. System-wide is asked first: every program can write the
/// per-user record.
pub fn installed(app_id: &str) -> Install {
    let folder = || fs::canonicalize(std::env::current_exe().ok()?.parent()?).ok();
    let Some(ours) = folder() else { return Install::NotInstalled };
    let is_ours = |root| recorded_folder(root, app_id).and_then(|f| fs::canonicalize(f).ok()).as_ref() == Some(&ours);
    match () {
        _ if is_ours(HKEY_LOCAL_MACHINE) => Install::SystemWide,
        _ if is_ours(HKEY_CURRENT_USER) => Install::PerUser,
        _ => Install::NotInstalled,
    }
}

fn recorded_folder(root: HKEY, app_id: &str) -> Option<String> {
    let key = wide(format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{app_id}_is1"));
    let mut buf = [0u16; 1024];
    let mut len = size_of_val(&buf) as u32;
    // SAFETY: NUL-terminated names; the buffer and its size in bytes are passed together.
    let status = unsafe {
        let (value, flags) = (wide("InstallLocation"), RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY);
        let out = buf.as_mut_ptr().cast();
        RegGetValueW(root, key.as_ptr(), value.as_ptr(), flags, ptr::null_mut(), out, &mut len)
    };
    (status == 0).then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
}

/// Asked from Windows: the user's own settings can change %SystemRoot%, also for a program that runs as administrator.
pub fn system32() -> PathBuf {
    let mut buf = [0u16; 260];
    // SAFETY: the buffer and its length are passed together.
    let len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    match buf.get(..len) {
        Some(path) if len > 0 => String::from_utf16_lossy(path).into(),
        _ => r"C:\Windows\System32".into(),
    }
}

/// Copies the setup to where only administrators can write, and checks the copy. `from` can be a link to a file that its
/// owner may not read, and everyone can read the copy, so nothing is copied before it is known to be the setup.
pub fn take_in(from: &Path, folder: &Path, expected: &File) -> Option<(PathBuf, fs::File)> {
    let mut from = verified(from, expected)?;
    from.rewind().ok()?;
    let to = folder.join(&expected.name);
    let mut copy = fs::OpenOptions::new().write(true).create_new(true).open(&to).ok()?;
    io::copy(&mut from, &mut copy).ok()?;
    drop(copy);
    let held = verified(&to, expected)?;
    Some((to, held))
}

/// Whether a setup of `app` is running, whoever started it.
pub fn setup_runs(app: &str) -> bool {
    mutex_exists(&format!("{app}.Setup"))
}

/// Whether `setup`, which this process just started, gets to work. Waits for that, because only then does another copy
/// of the app that the user opens know that a setup runs. `false`: it ended first, so it didn't start.
pub fn gets_to_work(app: &str, setup: &mut Child) -> bool {
    let end = Instant::now() + Duration::from_secs(30);
    while !setup_runs(app) && Instant::now() < end {
        if !matches!(setup.try_wait(), Ok(None)) {
            return setup_runs(app);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

/// Waits until the setup of `app`, started by another process, has come and gone: half a minute for it to come, and ten
/// minutes for it to go, because any program can hold on to that name.
pub fn wait_for_setup(app: &str) {
    let wait_until = |there: bool, seconds: u64| {
        let end = Instant::now() + Duration::from_secs(seconds);
        while setup_runs(app) != there && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    wait_until(true, 30);
    wait_until(false, 600);
}

pub fn os_build() -> u32 {
    // SAFETY: a zeroed struct with its size set.
    unsafe {
        let mut info: OSVERSIONINFOW = std::mem::zeroed();
        info.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
        RtlGetVersion(&mut info);
        info.dwBuildNumber
    }
}

/// Also when it belongs to someone else, such as a copy of the app with administrator rights.
pub fn mutex_exists(name: &str) -> bool {
    let name = wide(name);
    // SAFETY: a NUL-terminated name; the handle is closed at once.
    unsafe {
        let handle = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
        // Denied: it is there, but belongs to someone else.
        if handle.is_null() {
            GetLastError() == ERROR_ACCESS_DENIED
        } else {
            CloseHandle(handle) != 0
        }
    }
}

/// Creates a mutex that lives as long as this process. Everyone may see it: the setup can run as another account.
pub fn hold_mutex(name: &str) {
    // The number is SYNCHRONIZE, for Everyone.
    let (name, access) = (wide(name), wide("D:(A;;GA;;;SY)(A;;0x100000;;;WD)"));
    // SAFETY: NUL-terminated strings; the descriptor is freed after its only use. The handle is left open on purpose.
    unsafe {
        let mut sd = ptr::null_mut();
        let to = &mut sd;
        ConvertStringSecurityDescriptorToSecurityDescriptorW(access.as_ptr(), SDDL_REVISION_1, to, ptr::null_mut());
        // Without a descriptor, Windows' default: this account and SYSTEM.
        let size = size_of::<SECURITY_ATTRIBUTES>() as u32;
        let attributes = SECURITY_ATTRIBUTES { nLength: size, lpSecurityDescriptor: sd, bInheritHandle: 0 };
        CreateMutexW(&attributes, 0, name.as_ptr());
        LocalFree(sd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// If this breaks, a damaged or swapped setup runs.
    #[test]
    fn only_the_exact_file_passes_and_it_cannot_change_while_held() {
        let path = std::env::temp_dir().join(format!("updater-file-{}.exe", std::process::id()));
        fs::write(&path, "abc").unwrap();
        let mut file = File {
            platform: String::new(),
            min_os: 0,
            name: String::new(),
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        let held = verified(&path, &file).unwrap();
        assert!(fs::write(&path, "abd").is_err() && fs::remove_file(&path).is_err());
        drop(held);
        fs::write(&path, "abd").unwrap();
        assert!(verified(&path, &file).is_none());
        file.size = 4;
        fs::write(&path, "abc").unwrap();
        assert!(verified(&path, &file).is_none());
        fs::remove_file(path).unwrap();
    }
}
