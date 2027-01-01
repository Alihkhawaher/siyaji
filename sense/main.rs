//! FenceSense: what does an app look up about Windows? It reads Windows' own tracing live, needs no driver, refuses nothing and changes nothing.
//!   fencesense watch OUT.tsv NAME=PART-OF-THE-PATH ...    until "fencesense stop"; as administrator
//!   fencesense stop                                       ends it, and says how much Windows' tracing lost
//!   fencesense plan OUT.tsv NAME REGION [FACT=on|off ...]  what would be allowed or refused with that region's rules and that consent (only shown)
//!   fencesense again OUT.tsv [NAME] [SINCE]               the same, counted from the lines; SINCE as in the lines: "2027-01-01 18:00:00"
//!   fencesense count OUT.tsv [NAME]                       which telling facts (src/facts/points.json) did the apps ask for, in their whole life?
//! It follows the programs whose path has that part, and everything they start. Written down are names, never contents: registry keys and values that
//! were asked for (not what was in them), files in Windows' and the programs' folders, questions to WMI, names looked up, programs started or opened.
//! Not seen: what was sent, the clipboard, pictures of the screen, and lists of running programs or windows.
//! A line: first time, last time, app, program, kind, times, result, what. The same thing again within 10 seconds is one line.
use pcbash::facts::{self, Points};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::ffi::c_void;
use std::io::Write;
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, SYSTEMTIME};
use windows_sys::Win32::Storage::FileSystem::{FileTimeToLocalFileTime, QueryDosDeviceW};
use windows_sys::Win32::System::Diagnostics::Etw::*;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::System::Time::FileTimeToSystemTime;

const SESSION: &str = "FenceSense";
const REGISTRY: GUID = GUID::from_u128(0x70eb4f03_c1de_4f73_a051_33d13d5413bd);
const PROCESS: GUID = GUID::from_u128(0x22fb2cd6_0e7b_422b_a0c7_2fad1fd0e716);
const FILE: GUID = GUID::from_u128(0xedd08927_9cc4_4e65_b970_c2560fb5c289);
const WMI: GUID = GUID::from_u128(0x1418ef04_b0b4_4623_bf7e_d74ab47bbdaa);
const DNS: GUID = GUID::from_u128(0x1c95126e_7eea_49a9_a3fe_a378b03ddb4d);
const AUDIT: GUID = GUID::from_u128(0xe02a841c_75a3_4fa7_afc8_ae09cf9b7f23);

/// (app, program, kind, result, what)
type Seen = (String, String, &'static str, String, String);

struct State {
    apps: Vec<(String, String)>,     // name, part of the path in small letters
    who: HashMap<u32, String>,       // process -> app
    image: HashMap<u32, String>,     // process -> its file, for every process
    keys: HashMap<u64, String>,      // an open registry key -> its name
    asked: Vec<(i64, String)>,       // apps that just called pcbash; the service starts the command for them outside the fence
    disk: String,                    // \Device\HarddiskVolumeN of C:
    seen: HashMap<Seen, (u64, i64, i64)>,
    points: Points,
    life: Map<String, Value>,        // every app's points, kept in a file of its own
}
static STATE: OnceLock<Mutex<State>> = OnceLock::new();

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn text(b: &[u8]) -> String {
    let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&w)
}

fn file_name(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or(path).to_lowercase()
}

/// A registry name as people write it. The user's own number becomes HKCU.
fn key_name(k: &str) -> String {
    // the number of the set in use, and the 32-bit programs' copy, say nothing here
    let k = &["ControlSet001", "ControlSet002", "ControlSet003"].iter().fold(k.replace("\\WOW6432Node\\", "\\"), |k, c| k.replace(&format!("\\{c}"), "\\CurrentControlSet"));
    let k = k.strip_prefix("(a key opened earlier)").filter(|r| r.starts_with("\\S-1-5-21-")).map_or(k.to_string(), |r| format!("\\REGISTRY\\USER{r}"));
    let k = k.as_str();
    let up = k.to_uppercase();
    if up.starts_with("\\REGISTRY\\MACHINE") {
        return format!("HKLM{}", &k[17..]);
    }
    if up.starts_with("\\REGISTRY\\USER") {
        let rest = k[14..].trim_start_matches('\\');
        let (sid, more) = rest.split_at(rest.find('\\').unwrap_or(rest.len()));
        return match sid.to_uppercase() {
            s if s.starts_with("S-1-5-21-") && s.ends_with("_CLASSES") => format!("HKCU\\Software\\Classes{more}"),
            s if s.starts_with("S-1-5-21-") => format!("HKCU{more}"),
            _ => format!("HKU\\{rest}"),
        };
    }
    k.to_string()
}

fn result(status: u32) -> String {
    match status {
        0 | 0x8000_0005 | 0xC000_0023 => "there".into(), // also: there, but longer than the caller's room
        0xC000_0034 | 0xC000_003A => "not there".into(),
        0x8000_001A => "end of list".into(),
        0xC000_0022 => "refused".into(),
        s => format!("0x{s:X}"),
    }
}

fn app_for(apps: &[(String, String)], path: &str) -> Option<String> {
    let p = path.to_lowercase();
    apps.iter().find(|a| p.contains(&a.1)).map(|a| a.0.clone())
}

struct Event<'a>(&'a EVENT_RECORD);
impl Event<'_> {
    fn raw(&self, name: &str) -> Option<Vec<u8>> {
        let n = wide(name);
        let d = PROPERTY_DATA_DESCRIPTOR { PropertyName: n.as_ptr() as u64, ArrayIndex: u32::MAX, Reserved: 0 };
        let mut size = 0;
        unsafe {
            if TdhGetPropertySize(self.0, 0, null(), 1, &d, &mut size) != 0 {
                return None;
            }
            let mut b = vec![0u8; size as usize];
            (TdhGetProperty(self.0, 0, null(), 1, &d, size, b.as_mut_ptr()) == 0).then_some(b)
        }
    }
    fn text(&self, name: &str) -> String {
        self.raw(name).map(|b| text(&b)).unwrap_or_default()
    }
    fn number(&self, name: &str) -> u64 {
        self.raw(name).map_or(0, |b| b.iter().take(8).rev().fold(0, |n, x| n << 8 | *x as u64))
    }
}

impl State {
    fn note(&mut self, time: i64, pid: u32, kind: &'static str, result: String, what: String) {
        let Some(app) = self.who.get(&pid).cloned() else { return };
        let program = self.image.get(&pid).map(|p| file_name(p)).unwrap_or_default();
        let clean = what.replace(['\t', '\r', '\n'], " ");
        if let Some(i) = self.points.find(&app, kind, &clean) {
            let own = self.image.get(&pid).is_some_and(|p| app_for(&self.apps, p).is_some());
            self.points.add(&mut self.life, &app, i, &clock(time), &program, own, 1);
        }
        let e = self.seen.entry((app, program, kind, result, clean)).or_insert((0, time, time));
        e.0 += 1;
        e.1 = e.1.min(time);
        e.2 = e.2.max(time);
    }

    fn event(&mut self, r: &EVENT_RECORD) {
        let (e, h) = (Event(r), &r.EventHeader);
        let (id, pid, time) = (h.EventDescriptor.Id, h.ProcessId, h.TimeStamp);
        let is = |g: &GUID| (g.data1, g.data2, g.data3, g.data4) == (h.ProviderId.data1, h.ProviderId.data2, h.ProviderId.data3, h.ProviderId.data4);
        if is(&PROCESS) {
            if id == 1 {
                let (new, parent, image) = (e.number("ProcessID") as u32, e.number("ParentProcessID") as u32, e.text("ImageName"));
                let image = self.path(&image);
                self.note(time, parent, "starts", "there".into(), image.clone());
                // a command through pcbash is the app's too: the service starts it, in the order of the calls. Of two apps that call in the same
                // moment the wrong one could be taken
                let (is_command, by_service) = (file_name(&image) == "pcbash.exe", self.image.get(&parent).is_some_and(|p| file_name(p) == "pcbash-service.exe"));
                self.asked.retain(|a| time - a.0 < 100_000_000); // 10 seconds: such a call was refused or only asked for help
                let for_app = (is_command && by_service && !self.asked.is_empty()).then(|| self.asked.remove(0).1);
                if is_command && !by_service {
                    self.asked.extend(self.who.get(&parent).map(|a| (time, a.clone())));
                }
                match self.who.get(&parent).cloned().or(for_app).or_else(|| app_for(&self.apps, &image)) {
                    Some(a) => self.who.insert(new, a),
                    None => self.who.remove(&new), // the number belonged to an ended program
                };
                self.image.insert(new, image);
            }
        } else if is(&WMI) {
            // the question comes from Windows' WMI service; the asker is named in it
            let from = if matches!(id, 11 | 22 | 23) { e.number("ClientProcessId") as u32 } else { return };
            if self.who.contains_key(&from) {
                let what = match id {
                    11 => e.text("Operation"),
                    22 => format!("{}.{}", e.text("ClassName"), e.text("MethodName")),
                    _ => "starts a program through WMI".into(),
                };
                self.note(time, from, "wmi", String::new(), what);
            }
        } else if !self.who.contains_key(&pid) {
            // somebody else's
        } else if is(&REGISTRY) {
            match id {
                1 | 2 => {
                    let (base, rel, base_name) = (e.number("BaseObject"), e.text("RelativeName"), e.text("BaseName"));
                    let full = if rel.starts_with('\\') { rel } else {
                        let b = self.keys.get(&base).cloned().filter(|_| base != 0).unwrap_or(if base_name.is_empty() { "(a key opened earlier)".into() } else { base_name });
                        if rel.is_empty() { b } else { format!("{}\\{rel}", b.trim_end_matches('\\')) }
                    };
                    let (status, made) = (e.number("Status") as u32, id == 1 && e.number("Disposition") == 1);
                    if status == 0 {
                        if self.keys.len() > 300_000 {
                            self.keys.clear();
                        }
                        self.keys.insert(e.number("KeyObject"), full.clone());
                    }
                    self.note(time, pid, if made { "reg-write" } else { "reg-open" }, result(status), key_name(&full));
                }
                3 | 5 | 6 | 7 | 8 | 9 => {
                    let given = e.text("KeyName");
                    let key = self.keys.get(&e.number("KeyObject")).cloned().unwrap_or(if given.is_empty() { "(a key opened earlier)".into() } else { given });
                    let key = key_name(&key);
                    let status = result(e.number("Status") as u32);
                    match id {
                        7 => self.note(time, pid, "reg-read", status, format!("{key} > {}", e.text("ValueName"))),
                        8 | 9 => self.note(time, pid, "reg-list", String::new(), key),
                        3 => self.note(time, pid, "reg-write", status, format!("{key} (deleted)")),
                        _ => self.note(time, pid, "reg-write", status, format!("{key} > {}", e.text("ValueName"))),
                    }
                }
                _ => {}
            }
        } else if is(&FILE) {
            let p = self.path(&e.text("FileName"));
            let low = p.to_lowercase();
            let own = self.who.get(&pid).and_then(|a| self.apps.iter().find(|x| x.0 == *a)).is_some_and(|a| low.contains(&a.1));
            // the other folders are in Siyaji's own log; of them only what is a point
            let app = self.who.get(&pid).cloned().unwrap_or_default();
            if !own && (!low.starts_with("c:") || ["c:\\windows", "c:\\program files", "c:\\programdata"].iter().any(|d| low.starts_with(d)) || self.points.find(&app, "file", &p).is_some()) {
                self.note(time, pid, "file", String::new(), p);
            }
        } else if is(&DNS) {
            self.note(time, pid, "name", String::new(), e.text("QueryName"));
        } else if is(&AUDIT) && id == 5 {
            let (to, access) = (e.number("TargetProcessId") as u32, e.number("DesiredAccess"));
            // a program of the same app is its own business
            if to != pid && self.who.get(&to) != self.who.get(&pid) {
                let name = self.image.get(&to).map(|p| file_name(p)).unwrap_or("?".into());
                // 0x10: may read its memory; 0x20, 0x8 and 0x2: may change it or start code in it
                let how = if access & 0x2A != 0 { " to change it" } else if access & 0x10 != 0 { " to read its memory" } else { "" };
                self.note(time, pid, "opens-program", result(e.number("ReturnCode") as u32), format!("{name}{how} (0x{access:X})"));
            }
        }
    }

    fn path(&self, p: &str) -> String {
        match p.strip_prefix(self.disk.as_str()).filter(|r| !self.disk.is_empty() && (r.is_empty() || r.starts_with('\\'))) {
            Some(rest) => format!("C:{rest}"),
            None => p.to_string(),
        }
    }

    fn lines(&mut self) -> String {
        let mut l: Vec<_> = self.seen.drain().collect();
        l.sort_by_key(|x| x.1 .1);
        l.iter().map(|((app, program, kind, result, what), (n, a, b))| format!("{}\t{}\t{app}\t{program}\t{kind}\t{n}\t{result}\t{what}\n", clock(*a), clock(*b))).collect()
    }

    /// The programs that already run.
    fn running(&mut self) {
        let mut all: HashMap<u32, (u32, u64)> = HashMap::new();
        unsafe {
            let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            let mut e: PROCESSENTRY32W = zeroed();
            e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(s, &mut e);
            while more != 0 {
                let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, e.th32ProcessID);
                let (mut path, mut born) = (String::new(), 0);
                if !p.is_null() {
                    let (mut b, mut n, mut t): ([u16; 1024], u32, [FILETIME; 4]) = ([0; 1024], 1024, zeroed());
                    if QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut n) != 0 {
                        path = String::from_utf16_lossy(&b[..n as usize]);
                    }
                    let [a, x, k, u] = &mut t;
                    GetProcessTimes(p, a, x, k, u);
                    born = (t[0].dwHighDateTime as u64) << 32 | t[0].dwLowDateTime as u64;
                    CloseHandle(p);
                }
                if let Some(a) = app_for(&self.apps, &path) {
                    self.who.insert(e.th32ProcessID, a);
                }
                all.insert(e.th32ProcessID, (e.th32ParentProcessID, born));
                self.image.insert(e.th32ProcessID, path);
                more = Process32NextW(s, &mut e);
            }
            CloseHandle(s);
        }
        loop {
            // a parent is older than its child; else its number was used again
            let new: Vec<_> = all.iter().filter(|(p, (up, born))| !self.who.contains_key(p) && all.get(up).is_some_and(|u| u.1 <= *born)).filter_map(|(p, (up, _))| Some((*p, self.who.get(up)?.clone()))).collect();
            if new.is_empty() {
                break;
            }
            self.who.extend(new);
        }
    }
}

fn clock(t: i64) -> String {
    unsafe {
        let f = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        let (mut l, mut s): (FILETIME, SYSTEMTIME) = (zeroed(), zeroed());
        FileTimeToLocalFileTime(&f, &mut l);
        FileTimeToSystemTime(&l, &mut s);
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", s.wYear, s.wMonth, s.wDay, s.wHour, s.wMinute, s.wSecond)
    }
}

/// The settings of the session, with room behind them for its name.
fn settings() -> Vec<u64> {
    let mut b = vec![0u64; (size_of::<EVENT_TRACE_PROPERTIES>() + 512) / 8 + 1];
    let p = b.as_mut_ptr().cast::<EVENT_TRACE_PROPERTIES>();
    unsafe {
        (*p).Wnode.BufferSize = (b.len() * 8) as u32;
        (*p).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        (*p).Wnode.ClientContext = 1;
        (*p).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        (*p).BufferSize = 256; // KB each
        (*p).MinimumBuffers = 16;
        (*p).MaximumBuffers = 128;
        (*p).FlushTimer = 1;
        (*p).LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    }
    b
}

fn stop() -> u32 {
    let (mut s, name) = (settings(), wide(SESSION));
    let p = s.as_mut_ptr().cast::<EVENT_TRACE_PROPERTIES>();
    unsafe {
        let r = ControlTraceW(zeroed(), name.as_ptr(), p, EVENT_TRACE_CONTROL_STOP);
        if r == 0 {
            println!("ended; lost: {} events, {} buffers", (*p).EventsLost, (*p).RealTimeBuffersLost);
        }
        r
    }
}

unsafe extern "system" fn on_event(r: *mut EVENT_RECORD) {
    STATE.get().unwrap().lock().unwrap().event(&*r);
}

fn life_file(out: &str) -> PathBuf {
    Path::new(out).with_extension("life.json")
}

/// Writes what was seen since the last time, and the apps' lives.
fn keep(out: &str) -> std::io::Result<()> {
    let mut s = STATE.get().unwrap().lock().unwrap();
    let (lines, life) = (s.lines(), s.life.clone());
    drop(s); // Windows' tracing must not wait for the disk
    std::fs::OpenOptions::new().create(true).append(true).open(out)?.write_all(lines.as_bytes())?;
    facts::save(&life_file(out), &life)
}

fn watch(out: &str, apps: &[String]) -> Result<(), String> {
    let mut st = State { apps: apps.iter().filter_map(|a| a.split_once('=').map(|(n, p)| (n.to_string(), p.to_lowercase()))).collect(), who: HashMap::new(), image: HashMap::new(), keys: HashMap::new(), asked: vec![], disk: String::new(), seen: HashMap::new(), points: Points::new(), life: facts::load(&life_file(out)) };
    if st.apps.is_empty() {
        return Err("which app? NAME=PART-OF-THE-PATH".into());
    }
    std::fs::OpenOptions::new().create(true).append(true).open(out).map_err(|e| format!("{out}: {e}"))?;
    let mut b = [0u16; 512];
    unsafe { QueryDosDeviceW(wide("C:").as_ptr(), b.as_mut_ptr(), 512) };
    st.disk = String::from_utf16_lossy(&b).split('\0').next().unwrap_or("").to_string();
    stop(); // one that was left over
    unsafe {
        let (mut s, name) = (settings(), wide(SESSION));
        let mut h = zeroed();
        let r = StartTraceW(&mut h, name.as_ptr(), s.as_mut_ptr().cast());
        if r != 0 {
            return Err(format!("Windows' tracing can't be started: error {r}{}", if r == 5 { " (administrator rights are needed)" } else { "" }));
        }
        // open, create, read a value, lists, write, delete; not: close, sizes, security
        for (g, keywords) in [(PROCESS, 0x10), (REGISTRY, 0x1000 | 0x2000 | 0x400 | 0x800 | 0x10 | 0x100 | 0x200 | 0x4000), (FILE, 0x80), (WMI, 0), (DNS, 0), (AUDIT, 0)] {
            // names looked up: only the question itself, event 3006
            let ids = [1u8, 0, 1, 0, 0xBE, 0x0B, 0, 0];
            let mut f = EVENT_FILTER_DESCRIPTOR { Ptr: ids.as_ptr() as u64, Size: 6, Type: EVENT_FILTER_TYPE_EVENT_ID };
            let mut p: ENABLE_TRACE_PARAMETERS = zeroed();
            p.Version = 2;
            p.EnableFilterDesc = &mut f;
            p.FilterDescCount = 1;
            let more = if g.data1 == DNS.data1 { &p as *const _ } else { null() };
            let r = EnableTraceEx2(h, &g, EVENT_CONTROL_CODE_ENABLE_PROVIDER, 5, keywords, 0, 0, more);
            if r != 0 {
                println!("NOT WATCHED, error {r}: {:x}", g.data1);
            }
        }
        st.running();
        println!("watching since {}; already running: {}", clock(now()), st.who.len());
        let _ = STATE.set(Mutex::new(st));
        let mut l: EVENT_TRACE_LOGFILEW = zeroed();
        let mut n = wide(SESSION);
        l.LoggerName = n.as_mut_ptr();
        l.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        l.Anonymous2.EventRecordCallback = Some(on_event);
        let t = OpenTraceW(&mut l);
        if t.Value == u64::MAX {
            stop();
            return Err("Windows' tracing can't be read".into());
        }
        let to = out.to_string();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(10));
            if let Err(e) = keep(&to) {
                eprintln!("{to} can't be written: {e}");
            }
        });
        let r = ProcessTrace(&t, 1, null(), null_mut::<c_void>().cast()); // until "stop"
        keep(out).map_err(|e| format!("{out}: {e}"))?;
        CloseTrace(t);
        if r != 0 { Err(format!("the reading ended with error {r}")) } else { Ok(()) }
    }
}

fn now() -> i64 {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    (d.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = match a.first().map(String::as_str) {
        Some("watch") if a.len() > 2 => watch(&a[1], &a[2..]),
        Some("stop") => match stop() {
            0 => Ok(()),
            4201 => Err("it does not run".into()),
            e => Err(format!("error {e}")),
        },
        Some("count") if a.len() > 1 => {
            print!("{}", Points::new().report(&facts::load(&life_file(&a[1])), a.get(2).map(String::as_str)));
            Ok(())
        }
        Some("plan") if a.len() > 3 => {
            let (p, life) = (Points::new(), facts::load(&life_file(&a[1])));
            let consent: Map<String, Value> = a[4..].iter().filter_map(|c| c.split_once('=')).map(|(k, v)| (k.to_string(), Value::Bool(v == "on"))).collect();
            match life.iter().find(|l| l.0.eq_ignore_ascii_case(&a[2])) {
                Some(l) => {
                    print!("{}: {}", l.0, p.plan(l.1, &a[3], &Value::Object(consent)));
                    Ok(())
                }
                None => Err(format!("nothing is known of {}", a[2])),
            }
        }
        // the same from the lines, also of a time before a point was in the list; which programs were the app's own isn't known there
        Some("again") if a.len() > 1 => std::fs::read_to_string(&a[1]).map_err(|e| format!("{}: {e}", a[1])).map(|t| {
            let (mut p, mut life) = (Points::new(), Map::new());
            for f in t.lines().map(|l| l.split('\t').collect::<Vec<_>>()).filter(|f| f.len() > 7 && a.get(3).is_none_or(|s| f[1] >= s.as_str())) {
                if let Some(i) = p.find(f[2], f[4], f[7]) {
                    p.add(&mut life, f[2], i, f[0], f[3], true, 1);
                }
            }
            print!("{}", p.report(&life, a.get(2).map(String::as_str)));
        }),
        _ => Err("fencesense watch OUT.tsv NAME=PART-OF-THE-PATH ... | fencesense stop | fencesense count OUT.tsv [NAME]".into()),
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_names_are_readable() {
        for (k, want) in [("\\REGISTRY\\MACHINE\\SOFTWARE\\Microsoft\\Cryptography", "HKLM\\SOFTWARE\\Microsoft\\Cryptography"), ("\\Registry\\Machine", "HKLM"), ("\\REGISTRY\\USER\\S-1-5-21-1-2-3-1000\\Software\\X", "HKCU\\Software\\X"),
            ("\\REGISTRY\\USER\\S-1-5-21-1-2-3-1000_Classes\\.js", "HKCU\\Software\\Classes\\.js"), ("\\REGISTRY\\USER\\.DEFAULT\\X", "HKU\\.DEFAULT\\X"), ("(a key opened earlier)\\X", "(a key opened earlier)\\X"),
            ("(a key opened earlier)\\S-1-5-21-1-2-3-1000\\SOFTWARE", "HKCU\\SOFTWARE"), ("\\REGISTRY\\MACHINE\\SYSTEM\\ControlSet001\\Control", "HKLM\\SYSTEM\\CurrentControlSet\\Control")] {
            assert_eq!(key_name(k), want);
        }
    }

    #[test]
    fn apps_are_found_by_a_part_of_the_path() {
        let a = vec![("Codex".to_string(), "\\windowsapps\\openai.codex".to_string())];
        assert_eq!(app_for(&a, "C:\\Program Files\\WindowsApps\\OpenAI.Codex_1_x64\\app\\codex.exe").as_deref(), Some("Codex"));
        assert_eq!(app_for(&a, "C:\\Windows\\explorer.exe"), None);
    }

    #[test]
    fn the_same_thing_is_one_line() {
        let mut s = State { apps: vec![], who: HashMap::new(), image: HashMap::new(), keys: HashMap::new(), asked: vec![], disk: String::new(), seen: HashMap::new(), points: Points::new(), life: Map::new() };
        s.who.insert(7, "A".into());
        s.image.insert(7, "C:\\A\\a.exe".into());
        for t in [20_000_000, 10_000_000] {
            s.note(t, 7, "name", String::new(), "example.com".into());
        }
        s.note(1, 8, "name", String::new(), "somebody else".into());
        let l = s.lines();
        assert_eq!(l.lines().count(), 1);
        assert!(l.contains("\tA\ta.exe\tname\t2\t\texample.com"), "{l}");
        assert!(s.lines().is_empty());
    }
}
