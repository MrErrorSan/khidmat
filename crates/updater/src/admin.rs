//! Administrator rights: who has them, which folders only they can write to, and crossing the line both ways.
use crate::install::wide;
use std::ffi::{c_void, OsString};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Component, Path};
use std::{fs, io, ptr};
use windows_sys::Win32::Foundation::{LocalFree, ERROR_NOT_FOUND, GENERIC_ALL, GENERIC_WRITE, HANDLE};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_APPEND_DATA, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DELETE_CHILD, FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA,
    FILE_WRITE_EA, WRITE_DAC, WRITE_OWNER,
};
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::{
    GetUserProfileDirectoryW, ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId, SW_SHOWNORMAL};

/// SYSTEM counts too. An administrator's ordinary, not elevated program doesn't.
pub fn is_admin() -> bool {
    let mut sid = [0u64; 9]; // SECURITY_MAX_SID_SIZE is 68
    let (mut len, mut yes) = (size_of_val(&sid) as u32, 0);
    // SAFETY: an aligned buffer passed with its size.
    unsafe {
        let sid = sid.as_mut_ptr().cast();
        CreateWellKnownSid(WinBuiltinAdministratorsSid, ptr::null_mut(), sid, &mut len) != 0
            && CheckTokenMembership(ptr::null_mut(), sid, &mut yes) != 0
            && yes != 0
    }
}

/// SYSTEM, Administrators and TrustedInstaller, which owns `C:\` and `Program Files`.
const TRUSTED: [&str; 3] =
    ["S-1-5-18", "S-1-5-32-544", "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"];
/// What a new file gives to whoever made it. In a folder where only administrators make files, that is one of them.
const CREATOR_OWNER: &str = "S-1-3-0";

/// Enough to put another file or folder in this one's place.
const REPLACE: u32 = FILE_DELETE_CHILD | DELETE | WRITE_DAC | WRITE_OWNER | GENERIC_ALL;
const CHANGE: u32 =
    REPLACE | FILE_WRITE_DATA | FILE_APPEND_DATA | FILE_WRITE_EA | FILE_WRITE_ATTRIBUTES | GENERIC_WRITE;

/// Whether only administrators and SYSTEM can change this file or folder, what is made in it later, or the way to it.
/// Anything unclear is a no: a link, a drive without access rights, a kind of entry this doesn't know.
pub fn is_protected(path: &Path) -> bool {
    let plain = path.is_absolute() && !path.components().any(|c| c == Component::ParentDir);
    plain && only_admins(path, CHANGE, true) && path.ancestors().skip(1).all(|p| only_admins(p, REPLACE, false))
}

/// `inherited`: also look at the entries that only count for what is made inside.
fn only_admins(path: &Path, forbidden: u32, inherited: bool) -> bool {
    if !fs::symlink_metadata(path).is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0) {
        return false;
    }
    let path = wide(path);
    let mut buf = [0u64; 512];
    let mut needed = 0;
    let what = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    // SAFETY: an aligned buffer passed with its size; the owner, the list and its entries point into it.
    unsafe {
        let sd = buf.as_mut_ptr().cast();
        let (mut owner, mut list, mut present, mut by_default) = (ptr::null_mut(), ptr::null_mut(), 0, 0);
        if GetFileSecurityW(path.as_ptr(), what, sd, size_of_val(&buf) as u32, &mut needed) == 0
            || GetSecurityDescriptorOwner(sd, &mut owner, &mut by_default) == 0
            || GetSecurityDescriptorDacl(sd, &mut present, &mut list, &mut by_default) == 0
            || !TRUSTED.contains(&sid_text(owner).as_str())
            // No list means that everyone may do everything.
            || present == 0
            || list.is_null()
        {
            return false;
        }
        (0..u32::from((*list).AceCount)).all(|i| {
            let mut entry: *mut c_void = ptr::null_mut();
            if GetAce(list, i, &mut entry) == 0 {
                return false;
            }
            let header = *entry.cast::<ACE_HEADER>();
            let inherit_only = u32::from(header.AceFlags) & INHERIT_ONLY_ACE != 0;
            match header.AceType {
                _ if inherit_only && !inherited => true,
                1 => true, // It denies.
                0 => {
                    let allowed = entry.cast::<ACCESS_ALLOWED_ACE>();
                    let who = sid_text(ptr::addr_of_mut!((*allowed).SidStart).cast());
                    (*allowed).Mask & forbidden == 0
                        || TRUSTED.contains(&who.as_str())
                        || (inherit_only && who == CREATOR_OWNER)
                }
                _ => false,
            }
        })
    }
}

/// `S-1-…`, or nothing.
///
/// # Safety
/// `sid` is null or a valid SID.
unsafe fn sid_text(sid: PSID) -> String {
    let mut text = ptr::null_mut::<u16>();
    if sid.is_null() || ConvertSidToStringSidW(sid, &mut text) == 0 {
        return String::new();
    }
    let len = (0..).take_while(|&i| *text.add(i) != 0).count();
    let result = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
    LocalFree(text.cast());
    result
}

/// Whether a downloaded setup may be kept here and run with administrator rights. The folder around both must exist.
pub fn folders_are_protected(state: &Path, downloads: &Path) -> bool {
    let missing = |p: &Path| fs::symlink_metadata(p).is_err_and(|e| e.kind() == io::ErrorKind::NotFound);
    let around = |p: &Path| p.parent().is_some_and(is_protected);
    around(state)
        && around(downloads)
        && [state, &state.with_extension("json.tmp"), downloads].into_iter().all(|p| missing(p) || is_protected(p))
}

/// Runs this program again with administrator rights: Windows asks the user. Refused is `ERROR_CANCELLED`.
pub fn run_again_as_admin(args: &[OsString]) -> io::Result<OwnedHandle> {
    let (exe, args, verb) = (wide(std::env::current_exe()?), wide(quoted(args)?), wide("runas"));
    // SAFETY: a zeroed struct with its size set; the strings outlive the call, and the handle is ours to close.
    unsafe {
        CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = exe.as_ptr();
        info.lpParameters = args.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
        owned(info.hProcess)
    }
}

/// Waits for it to end. Whether it said 0.
pub fn succeeded(process: &OwnedHandle) -> bool {
    let mut code = 1;
    // SAFETY: an open process handle.
    unsafe {
        let process = process.as_raw_handle();
        WaitForSingleObject(process, INFINITE) == 0 && GetExitCodeProcess(process, &mut code) != 0 && code == 0
    }
}

/// Runs this program again as a child of the desktop (Explorer), and so as the signed-in user and without administrator
/// rights. Only the environment is still ours; `run_again_with_own_environment` puts that right.
/// The desktop's token would do too, but an administrator with another account may not open it.
pub fn run_again_from_desktop(args: &[OsString]) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let mut command = wide(format!("\"{}\" {}", exe.display(), quoted(args)?.to_string_lossy()));
    let exe = wide(exe);
    // SAFETY: NUL-terminated strings and zeroed structs with their size set. The attribute list has the size that
    // Windows asks for, and it and the handle it points to outlive the call. All handles are closed.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), &mut pid);
        if pid == 0 {
            return Err(io::Error::from_raw_os_error(ERROR_NOT_FOUND as i32)); // No desktop here.
        }
        allow_opening_others();
        let desktop = owned(OpenProcess(PROCESS_CREATE_PROCESS, 0, pid))?;
        let parent = desktop.as_raw_handle();
        let mut size = 0;
        InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut size);
        let mut buf = vec![0u64; size.div_ceil(8)];
        let list = buf.as_mut_ptr().cast();
        check(InitializeProcThreadAttributeList(list, 1, 0, &mut size))?;
        let (what, value) = (PROC_THREAD_ATTRIBUTE_PARENT_PROCESS as usize, ptr::addr_of!(parent).cast());
        check(UpdateProcThreadAttribute(list, 0, what, value, size_of::<HANDLE>(), ptr::null_mut(), ptr::null()))?;
        let mut startup: STARTUPINFOEXW = std::mem::zeroed();
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        startup.lpAttributeList = list;
        // Detached: a console program can't share our console from under the desktop, and wouldn't start.
        let (info, flags) = (ptr::addr_of!(startup).cast(), EXTENDED_STARTUPINFO_PRESENT | DETACHED_PROCESS);
        let mut started: PROCESS_INFORMATION = std::mem::zeroed();
        let (exe, command, none) = (exe.as_ptr(), command.as_mut_ptr(), ptr::null());
        check(CreateProcessW(exe, command, none, none, 0, flags, ptr::null(), ptr::null(), info, &mut started))?;
        drop((owned(started.hProcess), owned(started.hThread)));
    }
    Ok(())
}

/// Turns on this process's right to open other accounts' processes, if it has it. Only needed when the administrator
/// prompt was answered with another account.
fn allow_opening_others() {
    let name = wide("SeDebugPrivilege");
    // SAFETY: a zeroed struct is filled in before it is used, and the token is closed.
    unsafe {
        let mut wanted: TOKEN_PRIVILEGES = std::mem::zeroed();
        wanted.PrivilegeCount = 1;
        wanted.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        let mut token = ptr::null_mut();
        if LookupPrivilegeValueW(ptr::null(), name.as_ptr(), &mut wanted.Privileges[0].Luid) != 0
            && OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token) != 0
        {
            AdjustTokenPrivileges(token, 0, &wanted, 0, ptr::null_mut(), ptr::null_mut());
            drop(owned(token));
        }
    }
}

/// Runs this program again with the environment of the user it runs as, whoever started it.
pub fn run_again_with_own_environment(args: &[OsString]) -> io::Result<()> {
    let vars = environment_of(Some(&own_token()?))?;
    std::process::Command::new(std::env::current_exe()?).args(args).env_clear().envs(vars).spawn().map(drop)
}

/// An environment that only administrators have a say in. Any program can add variables to its user's, and some of them
/// make other programs load a file.
pub fn environment_for_setup() -> io::Result<Vec<(OsString, OsString)>> {
    let mut vars = environment_of(None)?;
    // Windows puts the template for new users here, and every folder of the user would lead there.
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: an open token, and the buffer is passed with its length.
    check(unsafe { GetUserProfileDirectoryW(own_token()?.as_raw_handle(), buf.as_mut_ptr(), &mut len) })?;
    let end = buf.iter().position(|&c| c == 0).unwrap_or_default();
    vars.push(("USERPROFILE".into(), OsString::from_wide(&buf[..end])));
    Ok(vars)
}

fn own_token() -> io::Result<OwnedHandle> {
    let mut token = ptr::null_mut();
    // SAFETY: a real handle, closed when it goes out of scope.
    unsafe {
        check(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut token))?;
        owned(token)
    }
}

/// The environment of the user that `token` stands for. `None`: only what is set for the whole PC.
fn environment_of(token: Option<&OwnedHandle>) -> io::Result<Vec<(OsString, OsString)>> {
    let token = token.map_or(ptr::null_mut(), |t| t.as_raw_handle());
    let mut vars = Vec::new();
    // SAFETY: the block is a list of NUL-terminated strings that ends with an empty one, and is freed after its use.
    unsafe {
        let mut block = ptr::null_mut();
        check(CreateEnvironmentBlock(&mut block, token, 0))?;
        let mut at = block.cast::<u16>().cast_const();
        while *at != 0 {
            let len = (0..).take_while(|&i| *at.add(i) != 0).count();
            let var = std::slice::from_raw_parts(at, len);
            // A name can start with `=`, as in `=C:`.
            if let Some(end) = var.iter().skip(1).position(|&c| c == u16::from(b'=')) {
                vars.push((OsString::from_wide(&var[..end + 1]), OsString::from_wide(&var[end + 2..])));
            }
            at = at.add(len + 1);
        }
        DestroyEnvironmentBlock(block);
    }
    Ok(vars)
}

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// # Safety
/// `handle` is null or open, and nobody else closes it.
unsafe fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(OwnedHandle::from_raw_handle(handle))
}

/// Only flags and paths to files come through here, so a quote or a last `\` is refused instead of escaped.
fn quoted(args: &[OsString]) -> io::Result<OsString> {
    let mut line = OsString::new();
    for arg in args {
        let text = arg.to_string_lossy();
        if text.contains('"') || text.ends_with('\\') {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        line.push("\"");
        line.push(arg);
        line.push("\" ");
    }
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// If this breaks, any program can swap the setup that an app or service then runs with full rights.
    #[test]
    fn a_folder_that_normal_users_can_write_to_is_refused() {
        let mine = std::env::temp_dir().join(format!("updater-admin-{}", std::process::id()));
        fs::create_dir(&mine).unwrap();
        assert!(!is_protected(&mine) && !folders_are_protected(&mine.join("updates.json"), &mine.join("update")));
        fs::remove_dir(&mine).unwrap();
        // Owned by SYSTEM, but everyone can add files.
        assert!(!is_protected(Path::new(r"C:\ProgramData")));
        assert!(!is_protected(Path::new(r"C:\no such folder")) && !is_protected(Path::new("Windows")));
        // A link, though an administrator made it.
        assert!(!is_protected(Path::new(r"C:\Documents and Settings")));
        assert!(is_protected(Path::new(r"C:\Windows\System32\drivers")));
        assert!(is_protected(Path::new(r"C:\Program Files\Common Files")));
    }
}
