//! The Windows Filtering Platform: puts filters in, hears what they refused. Everything is in a dynamic session: Windows takes the filters
//! out by itself when this process ends, also after a crash.

use crate::filter::{wide, Res};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_void;
use std::net::IpAddr;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{FILETIME, HANDLE};
use windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::*;

const SUBLAYER: GUID = GUID::from_u128(0x5b6f4c0e_7a52_4f1e_9d3a_70636261_7368);

/// The driver's part: where it is asked, and its names for the questions (driver/src/net.rs). The filters have names of their own.
const DRIVER_SUBLAYER: GUID = GUID::from_u128(0x5b6f4c0f_7a52_4f1e_9d3a_706362617368);
const ASKED: [GUID; 4] = [FWPM_LAYER_ALE_AUTH_CONNECT_V4, FWPM_LAYER_ALE_AUTH_CONNECT_V6, FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4, FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6];
const fn key(n: u32) -> GUID {
    GUID { data1: 0x5b6f_4c10 + n, data2: 0x7a52, data3: 0x4f1e, data4: [0x9d, 0x3a, 0x70, 0x63, 0x62, 0x61, 0x73, 0x68] }
}

/// From now on (on) Windows asks the driver about every connection, or no more. Unlike the filters below, these stay when this process
/// ends, as the file rules do: an app's list must not open because the service stopped. They go when Windows or its filter engine starts
/// again (`asked`), and without the driver they let everything through. Done again, it also makes Windows ask about connections that are already open.
pub fn ask_driver(on: bool) -> Res<()> {
    unsafe {
        let mut h = null_mut();
        check("opening it", FwpmEngineOpen0(null(), 10, null(), null(), &mut h))?;
        let r = change_driver(h, on);
        FwpmEngineClose0(h);
        r
    }
}

/// Are all four still there?
pub fn asked() -> bool {
    unsafe {
        let mut h = null_mut();
        if FwpmEngineOpen0(null(), 10, null(), null(), &mut h) != 0 {
            return false;
        }
        let all = (4..8).all(|n| {
            let mut f = null_mut();
            let there = FwpmFilterGetByKey0(h, &key(n), &mut f) == 0;
            if there {
                FwpmFreeMemory0(&mut f as *mut _ as *mut *mut c_void);
            }
            there
        });
        FwpmEngineClose0(h);
        all
    }
}

unsafe fn change_driver(h: HANDLE, on: bool) -> Res<()> {
    const GONE: [u32; 4] = [0, 0x8032_0001, 0x8032_0003, 0x8032_0007]; // done; there is no such callout, filter, sublayer
    check("starting a change", FwpmTransactionBegin0(h, 0))?;
    let r = (|| {
        let out = |e: u32| check("taking the driver's filters out", if GONE.contains(&e) { 0 } else { e });
        for n in 0..4 {
            out(FwpmFilterDeleteByKey0(h, &key(n + 4)))?;
            out(FwpmCalloutDeleteByKey0(h, &key(n)))?;
        }
        out(FwpmSubLayerDeleteByKey0(h, &DRIVER_SUBLAYER))?;
        if !on {
            return Ok(());
        }
        let mut name = wide("pcbash network lists (driver)");
        let text = FWPM_DISPLAY_DATA0 { name: name.as_mut_ptr(), description: null_mut() };
        let layer = FWPM_SUBLAYER0 { subLayerKey: DRIVER_SUBLAYER, displayData: text, weight: 0xFFFF, ..Default::default() };
        check("adding the driver's layer", FwpmSubLayerAdd0(h, &layer, null_mut()))?;
        for (n, at) in ASKED.into_iter().enumerate() {
            let c = FWPM_CALLOUT0 { calloutKey: key(n as u32), displayData: text, applicableLayer: at, ..Default::default() };
            check("naming the driver", FwpmCalloutAdd0(h, &c, null_mut(), null_mut()))?;
            let f = FWPM_FILTER0 {
                filterKey: key(n as u32 + 4),
                displayData: text,
                flags: FWPM_FILTER_FLAG_PERMIT_IF_CALLOUT_UNREGISTERED,
                layerKey: at,
                subLayerKey: DRIVER_SUBLAYER,
                action: FWPM_ACTION0 { r#type: FWP_ACTION_CALLOUT_UNKNOWN, Anonymous: FWPM_ACTION0_0 { calloutKey: key(n as u32) } },
                ..Default::default()
            };
            check("adding the driver's filter", FwpmFilterAdd0(h, &f, null_mut(), null_mut()))?;
        }
        Ok(())
    })();
    if r.is_err() {
        FwpmTransactionAbort0(h);
        return r;
    }
    check("finishing a change", FwpmTransactionCommit0(h))
}

/// Programs with the same rules.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Group {
    pub programs: BTreeSet<String>,
    pub allow: BTreeSet<IpAddr>,
    /// Name servers: only port 53.
    pub names: BTreeSet<IpAddr>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Loopback,
    NameServer,
    Allowed,
    Rest,
}

/// The filters of a group: (layer, what for). The strongest first. Incoming connections are closed too, else another computer could fetch
/// what the app may not send.
fn plan(g: &Group) -> Vec<(GUID, bool, Kind)> {
    let mut all = vec![];
    for (out, inn, v6) in [(FWPM_LAYER_ALE_AUTH_CONNECT_V4, FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4, false), (FWPM_LAYER_ALE_AUTH_CONNECT_V6, FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6, true)] {
        all.push((out, v6, Kind::Loopback));
        if g.names.iter().any(|a| a.is_ipv6() == v6) {
            all.push((out, v6, Kind::NameServer));
        }
        if g.allow.iter().any(|a| a.is_ipv6() == v6) {
            all.push((out, v6, Kind::Allowed));
        }
        all.extend([(out, v6, Kind::Rest), (inn, v6, Kind::Loopback), (inn, v6, Kind::Rest)]);
    }
    all
}

/// A connection that Windows refused or let through.
#[derive(Clone, Debug)]
pub struct Event {
    /// FILETIME: 100 ns since 1601.
    pub time: u64,
    /// As Windows names it: \device\harddiskvolume3\x.exe
    pub program: String,
    pub address: IpAddr,
    pub port: u16,
    pub inbound: bool,
    pub loopback: bool,
    /// The filter that refused it; None: it was let through.
    pub refused_by: Option<u64>,
}

type Queue = Mutex<Vec<Event>>;
const MOST: usize = 20_000;
/// FWPS_LAYER_ALE_AUTH_CONNECT_V4 and _V6 (fwpstypes.h), as Windows numbers them in its log.
const CONNECT: [u16; 2] = [48, 50];

pub struct Engine {
    h: HANDLE,
    subscription: HANDLE,
    queue: *const Queue,
    /// The setting as it was, while "also tell what was let through" is on.
    keywords: Option<u32>,
    /// Up to when the list of connections let through has been read: for us, and as Windows' time.
    read: (Instant, u64),
}
unsafe impl Send for Engine {} // the handle may be used from any thread; the queue has a lock

fn check(what: &str, e: u32) -> Res<()> {
    match e {
        0 => Ok(()),
        5 => Err(format!("Windows' network filter: {what} needs administrator rights")),
        _ => Err(format!("Windows' network filter: {what} failed (0x{e:08X})")),
    }
}

impl Engine {
    pub fn open() -> Res<Engine> {
        let mut name = wide("pcbash network filter");
        let text = FWPM_DISPLAY_DATA0 { name: name.as_mut_ptr(), description: null_mut() };
        let session = FWPM_SESSION0 { displayData: text, flags: FWPM_SESSION_FLAG_DYNAMIC, txnWaitTimeoutInMSec: 5000, ..Default::default() };
        let mut h = null_mut();
        unsafe {
            // 10: RPC_C_AUTHN_WINNT
            check("opening it", FwpmEngineOpen0(null(), 10, null(), &session, &mut h))?;
            let mut e = Engine { h, subscription: null_mut(), queue: Box::into_raw(Box::new(Queue::default())), keywords: None, read: (Instant::now(), super::programs::now_filetime()) };
            let layer = FWPM_SUBLAYER0 { subLayerKey: SUBLAYER, displayData: text, weight: 0xFFFE, ..Default::default() }; // after the driver's
            check("adding a layer (does pcbash already run?)", FwpmSubLayerAdd0(h, &layer, null_mut()))?;
            let all = FWPM_NET_EVENT_SUBSCRIPTION0::default();
            check("listening to the log", FwpmNetEventSubscribe1(h, &all, Some(heard), e.queue.cast(), &mut e.subscription))?;
            Ok(e)
        }
    }

    /// False: somebody has switched Windows' network log off. Then connections are refused, but not written down.
    pub fn log_is_on(&self) -> bool {
        self.option(FWPM_ENGINE_COLLECT_NET_EVENTS) != Some(0)
    }

    fn option(&self, which: i32) -> Option<u32> {
        unsafe {
            let mut v = null_mut();
            if FwpmEngineGetOption0(self.h, which, &mut v) != 0 {
                return None;
            }
            let n = (*v).Anonymous.uint32;
            FwpmFreeMemory0(&mut v as *mut _ as *mut *mut c_void);
            Some(n)
        }
    }

    /// For monitor mode: also tell what was let through. This is a setting of the whole PC, but only of Windows' log: it refuses nothing.
    /// It is put back when it is no longer needed; a crash leaves it on.
    pub fn tell_allowed(&mut self, on: bool) -> Res<()> {
        let new = match (on, self.keywords) {
            (true, None) => {
                let old = self.option(FWPM_ENGINE_NET_EVENT_MATCH_ANY_KEYWORDS).unwrap_or(0);
                self.keywords = Some(old);
                self.read = (Instant::now(), super::programs::now_filetime());
                old | FWPM_NET_EVENT_KEYWORD_CLASSIFY_ALLOW
            }
            (false, Some(old)) => {
                self.keywords = None;
                old
            }
            _ => return Ok(()),
        };
        let v = FWP_VALUE0 { r#type: FWP_UINT32, Anonymous: FWP_VALUE0_0 { uint32: new } };
        // not allowed from a dynamic session (FWP_E_DYNAMIC_SESSION_IN_PROGRESS), so from one of its own
        unsafe {
            let mut h = null_mut();
            check("opening it", FwpmEngineOpen0(null(), 10, null(), null(), &mut h))?;
            let e = FwpmEngineSetOption0(h, FWPM_ENGINE_NET_EVENT_MATCH_ANY_KEYWORDS, &v);
            FwpmEngineClose0(h);
            check("switching the log", e)
        }
    }

    pub fn events(&mut self) -> Vec<Event> {
        let mut all = std::mem::take(&mut *unsafe { &*self.queue }.lock().unwrap_or_else(|e| e.into_inner()));
        if self.keywords.is_some() && self.read.0.elapsed() > Duration::from_secs(1) {
            all.extend(self.let_through());
        }
        all
    }

    /// Windows doesn't tell a listener what it let through (tried on Windows 10 22H2), but keeps it in its list.
    fn let_through(&mut self) -> Vec<Event> {
        let (from, to) = (self.read.1, super::programs::now_filetime());
        let time = |t: u64| FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        let what = FWPM_NET_EVENT_ENUM_TEMPLATE0 { startTime: time(from), endTime: time(to), ..Default::default() };
        let mut all = vec![];
        unsafe {
            let mut list = null_mut();
            if FwpmNetEventCreateEnumHandle0(self.h, &what, &mut list) != 0 {
                return all;
            }
            loop {
                let (mut e, mut n): (*mut *mut FWPM_NET_EVENT2, u32) = (null_mut(), 0);
                if FwpmNetEventEnum2(self.h, list, 500, &mut e, &mut n) != 0 {
                    break;
                }
                all.extend((0..n as usize).filter_map(|i| read(&**e.add(i))).filter(|e| e.refused_by.is_none() && e.time > from));
                FwpmFreeMemory0(&mut e as *mut _ as *mut *mut c_void);
                if n < 500 {
                    break;
                }
            }
            FwpmNetEventDestroyEnumHandle0(self.h, list);
        }
        self.read = (Instant::now(), all.iter().map(|e| e.time).max().unwrap_or(from));
        all
    }

    /// Takes filters out and puts others in, all at once: no moment without rules. Gives the new numbers, group by group; true: it refuses
    /// outgoing connections.
    pub fn change(&self, out: &[u64], new: &[Group]) -> Res<Vec<Vec<(u64, bool)>>> {
        unsafe {
            check("starting a change", FwpmTransactionBegin0(self.h, 0))?;
            let r: Res<Vec<_>> = (|| {
                for id in out {
                    check("taking a filter out", FwpmFilterDeleteById0(self.h, *id))?;
                }
                new.iter().map(|g| self.add(g)).collect()
            })();
            if r.is_err() {
                FwpmTransactionAbort0(self.h);
                return r;
            }
            check("finishing a change", FwpmTransactionCommit0(self.h)).and(r)
        }
    }

    unsafe fn add(&self, g: &Group) -> Res<Vec<(u64, bool)>> {
        let ids: BTreeMap<&String, AppId> = g.programs.iter().filter_map(|p| Some((p, AppId::of(p)?))).collect();
        if ids.is_empty() {
            return Ok(vec![]); // without a program a filter would count for every program
        }
        let mut name = wide("pcbash");
        let programs: Vec<_> = ids.values().map(|i| condition(FWPM_CONDITION_ALE_APP_ID, FWP_BYTE_BLOB_TYPE, FWP_CONDITION_VALUE0_0 { byteBlob: i.0 })).collect();
        let mut done = vec![];
        for (layer, v6, kind) in plan(g) {
            // several conditions on one field: one of them; on different fields: all of them
            let mut c = programs.clone();
            let addresses = match kind {
                Kind::NameServer => &g.names,
                _ => &g.allow,
            };
            let mut long: Vec<FWP_BYTE_ARRAY16> = addresses.iter().filter_map(|a| if let IpAddr::V6(x) = a { Some(FWP_BYTE_ARRAY16 { byteArray16: x.octets() }) } else { None }).collect();
            match kind {
                Kind::Loopback => {
                    let mut f = condition(FWPM_CONDITION_FLAGS, FWP_UINT32, FWP_CONDITION_VALUE0_0 { uint32: FWP_CONDITION_FLAG_IS_LOOPBACK });
                    f.matchType = FWP_MATCH_FLAGS_ALL_SET;
                    c.push(f);
                }
                Kind::NameServer | Kind::Allowed if v6 => {
                    c.extend(long.iter_mut().map(|x| condition(FWPM_CONDITION_IP_REMOTE_ADDRESS, FWP_BYTE_ARRAY16_TYPE, FWP_CONDITION_VALUE0_0 { byteArray16: x })));
                }
                Kind::NameServer | Kind::Allowed => {
                    for a in addresses {
                        if let IpAddr::V4(x) = a {
                            c.push(condition(FWPM_CONDITION_IP_REMOTE_ADDRESS, FWP_UINT32, FWP_CONDITION_VALUE0_0 { uint32: u32::from(*x) }));
                        }
                    }
                }
                Kind::Rest => {}
            }
            if kind == Kind::NameServer {
                c.push(condition(FWPM_CONDITION_IP_REMOTE_PORT, FWP_UINT16, FWP_CONDITION_VALUE0_0 { uint16: 53 }));
            }
            let rest = kind == Kind::Rest;
            let filter = FWPM_FILTER0 {
                displayData: FWPM_DISPLAY_DATA0 { name: name.as_mut_ptr(), description: null_mut() },
                // a refusal is final; a permission is not: the PC's firewall can still refuse
                flags: if rest { FWPM_FILTER_FLAG_CLEAR_ACTION_RIGHT } else { 0 },
                layerKey: layer,
                subLayerKey: SUBLAYER,
                weight: FWP_VALUE0 { r#type: FWP_UINT8, Anonymous: FWP_VALUE0_0 { uint8: if rest { 1 } else { 10 } } },
                numFilterConditions: c.len() as u32,
                filterCondition: c.as_mut_ptr(),
                action: FWPM_ACTION0 { r#type: if rest { FWP_ACTION_BLOCK } else { FWP_ACTION_PERMIT }, ..Default::default() },
                ..Default::default()
            };
            let mut id = 0;
            check("adding a filter", FwpmFilterAdd0(self.h, &filter, null_mut(), &mut id))?;
            done.push((id, rest && [FWPM_LAYER_ALE_AUTH_CONNECT_V4, FWPM_LAYER_ALE_AUTH_CONNECT_V6].iter().any(|l| l.data1 == layer.data1)));
        }
        Ok(done)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.tell_allowed(false);
        unsafe {
            if !self.subscription.is_null() {
                FwpmNetEventUnsubscribe0(self.h, self.subscription); // waits for a running call of `heard`
            }
            FwpmEngineClose0(self.h);
            drop(Box::from_raw(self.queue as *mut Queue));
        }
    }
}

fn condition(field: GUID, kind: FWP_DATA_TYPE, value: FWP_CONDITION_VALUE0_0) -> FWPM_FILTER_CONDITION0 {
    FWPM_FILTER_CONDITION0 { fieldKey: field, matchType: FWP_MATCH_EQUAL, conditionValue: FWP_CONDITION_VALUE0 { r#type: kind, Anonymous: value } }
}

/// A program file as Windows' filter names it.
struct AppId(*mut FWP_BYTE_BLOB);

impl AppId {
    fn of(path: &str) -> Option<AppId> {
        let mut b = null_mut();
        (unsafe { FwpmGetAppIdFromFileName0(wide(path).as_ptr(), &mut b) } == 0).then_some(AppId(b))
    }
}
impl Drop for AppId {
    fn drop(&mut self) {
        unsafe { FwpmFreeMemory0(&mut self.0 as *mut _ as *mut *mut c_void) };
    }
}

pub fn app_id(path: &str) -> Option<String> {
    AppId::of(path).map(|a| unsafe { blob(&*a.0) })
}

unsafe fn blob(b: &FWP_BYTE_BLOB) -> String {
    if b.data.is_null() {
        return String::new();
    }
    let w: Vec<u16> = std::slice::from_raw_parts(b.data, b.size as usize).chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&w).trim_end_matches('\0').to_lowercase()
}

unsafe extern "system" fn heard(queue: *mut c_void, e: *const FWPM_NET_EVENT2) {
    let (Some(queue), Some(e)) = ((queue as *const Queue).as_ref(), e.as_ref()) else { return };
    let Some(event) = read(e).filter(|e| e.refused_by.is_some()) else { return };
    let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < MOST {
        q.push(event);
    }
}

unsafe fn read(e: &FWPM_NET_EVENT2) -> Option<Event> {
    let (refused_by, direction, loopback) = match e.r#type {
        FWPM_NET_EVENT_TYPE_CLASSIFY_DROP => match e.Anonymous.classifyDrop.as_ref() {
            Some(d) => (Some(d.filterId), d.msFwpDirection, d.isLoopback != 0),
            None => return None,
        },
        FWPM_NET_EVENT_TYPE_CLASSIFY_ALLOW => match e.Anonymous.classifyAllow.as_ref() {
            // only this layer: outgoing, once per connection. Others tell of opened ports and of the same connection again
            Some(d) if CONNECT.contains(&d.layerId) => (None, d.msFwpDirection, d.isLoopback != 0),
            _ => return None,
        },
        _ => return None,
    };
    let h = &e.header;
    let need = FWPM_NET_EVENT_FLAG_REMOTE_ADDR_SET | FWPM_NET_EVENT_FLAG_APP_ID_SET | FWPM_NET_EVENT_FLAG_IP_VERSION_SET;
    if h.flags & need != need {
        return None;
    }
    let address = match h.ipVersion {
        FWP_IP_VERSION_V4 => IpAddr::from(h.Anonymous2.remoteAddrV4.to_be_bytes()),
        _ => IpAddr::from(h.Anonymous2.remoteAddrV6.byteArray16),
    };
    Some(Event {
        time: (h.timeStamp.dwHighDateTime as u64) << 32 | h.timeStamp.dwLowDateTime as u64,
        program: blob(&h.appId),
        address,
        port: if h.flags & FWPM_NET_EVENT_FLAG_REMOTE_PORT_SET != 0 { h.remotePort } else { 0 },
        // Windows gives 0x3900 (in) and 0x3901 (out) here, older ones FWP_DIRECTION (out 0, in 1)
        inbound: direction == 0x3900 || direction == FWP_DIRECTION_INBOUND as u32,
        loopback,
        refused_by,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layer_ends_with_the_refusal() {
        let g = Group { programs: ["a".into()].into(), allow: ["192.0.2.1".parse().unwrap()].into(), names: ["2001:db8::53".parse().unwrap()].into() };
        let p = plan(&g);
        let of = |l: GUID| p.iter().filter(|x| x.0.data1 == l.data1).map(|x| x.2).collect::<Vec<_>>();
        assert_eq!(of(FWPM_LAYER_ALE_AUTH_CONNECT_V4), [Kind::Loopback, Kind::Allowed, Kind::Rest]);
        assert_eq!(of(FWPM_LAYER_ALE_AUTH_CONNECT_V6), [Kind::Loopback, Kind::NameServer, Kind::Rest]);
        assert_eq!(of(FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4), [Kind::Loopback, Kind::Rest]);
        assert_eq!(of(FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6), [Kind::Loopback, Kind::Rest]);
    }

    #[test]
    fn a_program_has_windows_name() {
        let me = std::env::current_exe().unwrap();
        let id = app_id(me.to_str().unwrap()).unwrap();
        assert!(id.starts_with("\\device\\") && id.ends_with(&me.file_name().unwrap().to_string_lossy().to_lowercase()), "{id}");
        assert!(app_id(r"C:\No-such-folder\a.exe").is_none());
    }
}
