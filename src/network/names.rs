//! The addresses behind the allowed names, and the names behind the addresses for the log.

use crate::filter::wide;
use crate::resolver::{judge, look_up_cached, under, Answer, Verdict};
use crate::filter::Res;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::ptr::{null, null_mut};
use windows_sys::Win32::NetworkManagement::Dns::{DnsFree, DnsFreeFlat, DNS_TYPE_A, DNS_TYPE_AAAA, DNS_TYPE_CNAME};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_FRIENDLY_NAME, GAA_FLAG_SKIP_MULTICAST, GAA_FLAG_SKIP_UNICAST, IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, SOCKADDR_IN, SOCKADDR_IN6};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

/// Big sites give other addresses with every answer, and the app may still use one of the last answer. So an address stays allowed for
/// this many seconds after its answer has run out.
const KEEP: u64 = 3600;

/// Does an entry of the allow list stand for this name? Exact, or `*.example.com`: everything under it, not example.com itself.
pub fn listed(entry: &str, name: &str) -> bool {
    match entry.strip_prefix("*.") {
        Some(d) => name != d && under(name, d),
        None => entry == name,
    }
}

struct Name {
    verdict: Verdict,
    chain: Vec<String>,
    /// Each address, and until when it is allowed.
    addresses: BTreeMap<IpAddr, u64>,
    /// When to ask again.
    next: u64,
}

/// Times are seconds since the start.
#[derive(Default)]
pub struct Names {
    names: BTreeMap<String, Name>,
    /// The name that was last seen with an address, and where it ends.
    hosts: HashMap<IpAddr, (String, Option<String>)>,
}

impl Names {
    pub fn learn(&mut self, name: &str, answer: &Res<Answer>, now: u64) {
        let verdict = judge(name, answer);
        let n = self.names.entry(name.into()).or_insert_with(|| Name { verdict: verdict.clone(), chain: vec![], addresses: BTreeMap::new(), next: 0 });
        match answer {
            Ok(a) => {
                n.chain = a.chain.clone();
                for x in a.addresses.iter().filter(|x| !x.is_unspecified() && !x.is_multicast()) {
                    n.addresses.insert(*x, now + a.ttl as u64 + KEEP);
                    self.hosts.insert(*x, (name.into(), a.chain.last().cloned()));
                }
                n.next = now + a.ttl.clamp(5, 300) as u64;
                n.verdict = verdict;
            }
            Err(_) => {
                n.next = now + 10;
                if n.addresses.is_empty() {
                    n.verdict = verdict; // else what was known stays
                }
            }
        }
    }

    /// Every name that stands in an allow list and has to be asked again.
    pub fn due<'a>(&self, entries: impl Iterator<Item = &'a String>, now: u64) -> BTreeSet<String> {
        entries.filter(|e| !e.starts_with("*.") && self.names.get(*e).is_none_or(|n| n.next <= now)).cloned().collect()
    }

    /// What these entries allow now. A name that leads to a known tracker allows nothing.
    pub fn allowed(&self, entries: &[String], now: u64) -> BTreeSet<IpAddr> {
        let names = self.names.iter().filter(|(n, x)| !matches!(x.verdict, Verdict::Tracker(_)) && entries.iter().any(|e| listed(e, n)));
        names.flat_map(|(_, x)| x.addresses.iter().filter(|a| *a.1 > now).map(|a| *a.0)).collect()
    }

    pub fn checks(&self, entries: &[String]) -> Vec<(String, Vec<String>, Verdict)> {
        self.names.iter().filter(|(n, _)| entries.iter().any(|e| listed(e, n))).map(|(n, x)| (n.clone(), x.chain.clone(), x.verdict.clone())).collect()
    }

    /// The name last seen with this address, and where it ends. With a shared address it can be another name than the app used.
    pub fn host(&self, a: &IpAddr) -> Option<&(String, Option<String>)> {
        self.hosts.get(a)
    }

    /// Reads what Windows has looked up for all programs. `want`: only the names it says yes to.
    pub fn learn_from_windows(&mut self, now: u64, want: impl Fn(&str) -> bool) {
        for name in windows_cache().iter().filter(|n| want(n)) {
            if let Ok(a) = look_up_cached(name) {
                self.learn(name, &Ok(a), now);
            }
        }
    }

    pub fn clean_up(&mut self, now: u64, entries: &[String]) {
        for n in self.names.values_mut() {
            n.addresses.retain(|_, until| *until > now);
        }
        self.names.retain(|n, x| !x.addresses.is_empty() || entries.iter().any(|e| listed(e, n)));
        if self.hosts.len() > 20_000 {
            self.hosts.clear();
        }
    }
}

#[repr(C)]
struct CacheEntry {
    next: *mut CacheEntry,
    name: *mut u16,
    kind: u16,
    length: u16,
    flags: u32,
}

/// The names in Windows' own list of answers (`ipconfig /displaydns`). The function isn't documented; if it is gone, `*.` entries find
/// nothing and the log shows addresses without names. Nothing opens by mistake.
fn windows_cache() -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    unsafe {
        let Some(f) = GetProcAddress(LoadLibraryW(wide("dnsapi.dll").as_ptr()), c"DnsGetCacheDataTable".as_ptr().cast()) else { return names };
        let f: unsafe extern "system" fn(*mut *mut CacheEntry) -> i32 = std::mem::transmute(f);
        let mut e: *mut CacheEntry = null_mut();
        if f(&mut e) == 0 {
            return names;
        }
        while let Some(x) = e.as_ref() {
            if !x.name.is_null() {
                let n = (0..).take_while(|i| *x.name.add(*i) != 0).count();
                if [DNS_TYPE_A, DNS_TYPE_AAAA, DNS_TYPE_CNAME].contains(&x.kind) {
                    names.insert(String::from_utf16_lossy(std::slice::from_raw_parts(x.name, n)).to_ascii_lowercase());
                }
                DnsFree(x.name as *const c_void, DnsFreeFlat);
            }
            let next = x.next;
            DnsFree(e as *const c_void, DnsFreeFlat);
            e = next;
        }
    }
    names
}

/// The name servers this PC uses.
pub fn servers() -> BTreeSet<IpAddr> {
    let mut out = BTreeSet::new();
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_UNICAST | GAA_FLAG_SKIP_FRIENDLY_NAME;
    let mut b = vec![0u64; 8192];
    let mut n = (b.len() * 8) as u32;
    unsafe {
        let mut e = GetAdaptersAddresses(0, flags, null(), b.as_mut_ptr().cast(), &mut n);
        if e == 111 {
            b = vec![0; n as usize / 8 + 1024];
            n = (b.len() * 8) as u32;
            e = GetAdaptersAddresses(0, flags, null(), b.as_mut_ptr().cast(), &mut n);
        }
        if e != 0 {
            return out;
        }
        let mut a = b.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while let Some(x) = a.as_ref() {
            let mut s = x.FirstDnsServerAddress;
            while let Some(y) = s.as_ref() {
                if let Some(k) = y.Address.lpSockaddr.as_ref() {
                    match k.sa_family {
                        AF_INET => out.insert(Ipv4Addr::from((*(k as *const _ as *const SOCKADDR_IN)).sin_addr.S_un.S_addr.to_ne_bytes()).into()),
                        AF_INET6 => out.insert(Ipv6Addr::from((*(k as *const _ as *const SOCKADDR_IN6)).sin6_addr.u.Byte).into()),
                        _ => false,
                    };
                }
                s = y.Next;
            }
            a = x.Next;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(chain: &[&str], addresses: &[&str]) -> Res<Answer> {
        Ok(Answer { chain: chain.iter().map(|s| s.to_string()).collect(), addresses: addresses.iter().map(|a| a.parse().unwrap()).collect(), ttl: 60 })
    }
    fn list(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| s.to_string()).collect()
    }

    /// Needs a network: cargo test -- --ignored. Says only how many names there are, not which.
    #[test]
    #[ignore]
    fn windows_list_has_a_name_that_was_just_looked_up() {
        crate::resolver::look_up("www.example.com").unwrap();
        let all = windows_cache();
        println!("{} names, cached answer: {:?}", all.len(), look_up_cached("www.example.com"));
        assert!(all.contains("www.example.com"));
    }

    #[test]
    fn exact_names_and_stars() {
        assert!(listed("a.example.com", "a.example.com") && !listed("a.example.com", "b.a.example.com") && !listed("example.com", "a.example.com"));
        assert!(listed("*.example.com", "a.b.example.com") && !listed("*.example.com", "example.com") && !listed("*.example.com", "a.badexample.com"));
    }

    #[test]
    fn addresses_of_old_answers_stay_for_a_while() {
        let mut n = Names::default();
        let allow = list(&["a.example.com"]);
        assert_eq!(n.due(allow.iter(), 0).len(), 1);
        n.learn("a.example.com", &answer(&[], &["192.0.2.1", "2001:db8::1"]), 0);
        assert!(n.due(allow.iter(), 59).is_empty());
        assert_eq!(n.due(allow.iter(), 60).len(), 1);
        n.learn("a.example.com", &answer(&[], &["192.0.2.2"]), 60);
        assert_eq!(n.allowed(&allow, 61).len(), 3);
        n.learn("a.example.com", &Err("no network".into()), 120);
        assert_eq!(n.allowed(&allow, 121).len(), 3, "no answer takes nothing away");
        assert_eq!(n.allowed(&allow, 60 + KEEP), ["192.0.2.2".parse().unwrap()].into());
        assert!(n.allowed(&allow, 60 + 60 + KEEP).is_empty());
        assert!(n.allowed(&list(&["b.example.com"]), 61).is_empty());
    }

    #[test]
    fn a_listed_name_that_leads_to_a_tracker_allows_nothing() {
        let mut n = Names::default();
        n.learn("s-cdn.anthropic.com", &answer(&["b-0.hexagon-cdn.com"], &["34.54.194.141"]), 0);
        n.learn("x.anthropic.com", &answer(&["x.cdn.cloudflare.net"], &["192.0.2.9"]), 0);
        let allow = list(&["s-cdn.anthropic.com", "*.anthropic.com"]);
        assert_eq!(n.allowed(&allow, 1), ["192.0.2.9".parse().unwrap()].into());
        assert!(matches!(n.checks(&allow)[..], [(_, _, Verdict::Tracker(_)), (_, _, Verdict::OtherCompany(_))]));
        assert_eq!(n.host(&"34.54.194.141".parse().unwrap()).unwrap().1.as_deref(), Some("b-0.hexagon-cdn.com"));
    }

    #[test]
    fn a_name_switched_off_by_the_hosts_file_allows_nothing() {
        let mut n = Names::default();
        n.learn("a.example.com", &answer(&[], &["0.0.0.0", "::"]), 0);
        assert!(n.allowed(&list(&["a.example.com"]), 1).is_empty());
    }
}
