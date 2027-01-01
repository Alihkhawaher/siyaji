//! Windows: services, the registry, rights, questions.
use pcbash::filter::{wide, Res};
use pcbash::service::win::{why, Handle, Rights};
use std::mem::{size_of, zeroed};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Authorization::{GetNamedSecurityInfoW, SetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};
use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Services::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn ask(text: &str, how: u32) -> i32 {
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("Siyaji").as_ptr(), how | MB_SETFOREGROUND) }
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

/// The same program once more with administrator rights; Windows asks the user.
pub fn again_as_admin(args: &str) -> Res<i32> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    unsafe {
        let (verb, file, args) = (wide("runas"), wide(&exe.to_string_lossy()), wide(args));
        let mut i: SHELLEXECUTEINFOW = zeroed();
        i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        i.fMask = SEE_MASK_NOCLOSEPROCESS;
        (i.lpVerb, i.lpFile, i.lpParameters, i.nShow) = (verb.as_ptr(), file.as_ptr(), args.as_ptr(), SW_SHOWNORMAL);
        if ShellExecuteExW(&mut i) == 0 {
            return Err("Administrator rights are needed. Nothing was changed.".into());
        }
        let (p, mut code) = (Handle(i.hProcess), 1);
        WaitForSingleObject(p.0, INFINITE);
        GetExitCodeProcess(p.0, &mut code);
        Ok(code as i32)
    }
}

// ---------------------------------------------------------------- files

/// Puts a file in place. One that is in use is moved aside and goes at the next restart.
pub fn put(to: &Path, bytes: &[u8]) -> Res<()> {
    let text = |e: std::io::Error| format!("{}: {e}", to.display());
    let new = to.with_extension("new");
    std::fs::write(&new, bytes).map_err(text)?;
    let w = |p: &Path| wide(&p.to_string_lossy());
    let swap = || unsafe { MoveFileExW(w(&new).as_ptr(), w(to).as_ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) != 0 };
    if swap() {
        return Ok(());
    }
    if to.exists() {
        aside(to)?;
    }
    if swap() { Ok(()) } else { Err(why(&to.display().to_string())) }
}

fn aside(f: &Path) -> Res<()> {
    let old = f.with_extension(format!("old{}", std::process::id()));
    std::fs::rename(f, &old).map_err(|e| format!("{}: {e}", f.display()))?;
    at_restart(&old);
    Ok(())
}

/// Windows deletes it when it starts the next time; a folder only if it is empty by then.
pub fn at_restart(f: &Path) {
    unsafe { MoveFileExW(wide(&f.to_string_lossy()).as_ptr(), null(), MOVEFILE_DELAY_UNTIL_REBOOT) };
}

/// Deletes a file; one in use goes at the next restart.
pub fn remove(f: &Path) -> Res<()> {
    match std::fs::remove_file(f) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => aside(f),
        _ => Ok(()),
    }
}

/// The service and administrators may write, users of the PC may read.
pub fn protect(dir: &Path) -> Res<()> {
    let r = Rights::new("O:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)")?;
    let e = unsafe {
        let (mut owner, mut d) = (null_mut(), 0);
        GetSecurityDescriptorOwner(r.0, &mut owner, &mut d);
        let what = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
        SetNamedSecurityInfoW(wide(&dir.to_string_lossy()).as_ptr(), SE_FILE_OBJECT, what, owner, null_mut(), r.dacl(), null())
    };
    if e == 0 { Ok(()) } else { Err(format!("{}: {}", dir.display(), std::io::Error::from_raw_os_error(e as i32))) }
}

/// Made by an administrator or the system? Every user may make folders in ProgramData.
pub fn is_ours(dir: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    if !std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && m.file_attributes() & 0x400 == 0) {
        return false;
    }
    unsafe {
        let (mut owner, mut sd) = (null_mut(), null_mut());
        let e = GetNamedSecurityInfoW(wide(&dir.to_string_lossy()).as_ptr(), SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, &mut owner, null_mut(), null_mut(), null_mut(), &mut sd);
        let yes = e == 0 && (IsWellKnownSid(owner, WinBuiltinAdministratorsSid) != 0 || IsWellKnownSid(owner, WinLocalSystemSid) != 0);
        LocalFree(sd);
        yes
    }
}

// ---------------------------------------------------------------- the registry (HKEY_LOCAL_MACHINE)

pub enum Val<'a> {
    Text(&'a str),
    Number(u32),
}

pub fn set(key: &str, name: &str, v: Val) -> Res<()> {
    let (kind, b): (u32, Vec<u8>) = match v {
        Val::Text(t) => (REG_SZ, wide(t).iter().flat_map(|c| c.to_le_bytes()).collect()),
        Val::Number(n) => (REG_DWORD, n.to_le_bytes().into()),
    };
    match unsafe { RegSetKeyValueW(HKEY_LOCAL_MACHINE, wide(key).as_ptr(), wide(name).as_ptr(), kind, b.as_ptr().cast(), b.len() as u32) } {
        0 => Ok(()),
        e => Err(format!("the registry, {key}: {}", std::io::Error::from_raw_os_error(e as i32))),
    }
}

/// Takes one value away and leaves the key.
pub fn unset_value(key: &str, name: &str) -> Res<()> {
    match unsafe { RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, wide(key).as_ptr(), wide(name).as_ptr()) } {
        0 | ERROR_FILE_NOT_FOUND => Ok(()),
        e => Err(format!("the registry, {key}: {}", std::io::Error::from_raw_os_error(e as i32))),
    }
}

/// Ends the running programs of this file, so that it can be replaced or deleted.
pub fn end_all(exe: &Path) {
    let Ok(want) = pcbash::filter::real_path(&exe.to_string_lossy()) else { return };
    let mut all = vec![0u32; 8192];
    let mut n = 0;
    unsafe {
        K32EnumProcesses(all.as_mut_ptr(), 4 * all.len() as u32, &mut n);
        for pid in &all[..n as usize / 4] {
            let h = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, *pid));
            let (mut b, mut n) = ([0u16; 2048], 2048);
            if !h.0.is_null() && QueryFullProcessImageNameW(h.0, PROCESS_NAME_NATIVE, b.as_mut_ptr(), &mut n) != 0 && String::from_utf16_lossy(&b[..n as usize]).eq_ignore_ascii_case(&want) {
                TerminateProcess(h.0, 0);
                WaitForSingleObject(h.0, 5000);
            }
        }
    }
}

pub fn unset(key: &str) -> Res<()> {
    match unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, wide(key).as_ptr()) } {
        0 | ERROR_FILE_NOT_FOUND => Ok(()),
        e => Err(format!("the registry, {key}: {}", std::io::Error::from_raw_os_error(e as i32))),
    }
}

// ---------------------------------------------------------------- services

struct Sc(SC_HANDLE);
impl Drop for Sc {
    fn drop(&mut self) {
        unsafe { CloseServiceHandle(self.0) };
    }
}

fn manager() -> Res<Sc> {
    let h = unsafe { OpenSCManagerW(null(), null(), SC_MANAGER_ALL_ACCESS) };
    if h.is_null() { Err(why("the services")) } else { Ok(Sc(h)) }
}

/// None: there is no such service.
fn service(name: &str) -> Res<Option<Sc>> {
    let m = manager()?;
    let h = unsafe { OpenServiceW(m.0, wide(name).as_ptr(), SERVICE_ALL_ACCESS) };
    match h.is_null() {
        false => Ok(Some(Sc(h))),
        _ if unsafe { GetLastError() } == ERROR_SERVICE_DOES_NOT_EXIST => Ok(None),
        _ => Err(why(name)),
    }
}

pub fn exists(name: &str) -> bool {
    matches!(service(name), Ok(Some(_)))
}

pub struct New<'a> {
    pub name: &'a str,
    pub title: &'a str,
    pub kind: u32,
    pub start: u32,
    pub path: &'a str,
    pub group: &'a str,
    pub needs: &'a str,
}

/// Makes the service, or brings the one that is there up to date.
pub fn create(n: &New) -> Res<()> {
    let mut needs: Vec<u16> = wide(n.needs);
    needs.push(0);
    let (name, title, path, group) = (wide(n.name), wide(n.title), wide(n.path), wide(n.group));
    let group = if n.group.is_empty() { null() } else { group.as_ptr() };
    let needs = if n.needs.is_empty() { null() } else { needs.as_ptr() };
    if let Some(s) = service(n.name)? {
        let ok = unsafe { ChangeServiceConfigW(s.0, n.kind, n.start, SERVICE_ERROR_NORMAL, path.as_ptr(), group, null_mut(), needs, null(), null(), title.as_ptr()) };
        return if ok == 0 { Err(why(n.name)) } else { Ok(()) };
    }
    let m = manager()?;
    let h = unsafe { CreateServiceW(m.0, name.as_ptr(), title.as_ptr(), SERVICE_ALL_ACCESS, n.kind, n.start, SERVICE_ERROR_NORMAL, path.as_ptr(), group, null_mut(), needs, null(), null()) };
    if h.is_null() { Err(why(n.name)) } else { drop(Sc(h)); Ok(()) }
}

/// What it is for, and that Windows starts it again if it ever ends by itself.
pub fn describe(name: &str, text: &str) -> Res<()> {
    let s = service(name)?.ok_or("the service is gone")?;
    let mut t = wide(text);
    let d = SERVICE_DESCRIPTIONW { lpDescription: t.as_mut_ptr() };
    let mut again = [SC_ACTION { Type: SC_ACTION_RESTART, Delay: 5000 }; 3];
    let f = SERVICE_FAILURE_ACTIONSW { dwResetPeriod: 86400, lpRebootMsg: null_mut(), lpCommand: null_mut(), cActions: 3, lpsaActions: again.as_mut_ptr() };
    unsafe {
        let ok = ChangeServiceConfig2W(s.0, SERVICE_CONFIG_DESCRIPTION, (&d as *const SERVICE_DESCRIPTIONW).cast()) != 0
            && ChangeServiceConfig2W(s.0, SERVICE_CONFIG_FAILURE_ACTIONS, (&f as *const SERVICE_FAILURE_ACTIONSW).cast()) != 0;
        if ok { Ok(()) } else { Err(why(name)) }
    }
}

fn state(s: &Sc) -> (u32, u32) {
    unsafe {
        let (mut p, mut n): (SERVICE_STATUS_PROCESS, u32) = (zeroed(), 0);
        QueryServiceStatusEx(s.0, SC_STATUS_PROCESS_INFO, (&mut p as *mut SERVICE_STATUS_PROCESS).cast(), size_of::<SERVICE_STATUS_PROCESS>() as u32, &mut n);
        (p.dwCurrentState, p.dwWin32ExitCode)
    }
}

fn until(s: &Sc, want: u32) -> bool {
    (0..100).any(|_| state(s).0 == want || { std::thread::sleep(Duration::from_millis(200)); false })
}

pub fn start(name: &str) -> Res<()> {
    let s = service(name)?.ok_or("the service is gone")?;
    if unsafe { StartServiceW(s.0, 0, null()) } == 0 && unsafe { GetLastError() } != ERROR_SERVICE_ALREADY_RUNNING {
        return Err(why(name));
    }
    if until(&s, SERVICE_RUNNING) { Ok(()) } else { Err(format!("{name} did not start (code {})", state(&s).1)) }
}

pub fn stop(name: &str) -> Res<()> {
    let Some(s) = service(name)? else { return Ok(()) };
    let process = unsafe {
        let (mut p, mut n): (SERVICE_STATUS_PROCESS, u32) = (zeroed(), 0);
        QueryServiceStatusEx(s.0, SC_STATUS_PROCESS_INFO, (&mut p as *mut SERVICE_STATUS_PROCESS).cast(), size_of::<SERVICE_STATUS_PROCESS>() as u32, &mut n);
        Handle(if p.dwProcessId == 0 { null_mut() } else { OpenProcess(PROCESS_SYNCHRONIZE, 0, p.dwProcessId) })
    };
    let mut st: SERVICE_STATUS = unsafe { zeroed() };
    unsafe { ControlService(s.0, SERVICE_CONTROL_STOP, &mut st) };
    if !until(&s, SERVICE_STOPPED) {
        return Err(format!("{name} does not stop"));
    }
    // it says "stopped" a moment before its process ends, and until then its file can't be deleted
    if !process.0.is_null() {
        unsafe { WaitForSingleObject(process.0, 10_000) };
    }
    Ok(())
}

pub fn delete(name: &str) -> Res<()> {
    let Some(s) = service(name)? else { return Ok(()) };
    match unsafe { DeleteService(s.0) } {
        0 if unsafe { GetLastError() } != ERROR_SERVICE_MARKED_FOR_DELETE => Err(why(name)),
        _ => Ok(()),
    }
}

/// Explorer looks at the menus again.
pub fn tell_explorer() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) };
}
