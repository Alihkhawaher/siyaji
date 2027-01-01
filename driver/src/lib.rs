//! The file filter. A listed app, and every program it starts, opens only what its rules allow. All else gets "access denied" and
//! a line in the log. Nothing is changed or faked, and programs that are not listed are not touched.
//!
//! The rules come from pcbash-service (an administrator or the system) through the port \pcbash:
//!   1  new rules: count, then per rule app number, kind, length, text. The kinds:
//!        1 the app's program, 2 read, 3 read and write, 4 monitor (nothing is refused, only written down), 5 never, also in monitor mode
//!   2  the log since the last time
//!   3  how many: rules, fenced programs, log lines lost
//!   4  fence in one program that was started paused: process number, app number ("Run in sandbox")
//!   5  which app is this process fenced in as (0: none)
//!   6  the network lists, 7 what they refused: net.rs
//!   8  the telling facts per app, 9 which were asked for: facts.rs
//!   10 for which app do this process's facts count (0: none)
//! In message 4, 0x10000 added to the app number: only the app's facts count for this program and what it starts; files and connections are free.
//! No rules for an app means everything is closed to it.
#![no_std]
#![allow(static_mut_refs)]
mod facts;
mod net;
mod nt;
use core::mem::{size_of, zeroed};
use core::ptr::{addr_of, addr_of_mut, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use nt::*;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { KeBugCheckEx(0xE0C0_BA54, 0, 0, 0, 0) }
}

const TAG: u32 = u32::from_le_bytes(*b"pcbF");
const APP: u16 = 1;
const READ: u16 = 2;
const WRITE: u16 = 3;
const MONITOR: u16 = 4;
const NEVER: u16 = 5;
const MAX_RULES: usize = 256 * 1024; // bytes

static mut FILTER: Ptr = null_mut();
static mut PORT: Ptr = null_mut();

// ---------------------------------------------------------------- who is fenced in

/// Process number << 16 | app number; 0 is free. Read for every file that any program opens, so without a lock.
static FENCED: [AtomicU64; 2048] = [const { AtomicU64::new(0) }; 2048];
/// No entry beyond this one is used.
static HIGHEST: AtomicUsize = AtomicUsize::new(0);
/// In an entry: a command that the service runs for the app outside the fence. Only the facts count.
const ONLY_FACTS: u64 = 1 << 63;

fn is(entry: u64, pid: usize) -> bool {
    entry != 0 && ((entry & !ONLY_FACTS) >> 16) as usize == pid
}

fn entry(pid: usize) -> Option<u64> {
    let n = HIGHEST.load(Acquire);
    FENCED.iter().take(n).map(|e| e.load(Relaxed)).find(|e| is(*e, pid))
}

/// The app this program is fenced in as: files and connections.
fn app_of(pid: usize) -> Option<u16> {
    entry(pid).filter(|e| e & ONLY_FACTS == 0).map(|e| e as u16)
}

/// The app whose facts count for this program.
fn facts_of(pid: usize) -> Option<u16> {
    entry(pid).map(|e| e as u16)
}

fn fence(pid: usize, app: u16, only_facts: bool) -> bool {
    let v = (pid as u64) << 16 | app as u64 | if only_facts { ONLY_FACTS } else { 0 };
    for (i, e) in FENCED.iter().enumerate() {
        if e.compare_exchange(0, v, AcqRel, Relaxed).is_ok() {
            HIGHEST.fetch_max(i + 1, AcqRel);
            return true;
        }
    }
    false
}

fn forget(pid: usize) {
    let n = HIGHEST.load(Acquire);
    for e in FENCED.iter().take(n) {
        let v = e.load(Relaxed);
        if is(v, pid) {
            let _ = e.compare_exchange(v, 0, AcqRel, Relaxed);
        }
    }
}

unsafe extern "system" fn process(_: Ptr, pid: usize, info: *mut PS_CREATE_NOTIFY_INFO) {
    if info.is_null() {
        return forget(pid);
    }
    forget(pid); // a program that ended just before it was fenced in (message 4) may have left this number
    let i = &mut *info;
    // what a fenced program starts is fenced like it, also when it names another parent
    let app = app_of(i.ParentProcessId).or_else(|| app_of(i.CreatingProcess)).or_else(|| listed(pid as u32, i.FileObject)).map(|a| (a, false));
    // an app that a command starts is fenced in fully; all else a command starts is a command
    let Some((app, only_facts)) = app.or_else(|| facts_of(i.ParentProcessId).or_else(|| facts_of(i.CreatingProcess)).map(|a| (a, true))) else { return };
    if facts::any() && !may_start(i, app) {
        i.CreationStatus = ACCESS_DENIED;
    } else if !fence(pid, app, only_facts) {
        i.CreationStatus = NO_RESOURCES; // better not started than not fenced
    }
}

/// By the file's full name: what Windows says beside it can be only a part.
unsafe fn may_start(i: &PS_CREATE_NOTIFY_INFO, app: u16) -> bool {
    let mut n = null_mut();
    if i.FileObject.is_null() || FltGetFileNameInformationUnsafe(i.FileObject, null_mut(), NORMALIZED, &mut n) < 0 && FltGetFileNameInformationUnsafe(i.FileObject, null_mut(), OPENED, &mut n) < 0 {
        return facts::may_start(i.CreatingProcess, app, i.ImageFileName);
    }
    let ok = facts::may_start(i.CreatingProcess, app, &(*n).Name);
    FltReleaseFileNameInformation(n);
    ok
}

/// Is this program's file one of the apps?
unsafe fn listed(pid: u32, file: Ptr) -> Option<u16> {
    if file.is_null() {
        return None;
    }
    let mut n = null_mut();
    if FltGetFileNameInformationUnsafe(file, null_mut(), NORMALIZED, &mut n) < 0
        && FltGetFileNameInformationUnsafe(file, null_mut(), OPENED, &mut n) < 0
    {
        // refusing would stop programs that are not listed; so it runs free, and the log says so
        if RULES_COUNT.load(Relaxed) > 0 {
            log(pid, 0, 4, 0, None);
        }
        return None;
    }
    let mut found = None;
    rules(|r| {
        if r.kind == APP && below(&r.path, &(*n).Name) {
            found = Some(r.app);
        }
        found.is_none()
    });
    FltReleaseFileNameInformation(n);
    found
}

// ---------------------------------------------------------------- the rules

struct Rule {
    app: u16,
    kind: u16,
    path: UNICODE_STRING,
}

static mut RULES_LOCK: usize = 0;
static mut RULES: *mut u8 = null_mut(); // as they came, checked by valid()
static mut RULES_SIZE: usize = 0;
static RULES_COUNT: AtomicU32 = AtomicU32::new(0);

/// The rule at `at` and where the next one is. 8 bytes: app, kind, length in bytes, 0; then the text.
unsafe fn rule(b: *const u8, size: usize, at: usize) -> Option<(Rule, usize)> {
    if size < 8 || at > size - 8 {
        return None;
    }
    let p = b.add(at) as *const u16;
    let (app, kind, len) = (*p, *p.add(1), *p.add(2));
    let end = at + 8 + len as usize;
    if end > size {
        return None;
    }
    Some((Rule { app, kind, path: UNICODE_STRING { Length: len, MaximumLength: len, Buffer: p.add(4) } }, end))
}

unsafe fn rules(mut each: impl FnMut(&Rule) -> bool) {
    FltAcquirePushLockSharedEx(addr_of_mut!(RULES_LOCK), 0);
    let mut at = 0;
    while let Some((r, next)) = rule(RULES, RULES_SIZE, at) {
        if !each(&r) {
            break;
        }
        at = next;
    }
    FltReleasePushLockEx(addr_of_mut!(RULES_LOCK), 0);
}

unsafe fn set_rules(from: *const u8, size: usize) -> NTSTATUS {
    if size > MAX_RULES || size % 2 != 0 {
        return INVALID_PARAMETER;
    }
    let mut new: *mut u8 = null_mut();
    let mut count = 0;
    if size > 0 {
        new = ExAllocatePool2(POOL_FLAG_PAGED, size, TAG) as *mut u8;
        if new.is_null() {
            return NO_RESOURCES;
        }
        let mut s = pcb_copy(new, from, size, 1);
        let mut at = 0;
        while s >= 0 && at < size {
            match rule(new, size, at) {
                // an empty path would allow everything
                Some((r, next)) if r.app != 0 && (APP..=NEVER).contains(&r.kind) && r.path.Length >= 4 && r.path.Length % 2 == 0 && char_at(&r.path, 0) == 0x5C => {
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
    }
    FltAcquirePushLockExclusiveEx(addr_of_mut!(RULES_LOCK), 0);
    let old = RULES;
    RULES = new;
    RULES_SIZE = size;
    RULES_COUNT.store(count, Relaxed);
    FltReleasePushLockEx(addr_of_mut!(RULES_LOCK), 0);
    if !old.is_null() {
        ExFreePoolWithTag(old.cast(), TAG);
    }
    SUCCESS
}

unsafe fn char_at(s: &UNICODE_STRING, byte: u16) -> u16 {
    *s.Buffer.add(byte as usize / 2)
}

/// Is `name` this folder or file, or inside it?
unsafe fn below(folder: &UNICODE_STRING, name: &UNICODE_STRING) -> bool {
    RtlPrefixUnicodeString(folder, name, 1) != 0
        && (name.Length == folder.Length || matches!(char_at(name, folder.Length), 0x5C | 0x3A) || char_at(folder, folder.Length - 2) == 0x5C)
}

struct Fixed(UNICODE_STRING);
unsafe impl Sync for Fixed {}
impl core::ops::Deref for Fixed {
    type Target = UNICODE_STRING;
    fn deref(&self) -> &UNICODE_STRING {
        &self.0
    }
}
const fn chars<const N: usize>(b: &[u8; N]) -> [u16; N] {
    let mut o = [0; N];
    let mut i = 0;
    while i < N {
        o[i] = b[i] as u16;
        i += 1;
    }
    o
}
static NETWORK_TEXT: [u16; 11] = chars(b"\\Device\\Mup");
static NETWORK: Fixed = Fixed(UNICODE_STRING { Length: 22, MaximumLength: 22, Buffer: NETWORK_TEXT.as_ptr() });

enum May {
    Yes,
    OnlyRead,
    /// On the way to an allowed folder: it may be looked at, but not listed.
    PassBy,
    No,
}

/// What the rules say, and whether the app is only monitored here.
unsafe fn may(app: u16, name: Option<&UNICODE_STRING>) -> (May, bool) {
    let (mut best, mut monitor, mut never, mut any_never) = (May::No, false, false, false);
    rules(|r| {
        if r.app != app || r.kind == APP {
            return true;
        }
        if r.kind == MONITOR {
            monitor = true;
            return true;
        }
        any_never |= r.kind == NEVER;
        let Some(name) = name else { return true };
        if r.kind == NEVER {
            // a "never" folder of this PC can also be reached as a network share: with such a folder, shares stay closed too
            never = below(&r.path, name) || below(&NETWORK, name);
        } else if below(&r.path, name) {
            if r.kind == WRITE || !matches!(best, May::Yes) {
                best = if r.kind == WRITE { May::Yes } else { May::OnlyRead };
            }
        } else if matches!(best, May::No) && below(name, &r.path) {
            best = May::PassBy;
        }
        !never
    });
    // without a name it could be a "never" folder
    if never || name.is_none() && any_never { (May::No, false) } else { (best, monitor) }
}

// ---------------------------------------------------------------- the files

const LIST: u32 = 1 | 0x8000_0000; // FILE_LIST_DIRECTORY, FILE_READ_DATA; GENERIC_READ
/// Changing data, attributes, permissions or owner, deleting; also "everything", "write" and "as much as I may get".
const CHANGE: u32 = 0x2 | 0x4 | 0x10 | 0x40 | 0x100 | 0x1_0000 | 0x4_0000 | 0x8_0000 | 0x1000_0000 | 0x4000_0000 | 0x0200_0000;

unsafe fn refuse(d: &mut FLT_CALLBACK_DATA) -> i32 {
    d.Status = ACCESS_DENIED;
    d.Information = 0;
    FLT_PREOP_COMPLETE
}

unsafe extern "system" fn open(data: *mut FLT_CALLBACK_DATA, _: Ptr, _: *mut Ptr) -> i32 {
    let d = &mut *data;
    // Windows itself; but not when it acts for the program with the program's rights, as for the folder a file is moved to
    if d.RequestorMode == 0 && (*d.Iopb).OperationFlags & SL_FORCE_ACCESS_CHECK == 0 {
        return FLT_PREOP_SUCCESS_NO_CALLBACK;
    }
    let pid = FltGetRequestorProcessId(d);
    let Some(app) = app_of(pid as usize) else { return FLT_PREOP_SUCCESS_NO_CALLBACK };
    let c = (*d.Iopb).Parameters.Create;
    let access = if c.SecurityContext.is_null() { 0 } else { (*c.SecurityContext).DesiredAccess };
    let changes = access & CHANGE != 0 || c.Options & FILE_DELETE_ON_CLOSE != 0 || c.Options >> 24 != 1;
    let mut n = null_mut();
    // the full name; for a file that isn't there, the name as the program wrote it
    if FltGetFileNameInformation(d, NORMALIZED, &mut n) < 0 && FltGetFileNameInformation(d, OPENED, &mut n) < 0 {
        let monitor = may(app, None).1;
        log(pid, app, if monitor { 11 } else { 1 }, access, None);
        return if monitor { FLT_PREOP_SUCCESS_NO_CALLBACK } else { refuse(d) };
    }
    let i = &*n;
    let (rule, monitor) = may(app, Some(&i.Name));
    let ok = if c.Options & FILE_OPEN_BY_FILE_ID != 0 {
        false // by number: its folder can't be known here
    } else if i.Name.Length <= i.Volume.Length {
        access & (CHANGE | LIST) == 0 // the drive itself: questions about it, not its contents
    } else {
        match rule {
            May::Yes => true,
            May::OnlyRead => !changes,
            May::PassBy => !changes && access & LIST == 0,
            May::No => false,
        }
    };
    if !ok {
        log(pid, app, if changes { 2 } else { 1 } + if monitor { 10 } else { 0 }, access, Some(&i.Name));
    }
    FltReleaseFileNameInformation(n);
    if ok || monitor { FLT_PREOP_SUCCESS_NO_CALLBACK } else { refuse(d) }
}

/// A short cut for "does it exist, how big is it": sent the long way, through open().
unsafe extern "system" fn quick(data: *mut FLT_CALLBACK_DATA, _: Ptr, _: *mut Ptr) -> i32 {
    if app_of(FltGetRequestorProcessId(data) as usize).is_some() { FLT_PREOP_DISALLOW_FASTIO } else { FLT_PREOP_SUCCESS_NO_CALLBACK }
}

/// Where a move or link goes. The buffer is Windows' own copy; its sizes came from the program.
unsafe fn destination(io: &FLT_IO_PARAMETER_BLOCK, s: &SetFile, n: &mut *mut FLT_FILE_NAME_INFORMATION) -> bool {
    let text = core::mem::offset_of!(FILE_RENAME_INFORMATION, FileName);
    let r = s.InfoBuffer;
    if r.is_null() || (s.Length as usize) < size_of::<FILE_RENAME_INFORMATION>() {
        return false;
    }
    let len = (*r).FileNameLength;
    if len == 0 || len % 2 != 0 || len as usize > s.Length as usize - text {
        return false;
    }
    let name = (r as *const u8).add(text) as *const u16;
    FltGetDestinationFileNameInformation(io.TargetInstance, io.TargetFileObject, (*r).RootDirectory, name, len, NORMALIZED, n) >= 0
}

/// May the app move or link the file that is open here? Not out of a folder it may only read: the link could then be written to. And not a
/// folder that has a read-only or "never" folder inside: under the new name its rule would no longer fit.
/// The second answer: a "never" folder is in it, so it stays also in monitor mode.
unsafe fn may_leave(d: &mut FLT_CALLBACK_DATA, app: u16) -> (bool, bool) {
    let mut n = null_mut();
    if FltGetFileNameInformation(d, NORMALIZED, &mut n) < 0 {
        return (false, !may(app, None).1);
    }
    let name = &(*n).Name;
    let (mut ok, mut never) = (matches!(may(app, Some(name)).0, May::Yes), false);
    rules(|r| {
        if r.app == app && matches!(r.kind, READ | NEVER) && below(name, &r.path) {
            ok = false;
            never |= r.kind == NEVER;
        }
        !never
    });
    FltReleaseFileNameInformation(n);
    (ok, never)
}

/// Moving or linking a file to a place the app may not write to, or away from one it may only read.
unsafe extern "system" fn change(data: *mut FLT_CALLBACK_DATA, _: Ptr, _: *mut Ptr) -> i32 {
    let d = &mut *data;
    let io = &*d.Iopb;
    let s = io.Parameters.SetFile;
    if !matches!(s.FileInformationClass, 10 | 11 | 65 | 72) || d.RequestorMode == 0 {
        return FLT_PREOP_SUCCESS_NO_CALLBACK;
    }
    let pid = FltGetRequestorProcessId(d);
    let Some(app) = app_of(pid as usize) else { return FLT_PREOP_SUCCESS_NO_CALLBACK };
    let mut n = null_mut();
    if !destination(io, &s, &mut n) {
        let monitor = may(app, None).1;
        log(pid, app, if monitor { 13 } else { 3 }, 0, None);
        return if monitor { FLT_PREOP_SUCCESS_NO_CALLBACK } else { refuse(d) };
    }
    let (rule, monitor) = may(app, Some(&(*n).Name));
    let (leave, never) = may_leave(d, app);
    let (ok, monitor) = (matches!(rule, May::Yes) && leave, monitor && !never);
    if !ok {
        log(pid, app, if monitor { 13 } else { 3 }, 0, Some(&(*n).Name));
    }
    FltReleaseFileNameInformation(n);
    if ok || monitor { FLT_PREOP_SUCCESS_NO_CALLBACK } else { refuse(d) }
}

// ---------------------------------------------------------------- the log

/// One refused access. The same in src/filter.rs.
#[repr(C)]
#[derive(Clone, Copy)]
struct Line {
    time: i64,
    pid: u32,
    access: u32,
    app: u16,
    kind: u16, // 1 read, 2 change, 3 move, 4 a program that could not be recognised; 10 more: monitor mode, so it was not refused
    length: u16, // characters
    more: u16,   // how often again
    name: [u16; 320],
}
const LINES: usize = 512;
static mut LOG_LOCK: usize = 0;
static mut LOG: [Line; LINES] = [Line { time: 0, pid: 0, access: 0, app: 0, kind: 0, length: 0, more: 0, name: [0; 320] }; LINES];
static mut WRITTEN: usize = 0;
static mut READ_TO: usize = 0;
static LOST: AtomicU32 = AtomicU32::new(0);

unsafe fn log(pid: u32, app: u16, kind: u16, access: u32, name: Option<&UNICODE_STRING>) {
    let (text, len) = name.map_or((core::ptr::null(), 0), |n| (n.Buffer, (n.Length as usize / 2).min(320)));
    FltAcquirePushLockExclusiveEx(addr_of_mut!(LOG_LOCK), 0);
    let log = &mut *addr_of_mut!(LOG);
    let same = |l: &Line| l.pid == pid && l.kind == kind && l.length as usize == len && (0..len).all(|i| *text.add(i) == l.name[i % 320]);
    // the same again, a moment ago
    let from = WRITTEN.saturating_sub(16).max(READ_TO);
    if let Some(i) = (from..WRITTEN).find(|i| same(&log[i % LINES])) {
        let l = &mut log[i % LINES];
        l.more = l.more.saturating_add(1);
    } else if WRITTEN - READ_TO >= LINES {
        LOST.fetch_add(1, Relaxed);
    } else {
        let l = &mut log[WRITTEN % LINES];
        KeQuerySystemTimePrecise(&mut l.time);
        (l.pid, l.access, l.app, l.kind, l.length, l.more) = (pid, access, app, kind, len as u16, 0);
        for i in 0..len {
            l.name[i % 320] = *text.add(i);
        }
        WRITTEN += 1;
    }
    FltReleasePushLockEx(addr_of_mut!(LOG_LOCK), 0);
}

unsafe fn read_log(out: *mut u8, size: usize, done: *mut u32) -> NTSTATUS {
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
        *copy.add(n) = (*addr_of_mut!(LOG))[READ_TO % LINES];
        READ_TO += 1;
        n += 1;
    }
    FltReleasePushLockEx(addr_of_mut!(LOG_LOCK), 0);
    let s = pcb_copy(out, copy.cast(), n * size_of::<Line>(), 0);
    ExFreePoolWithTag(copy.cast(), TAG);
    if s < 0 {
        LOST.fetch_add(n as u32, Relaxed);
        return s;
    }
    *done = (n * size_of::<Line>()) as u32;
    s
}

// ---------------------------------------------------------------- talking to pcbash-service

unsafe extern "system" fn connect(client: Ptr, _: Ptr, _: Ptr, _: u32, cookie: *mut Ptr) -> NTSTATUS {
    *cookie = client;
    SUCCESS
}

unsafe extern "system" fn disconnect(client: Ptr) {
    let mut c = client;
    FltCloseClientPort(FILTER, &mut c);
}

unsafe extern "system" fn message(_: Ptr, from: *const u8, size: u32, out: *mut u8, room: u32, done: *mut u32) -> NTSTATUS {
    *done = 0;
    let mut what = [0u8; 4];
    if from.is_null() || size < 4 {
        return INVALID_PARAMETER;
    }
    let s = pcb_copy(what.as_mut_ptr(), from, 4, 1);
    if s < 0 {
        return s;
    }
    match u32::from_le_bytes(what) {
        1 => set_rules(from.add(4), size as usize - 4),
        2 if !out.is_null() => read_log(out, room as usize, done),
        3 if !out.is_null() && room >= 12 => {
            let fenced = FENCED.iter().map(|e| e.load(Relaxed)).filter(|e| *e != 0 && e & ONLY_FACTS == 0).count() as u32;
            let v = [RULES_COUNT.load(Relaxed), fenced, LOST.load(Relaxed)];
            *done = 12;
            pcb_copy(out, v.as_ptr().cast(), 12, 0)
        }
        4 if size >= 12 => {
            let mut v = [0u32; 2];
            let s = pcb_copy(v.as_mut_ptr().cast(), from.add(4), 8, 1);
            if s < 0 {
                return s;
            }
            let (pid, app) = (v[0] as usize, v[1]);
            if pid == 0 || app & 0xFFFF == 0 || app > 0x1_FFFF {
                return INVALID_PARAMETER;
            }
            forget(pid);
            if fence(pid, app as u16, app > 0xFFFF) { SUCCESS } else { NO_RESOURCES }
        }
        // is this program fenced in, and as which app? 0: no. 10: also a command that runs for an app
        what @ (5 | 10) if size >= 8 && !out.is_null() && room >= 4 => {
            let mut pid = [0u8; 4];
            let s = pcb_copy(pid.as_mut_ptr(), from.add(4), 4, 1);
            if s < 0 {
                return s;
            }
            let pid = u32::from_le_bytes(pid) as usize;
            let app = if what == 5 { app_of(pid) } else { facts_of(pid) }.unwrap_or(0) as u32;
            *done = 4;
            pcb_copy(out, addr_of!(app).cast(), 4, 0)
        }
        6 => net::set(from.add(4), size as usize - 4),
        7 if !out.is_null() => net::read_log(out, room as usize, done),
        8 => facts::set(from.add(4), size as usize - 4),
        9 if !out.is_null() => facts::read_log(out, room as usize, done),
        _ => INVALID_PARAMETER,
    }
}

// ---------------------------------------------------------------- start and stop

struct Ops([FLT_OPERATION_REGISTRATION; 4]);
unsafe impl Sync for Ops {}
const fn op(major: u8, pre: Option<PreOp>) -> FLT_OPERATION_REGISTRATION {
    FLT_OPERATION_REGISTRATION { MajorFunction: major, Flags: 0, PreOperation: pre, PostOperation: null_mut(), Reserved1: null_mut() }
}
static OPS: Ops = Ops([op(IRP_MJ_CREATE, Some(open)), op(IRP_MJ_NETWORK_QUERY_OPEN, Some(quick)), op(IRP_MJ_SET_INFORMATION, Some(change)), op(IRP_MJ_OPERATION_END, None)]);

unsafe extern "system" fn unload(_: u32) -> NTSTATUS {
    FltCloseCommunicationPort(PORT);
    PsSetCreateProcessNotifyRoutineEx(process, 1);
    FltUnregisterFilter(FILTER); // waits for running messages
    net::stop();
    facts::stop();
    set_rules(null_mut(), 0);
    SUCCESS
}

static NAME: [u16; 7] = chars(b"\\pcbash");

/// # Safety
/// Called by Windows when the driver is loaded.
#[no_mangle]
pub unsafe extern "system" fn DriverEntry(driver: Ptr, _: Ptr) -> NTSTATUS {
    FltInitializePushLock(addr_of_mut!(RULES_LOCK));
    FltInitializePushLock(addr_of_mut!(LOG_LOCK));
    let mut r: FLT_REGISTRATION = zeroed();
    r.Size = size_of::<FLT_REGISTRATION>() as u16;
    r.Version = FLT_REGISTRATION_VERSION;
    r.OperationRegistration = OPS.0.as_ptr();
    r.FilterUnloadCallback = Some(unload);
    let mut s = FltRegisterFilter(driver, &r, addr_of_mut!(FILTER));
    if s < 0 {
        return s;
    }
    net::start(driver);
    facts::start(driver);
    let mut sd = null_mut();
    s = FltBuildDefaultSecurityDescriptor(&mut sd, FLT_PORT_ALL_ACCESS); // the system and administrators
    if s >= 0 {
        let name = UNICODE_STRING { Length: 14, MaximumLength: 14, Buffer: NAME.as_ptr() };
        let a = OBJECT_ATTRIBUTES {
            Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
            RootDirectory: null_mut(),
            ObjectName: &name,
            Attributes: OBJ_KERNEL_HANDLE | OBJ_CASE_INSENSITIVE,
            SecurityDescriptor: sd,
            SecurityQualityOfService: null_mut(),
        };
        s = FltCreateCommunicationPort(FILTER, addr_of_mut!(PORT), &a, null_mut(), connect, disconnect, message, 4);
        FltFreeSecurityDescriptor(sd);
    }
    if s >= 0 {
        s = PsSetCreateProcessNotifyRoutineEx(process, 0);
        if s >= 0 {
            s = FltStartFiltering(FILTER);
            if s < 0 {
                PsSetCreateProcessNotifyRoutineEx(process, 1);
            }
        }
        if s < 0 {
            FltCloseCommunicationPort(PORT);
        }
    }
    if s < 0 {
        FltUnregisterFilter(FILTER);
        net::stop();
        facts::stop();
        set_rules(null_mut(), 0); // some may have come in already
    }
    s
}
