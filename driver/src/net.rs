//! The network lists. Windows asks here before a program connects or is connected to, and says which process it is. A fenced program of an
//! app with a list reaches only the addresses in it, from its first moment on. All else is refused and written down.
//!
//! The service looks the names up and sends the addresses (message 6); it also puts the filters into Windows that ask here
//! (src/network/wfp.rs). Nothing here looks at, changes or keeps what a program sends.
//! classify() can be called at a level where nothing may wait: only spin locks and memory that is never paged out.
use crate::nt::*;
use crate::{app_of, TAG};
use core::mem::size_of;
use core::ptr::{addr_of, addr_of_mut, null_mut};
use core::sync::atomic::{AtomicBool, Ordering::*};

/// The same in src/filter.rs.
#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    app: u16,
    kind: u16,
    port: u16, // 0: any
    v6: u16,   // 0 or 1
    address: [u8; 16], // as on the wire; IPv4: the first four
}
const LIST: u16 = 1; // the app has a list; what it lacks is refused
const MONITOR: u16 = 2; // nothing is refused, only written down
const ADDRESS: u16 = 3; // an address of the list
const MOST: usize = 4096; // read through for each new connection of a fenced program

static mut LOCK: i32 = 0;
static mut ENTRIES: *mut Entry = null_mut();
static mut COUNT: usize = 0;

static ON: AtomicBool = AtomicBool::new(false);
static mut DEVICE: Ptr = null_mut();
static mut IDS: [u32; 4] = [0; 4];
/// Our names for the four questions: connect IPv4, connect IPv6, be connected to IPv4, IPv6. The same in src/network/wfp.rs.
const fn key(n: u32) -> GUID {
    GUID { Data1: 0x5b6f_4c10 + n, Data2: 0x7a52, Data3: 0x4f1e, Data4: [0x9d, 0x3a, 0x70, 0x63, 0x62, 0x61, 0x73, 0x68] }
}

/// Without this part (an error) the driver still guards the files, and message 6 says that lists are not possible.
pub unsafe fn start(driver: Ptr) {
    if IoCreateDevice(driver, 0, null_mut(), FILE_DEVICE_NETWORK, FILE_DEVICE_SECURE_OPEN, 0, addr_of_mut!(DEVICE)) < 0 {
        DEVICE = null_mut();
        return;
    }
    for n in 0..4 {
        let c = FWPS_CALLOUT1 { calloutKey: key(n), flags: 0, classifyFn: classify, notifyFn: notify, flowDeleteFn: null_mut() };
        let mut id = 0;
        if FwpsCalloutRegister1(DEVICE, &c, &mut id) < 0 {
            return stop();
        }
        IDS[n as usize] = id;
    }
    ON.store(true, Release);
}

/// After this, nothing of Windows calls in here. Called when the driver goes, after the port: no message may bring a list afterwards.
pub unsafe fn stop() {
    ON.store(false, Release);
    for n in 0..4 {
        // a driver may not go before Windows has let go of it, whatever the reason
        while IDS[n] != 0 && !matches!(FwpsCalloutUnregisterById0(IDS[n]), SUCCESS | CALLOUT_NOT_FOUND) {
            KeDelayExecutionThread(0, 0, &-100_000i64); // 10 ms
        }
        IDS[n] = 0;
    }
    if !DEVICE.is_null() {
        IoDeleteDevice(DEVICE);
        DEVICE = null_mut();
    }
    swap(null_mut(), 0);
}

unsafe fn swap(new: *mut Entry, count: usize) {
    let level = ExAcquireSpinLockExclusive(addr_of_mut!(LOCK));
    let old = ENTRIES;
    ENTRIES = new;
    COUNT = count;
    ExReleaseSpinLockExclusive(addr_of_mut!(LOCK), level);
    if !old.is_null() {
        ExFreePoolWithTag(old.cast(), TAG);
    }
}

pub unsafe fn set(from: *const u8, size: usize) -> NTSTATUS {
    if !ON.load(Acquire) {
        return NOT_SUPPORTED;
    }
    let count = size / size_of::<Entry>();
    if size % size_of::<Entry>() != 0 || count > MOST {
        return INVALID_PARAMETER;
    }
    if count == 0 {
        swap(null_mut(), 0);
        return SUCCESS;
    }
    let new = ExAllocatePool2(POOL_FLAG_NON_PAGED, size, TAG) as *mut Entry;
    if new.is_null() {
        return NO_RESOURCES;
    }
    let mut s = pcb_copy(new.cast(), from, size, 1);
    if s >= 0 && (0..count).any(|i| { let e = &*new.add(i); e.app == 0 || e.v6 > 1 || !(LIST..=ADDRESS).contains(&e.kind) }) {
        s = INVALID_PARAMETER;
    }
    if s < 0 {
        ExFreePoolWithTag(new.cast(), TAG);
        return s;
    }
    swap(new, count);
    if !ON.load(Acquire) {
        swap(null_mut(), 0); // the driver went meanwhile
    }
    SUCCESS
}

enum Say {
    Nothing,
    WriteDown,
    Refuse,
}

unsafe fn judge(app: u16, out: bool, v6: u16, address: &[u8; 16], port: u16) -> Say {
    let (mut mode, mut listed) = (0, false);
    let level = ExAcquireSpinLockShared(addr_of_mut!(LOCK));
    for i in 0..COUNT {
        let e = &*ENTRIES.add(i);
        if e.app != app {
            continue;
        }
        match e.kind {
            // both: the stricter one
            LIST => mode = LIST,
            MONITOR if mode == 0 => mode = MONITOR,
            ADDRESS => listed |= e.v6 == v6 && (e.port == 0 || e.port == port) && e.address == *address,
            _ => {}
        }
    }
    ExReleaseSpinLockShared(addr_of_mut!(LOCK), level);
    match mode {
        // another computer could fetch what the app may not send
        LIST if !(out && listed) => Say::Refuse,
        MONITOR if out && !listed => Say::WriteDown,
        _ => Say::Nothing,
    }
}

unsafe extern "system" fn notify(_: u32, _: *const GUID, _: Ptr) -> NTSTATUS {
    SUCCESS
}

unsafe extern "system" fn classify(values: *const FWPS_INCOMING_VALUES0, meta: *const FWPS_INCOMING_METADATA_VALUES0, _: Ptr, _: *const u8, _: *const u8, _: u64, answer: *mut FWPS_CLASSIFY_OUT0) {
    let (v, m, a) = (&*values, &*meta, &mut *answer);
    if a.rights & FWPS_RIGHT_ACTION_WRITE != 0 {
        a.actionType = FWP_ACTION_CONTINUE; // no opinion: the PC's firewall decides as always
    } else if a.actionType != FWP_ACTION_PERMIT {
        return; // without this right only a permission may be changed, into a refusal
    }
    let (out, v6, flags) = match v.layerId {
        CONNECT_V4 => (true, 0u16, 12),
        CONNECT_V6 => (true, 1, 12),
        ACCEPT_V4 => (false, 0, 11),
        ACCEPT_V6 => (false, 1, 11),
        _ => return,
    };
    if v.valueCount <= flags {
        return;
    }
    let pid = if m.currentMetadataValues & FWPS_METADATA_FIELD_PROCESS_ID != 0 { m.processId as usize } else { 0 };
    let value = |i: u32| &*v.incomingValue.add(i as usize);
    let flag = value(flags).value as u32;
    // a connection that one program made and left to another: also the one that uses it counts. Not for the system's own (4), and not when
    // Windows asks again about an open connection: then any program may be the current one
    let user = if out && pid != 4 && flag & FWP_CONDITION_FLAG_IS_REAUTHORIZE == 0 && KeGetCurrentIrql() == 0 { PsGetCurrentProcessId() } else { 0 };
    let Some((pid, app)) = [pid, user].into_iter().filter(|p| *p != 0).find_map(|p| Some((p, app_of(p)?))) else { return };
    if flag & FWP_CONDITION_FLAG_IS_LOOPBACK != 0 {
        return; // inside this PC
    }
    let mut address = [0u8; 16];
    let r = value(6);
    match r.kind {
        FWP_UINT32 => address[..4].copy_from_slice(&(r.value as u32).to_be_bytes()),
        FWP_BYTE_ARRAY16_TYPE if r.value != 0 => address = *(r.value as *const [u8; 16]),
        _ => {} // Windows gave none: 0.0.0.0, which is in no list
    }
    let port = value(7).value as u16;
    let say = judge(app, out, v6, &address, port);
    if let Say::Nothing = say {
        return;
    }
    let refuse = matches!(say, Say::Refuse);
    let kind = if !refuse { 11 } else if out { 1 } else { 2 };
    log(pid as u32, app, kind, v6, &address, port, value(0));
    if refuse {
        a.actionType = FWP_ACTION_BLOCK;
        a.rights &= !FWPS_RIGHT_ACTION_WRITE; // final
    }
}

/// One refused connection. The same in src/filter.rs.
#[repr(C)]
#[derive(Clone, Copy)]
struct Line {
    time: i64,
    pid: u32,
    more: u32, // how often again
    app: u16,
    kind: u16, // 1 refused, 2 refused from outside, 11 monitor mode: written down, not refused
    port: u16,
    v6: u16,
    address: [u8; 16],
    length: u16, // characters
    program: [u16; 259],
}
const LINES: usize = 256;
static mut LOG_LOCK: usize = 0; // 0 is what KeInitializeSpinLock writes
static mut LOG: [Line; LINES] = [Line { time: 0, pid: 0, more: 0, app: 0, kind: 0, port: 0, v6: 0, address: [0; 16], length: 0, program: [0; 259] }; LINES];
static mut WRITTEN: usize = 0;
static mut READ_TO: usize = 0;

unsafe fn log(pid: u32, app: u16, kind: u16, v6: u16, address: &[u8; 16], port: u16, program: &FWPS_INCOMING_VALUE0) {
    let level = KeAcquireSpinLockRaiseToDpc(addr_of_mut!(LOG_LOCK));
    let log = &mut *addr_of_mut!(LOG);
    let from = WRITTEN.saturating_sub(16).max(READ_TO);
    if let Some(i) = (from..WRITTEN).find(|i| { let l = &log[i % LINES]; l.pid == pid && l.app == app && l.kind == kind && l.v6 == v6 && l.port == port && l.address == *address }) {
        let l = &mut log[i % LINES];
        l.more = l.more.saturating_add(1);
    } else if WRITTEN - READ_TO >= LINES {
        crate::LOST.fetch_add(1, Relaxed);
    } else {
        let l = &mut log[WRITTEN % LINES];
        KeQuerySystemTimePrecise(&mut l.time);
        (l.pid, l.more, l.app, l.kind, l.port, l.v6, l.address, l.length) = (pid, 0, app, kind, port, v6, *address, 0);
        let b = program.value as *const FWP_BYTE_BLOB;
        if program.kind == FWP_BYTE_BLOB_TYPE && !b.is_null() && !(*b).data.is_null() {
            let n = ((*b).size as usize / 2).min(259);
            for i in 0..n {
                l.program[i % 259] = ((*b).data as *const u16).add(i).read_unaligned();
            }
            l.length = n as u16;
        }
        WRITTEN += 1;
    }
    KeReleaseSpinLock(addr_of_mut!(LOG_LOCK), level);
}

pub unsafe fn read_log(out: *mut u8, size: usize, done: *mut u32) -> NTSTATUS {
    let room = (size / size_of::<Line>()).min(64);
    if room == 0 {
        return INVALID_PARAMETER;
    }
    let copy = ExAllocatePool2(POOL_FLAG_NON_PAGED, room * size_of::<Line>(), TAG) as *mut Line;
    if copy.is_null() {
        return NO_RESOURCES;
    }
    let mut n = 0;
    let level = KeAcquireSpinLockRaiseToDpc(addr_of_mut!(LOG_LOCK));
    while n < room && READ_TO < WRITTEN {
        *copy.add(n) = (*addr_of!(LOG))[READ_TO % LINES];
        READ_TO += 1;
        n += 1;
    }
    KeReleaseSpinLock(addr_of_mut!(LOG_LOCK), level);
    let s = pcb_copy(out, copy.cast(), n * size_of::<Line>(), 0);
    ExFreePoolWithTag(copy.cast(), TAG);
    if s < 0 {
        crate::LOST.fetch_add(n as u32, Relaxed);
        return s;
    }
    *done = (n * size_of::<Line>()) as u32;
    s
}
