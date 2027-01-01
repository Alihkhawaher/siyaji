//! Telling facts about this PC. Windows asks here before a program opens, reads or lists a registry key. For a fenced program the service's
//! rules (message 8) say which keys and values are such a fact, and whether the question is refused or only written down. Also here: Windows'
//! tools that print such facts, which an app may then not start.
//!
//! Nothing is faked: a refused question gets "access denied". What the values hold is never looked at or kept.
//! An open key is judged by its real name, as Windows knows it, so a link or another way of writing it doesn't help. Before a key is open there is
//! only the name as the program wrote it; that refusal also hides whether the key is there.
#![allow(non_upper_case_globals)] // Microsoft's own names in nt.rs
use crate::nt::*;
use crate::{facts_of, TAG};
use core::mem::size_of;
use core::ptr::{addr_of, addr_of_mut, null_mut};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};

// The kinds of rules. The same in src/facts/driver.rs.
const KEY: u16 = 1; // a key: everything about it
const VALUE: u16 = 2; // one value; also the list of the key's values, and several values asked for at once: it could be among them
const LIST: u16 = 3; // only the list of a key
const START: u16 = 4; // a program's file
const NOT: u16 = 5; // looks like one of the others and isn't
const WRITE_DOWN: u16 = 1;
const REFUSE: u16 = 2;
const MAX: usize = 1024 * 1024; // bytes

struct Rule {
    app: u16,
    kind: u16,
    say: u16,
    plain: usize, // characters before the first *; set() counts them once
    fact: u16,
    key: Text,
    value: Text,
}

static mut LOCK: usize = 0;
static mut RULES: *mut u8 = null_mut(); // as they came, checked by set()
static mut SIZE: usize = 0;
static COUNT: AtomicU32 = AtomicU32::new(0);
static ON: AtomicBool = AtomicBool::new(false);
static mut COOKIE: i64 = 0;
static ALTITUDE: [u16; 6] = crate::chars(b"370031");

/// Without this part (an error) the driver still guards files and connections, and message 8 says that it is not possible.
pub unsafe fn start(driver: Ptr) {
    FltInitializePushLock(addr_of_mut!(LOCK));
    FltInitializePushLock(addr_of_mut!(LOG_LOCK));
    let a = UNICODE_STRING { Length: 12, MaximumLength: 12, Buffer: ALTITUDE.as_ptr() };
    if CmRegisterCallbackEx(registry, &a, driver, null_mut(), addr_of_mut!(COOKIE), null_mut()) >= 0 {
        ON.store(true, Release);
    }
}

/// After this, nothing of Windows calls in here. Called when the driver goes, after the port: no message may bring rules afterwards.
pub unsafe fn stop() {
    if ON.swap(false, AcqRel) {
        CmUnRegisterCallback(COOKIE); // waits for running calls
    }
    swap(null_mut(), 0, 0);
}

// ---------------------------------------------------------------- the rules

/// Text in memory, not ended by 0.
#[derive(Clone, Copy)]
struct Text {
    at: *const u16,
    len: usize, // characters
}

const NOTHING: Text = Text { at: null_mut(), len: 0 };

impl Text {
    unsafe fn of(u: *const UNICODE_STRING) -> Text {
        if u.is_null() || (*u).Buffer.is_null() {
            return NOTHING;
        }
        Text { at: (*u).Buffer, len: (*u).Length as usize / 2 }
    }
}

fn upper(c: u16) -> u16 {
    if (0x61..=0x7A).contains(&c) { c - 32 } else { c } // the rules' names are all plain letters
}

/// A name in two parts, as if there were a \ between them. The second may be empty.
#[derive(Clone, Copy)]
struct Name(Text, Text);

impl Name {
    fn len(&self) -> usize {
        if self.1.len == 0 { self.0.len } else { self.0.len + 1 + self.1.len }
    }
    unsafe fn at(&self, i: usize) -> u16 {
        if i < self.0.len {
            *self.0.at.add(i)
        } else if i == self.0.len {
            0x5C
        } else {
            *self.1.at.add(i - self.0.len - 1)
        }
    }
}

/// Most rules are ruled out by one or two characters: this runs for each registry question of a fenced program.
unsafe fn can_fit(r: &Rule, name: &Name) -> bool {
    let (n, k) = (name.len(), r.key.len);
    let same = |i: usize, j: usize| upper(name.at(i)) == *r.key.at.add(j);
    n >= r.plain && (r.plain == 0 || same(r.plain - 1, r.plain - 1)) && (*r.key.at.add(k - 1) == 0x2A || n > 0 && same(n - 1, k - 1))
}

/// `*` in the rule stands for anything. The rule is in capital letters.
unsafe fn fits(rule: Text, name: &Name) -> bool {
    let (n, mut i, mut j, mut star) = (name.len(), 0, 0, None);
    while j < n {
        let r = if i < rule.len { *rule.at.add(i) } else { 0 };
        if r == 0x2A {
            star = Some((i, j));
            i += 1;
        } else if i < rule.len && r == upper(name.at(j)) {
            (i, j) = (i + 1, j + 1);
        } else if let Some((a, b)) = star {
            star = Some((a, b + 1));
            (i, j) = (a + 1, b + 1);
        } else {
            return false;
        }
    }
    (i..rule.len).all(|i| *rule.at.add(i) == 0x2A)
}

/// The rule at `at` and where the next one is. 12 bytes: app, kind, what to do, length of the key, of the value, fact; then the two texts.
unsafe fn rule(b: *const u8, size: usize, at: usize) -> Option<(Rule, usize)> {
    if size < 12 || at > size - 12 {
        return None;
    }
    let p = b.add(at) as *const u16;
    let (k, v) = (*p.add(3) as usize, *p.add(4) as usize);
    let end = at + 12 + k + v;
    if end > size {
        return None;
    }
    let key = Text { at: p.add(6), len: k / 2 };
    let what = *p.add(2);
    Some((Rule { app: *p, kind: *p.add(1), say: what & 3, plain: (what >> 2) as usize, fact: *p.add(5), key, value: Text { at: p.add(6 + k / 2), len: v / 2 } }, end))
}

unsafe fn swap(new: *mut u8, size: usize, count: u32) {
    FltAcquirePushLockExclusiveEx(addr_of_mut!(LOCK), 0);
    let old = RULES;
    RULES = new;
    SIZE = size;
    COUNT.store(count, Release);
    FltReleasePushLockEx(addr_of_mut!(LOCK), 0);
    if !old.is_null() {
        ExFreePoolWithTag(old.cast(), TAG);
    }
}

pub unsafe fn set(from: *const u8, size: usize) -> NTSTATUS {
    if !ON.load(Acquire) {
        return NOT_SUPPORTED;
    }
    if size > MAX || size % 2 != 0 {
        return INVALID_PARAMETER;
    }
    if size == 0 {
        swap(null_mut(), 0, 0);
        return SUCCESS;
    }
    let new = ExAllocatePool2(POOL_FLAG_PAGED, size, TAG) as *mut u8;
    if new.is_null() {
        return NO_RESOURCES;
    }
    let (mut s, mut at, mut count) = (pcb_copy(new, from, size, 1), 0, 0);
    while s >= 0 && at < size {
        let lengths = |at: usize| (*(new.add(at) as *const u16).add(3) | *(new.add(at) as *const u16).add(4)) % 2 == 0;
        match rule(new, size, at) {
            Some((r, next)) if r.app != 0 && (KEY..=NOT).contains(&r.kind) && (WRITE_DOWN..=REFUSE).contains(&r.say) && r.plain == 0 && lengths(at) && r.key.len > 0 && (r.kind == VALUE) == (r.value.len > 0) => {
                let plain = (0..r.key.len).find(|i| *r.key.at.add(*i) == 0x2A).unwrap_or(r.key.len).min(0x3FFF);
                *(new.add(at) as *mut u16).add(2) = r.say | (plain as u16) << 2; // in our own copy
                at = next;
                count += 1;
            }
            _ => s = INVALID_PARAMETER,
        }
    }
    if s < 0 {
        ExFreePoolWithTag(new.cast(), TAG);
        return s;
    }
    swap(new, size, count);
    SUCCESS
}

// ---------------------------------------------------------------- the questions

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    /// Open or create a key, or how many things are in it
    Open,
    Value,
    /// The list of a key's values
    Values,
    /// The list of a key's keys
    Keys,
    Start,
}

/// Which fact is this, and what to do? Refusing goes before writing down.
unsafe fn judge(app: u16, ask: Ask, name: &Name, value: Text) -> Option<(u16, bool)> {
    let mut found = None;
    FltAcquirePushLockSharedEx(addr_of_mut!(LOCK), 0);
    let mut at = 0;
    while let Some((r, next)) = rule(RULES, SIZE, at) {
        at = next;
        if r.app != app || found.is_some() && r.say == WRITE_DOWN && r.kind != NOT {
            continue;
        }
        let about = match (r.kind, ask) {
            (START, Ask::Start) => true,
            (START, _) | (_, Ask::Start) => false,
            (KEY | NOT, _) => true,
            (VALUE, Ask::Value | Ask::Values) => true,
            (LIST, Ask::Values | Ask::Keys) => true,
            _ => false,
        };
        if about && can_fit(&r, name) && fits(r.key, name) && (r.kind != VALUE || ask != Ask::Value || fits(r.value, &Name(value, NOTHING))) {
            if r.kind == NOT {
                found = None;
                break;
            }
            found = Some((r.fact, r.say == REFUSE));
            if r.say == REFUSE {
                break; // the rules that say "not" come first
            }
        }
    }
    FltReleasePushLockEx(addr_of_mut!(LOCK), 0);
    found
}

/// Judges, writes down, and says whether it is refused.
unsafe fn refused(pid: usize, app: u16, ask: Ask, name: &Name, value: Text) -> bool {
    let Some((fact, refuse)) = judge(app, ask, name, value) else { return false };
    log(pid as u32, app, fact, if refuse { 1 } else { 11 }, name, value);
    refuse
}

/// Are there any rules at all?
pub fn any() -> bool {
    COUNT.load(Acquire) != 0
}

/// May a program of this app be started from this file?
pub unsafe fn may_start(pid: usize, app: u16, file: *const UNICODE_STRING) -> bool {
    let mut t = Text::of(file);
    // x.exe::$DATA is x.exe
    let last = (0..t.len).rev().find(|i| *t.at.add(*i) == 0x5C).map_or(0, |i| i + 1);
    t.len = (last..t.len).find(|i| *t.at.add(*i) == 0x3A).unwrap_or(t.len);
    !refused(pid, app, Ask::Start, &Name(t, NOTHING), NOTHING)
}

unsafe extern "system" fn registry(_: Ptr, class: usize, info: Ptr) -> NTSTATUS {
    // Windows' own questions are not the program's
    if !any() || info.is_null() || ExGetPreviousMode() == 0 {
        return SUCCESS;
    }
    let ask = match class as u32 {
        RegNtPreOpenKeyEx | RegNtPreCreateKeyEx | RegNtQueryKey => Ask::Open,
        RegNtQueryValueKey => Ask::Value,
        RegNtEnumerateValueKey | RegNtQueryMultipleValueKey => Ask::Values,
        RegNtEnumerateKey => Ask::Keys,
        _ => return SUCCESS,
    };
    let pid = PsGetCurrentProcessId();
    let Some(app) = facts_of(pid) else { return SUCCESS };
    let opening = matches!(class as u32, RegNtPreOpenKeyEx | RegNtPreCreateKeyEx);
    let (key, rest) = if opening {
        let i = &*(info as *const REG_OPEN_KEY_INFORMATION);
        let mut rest = Text::of(i.CompleteName);
        while rest.len > 0 && *rest.at.add(rest.len - 1) == 0x5C {
            rest.len -= 1;
        }
        // a full name begins with \ and doesn't depend on another key
        (if rest.len > 0 && *rest.at == 0x5C { null_mut() } else { i.RootObject }, rest)
    } else {
        (*(info as *const Ptr), NOTHING) // the key comes first in each of these
    };
    let mut full: *const UNICODE_STRING = core::ptr::null();
    if !key.is_null() && CmCallbackGetKeyObjectIDEx(addr_of!(COOKIE), key, null_mut(), &mut full, 0) < 0 {
        return SUCCESS; // a key that is being deleted has no name any more
    }
    let name = if key.is_null() { Name(rest, NOTHING) } else { Name(Text::of(full), rest) };
    let value = if ask == Ask::Value { Text::of((*(info as *const REG_QUERY_VALUE_KEY_INFORMATION)).ValueName) } else { NOTHING };
    let no = name.len() > 0 && refused(pid, app, ask, &name, value);
    if !full.is_null() {
        CmCallbackReleaseKeyObjectIDEx(full);
    }
    if no { ACCESS_DENIED } else { SUCCESS }
}

// ---------------------------------------------------------------- the log

/// One question. The same in src/filter.rs.
#[repr(C)]
#[derive(Clone, Copy)]
struct Line {
    time: i64,
    pid: u32,
    more: u32, // how often again
    app: u16,
    fact: u16,
    kind: u16,   // 1 refused, 11 only written down
    length: u16, // characters
    name: [u16; 260],
}
const LINES: usize = 256;
static mut LOG_LOCK: usize = 0;
static mut LOG: [Line; LINES] = [Line { time: 0, pid: 0, more: 0, app: 0, fact: 0, kind: 0, length: 0, name: [0; 260] }; LINES];
static mut WRITTEN: usize = 0;
static mut READ_TO: usize = 0;

unsafe fn log(pid: u32, app: u16, fact: u16, kind: u16, name: &Name, value: Text) {
    FltAcquirePushLockExclusiveEx(addr_of_mut!(LOG_LOCK), 0);
    let log = &mut *addr_of_mut!(LOG);
    // the same fact once per program until the service has fetched it, with the first name
    if let Some(i) = (READ_TO..WRITTEN).find(|i| { let l = &log[i % LINES]; l.pid == pid && l.app == app && l.fact == fact && l.kind == kind }) {
        let l = &mut log[i % LINES];
        l.more = l.more.saturating_add(1);
    } else if WRITTEN - READ_TO >= LINES {
        crate::LOST.fetch_add(1, Relaxed);
    } else {
        let l = &mut log[WRITTEN % LINES];
        KeQuerySystemTimePrecise(&mut l.time);
        (l.pid, l.more, l.app, l.fact, l.kind) = (pid, 0, app, fact, kind);
        let mut n = 0;
        let mut put = |c: u16| {
            if n < 260 {
                l.name[n % 260] = c;
                n += 1;
            }
        };
        (0..name.len().min(260)).for_each(|i| put(name.at(i)));
        if value.len > 0 {
            [0x20, 0x3E, 0x20].into_iter().for_each(&mut put); // " > "
            (0..value.len.min(260)).for_each(|i| put(*value.at.add(i)));
        }
        l.length = n as u16;
        WRITTEN += 1;
    }
    FltReleasePushLockEx(addr_of_mut!(LOG_LOCK), 0);
}

pub unsafe fn read_log(out: *mut u8, size: usize, done: *mut u32) -> NTSTATUS {
    let room = (size / size_of::<Line>()).min(64);
    if room == 0 {
        return INVALID_PARAMETER;
    }
    let copy = ExAllocatePool2(POOL_FLAG_PAGED, room * size_of::<Line>(), TAG) as *mut Line;
    if copy.is_null() {
        return NO_RESOURCES;
    }
    let mut n = 0;
    FltAcquirePushLockExclusiveEx(addr_of_mut!(LOG_LOCK), 0);
    while n < room && READ_TO < WRITTEN {
        *copy.add(n) = (*addr_of!(LOG))[READ_TO % LINES];
        READ_TO += 1;
        n += 1;
    }
    FltReleasePushLockEx(addr_of_mut!(LOG_LOCK), 0);
    let s = pcb_copy(out, copy.cast(), n * size_of::<Line>(), 0);
    ExFreePoolWithTag(copy.cast(), TAG);
    if s < 0 {
        crate::LOST.fetch_add(n as u32, Relaxed);
        return s;
    }
    *done = (n * size_of::<Line>()) as u32;
    s
}
