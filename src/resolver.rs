//! The resolver check: where does a name really lead?
//!
//! `s-cdn.anthropic.com` looks like Anthropic's, but it is only another name (a CNAME) for `b-0.hexagon-cdn.com`. The check follows a name
//! to its end and compares the owners' domains. Another company is not a proof of anything: many honest services run on outside hosts
//! (Cloudflare, Akamai, Amazon). So only names in the small list `TRACKERS`, each with its source, are refused; the rest is for the user.
//!
//! What it can't see:
//! - A name that gives the other company's address directly (an A record, or a name server that hides the step) shows no other name.
//! - Two domains of one company (claude.ai and anthropic.com) count as two owners: "worth a look", not wrong.
//! - Where a domain's owner part begins is decided by the built-in rules below, not by the full Public Suffix List (publicsuffix.org,
//!   about 10,000 entries). A rare suffix that is missing here can make two owners look like one.

use crate::filter::{wide, Res};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::ptr::null_mut;
use windows_sys::Win32::NetworkManagement::Dns::{
    DnsFree, DnsFreeRecordList, DnsQuery_W, DNS_QUERY_NO_WIRE_QUERY, DNS_QUERY_STANDARD, DNS_RECORDW, DNS_TYPE_A, DNS_TYPE_AAAA, DNS_TYPE_CNAME,
};

/// What a name server said about a name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Answer {
    /// The names it goes through, without the first; the last one is where it ends. Empty: it has its own addresses.
    pub chain: Vec<String>,
    pub addresses: Vec<IpAddr>,
    /// For how many seconds the answer holds.
    pub ttl: u32,
}

/// A known tracker. Nothing gets in here without a source that says so.
#[derive(Debug, PartialEq)]
pub struct Tracker {
    pub domain: &'static str,
    pub company: &'static str,
    pub source: &'static str,
}

/// AdGuard's list of trackers that other companies' names lead to ("a list of popular CNAME trackers"); read 2027-01-01, only entries of
/// its category "tracker".
const ADGUARD: &str = "https://raw.githubusercontent.com/AdguardTeam/cname-trackers/master/script/src/cloaked-trackers.json";

pub const TRACKERS: &[Tracker] = &[
    // The saved files show a script of Sift, loaded in Claude Desktop from s-cdn.anthropic.com, a CNAME for b-0.hexagon-cdn.com (looked
    // up at 1.1.1.1 on 2027-01-01). No other source names the owner of hexagon-cdn.com.
    Tracker { domain: "hexagon-cdn.com", company: "Sift (reported)", source: "https://github.com/DavidBellamy/claude-sift-beacon-evidence" },
    Tracker { domain: "2o7.net", company: "Adobe Experience Cloud", source: ADGUARD },
    Tracker { domain: "sc.omtrdc.net", company: "Adobe Experience Cloud", source: ADGUARD },
    Tracker { domain: "data.adobedc.net", company: "Adobe Experience Cloud", source: ADGUARD },
    Tracker { domain: "sc.adobedc.net", company: "Adobe Experience Cloud", source: ADGUARD },
    Tracker { domain: "at-o.net", company: "AT Internet", source: ADGUARD },
    Tracker { domain: "actonservice.com", company: "Act-On", source: ADGUARD },
    Tracker { domain: "actonsoftware.com", company: "Act-On", source: ADGUARD },
    Tracker { domain: "a8.net", company: "A8.net", source: ADGUARD },
    Tracker { domain: "ebis.ne.jp", company: "AD EBiS", source: ADGUARD },
    Tracker { domain: "mr-in.com", company: "ActionIQ", source: ADGUARD },
];

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    SameOwner,
    /// Refused, whatever the allow list says.
    Tracker(&'static Tracker),
    /// "Worth a look": it goes through this other company's domain. The user decides.
    OtherCompany(String),
    NotFound(String),
}

/// A name as it is compared: small letters, no dot at the end. An error if it isn't a name; `*.` in front is for the caller.
pub fn clean(name: &str) -> Res<String> {
    let n = name.trim().trim_end_matches('.').to_ascii_lowercase();
    let good = |l: &str| !l.is_empty() && l.len() < 64 && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if n.len() > 253 || !n.contains('.') || !n.split('.').all(good) || n.parse::<IpAddr>().is_ok() {
        return Err(format!("{name}: not a name like api.example.com (no address, no https://, no path)"));
    }
    Ok(n)
}

/// Is `name` this domain, or under it? "notexample.com" is not under "example.com".
pub fn under(name: &str, domain: &str) -> bool {
    name == domain || name.strip_suffix(domain).is_some_and(|x| x.ends_with('.'))
}

/// Second parts that countries keep for everybody: co.uk, com.sa. Only under a two-letter ending.
const SECOND: &[&str] = &[
    "ac", "co", "com", "ed", "edu", "go", "gob", "gouv", "gov", "gv", "id", "ltd", "me", "mil", "ne", "net", "nom", "or", "org", "plc", "sch", "web",
];
/// Endings under which every customer has a name of its own: a.github.io and b.github.io are two owners. From the private part of the
/// Public Suffix List.
const SHARED: &[&str] = &[
    "github.io", "gitlab.io", "pages.dev", "workers.dev", "web.app", "firebaseapp.com", "netlify.app", "vercel.app", "herokuapp.com",
    "cloudfront.net", "azurewebsites.net", "cloudapp.net", "blob.core.windows.net", "azureedge.net", "s3.amazonaws.com", "fly.dev", "onrender.com",
    "blogspot.com", "appspot.com",
];

/// The part of a name that somebody registered: "a.b.example.co.uk" gives "example.co.uk".
pub fn owner(name: &str) -> String {
    let p: Vec<&str> = name.split('.').collect();
    let shared = SHARED.iter().find(|s| under(name, s)).map(|s| s.split('.').count());
    let ending = shared.unwrap_or(match p[..] {
        [.., second, top] if top.len() == 2 && SECOND.contains(&second) => 2,
        _ => 1,
    });
    p[p.len().saturating_sub(ending + 1)..].join(".")
}

pub fn tracker<'a>(names: impl IntoIterator<Item = &'a String>) -> Option<&'static Tracker> {
    names.into_iter().find_map(|n| TRACKERS.iter().find(|t| under(n, t.domain)))
}

/// Every step counts, not only the last: a tracker can itself run on an honest host.
pub fn judge(name: &str, answer: &Res<Answer>) -> Verdict {
    let name = name.to_ascii_lowercase();
    if let Some(t) = tracker([&name]) {
        return Verdict::Tracker(t);
    }
    match answer {
        Err(e) => Verdict::NotFound(e.clone()),
        Ok(a) => match (tracker(&a.chain), a.chain.iter().rev().find(|c| owner(c) != owner(&name))) {
            (Some(t), _) => Verdict::Tracker(t),
            (None, Some(other)) => Verdict::OtherCompany(owner(other)),
            (None, None) if a.addresses.is_empty() => Verdict::NotFound(format!("{name} has no address")),
            (None, None) => Verdict::SameOwner,
        },
    }
}

/// The steps from `name` to its end, out of the (name, leads to) pairs of an answer, in any order.
fn follow(name: &str, steps: &[(String, String)]) -> Vec<String> {
    let (mut at, mut chain) = (name.to_string(), vec![]);
    while let Some((_, to)) = steps.iter().find(|s| s.0 == at) {
        if *to == name || chain.contains(to) {
            break; // a circle
        }
        chain.push(to.clone());
        at = to.clone();
    }
    chain
}

/// Asks Windows, so it is the same answer the app gets, from the same cache. Waits for the network, for some seconds at worst.
pub fn look_up(name: &str) -> Res<Answer> {
    ask(name, DNS_QUERY_STANDARD)
}

/// Only what Windows already knows; asks nobody.
pub fn look_up_cached(name: &str) -> Res<Answer> {
    ask(name, DNS_QUERY_NO_WIRE_QUERY)
}

fn ask(name: &str, options: u32) -> Res<Answer> {
    let name = clean(name)?;
    let (mut steps, mut addresses, mut ttl, mut error) = (vec![], vec![], u32::MAX, 0);
    for kind in [DNS_TYPE_A, DNS_TYPE_AAAA] {
        let mut first = null_mut();
        let e = unsafe { DnsQuery_W(wide(&name).as_ptr(), kind, options, null_mut(), &mut first, null_mut()) };
        if e != 0 {
            error = e;
            continue;
        }
        let mut r = first as *const DNS_RECORDW;
        while let Some(x) = unsafe { r.as_ref() } {
            let used = unsafe {
                match x.wType {
                    DNS_TYPE_A => Some(IpAddr::from(Ipv4Addr::from(x.Data.A.IpAddress.to_ne_bytes()))),
                    DNS_TYPE_AAAA => Some(IpAddr::from(Ipv6Addr::from(x.Data.AAAA.Ip6Address.IP6Byte))),
                    DNS_TYPE_CNAME => {
                        let step = (text(x.pName), text(x.Data.CNAME.pNameHost));
                        if !steps.contains(&step) {
                            steps.push(step);
                        }
                        ttl = ttl.min(x.dwTtl);
                        None
                    }
                    _ => None,
                }
            };
            if let Some(a) = used.filter(|a| !addresses.contains(a)) {
                addresses.push(a);
                ttl = ttl.min(x.dwTtl);
            }
            r = x.pNext;
        }
        unsafe { DnsFree(first.cast(), DnsFreeRecordList) };
    }
    let chain = follow(&name, &steps);
    if addresses.is_empty() && chain.is_empty() {
        return Err(format!("{name} could not be looked up (Windows error {error})"));
    }
    Ok(Answer { chain, addresses, ttl: if ttl == u32::MAX { 0 } else { ttl } })
}

unsafe fn text(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let n = (0..).take_while(|i| *p.add(*i) != 0).count();
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n)).trim_end_matches('.').to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leads(chain: &[&str]) -> Res<Answer> {
        Ok(Answer { chain: chain.iter().map(|s| s.to_string()).collect(), addresses: vec!["192.0.2.1".parse().unwrap()], ttl: 60 })
    }

    #[test]
    fn the_owners_part_of_a_name() {
        for (name, want) in [
            ("s-cdn.anthropic.com", "anthropic.com"),
            ("anthropic.com", "anthropic.com"),
            ("a.b.example.co.uk", "example.co.uk"),
            ("www.shop.com.sa", "shop.com.sa"),
            ("x.ebis.ne.jp", "ebis.ne.jp"),
            ("a.github.io", "a.github.io"),
            ("www.a.github.io", "a.github.io"),
            ("d1.cloudfront.net", "d1.cloudfront.net"),
            ("co.uk", "co.uk"),
            ("t.co", "t.co"),
            ("me.example.com", "example.com"),
        ] {
            assert_eq!(owner(name), want, "{name}");
        }
    }

    #[test]
    fn a_known_tracker_is_found_with_its_source() {
        let Verdict::Tracker(t) = judge("s-cdn.anthropic.com", &leads(&["b-0.hexagon-cdn.com"])) else { panic!() };
        assert!(t.source.starts_with("https://"));
        assert!(matches!(judge("x.example.com", &leads(&["x.sc.omtrdc.net", "host.akamai.net"])), Verdict::Tracker(_)), "in the middle");
        assert!(matches!(judge("b-0.hexagon-cdn.com", &leads(&[])), Verdict::Tracker(_)), "named directly");
        assert!(matches!(judge("b-0.hexagon-cdn.com", &Err("no network".into())), Verdict::Tracker(_)), "also when it can't be looked up");
    }

    #[test]
    fn every_tracker_has_a_source() {
        for t in TRACKERS {
            assert!(t.source.starts_with("https://") && !t.company.is_empty() && clean(t.domain).as_deref() == Ok(t.domain), "{t:?}");
        }
    }

    #[test]
    fn another_company_is_not_called_a_tracker() {
        assert_eq!(judge("www.example.com", &leads(&["x.cdn.cloudflare.net"])), Verdict::OtherCompany("cloudflare.net".into()));
        assert_eq!(judge("a.one.co.uk", &leads(&["b.two.co.uk"])), Verdict::OtherCompany("two.co.uk".into()));
        assert_eq!(judge("x.example.com", &leads(&["nothexagon-cdn.com"])), Verdict::OtherCompany("nothexagon-cdn.com".into()));
    }

    #[test]
    fn the_same_owner_and_no_answer() {
        assert_eq!(judge("API.example.com", &leads(&["lb.eu.example.com"])), Verdict::SameOwner);
        assert_eq!(judge("a.example.co.uk", &leads(&["b.example.co.uk"])), Verdict::SameOwner);
        assert_eq!(judge("a.example.com", &leads(&[])), Verdict::SameOwner);
        assert!(matches!(judge("a.example.com", &Err("no".into())), Verdict::NotFound(_)));
        assert!(matches!(judge("a.example.com", &Ok(Answer::default())), Verdict::NotFound(_)));
    }

    #[test]
    fn a_chain_is_followed_in_any_order_and_a_circle_ends() {
        let s = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(follow("a.x", &[s("b.x", "c.x"), s("a.x", "b.x")]), ["b.x", "c.x"]);
        assert_eq!(follow("a.x", &[s("a.x", "b.x"), s("b.x", "a.x")]), ["b.x"]);
        assert!(follow("z.x", &[s("a.x", "b.x")]).is_empty());
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean(" API.Example.com. ").unwrap(), "api.example.com");
        for bad in ["", "localhost", "https://example.com", "example.com/x", "1.2.3.4", "a..b", "*.example.com", "a b.com"] {
            assert!(clean(bad).is_err(), "{bad}");
        }
    }
}
