//! Talks to the file filter (`driver/`): gives it the rules, reads its log. Needs administrator rights.
//!
//! The rules are a JSON file:
//!   { "apps": [ { "name": "Claude", "program": "C:\\...\\AnthropicClaude",
//!                 "folders": [ { "path": "%APPDATA%\\Claude", "write": true }, { "path": "C:\\Windows" } ] } ] }
//! `program` is the app's file, or a folder: every program in it. What the app starts is fenced in with it. Its own program folder can
//! always be read. Everything that is not listed is closed. More entries of an app:
//!   "id": 7                 its number. A running app keeps its number, so don't give it to another app. Without it: its place in the list
//!   "monitor": true        nothing is refused; the log shows what would have been, so the user can choose
//!   "never": [ "C:\\..." ]   closed also in monitor mode, and inside an allowed folder; network shares are
//!                            closed with it, because a folder of this PC can be reached as one

use serde_json::Value;
use std::ffi::c_void;
use std::net::IpAddr;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, GetFinalPathNameByHandleW, QueryDosDeviceW, FILE_FLAG_BACKUP_SEMANTICS, OPEN_EXISTING, VOLUME_NAME_NT,
};
use windows_sys::Win32::Storage::InstallableFileSystems::{FilterConnectCommunicationPort, FilterSendMessage};
use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;

pub type Res<T> = Result<T, String>;

const APP: u16 = 1;
const READ: u16 = 2;
const WRITE: u16 = 3;
const MONITOR: u16 = 4;
const NEVER: u16 = 5;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn expand(s: &str) -> String {
    let mut b = vec![0u16; 32768];
    let n = unsafe { ExpandEnvironmentStringsW(wide(s).as_ptr(), b.as_mut_ptr(), b.len() as u32) } as usize;
    String::from_utf16_lossy(&b[..n.clamp(1, b.len()) - 1])
}

/// A folder as the filter sees it. An existing one is followed to where it really is: Documents can be a link to another drive, and
/// a "never" for the link alone would close nothing.
pub fn real_path(path: &str) -> Res<String> {
    let plain = kernel_path(path)?;
    unsafe {
        let h = CreateFileW(wide(&expand(path)).as_ptr(), 0, 7, null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, null_mut());
        if h == INVALID_HANDLE_VALUE {
            return Ok(plain);
        }
        let mut b = vec![0u16; 32768];
        let n = GetFinalPathNameByHandleW(h, b.as_mut_ptr(), b.len() as u32, VOLUME_NAME_NT) as usize;
        CloseHandle(h);
        if n == 0 || n >= b.len() {
            return Ok(plain);
        }
        Ok(String::from_utf16_lossy(&b[..n]).trim_end_matches('\\').to_string())
    }
}

/// C:\x as the kernel names it: \Device\HarddiskVolume3\x
pub fn kernel_path(path: &str) -> Res<String> {
    let p = expand(path).replace('/', "\\");
    let (drive, rest) = p.split_at_checked(2).ok_or(format!("{path}: not a full path"))?;
    if !drive.ends_with(':') || !rest.starts_with('\\') || p.contains('%') || p.split('\\').any(|x| x == ".." || x == ".") {
        return Err(format!("{path}: not a full path like C:\\folder"));
    }
    let mut b = vec![0u16; 1024];
    if unsafe { QueryDosDeviceW(wide(drive).as_ptr(), b.as_mut_ptr(), b.len() as u32) } == 0 {
        return Err(format!("{path}: there is no drive {drive}"));
    }
    let dev = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
    if !dev.starts_with("\\Device\\") {
        return Err(format!("{path}: {drive} is another folder's name (subst); give the real folder"));
    }
    Ok(format!("{dev}{}", rest.trim_end_matches('\\')))
}

/// A rule file, as the filter wants it.
pub fn rules(json: &str) -> Res<Vec<u8>> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("the rules can't be read: {e}"))?;
    let mut out = vec![];
    let mut add = |app: u16, kind: u16, path: &str| -> Res<()> {
        let t: Vec<u16> = real_path(path)?.encode_utf16().collect();
        for x in [app, kind, (t.len() * 2) as u16, 0].iter().chain(&t) {
            out.extend(x.to_le_bytes());
        }
        Ok(())
    };
    let mut used = vec![];
    for (i, a) in v["apps"].as_array().ok_or("the rules have no \"apps\"")?.iter().enumerate() {
        let app = match a.get("id") {
            None => i as u64 + 1,
            Some(n) => n.as_u64().unwrap_or(0),
        };
        if !(1..=0xFFFF).contains(&app) || used.contains(&app) {
            return Err(format!("app {}: its \"id\" must be a number of its own, 1 to 65535", i + 1));
        }
        used.push(app);
        let app = app as u16;
        let program = a["program"].as_str().ok_or(format!("app {app} has no \"program\""))?;
        add(app, APP, program)?;
        let own = if program.to_lowercase().ends_with(".exe") { program.rsplit_once('\\').map_or(program, |x| x.0) } else { program };
        add(app, READ, own)?;
        for f in a["folders"].as_array().into_iter().flatten() {
            let p = f["path"].as_str().ok_or(format!("app {app}: a folder has no \"path\""))?;
            add(app, if f["write"] == true { WRITE } else { READ }, p)?;
        }
        if a["monitor"] == true {
            add(app, MONITOR, program)?;
        }
        for n in a["never"].as_array().into_iter().flatten() {
            add(app, NEVER, n.as_str().ok_or(format!("app {app}: \"never\" is a list of folders"))?)?;
        }
    }
    Ok(out)
}

/// One refused access. The same in driver/src/lib.rs.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Line {
    pub time: i64,
    pub pid: u32,
    pub access: u32,
    pub app: u16,
    pub kind: u16,
    pub length: u16,
    pub more: u16,
    pub name: [u16; 320],
}

impl Line {
    pub fn path(&self) -> String {
        String::from_utf16_lossy(&self.name[..(self.length as usize).min(320)])
    }
    pub fn what(&self) -> &'static str {
        match self.kind % 10 {
            1 => "read",
            2 => "change",
            3 => "move",
            _ => "not-recognised",
        }
    }
    /// Monitor mode: written down, not refused.
    pub fn allowed(&self) -> bool {
        self.kind >= 10
    }
}

/// One entry of the network lists, as the driver reads them. The same in driver/src/net.rs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Entry {
    /// The app has a list: what it lacks is refused.
    List(u16),
    /// Nothing is refused, only written down.
    Monitor(u16),
    /// An address of the app's list; port 0: any.
    Address(u16, IpAddr, u16),
}

impl Entry {
    pub fn bytes(&self) -> [u8; 24] {
        let (app, kind, address, port) = match *self {
            Entry::List(a) => (a, 1u16, None, 0),
            Entry::Monitor(a) => (a, 2, None, 0),
            Entry::Address(a, x, p) => (a, 3, Some(x), p),
        };
        let mut b = [0; 24];
        b[..2].copy_from_slice(&app.to_le_bytes());
        b[2..4].copy_from_slice(&kind.to_le_bytes());
        b[4..6].copy_from_slice(&port.to_le_bytes());
        match address {
            Some(IpAddr::V4(x)) => b[8..12].copy_from_slice(&x.octets()),
            Some(IpAddr::V6(x)) => {
                b[6] = 1;
                b[8..].copy_from_slice(&x.octets());
            }
            None => {}
        }
        b
    }
}

/// One refused connection. The same in driver/src/net.rs.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Connection {
    /// FILETIME
    pub time: i64,
    pub pid: u32,
    pub more: u32,
    pub app: u16,
    /// 1 refused, 2 refused from outside, 11 monitor mode: written down, not refused
    pub kind: u16,
    pub port: u16,
    pub v6: u16,
    pub address: [u8; 16],
    pub length: u16,
    pub program: [u16; 259],
}

impl Connection {
    pub fn address(&self) -> IpAddr {
        match self.v6 {
            0 => IpAddr::from([self.address[0], self.address[1], self.address[2], self.address[3]]),
            _ => IpAddr::from(self.address),
        }
    }
    /// As Windows names it: \device\harddiskvolume3\x.exe
    pub fn program(&self) -> String {
        String::from_utf16_lossy(&self.program[..(self.length as usize).min(259)]).trim_end_matches('\0').to_lowercase()
    }
}

/// One telling fact that was asked for. The same in driver/src/facts.rs.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Asked {
    /// FILETIME
    pub time: i64,
    pub pid: u32,
    pub more: u32,
    pub app: u16,
    /// Its place in the list, as the rules gave it
    pub fact: u16,
    /// 1 refused, 11 only written down
    pub kind: u16,
    pub length: u16,
    pub name: [u16; 260],
}

impl Asked {
    /// The registry key, and the value after " > "; or the program
    pub fn name(&self) -> String {
        String::from_utf16_lossy(&self.name[..(self.length as usize).min(260)])
    }
    pub fn refused(&self) -> bool {
        self.kind < 10
    }
}

pub struct Filter(HANDLE);
unsafe impl Send for Filter {} // the handle may be used from any thread

impl Filter {
    pub fn open() -> Res<Filter> {
        let mut h: HANDLE = null_mut();
        match unsafe { FilterConnectCommunicationPort(wide("\\pcbash").as_ptr(), 0, null(), 0, null_mut(), &mut h) } {
            0 => Ok(Filter(h)),
            e => Err(format!("the filter doesn't answer: is it loaded, and is this an administrator? (0x{e:08X})")),
        }
    }

    fn ask(&self, what: u32, more: &[u8], out: &mut [u8]) -> Res<usize> {
        let m: Vec<u8> = what.to_le_bytes().iter().chain(more).copied().collect();
        let mut n = 0u32;
        let (o, len) = if out.is_empty() { (null_mut(), 0) } else { (out.as_mut_ptr() as *mut c_void, out.len() as u32) };
        match unsafe { FilterSendMessage(self.0, m.as_ptr().cast(), m.len() as u32, o, len, &mut n) } {
            0 => Ok(n as usize),
            e => Err(format!("the filter refused message {what} (0x{e:08X})")),
        }
    }

    pub fn set_rules(&self, rules: &[u8]) -> Res<()> {
        self.ask(1, rules, &mut []).map(|_| ())
    }

    /// Rules, fenced programs, lost log lines.
    pub fn status(&self) -> Res<[u32; 3]> {
        let mut b = [0u8; 12];
        self.ask(3, &[], &mut b)?;
        Ok([0, 4, 8].map(|i| u32::from_le_bytes(b[i..i + 4].try_into().unwrap())))
    }

    /// What was refused since the last time.
    pub fn log(&self) -> Res<Vec<Line>> {
        unsafe { self.lines(2) }
    }

    /// The network lists from now on. A filter from before 2027-01-02, or one that could not reach Windows' network filter: an error.
    pub fn set_network(&self, entries: &[Entry]) -> Res<()> {
        let b: Vec<u8> = entries.iter().flat_map(|e| e.bytes()).collect();
        self.ask(6, &b, &mut []).map(|_| ())
    }

    /// The connections that were refused since the last time.
    pub fn network_log(&self) -> Res<Vec<Connection>> {
        unsafe { self.lines(7) }
    }

    /// The telling facts of each app from now on (facts::driver). A filter from before 2027-01-03: an error.
    pub fn set_facts(&self, rules: &[u8]) -> Res<()> {
        self.ask(8, rules, &mut []).map(|_| ())
    }

    /// The facts that were asked for since the last time.
    pub fn facts_log(&self) -> Res<Vec<Asked>> {
        unsafe { self.lines(9) }
    }

    /// `T` is a line of that log as the driver writes it: plain numbers, its size a multiple of 8.
    unsafe fn lines<T: Copy>(&self, what: u32) -> Res<Vec<T>> {
        let mut all = vec![];
        loop {
            let mut b = vec![0u64; 64 * size_of::<T>() / 8];
            let bytes = std::slice::from_raw_parts_mut(b.as_mut_ptr().cast::<u8>(), b.len() * 8);
            let n = match self.ask(what, &[], bytes) {
                Ok(n) => n / size_of::<T>(),
                Err(_) if !all.is_empty() => return Ok(all), // what was fetched is gone from the filter
                Err(e) => return Err(e),
            };
            all.extend_from_slice(std::slice::from_raw_parts(b.as_ptr().cast::<T>(), n));
            if n < 64 {
                return Ok(all);
            }
        }
    }

    /// Fences in a program that was started paused. With 0x10000 added to the app: only its facts count, all else is free.
    pub fn fence(&self, pid: u32, app: u32) -> Res<()> {
        let m: Vec<u8> = [pid, app].iter().flat_map(|x| x.to_le_bytes()).collect();
        self.ask(4, &m, &mut []).map(|_| ())
    }

    /// Which app is this program fenced in as? None: it isn't. A filter from before 2027-01-02 doesn't know the question: an error.
    pub fn app_of(&self, pid: u32) -> Res<Option<u32>> {
        self.app(5, pid)
    }

    /// For which app do this program's facts count? Also for a command that runs outside the fence for an app. A filter from before 2027-01-03: an error.
    pub fn facts_of(&self, pid: u32) -> Res<Option<u32>> {
        self.app(10, pid)
    }

    fn app(&self, what: u32, pid: u32) -> Res<Option<u32>> {
        let mut b = [0u8; 4];
        match self.ask(what, &pid.to_le_bytes(), &mut b)? {
            4 => Ok(Some(u32::from_le_bytes(b)).filter(|a| *a != 0)),
            n => Err(format!("the filter's answer has {n} bytes")),
        }
    }
}

impl Drop for Filter {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_become_what_the_filter_reads() {
        let r = rules(r#"{"apps":[{"program":"C:\\No-such-app\\a.exe","folders":[{"path":"C:\\No-such-data\\","write":true}],"monitor":true,"never":["C:\\No-such-keys"]}]}"#).unwrap();
        let w: Vec<u16> = r.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let (mut at, mut got) = (0, vec![]);
        while at < w.len() {
            let n = w[at + 2] as usize / 2;
            got.push((w[at], w[at + 1], String::from_utf16_lossy(&w[at + 4..at + 4 + n])));
            at += 4 + n;
        }
        let kinds: Vec<_> = got.iter().map(|g| (g.0, g.1)).collect();
        assert_eq!(kinds, [(1, APP), (1, READ), (1, WRITE), (1, MONITOR), (1, NEVER)]);
        assert!(got[0].2.starts_with("\\Device\\") && got[0].2.ends_with("\\No-such-app\\a.exe"));
        assert!(got[1].2.ends_with("\\No-such-app") && got[2].2.ends_with("\\No-such-data"));
    }

    #[test]
    fn a_path_that_is_not_full_is_refused() {
        for p in ["", "x", "folder\\x", "C:x", "\\\\server\\x", "C:\\a\\..\\b", "%NOT_THERE%\\x"] {
            assert!(kernel_path(p).is_err(), "{p}");
        }
    }

    #[test]
    fn a_link_is_followed_to_the_real_folder() {
        let d = std::env::temp_dir().join(format!("pcbash-link-{}", std::process::id()));
        let (real, link) = (d.join("real folder"), d.join("link"));
        std::fs::create_dir_all(&real).unwrap();
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&real).output().unwrap().status.success();
        assert!(ok, "no junction");
        let (a, b) = (real_path(link.to_str().unwrap()).unwrap(), real_path(real.to_str().unwrap()).unwrap());
        std::fs::remove_dir(&link).unwrap();
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(a, b);
        assert!(a.ends_with("\\real folder"), "{a}");
    }

    #[test]
    fn an_app_keeps_its_number() {
        let r = rules(r#"{"apps":[{"id":7,"program":"C:\\App\\a.exe"}]}"#).unwrap();
        assert_eq!(r[..2], [7, 0]);
        for bad in [r#"{"apps":[{"id":2,"program":"C:\\a"},{"id":2,"program":"C:\\b"}]}"#, r#"{"apps":[{"id":0,"program":"C:\\a"}]}"#] {
            assert!(rules(bad).is_err());
        }
    }

    #[test]
    fn the_line_has_the_drivers_size() {
        assert_eq!(size_of::<Line>(), 664);
        assert_eq!(size_of::<Connection>(), 560);
        assert_eq!(size_of::<Asked>(), 544);
    }

    #[test]
    fn list_entries_are_as_the_driver_reads_them() {
        let b = Entry::Address(7, "192.0.2.1".parse().unwrap(), 53).bytes();
        assert_eq!(b[..13], [7, 0, 3, 0, 53, 0, 0, 0, 192, 0, 2, 1, 0]);
        let b = Entry::Address(7, "2001:db8::1".parse().unwrap(), 0).bytes();
        assert_eq!((b[4], b[6], b[8], b[9], b[23]), (0, 1, 0x20, 0x01, 1));
        assert_eq!((Entry::List(1).bytes()[2], Entry::Monitor(1).bytes()[2]), (1, 2));
    }
}
