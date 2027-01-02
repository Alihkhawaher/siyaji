//! The addresses behind the allowed names, and the names behind the addresses for the log.

use super::heard::Heard;
use crate::resolver::{judge, under, Answer, Verdict};
use crate::filter::Res;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::ptr::null;
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_FRIENDLY_NAME, GAA_FLAG_SKIP_MULTICAST, GAA_FLAG_SKIP_UNICAST, IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, SOCKADDR_IN, SOCKADDR_IN6};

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
    /// What programs on this PC have looked up, the addresses it is said to have, and until when it is of use. Only hints (`heard`).
    recent: BTreeMap<String, (u64, BTreeSet<IpAddr>)>,
    /// Heard, and needed: to be asked at once.
    ask: BTreeSet<String>,
}

/// How long a name that was heard is kept, in seconds: the log comes a moment after it.
const RECENT: u64 = 300;
/// A program on a list can have any number of names looked up. A star allows at most so many.
const MOST: usize = 2000;

impl Names {
    pub fn learn(&mut self, name: &str, answer: &Res<Answer>, now: u64) {
        let verdict = judge(name, answer);
        self.ask.remove(name);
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

    /// Names that somebody on this PC has just looked up. Those that a star allows are asked for at once: the app connects in the next moment.
    pub fn heard(&mut self, heard: Heard, entries: &[String], now: u64) {
        for (name, addresses) in heard {
            if entries.iter().any(|e| e.starts_with("*.") && listed(e, &name)) && (self.names.len() < MOST || self.names.contains_key(&name)) {
                self.want(&name, now);
            }
            let r = self.recent.entry(name).or_default();
            r.0 = now + RECENT;
            r.1.extend(addresses);
        }
        if self.recent.len() > 3 * MOST {
            self.recent.clear();
        }
    }

    fn want(&mut self, name: &str, now: u64) {
        if self.names.get(name).is_none_or(|n| n.next <= now) {
            self.ask.insert(name.into());
        }
    }

    /// The log has an address without a name. True: a name was heard for it and is asked for now, so it is worth waiting a moment.
    pub fn seek(&mut self, a: &IpAddr, now: u64) -> bool {
        let with: Vec<String> = self.recent.iter().filter(|(_, r)| r.0 > now && r.1.contains(a)).map(|(n, _)| n.clone()).take(4).collect();
        with.iter().for_each(|n| self.want(n, now));
        with.iter().any(|n| self.ask.contains(n))
    }

    /// The names to ask for now. They are out of the list: an answer, or none, is the end of it.
    pub fn to_ask(&mut self) -> BTreeSet<String> {
        let some: BTreeSet<String> = self.ask.iter().take(32).cloned().collect();
        self.ask.retain(|n| !some.contains(n));
        some
    }

    pub fn clean_up(&mut self, now: u64, entries: &[String]) {
        for n in self.names.values_mut() {
            n.addresses.retain(|_, until| *until > now);
        }
        self.recent.retain(|_, r| r.0 > now);
        self.names.retain(|n, x| !x.addresses.is_empty() || entries.iter().any(|e| listed(e, n)));
        if self.hosts.len() > 20_000 {
            self.hosts.clear();
        }
    }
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

    fn heard(x: &[(&str, &str)]) -> Heard {
        x.iter().map(|(n, a)| (n.to_string(), a.split(' ').map(|a| a.parse().unwrap()).collect())).collect()
    }

    #[test]
    fn a_star_allows_a_heard_name_only_after_our_own_question() {
        let (mut n, allow) = (Names::default(), list(&["*.chatgpt.com", "claude.ai"]));
        n.heard(heard(&[("other.example.com", "192.0.2.8"), ("chatgpt.com", "192.0.2.9")]), &allow, 0);
        assert!(n.to_ask().is_empty(), "the star doesn't stand for the name itself");
        // the event says 192.0.2.66, which the name doesn't have: a program could have written that
        n.heard(heard(&[("ws.chatgpt.com", "192.0.2.66 192.0.2.7")]), &allow, 1);
        assert!(n.allowed(&allow, 1).is_empty(), "an event opens nothing");
        assert_eq!(n.to_ask(), ["ws.chatgpt.com".to_string()].into());
        assert!(n.to_ask().is_empty(), "once");
        n.learn("ws.chatgpt.com", &answer(&[], &["192.0.2.7"]), 1);
        assert_eq!(n.allowed(&allow, 2), ["192.0.2.7".parse().unwrap()].into());
        // heard again while the answer holds: nobody is asked
        n.heard(heard(&[("ws.chatgpt.com", "192.0.2.7")]), &allow, 30);
        assert!(n.to_ask().is_empty());
        n.heard(heard(&[("ws.chatgpt.com", "192.0.2.7")]), &allow, 100);
        assert_eq!(n.to_ask().len(), 1);
    }

    #[test]
    fn a_name_stands_in_the_log_only_if_it_is_confirmed() {
        let (mut n, real, false_one) = (Names::default(), "192.0.2.7".parse().unwrap(), "192.0.2.66".parse().unwrap());
        n.heard(heard(&[("good.example.com", "192.0.2.7 192.0.2.66")]), &[], 0);
        assert!(n.seek(&real, 1) && n.seek(&false_one, 1) && !n.seek(&"192.0.2.99".parse().unwrap(), 1));
        assert!(n.host(&real).is_none());
        assert_eq!(n.to_ask().len(), 1);
        n.learn("good.example.com", &answer(&[], &["192.0.2.7"]), 1);
        assert_eq!(n.host(&real).unwrap().0, "good.example.com");
        assert!(n.host(&false_one).is_none() && !n.seek(&false_one, 2), "and nobody waits for it again");
    }

    #[test]
    fn a_heard_name_that_leads_to_a_tracker_stays_closed() {
        let (mut n, allow) = (Names::default(), list(&["*.anthropic.com"]));
        n.heard(heard(&[("s-cdn.anthropic.com", "34.54.194.141")]), &allow, 0);
        assert_eq!(n.to_ask().len(), 1);
        n.learn("s-cdn.anthropic.com", &answer(&["b-0.hexagon-cdn.com"], &["34.54.194.141"]), 0);
        assert!(n.allowed(&allow, 1).is_empty());
    }

    #[test]
    fn a_flood_of_names_ends_somewhere() {
        let (mut n, allow) = (Names::default(), list(&["*.example.com"]));
        for k in 0..8u32 {
            n.heard((0..1000).map(|i| (format!("n{k}-{i}.example.com"), ["192.0.2.7".parse().unwrap()].into())).collect(), &allow, 0);
            loop {
                let some = n.to_ask();
                if some.is_empty() {
                    break;
                }
                some.iter().for_each(|x| n.learn(x, &answer(&[], &["192.0.2.7"]), 0));
            }
        }
        assert!(n.names.len() <= MOST + 1000 && n.recent.len() <= 3 * MOST, "{} {}", n.names.len(), n.recent.len());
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
