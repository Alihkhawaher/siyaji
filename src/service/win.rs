//! Windows: who calls, a pipe that reads and writes at the same time, and starting a program as the caller.
use std::collections::HashMap;
use std::ffi::c_void;
use std::io::{self, Read, Write};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, ConvertStringSidToSidW};
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::{CreateDirectoryW, CreateFileW, FlushFileBuffers, GetDriveTypeW, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::Pipes::*;
use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;
use windows_sys::Win32::System::RemoteDesktop::*;
use windows_sys::Win32::System::Registry::{RegEnumKeyExW, RegGetValueW, HKEY_USERS, RRF_RT_REG_SZ};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};

use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::*;

pub use crate::filter::{wide, Res};

pub struct Handle(pub HANDLE);
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe { CloseHandle(self.0) };
        }
    }
}

pub fn why(what: &str) -> String {
    format!("{what}: {}", io::Error::last_os_error())
}

fn text(p: *const u16) -> String {
    unsafe {
        let n = (0..).take_while(|i| *p.add(*i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

/// Rights written as text (SDDL), for a pipe, a folder or a token.
pub struct Rights(pub PSECURITY_DESCRIPTOR);
impl Rights {
    pub fn new(sddl: &str) -> Res<Rights> {
        let mut p = null_mut();
        match unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(sddl).as_ptr(), 1, &mut p, null_mut()) } {
            0 => Err(why("rights")),
            _ => Ok(Rights(p)),
        }
    }
    pub fn dacl(&self) -> *mut ACL {
        let (mut there, mut acl, mut d) = (0, null_mut(), 0);
        unsafe { GetSecurityDescriptorDacl(self.0, &mut there, &mut acl, &mut d) };
        acl
    }
}
impl Drop for Rights {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

/// A new folder that only the system and administrators can open (and the account this runs under, in a test).
pub fn private_folder(d: &std::path::Path) -> Res<()> {
    let r = Rights::new(&format!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;{})", me()?))?;
    let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: r.0, bInheritHandle: 0 };
    match unsafe { CreateDirectoryW(wide(&d.to_string_lossy()).as_ptr(), &sa) } {
        0 => Err(why(&d.display().to_string())),
        _ => Ok(()),
    }
}

// ---------------------------------------------------------------- pipes

/// A pipe's end that can be read and written at the same time; an ordinary handle makes one wait for the other.
pub struct Duplex(Handle);

fn overlapped(h: HANDLE, go: impl FnOnce(*mut OVERLAPPED) -> i32) -> io::Result<u32> {
    unsafe {
        let event = Handle(CreateEventW(null(), 1, 0, null()));
        let mut o: OVERLAPPED = zeroed();
        o.hEvent = event.0;
        if go(&mut o) == 0 && GetLastError() != ERROR_IO_PENDING {
            return Err(io::Error::last_os_error());
        }
        let mut n = 0;
        if GetOverlappedResult(h, &o, &mut n, 1) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(n)
    }
}

impl Duplex {
    /// The service's end. `first`: nobody else may have a pipe of this name yet.
    pub fn new(name: &str, first: bool) -> Res<Duplex> {
        // signed-in users of this PC, not over the network; they may not make another pipe of this name (no 0x4)
        let r = Rights::new(&format!("D:(D;;GA;;;NU)(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;{})(A;;0x12019b;;;IU)", me()?))?;
        let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: r.0, bInheritHandle: 0 };
        let open = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
        let h = Handle(unsafe { CreateNamedPipeW(wide(name).as_ptr(), open, PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, 65536, 65536, 0, &sa) });
        if h.0 == INVALID_HANDLE_VALUE {
            return Err(why(&format!("the pipe {name}")));
        }
        Ok(Duplex(h))
    }

    /// Waits for a caller. False: it was gone again at once.
    pub fn connect(&self) -> bool {
        match overlapped(self.0 .0, |o| unsafe { ConnectNamedPipe(self.0 .0, o) }) {
            Err(e) => e.raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32),
            _ => true,
        }
    }

    /// The caller's end.
    pub fn open(name: &str) -> Res<Duplex> {
        for _ in 0..50 {
            let h = unsafe { CreateFileW(wide(name).as_ptr(), 0x0012_019B, 0, null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, null_mut()) };
            if h != INVALID_HANDLE_VALUE {
                return Ok(Duplex(Handle(h)));
            }
            match unsafe { GetLastError() } {
                ERROR_PIPE_BUSY => std::thread::sleep(std::time::Duration::from_millis(40)),
                ERROR_FILE_NOT_FOUND => return Err("The Siyaji service is not running.".into()),
                _ => return Err(why("The Siyaji service can't be reached")),
            }
        }
        Err("The Siyaji service is busy. Try again.".into())
    }

    /// Has the other end gone?
    pub fn closed(&self) -> bool {
        unsafe { PeekNamedPipe(self.0 .0, null_mut(), 0, null_mut(), null_mut(), null_mut()) == 0 }
    }

    /// Waits until the other end has read everything.
    pub fn finish(&self) {
        unsafe { FlushFileBuffers(self.0 .0) };
    }

    pub fn hang_up(&self) {
        unsafe { DisconnectNamedPipe(self.0 .0) };
    }
}

impl Read for &Duplex {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match overlapped(self.0 .0, |o| unsafe { ReadFile(self.0 .0, b.as_mut_ptr(), b.len() as u32, null_mut(), o) }) {
            Err(e) if matches!(e.raw_os_error().map(|x| x as u32), Some(ERROR_BROKEN_PIPE | ERROR_PIPE_NOT_CONNECTED)) => Ok(0),
            r => r.map(|n| n as usize),
        }
    }
}
impl Write for &Duplex {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        overlapped(self.0 .0, |o| unsafe { WriteFile(self.0 .0, b.as_ptr(), b.len() as u32, null_mut(), o) }).map(|n| n as usize)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// One line, at most `max` bytes. None: the other end closed.
pub fn read_line(r: &mut impl io::BufRead, max: usize) -> Res<Option<String>> {
    let mut b = vec![];
    io::BufRead::read_until(&mut r.by_ref().take(max as u64 + 1), b'\n', &mut b).map_err(|e: io::Error| e.to_string())?;
    match b.last() {
        None => Ok(None),
        _ if b.len() > max => Err("the request is too long".into()),
        _ => String::from_utf8(b).map(Some).map_err(|_| "the request is not UTF-8".into()),
    }
}

// ---------------------------------------------------------------- who calls

pub struct Caller {
    pub pid: u32,
    /// Is it an administrator with the rights switched on? From Windows, not from the caller.
    pub admin: bool,
    /// The account's number (SID)
    pub sid: String,
    /// The caller's account without administrator rights, for starting programs. None if the caller only lets us see who it is
    /// (SECURITY_IDENTIFICATION), which is enough for everything else.
    token: Res<Handle>,
    pub system: bool,
    process: Handle,
}

impl Caller {
    /// After the first line was read; Windows doesn't say who calls before.
    pub fn of(pipe: &Duplex) -> Res<Caller> {
        unsafe {
            let mut pid = 0;
            if GetNamedPipeClientProcessId(pipe.0 .0, &mut pid) == 0 {
                return Err(why("the caller's number"));
            }
            let process = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid));
            if process.0.is_null() {
                return Err(why("the calling program"));
            }
            if ImpersonateNamedPipeClient(pipe.0 .0) == 0 {
                return Err(why("the caller's account"));
            }
            let mut t = null_mut();
            let ok = OpenThreadToken(GetCurrentThread(), TOKEN_QUERY | TOKEN_DUPLICATE, 1, &mut t);
            let e = why("the caller's account");
            if RevertToSelf() == 0 {
                std::process::abort(); // never go on with somebody else's account
            }
            if ok == 0 {
                return Err(e);
            }
            let t = Handle(t);
            let admin = member(&t, "S-1-5-32-544")?;
            let (token, sid) = (without_admin(&t, admin), user_sid(&t)?);
            Ok(Caller { pid, admin, system: sid == "S-1-5-18", sid, token, process })
        }
    }

    pub fn token(&self) -> Res<&Handle> {
        self.token.as_ref().map_err(Clone::clone)
    }

    /// Still the program that called, not another one with its number.
    pub fn runs(&self) -> bool {
        unsafe { WaitForSingleObject(self.process.0, 0) == WAIT_TIMEOUT }
    }
}

fn info<T>(t: &Handle, what: TOKEN_INFORMATION_CLASS) -> Res<T> {
    unsafe {
        let (mut v, mut n): (T, u32) = (zeroed(), 0);
        match GetTokenInformation(t.0, what, (&mut v as *mut T).cast(), size_of::<T>() as u32, &mut n) {
            0 => Err(why("the account")),
            _ => Ok(v),
        }
    }
}

fn member(t: &Handle, sid: &str) -> Res<bool> {
    unsafe {
        let (mut s, mut yes) = (null_mut(), 0);
        ConvertStringSidToSidW(wide(sid).as_ptr(), &mut s);
        let ok = CheckTokenMembership(t.0, s, &mut yes);
        LocalFree(s);
        if ok == 0 { Err(why("the account's groups")) } else { Ok(yes != 0) }
    }
}

pub fn user_sid(t: &Handle) -> Res<String> {
    unsafe {
        let (mut b, mut n) = ([0u64; 32], 0);
        if GetTokenInformation(t.0, TokenUser, b.as_mut_ptr().cast(), 256, &mut n) == 0 {
            return Err(why("the account"));
        }
        let mut s = null_mut();
        if ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut s) == 0 {
            return Err(why("the account"));
        }
        let r = text(s);
        LocalFree(s.cast());
        Ok(r)
    }
}

/// The account this program runs under: the system's for the service, the developer's in a test.
fn me() -> Res<String> {
    let mut t = null_mut();
    match unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t) } {
        0 => Err(why("the own account")),
        _ => user_sid(&Handle(t)),
    }
}

/// The same account, as its programs normally run: without administrator rights.
fn without_admin(t: &Handle, admin: bool) -> Res<Handle> {
    unsafe {
        let primary = |t: HANDLE| {
            let mut p = null_mut();
            match DuplicateTokenEx(t, 0x0200_0000, /* as much as I may */ null(), SecurityImpersonation, TokenPrimary, &mut p) {
                0 => Err(why("the caller's account")),
                _ => Ok(Handle(p)),
            }
        };
        if !admin {
            return primary(t.0);
        }
        if info::<TOKEN_ELEVATION_TYPE>(t, TokenElevationType)? == TokenElevationTypeFull {
            // Windows keeps the ordinary one beside it
            return primary(Handle(info::<TOKEN_LINKED_TOKEN>(t, TokenLinkedToken)?.LinkedToken).0);
        }
        // an administrator without that pair (User Account Control off): take the rights away
        let all = primary(t.0)?;
        let mut less = null_mut();
        if CreateRestrictedToken(all.0, LUA_TOKEN, 0, null(), 0, null(), 0, null(), &mut less) == 0 {
            return Err(why("the account without administrator rights"));
        }
        let less = Handle(less);
        let me = user_sid(&less)?;
        let set = |what, p: *const c_void, n: usize| match SetTokenInformation(less.0, what, p, n as u32) {
            0 => Err(why("the account without administrator rights")),
            _ => Ok(()),
        };
        let (mut medium, mut user) = (null_mut(), null_mut());
        ConvertStringSidToSidW(wide("S-1-16-8192").as_ptr(), &mut medium);
        ConvertStringSidToSidW(wide(&me).as_ptr(), &mut user);
        let r = Rights::new(&format!("D:(A;;GA;;;SY)(A;;GA;;;{me})"))?;
        let label = TOKEN_MANDATORY_LABEL { Label: SID_AND_ATTRIBUTES { Sid: medium, Attributes: 0x20 } };
        let all = set(TokenIntegrityLevel, (&label as *const TOKEN_MANDATORY_LABEL).cast(), size_of::<TOKEN_MANDATORY_LABEL>())
            .and_then(|_| set(TokenOwner, (&TOKEN_OWNER { Owner: user } as *const TOKEN_OWNER).cast(), size_of::<TOKEN_OWNER>()))
            .and_then(|_| set(TokenDefaultDacl, (&TOKEN_DEFAULT_DACL { DefaultDacl: r.dacl() } as *const TOKEN_DEFAULT_DACL).cast(), size_of::<TOKEN_DEFAULT_DACL>()));
        LocalFree(medium);
        LocalFree(user);
        all?;
        if member(&impersonation(&less)?, "S-1-5-32-544")? {
            return Err("the account still has administrator rights".into());
        }
        Ok(less)
    }
}

fn impersonation(t: &Handle) -> Res<Handle> {
    let mut p = null_mut();
    match unsafe { DuplicateTokenEx(t.0, TOKEN_QUERY | TOKEN_IMPERSONATE, null(), SecurityIdentification, TokenImpersonation, &mut p) } {
        0 => Err(why("the account")),
        _ => Ok(Handle(p)),
    }
}

// ---------------------------------------------------------------- users

/// A user's %...% names, in capitals.
pub type Env = HashMap<String, String>;

pub fn env_of(token: &Handle) -> Res<Env> {
    unsafe {
        let mut b = null_mut();
        if CreateEnvironmentBlock(&mut b, token.0, 0) == 0 {
            return Err(why("the user's folders"));
        }
        let (mut p, mut e) = (b as *const u16, Env::new());
        while *p != 0 {
            let line = text(p);
            p = p.add((0..).take_while(|i| *p.add(*i) != 0).count() + 1);
            if let Some((k, v)) = line.split_once('=').filter(|x| !x.0.is_empty()) {
                e.insert(k.to_uppercase(), v.into());
            }
        }
        DestroyEnvironmentBlock(b);
        Ok(e)
    }
}

/// Folders with the user's own files in them.
pub fn personal_folders(token: &Handle) -> Vec<String> {
    [&FOLDERID_Profile, &FOLDERID_Desktop, &FOLDERID_Documents, &FOLDERID_Downloads, &FOLDERID_Pictures, &FOLDERID_Videos, &FOLDERID_Music, &FOLDERID_PublicDesktop, &FOLDERID_PublicDocuments, &FOLDERID_PublicDownloads]
        .into_iter().filter_map(|f| unsafe {
            let mut p = null_mut();
            let ok = SHGetKnownFolderPath(f, 0, token.0, &mut p) == 0;
            let t = ok.then(|| text(p));
            CoTaskMemFree(p.cast());
            t
        }).collect()
}

/// Everyone who is signed in, also behind a locked screen. Only the system account may ask.
pub fn signed_in() -> Vec<Env> {
    let mut all = vec![];
    unsafe {
        let (mut p, mut n) = (null_mut(), 0);
        if WTSEnumerateSessionsW(null_mut(), 0, 1, &mut p, &mut n) == 0 {
            return all;
        }
        for s in std::slice::from_raw_parts(p, n as usize) {
            let mut t = null_mut();
            if s.SessionId != 0 && WTSQueryUserToken(s.SessionId, &mut t) != 0 {
                all.extend(env_of(&Handle(t)));
            }
        }
        WTSFreeMemory(p.cast());
    }
    all
}

/// Is this folder on a network drive? %NAME% folders are the user's own.
pub fn on_the_network(path: &str) -> bool {
    path.as_bytes().get(1) == Some(&b':') && unsafe { GetDriveTypeW(wide(&format!("{}\\", &path[..2])).as_ptr()) } == 4
}

/// The two letters of the country that the signed-in person has set in Windows; "" if nobody is, or it can't be read.
pub fn country() -> String {
    unsafe {
        for i in 0.. {
            let (mut b, mut n) = ([0u16; 256], 256);
            if RegEnumKeyExW(HKEY_USERS, i, b.as_mut_ptr(), &mut n, null(), null_mut(), null_mut(), null_mut()) != 0 {
                break;
            }
            let sid = String::from_utf16_lossy(&b[..n as usize]);
            if !sid.starts_with("S-1-5-21-") || sid.ends_with("_Classes") {
                continue;
            }
            let (mut v, mut size) = ([0u16; 16], 32);
            let key = wide(&format!("{sid}\\Control Panel\\International\\Geo"));
            if RegGetValueW(HKEY_USERS, key.as_ptr(), wide("Name").as_ptr(), RRF_RT_REG_SZ, null_mut(), v.as_mut_ptr().cast(), &mut size) == 0 {
                return String::from_utf16_lossy(&v[..v.iter().position(|c| *c == 0).unwrap_or(0)]);
            }
        }
    }
    String::new()
}

// ---------------------------------------------------------------- programs

pub fn program_of(pid: u32) -> Option<String> {
    unsafe {
        let h = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid));
        let (mut b, mut n) = ([0u16; 2048], 2048);
        (!h.0.is_null() && QueryFullProcessImageNameW(h.0, 0, b.as_mut_ptr(), &mut n) != 0).then(|| String::from_utf16_lossy(&b[..n as usize]))
    }
}

/// Every running program's file, as the kernel names it.
pub fn running() -> Vec<String> {
    let mut all = vec![0u32; 8192];
    let mut n = 0;
    unsafe {
        K32EnumProcesses(all.as_mut_ptr(), 4 * all.len() as u32, &mut n);
        all[..n as usize / 4].iter().filter_map(|pid| {
            let h = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, *pid));
            let (mut b, mut n) = ([0u16; 2048], 2048);
            (!h.0.is_null() && QueryFullProcessImageNameW(h.0, PROCESS_NAME_NATIVE, b.as_mut_ptr(), &mut n) != 0).then(|| String::from_utf16_lossy(&b[..n as usize]))
        }).collect()
    }
}

fn born(pid: u32) -> Option<u64> {
    unsafe {
        let h = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid));
        let mut t: [FILETIME; 4] = zeroed();
        let [a, b, c, d] = &mut t;
        (!h.0.is_null() && GetProcessTimes(h.0, a, b, c, d) != 0).then(|| (a.dwHighDateTime as u64) << 32 | a.dwLowDateTime as u64)
    }
}

/// The program, the one that started it, and so on, as far as they still run.
pub fn line_up(pid: u32) -> Vec<u32> {
    let mut parents = HashMap::new();
    unsafe {
        let s = Handle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0));
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(s.0, &mut e);
        while more != 0 {
            parents.insert(e.th32ProcessID, e.th32ParentProcessID);
            more = Process32NextW(s.0, &mut e);
        }
    }
    let mut all = vec![pid];
    while let Some(up) = parents.get(all.last().unwrap()).filter(|p| parents.contains_key(p) && !all.contains(p)) {
        // a younger one only got the number of the real parent
        if born(*up).zip(born(*all.last().unwrap())).is_some_and(|(up, me)| up > me) {
            break;
        }
        all.push(*up);
    }
    all
}

/// One program and everything it starts.
pub struct Job(Handle);
impl Job {
    pub fn new() -> Res<Job> {
        let h = Handle(unsafe { CreateJobObjectW(null(), null()) });
        if h.0.is_null() { Err(why("a job")) } else { Ok(Job(h)) }
    }
    pub fn empty(&self) -> bool {
        unsafe {
            let mut i: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = zeroed();
            QueryInformationJobObject(self.0 .0, JobObjectBasicAccountingInformation, (&mut i as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(), size_of_val(&i) as u32, null_mut()) != 0 && i.ActiveProcesses == 0
        }
    }
    /// Also this program, and everything it starts.
    pub fn add(&self, pid: u32) {
        unsafe {
            let h = Handle(OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid));
            if !h.0.is_null() {
                AssignProcessToJobObject(self.0 .0, h.0);
            }
        }
    }
    pub fn stop(&self) {
        unsafe { TerminateJobObject(self.0 .0, 1) };
    }
    pub fn has(&self, pid: u32) -> bool {
        unsafe {
            let (h, mut yes) = (Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid)), 0);
            !h.0.is_null() && IsProcessInJob(h.0, self.0 .0, &mut yes) != 0 && yes != 0
        }
    }
}

/// A program that was started paused. Dropped without `go`, it is ended: it has run nothing.
pub struct Paused {
    pub pid: u32,
    process: Handle,
    thread: Handle,
    going: bool,
}

impl Paused {
    pub fn go(mut self, job: &Job) -> Res<Handle> {
        unsafe {
            if AssignProcessToJobObject(job.0 .0, self.process.0) == 0 || ResumeThread(self.thread.0) == u32::MAX {
                return Err(why("the program can't be let go"));
            }
        }
        self.going = true;
        Ok(Handle(std::mem::replace(&mut self.process.0, null_mut())))
    }
}
impl Drop for Paused {
    fn drop(&mut self) {
        if !self.going {
            unsafe { TerminateProcess(self.process.0, 1) };
        }
    }
}

/// Starts a program paused, as `token`'s user on that user's screen. `io`: its input, output and error output.
pub fn start_paused(token: &Handle, exe: &str, args: &[String], dir: Option<&str>, io: Option<[HANDLE; 3]>) -> Res<Paused> {
    unsafe {
        let mut line = wide(&std::iter::once(exe).chain(args.iter().map(String::as_str)).map(quote).collect::<Vec<_>>().join(" "));
        if line.len() > 32767 {
            return Err("the command is too long for Windows (32767 characters)".into());
        }
        let mut env = null_mut();
        if CreateEnvironmentBlock(&mut env, token.0, 0) == 0 {
            return Err(why("the user's settings"));
        }
        let mut desktop = wide("winsta0\\default");
        let mut si: STARTUPINFOEXW = zeroed();
        si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        si.StartupInfo.lpDesktop = desktop.as_mut_ptr();
        // only these three handles go to the program, nothing else of the service
        let (mut room, mut n) = (vec![0u64; 64], 512);
        let mut flags = CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT;
        si.lpAttributeList = room.as_mut_ptr().cast();
        let mut ok = InitializeProcThreadAttributeList(si.lpAttributeList, 1, 0, &mut n) != 0;
        if let Some(io) = &io {
            flags |= CREATE_NO_WINDOW;
            si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            [si.StartupInfo.hStdInput, si.StartupInfo.hStdOutput, si.StartupInfo.hStdError] = *io;
            for h in io {
                ok &= SetHandleInformation(*h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) != 0;
            }
            ok &= UpdateProcThreadAttribute(si.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize, io.as_ptr().cast(), size_of_val(io), null_mut(), null()) != 0;
        }
        let mut pi: PROCESS_INFORMATION = zeroed();
        let dir = dir.map(wide);
        ok = ok && CreateProcessAsUserW(token.0, wide(exe).as_ptr(), line.as_mut_ptr(), null(), null(), io.is_some() as i32, flags, env, dir.as_ref().map_or(null(), |d| d.as_ptr()), &si.StartupInfo, &mut pi) != 0;
        let (code, e) = (GetLastError(), why(exe));
        DeleteProcThreadAttributeList(si.lpAttributeList);
        DestroyEnvironmentBlock(env);
        match (ok, code) {
            (true, _) => Ok(Paused { pid: pi.dwProcessId, process: Handle(pi.hProcess), thread: Handle(pi.hThread), going: false }),
            (_, ERROR_ELEVATION_REQUIRED) => Err(format!("{exe} asks for administrator rights. Siyaji starts nothing with them.")),
            _ => Err(e),
        }
    }
}

/// One argument, so that the program reads back exactly this text.
pub fn quote(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return a.into();
    }
    let (mut out, mut slashes) = (String::from("\""), 0);
    for c in a.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(slashes * 2 + 1));
                slashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(slashes));
                slashes = 0;
            }
        }
        if c != '\\' {
            out.push(c);
        }
    }
    out + &"\\".repeat(slashes * 2) + "\""
}

/// A one-way pipe: the end to read, the end to write.
pub fn pipe() -> Res<(Arc<Handle>, Arc<Handle>)> {
    let (mut r, mut w) = (null_mut(), null_mut());
    match unsafe { CreatePipe(&mut r, &mut w, null(), 65536) } {
        0 => Err(why("a pipe")),
        _ => Ok((Arc::new(Handle(r)), Arc::new(Handle(w)))),
    }
}

pub fn read(h: &Handle, b: &mut [u8]) -> usize {
    let mut n = 0;
    unsafe { ReadFile(h.0, b.as_mut_ptr(), b.len() as u32, &mut n, null_mut()) };
    n as usize
}

pub fn write_all(h: &Handle, mut b: &[u8]) -> bool {
    while !b.is_empty() {
        let mut n = 0;
        if unsafe { WriteFile(h.0, b.as_ptr(), b.len() as u32, &mut n, null_mut()) } == 0 {
            return false;
        }
        b = &b[n as usize..];
    }
    true
}

pub fn wait_end(process: &Handle) -> u32 {
    let mut code = 1;
    unsafe {
        WaitForSingleObject(process.0, INFINITE);
        GetExitCodeProcess(process.0, &mut code);
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

    #[test]
    fn arguments_come_back_as_they_were() {
        let all = ["", "a", "a b", "\"", "\\", "a b\\", "a\\\"b c", "\\\\server\\x y\\", "x\ny", "ä ö"];
        let line = wide(&std::iter::once("p.exe").chain(all).map(quote).collect::<Vec<_>>().join(" "));
        let mut n = 0;
        let p = unsafe { CommandLineToArgvW(line.as_ptr(), &mut n) };
        let got: Vec<String> = (1..n as usize).map(|i| text(unsafe { *p.add(i) })).collect();
        unsafe { LocalFree(p.cast()) };
        assert_eq!(got, all);
    }

    #[test]
    fn running_programs_are_found() {
        let me = crate::filter::real_path(std::env::current_exe().unwrap().to_str().unwrap()).unwrap();
        assert!(running().iter().any(|p| p.eq_ignore_ascii_case(&me)));
    }

    #[test]
    fn the_line_up_begins_with_the_program_and_its_parent() {
        let l = line_up(std::process::id());
        assert!(l[0] == std::process::id() && l.len() > 1, "{l:?}");
    }
}
