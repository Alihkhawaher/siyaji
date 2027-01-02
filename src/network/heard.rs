//! The names that programs on this PC have Windows look up, the moment the answer is there. From Windows' own tracing (ETW), the documented way.
//!
//! Any program can write events in this provider's name. So what an event says is only a hint: nothing is opened, and no name stands in the log, before a question of our
//! own has given the same answer (`Names::heard`). Otherwise a program on a list could open every address for itself, or hide behind another name.
//!
//! The names stay in memory and go nowhere. A program with a resolver of its own, or one that asks an encrypted name server itself, is not heard.

use crate::filter::{wide, Res};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_void;
use std::net::IpAddr;
use std::mem::{size_of, zeroed};
use std::ptr::null;
use std::sync::Mutex;
use std::thread::JoinHandle;
use windows_sys::core::GUID;
use windows_sys::Win32::System::Diagnostics::Etw::*;

const SESSION: &str = "Siyaji names";
/// Microsoft-Windows-DNS-Client. Its event 3008: a question is answered. It starts with the name.
const PROVIDER: GUID = GUID::from_u128(0x1c95126e_7eea_49a9_a3fe_a378b03ddb4d);
const ANSWERED: u16 = 3008;
/// FlushTimer is in thousandths of a second (evntrace.h; windows-sys doesn't have it).
const EVENT_TRACE_USE_MS_FLUSH_TIMER: u32 = 0x10;
/// More than this between two looks is no ordinary use. What is over is not kept.
const MOST: usize = 2000;

/// Names, and the addresses they are said to have.
pub type Heard = BTreeMap<String, BTreeSet<IpAddr>>;
static NAMES: Mutex<Heard> = Mutex::new(BTreeMap::new());

/// What was heard since the last time.
pub fn take() -> Heard {
    std::mem::take(&mut *NAMES.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Listens until it is dropped.
pub struct Listener(Option<JoinHandle<()>>);

impl Listener {
    pub fn start() -> Res<Listener> {
        stop(); // one that a crash left over
        unsafe {
            let (mut s, name, mut h) = (settings(), wide(SESSION), zeroed());
            let r = StartTraceW(&mut h, name.as_ptr(), s.as_mut_ptr().cast());
            if r != 0 {
                return Err(format!("the looked-up names can't be heard: error {r}"));
            }
            let mut ids = vec![1u8, 0, 1, 0]; // in, reserved, one number
            ids.extend(ANSWERED.to_le_bytes());
            let mut f = EVENT_FILTER_DESCRIPTOR { Ptr: ids.as_ptr() as u64, Size: ids.len() as u32, Type: EVENT_FILTER_TYPE_EVENT_ID };
            let mut p: ENABLE_TRACE_PARAMETERS = zeroed();
            (p.Version, p.EnableFilterDesc, p.FilterDescCount) = (2, &mut f, 1);
            let r = EnableTraceEx2(h, &PROVIDER, EVENT_CONTROL_CODE_ENABLE_PROVIDER, 5, 0, 0, 0, &p);
            if r != 0 {
                stop();
                return Err(format!("the looked-up names can't be heard: error {r}"));
            }
            let (mut l, mut n): (EVENT_TRACE_LOGFILEW, _) = (zeroed(), wide(SESSION));
            l.LoggerName = n.as_mut_ptr();
            l.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            l.Anonymous2.EventRecordCallback = Some(on_event);
            let t = OpenTraceW(&mut l);
            if t.Value == u64::MAX {
                stop();
                return Err("the looked-up names can't be read".into());
            }
            Ok(Listener(Some(std::thread::spawn(move || {
                ProcessTrace(&t, 1, null(), null()); // until stop()
                CloseTrace(t);
            }))))
        }
    }

    /// False: somebody ended it. Any administrator can.
    pub fn runs(&self) -> bool {
        self.0.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        stop();
        if let Some(t) = self.0.take() {
            let _ = t.join();
        }
    }
}

/// Windows keeps such a session also when its program is gone.
pub fn stop() {
    let (mut s, name) = (settings(), wide(SESSION));
    unsafe { ControlTraceW(zeroed(), name.as_ptr(), s.as_mut_ptr().cast(), EVENT_TRACE_CONTROL_STOP) };
}

/// The settings of the session, with room behind them for its name.
fn settings() -> Vec<u64> {
    let mut b = vec![0u64; (size_of::<EVENT_TRACE_PROPERTIES>() + 512) / 8 + 1];
    let p = b.as_mut_ptr().cast::<EVENT_TRACE_PROPERTIES>();
    unsafe {
        (*p).Wnode.BufferSize = (b.len() * 8) as u32;
        (*p).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        (*p).Wnode.ClientContext = 1;
        // the app connects a moment after the answer: a whole second would be too late
        (*p).LogFileMode = EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_USE_MS_FLUSH_TIMER;
        (*p).FlushTimer = 50;
        (*p).BufferSize = 16; // KB each
        (*p).MinimumBuffers = 4;
        (*p).MaximumBuffers = 32;
        (*p).LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    }
    b
}

unsafe extern "system" fn on_event(r: *mut EVENT_RECORD) {
    let r = &*r;
    // our own questions would be heard again and again
    if r.EventHeader.EventDescriptor.Id != ANSWERED || r.EventHeader.ProcessId == std::process::id() || r.UserData.is_null() {
        return;
    }
    let b = std::slice::from_raw_parts(r.UserData as *const c_void as *const u8, r.UserDataLength as usize);
    if let Some((n, a)) = read(b) {
        let mut all = NAMES.lock().unwrap_or_else(|e| e.into_inner());
        if all.len() < MOST || all.contains_key(&n) {
            all.entry(n).or_default().extend(a);
        }
    }
}

/// One text, and what comes after it. Without its end it was cut off, and would be another name.
fn text(b: &[u8]) -> Option<(String, &[u8])> {
    let end = b.chunks_exact(2).position(|x| x == [0, 0])?;
    let t: Vec<u16> = b[..end * 2].chunks_exact(2).map(|x| u16::from_le_bytes([x[0], x[1]])).collect();
    Some((String::from_utf16(&t).ok()?, &b[end * 2 + 2..]))
}

/// The name, then the kind of question (4 bytes), its options (8), the result (4; 0 is good), and the answer: "type:  5 b.example.net;::ffff:192.0.2.1;".
fn read(b: &[u8]) -> Option<(String, BTreeSet<IpAddr>)> {
    let (name, rest) = text(b)?;
    let name = crate::resolver::clean(&name).ok()?;
    let good = rest.get(12..16)? == [0; 4];
    let (answer, _) = text(rest.get(16..)?)?;
    let a: BTreeSet<IpAddr> = answer.split(';').filter_map(|x| x.trim().parse::<IpAddr>().ok()).map(|a| a.to_canonical()).take(64).collect();
    (good && !a.is_empty()).then_some((name, a))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(name: &str, result: u32, answer: &str) -> Vec<u8> {
        let text = |t: &str| t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        [text(name), 28u32.to_le_bytes().into(), 16u64.to_le_bytes().into(), result.to_le_bytes().into(), text(answer)].concat()
    }

    #[test]
    fn a_name_and_its_addresses_are_read() {
        let (n, a) = read(&event("WS.ChatGPT.com.", 0, "type:  5 ws.example.net;::ffff:192.0.2.1;2001:db8::1;")).unwrap();
        assert_eq!((n.as_str(), a), ("ws.chatgpt.com", ["192.0.2.1".parse().unwrap(), "2001:db8::1".parse().unwrap()].into()));
        for bad in ["", "wpad", "a b.example.com", "https://example.com", "..", &"a.".repeat(200)] {
            assert_eq!(read(&event(bad, 0, "192.0.2.1;")), None, "{bad}");
        }
        assert_eq!(read(&event("a.example.com", 9701, "192.0.2.1;")), None, "there was no answer");
        assert_eq!(read(&event("a.example.com", 0, "type:  5 b.example.com;")), None, "no address");
        let whole = event("a.example.com", 0, "192.0.2.1;");
        for n in 0..whole.len() {
            assert_eq!(read(&whole[..n]), None, "cut off after {n}");
        }
    }

    /// Needs an administrator and a network: cargo test -- --ignored heard
    #[test]
    #[ignore]
    fn another_programs_name_is_heard() {
        let l = Listener::start().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        take();
        let t = std::time::Instant::now();
        std::process::Command::new("curl.exe").args(["-sI", "-m", "8", "-o", "NUL", "https://www.example.com"]).status().unwrap();
        let mut all = take();
        while !all.contains_key("www.example.com") && t.elapsed().as_secs() < 5 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            all.extend(take());
        }
        assert!(all.get("www.example.com").is_some_and(|a| !a.is_empty()) && l.runs());
        drop(l);
    }
}
