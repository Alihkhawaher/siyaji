//! The facts as the driver recognises them (message 8): registry keys and values, and Windows' tools. What it can't see or refuse: questions to
//! WMI, other programs' memory, direct calls into Windows, and what a web page reads (docs/COLLECTION-THRESHOLD.md).
use super::Points;
use serde_json::Value;

/// A key: opening it, its values, its list.
const KEY: u16 = 1;
/// One value of a key; also the list of all values of that key, because the value would be in it.
const VALUE: u16 = 2;
/// Only the list of a key's keys and values.
const LIST: u16 = 3;
/// A program of this file may not be started.
const START: u16 = 4;
/// Looks like one of the others and isn't: nothing is done.
const NOT: u16 = 5;

const WRITE_DOWN: u16 = 1;
const REFUSE: u16 = 2;

/// How a key may be named inside Windows. * stands for anything, also for \.
fn keys(k: &str) -> Vec<String> {
    let k = k.to_uppercase();
    let full = match k.split_once('\\') {
        Some(("HKLM", rest)) => format!("\\REGISTRY\\MACHINE\\{rest}"),
        Some(("HKCU", rest)) => format!("\\REGISTRY\\USER\\*\\{rest}"),
        _ => return vec![], // not a registry name: points.json has none, see the test
    };
    // the copy for 32-bit programs
    let other = full.strip_prefix("\\REGISTRY\\MACHINE\\SOFTWARE\\").map(|rest| format!("\\REGISTRY\\MACHINE\\SOFTWARE\\WOW6432NODE\\{rest}"));
    std::iter::once(full).chain(other).collect()
}

/// One rule: app, kind, what to do, length of the key, of the value, the fact's place in the list; then both texts. The same in driver/src/facts.rs.
fn rule(out: &mut Vec<u8>, app: u16, kind: u16, say: u16, fact: usize, key: &str, value: &str) {
    let (k, v): (Vec<u16>, Vec<u16>) = (key.encode_utf16().collect(), value.encode_utf16().collect());
    for x in [app, kind, say, (k.len() * 2) as u16, (v.len() * 2) as u16, fact as u16].iter().chain(&k).chain(&v) {
        out.extend(x.to_le_bytes());
    }
}

impl Points {
    /// One app's facts for the driver: refused, or only written down. `monitor`: nothing is refused.
    pub fn for_driver(&self, app: u16, name: &str, region: &str, consent: &Value, monitor: bool) -> Vec<u8> {
        let mut out = vec![];
        for n in &self.never {
            for k in keys(n.split(" > ").next().unwrap_or(n)) {
                rule(&mut out, app, NOT, WRITE_DOWN, 0, &k, "");
            }
        }
        let name = name.to_lowercase();
        for (i, p) in self.list.iter().enumerate().filter(|(_, p)| !p.except.iter().any(|e| name.contains(e.as_str()))) {
            let refused = self.answer(region, consent, i).refused();
            if !p.counts() && !refused {
                continue; // every app asks for it: nothing to do and nothing to count
            }
            let say = if refused && !monitor { REFUSE } else { WRITE_DOWN };
            for (kind, w) in &p.want {
                let w = w.to_uppercase();
                match (kind.as_str(), w.split_once(" > ")) {
                    ("reg", Some((k, v))) => keys(k).iter().for_each(|k| rule(&mut out, app, VALUE, say, i, k, v)),
                    ("reg", None) => keys(&w).iter().for_each(|k| rule(&mut out, app, KEY, say, i, k, "")),
                    ("reg-list", _) => keys(&w).iter().for_each(|k| rule(&mut out, app, LIST, say, i, k, "")),
                    ("start", _) => rule(&mut out, app, START, say, i, &w, ""),
                    _ => {}
                }
            }
        }
        out
    }

    /// Facts that are files of Windows, which every app may read: refused through the app's "never" list. The others lie outside the app's
    /// folders and are closed already.
    pub fn closed_files(&self, region: &str, consent: &Value) -> Vec<String> {
        let hosts = self.list.iter().position(|p| p.id == "hosts-file").filter(|i| self.answer(region, consent, *i).refused());
        hosts.map(|_| format!("{}\\System32\\drivers\\etc\\hosts", std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()))).into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// kind, say, fact, key, value
    fn read(b: &[u8]) -> Vec<(u16, u16, usize, String, String)> {
        let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let (mut at, mut out) = (0, vec![]);
        while at < w.len() {
            let (k, v) = (w[at + 3] as usize / 2, w[at + 4] as usize / 2);
            assert_eq!(w[at], 7);
            let t = |from: usize, n: usize| String::from_utf16_lossy(&w[from..from + n]);
            out.push((w[at + 1], w[at + 2], w[at + 5] as usize, t(at + 6, k), t(at + 6 + k, v)));
            at += 6 + k + v;
        }
        out
    }

    #[test]
    fn the_region_and_the_consent_reach_the_driver() {
        let p = Points::new();
        let find = |region: &str, consent: Value, monitor: bool, value: &str| -> Vec<u16> {
            read(&p.for_driver(7, "X", region, &consent, monitor)).iter().filter(|r| r.4 == value).map(|r| r.1).collect()
        };
        assert_eq!(find("EU", json!({}), false, "MACHINEGUID"), [REFUSE, REFUSE]); // and the copy for 32-bit programs
        assert_eq!(find("Saudi Arabia", json!({}), false, "MACHINEGUID"), [WRITE_DOWN, WRITE_DOWN]);
        assert_eq!(find("EU", json!({"id": true}), false, "MACHINEGUID"), [WRITE_DOWN, WRITE_DOWN]);
        assert_eq!(find("Saudi Arabia", json!({"machine-guid": false}), false, "MACHINEGUID"), [REFUSE, REFUSE]);
        assert_eq!(find("EU", json!({}), true, "MACHINEGUID"), [WRITE_DOWN, WRITE_DOWN], "monitor mode");
    }

    #[test]
    fn the_names_are_windows_own() {
        let p = Points::new();
        let r = read(&p.for_driver(7, "X", "EU", &json!({}), false));
        let has = |kind: u16, key: &str| r.iter().any(|x| x.0 == kind && x.3 == key);
        assert!(has(KEY, "\\REGISTRY\\MACHINE\\SYSTEM\\*\\ENUM\\SCSI*"));
        assert!(has(LIST, "\\REGISTRY\\MACHINE\\SOFTWARE\\WOW6432NODE\\MICROSOFT\\WINDOWS\\CURRENTVERSION\\UNINSTALL") && has(LIST, "\\REGISTRY\\USER\\*\\SOFTWARE\\MICROSOFT\\WINDOWS\\CURRENTVERSION\\UNINSTALL"));
        assert!(has(START, "*\\SYSTEMINFO.EXE"));
        assert!(has(NOT, "\\REGISTRY\\MACHINE\\SYSTEM\\*\\SERVICES\\*\\PERFORMANCE"));
        // a fixed beginning: the driver rules such a name out by one character
        assert!(r.iter().all(|x| x.0 == START || x.3.starts_with("\\REGISTRY\\MACHINE\\") || x.3.starts_with("\\REGISTRY\\USER\\*\\")), "a name that Windows doesn't know");
        assert!(r.iter().all(|x| x.0 == VALUE || x.4.is_empty()));
        // nothing that every app asks for, unless the user says no
        let (graphics, lists) = (p.list.iter().position(|x| x.id == "graphics").unwrap(), |c: Value| read(&p.for_driver(7, "X", "EU", &c, false)));
        assert!(!r.iter().any(|x| x.2 == graphics && x.0 != NOT) && lists(json!({"graphics": false})).iter().any(|x| x.2 == graphics && x.1 == REFUSE));
    }

    #[test]
    fn the_hosts_file_follows_the_region() {
        let p = Points::new();
        assert_eq!(p.closed_files("EU", &json!({})).len(), 1);
        assert!(p.closed_files("California", &json!({})).is_empty() && p.closed_files("EU", &json!({"network": true})).is_empty());
    }
}
