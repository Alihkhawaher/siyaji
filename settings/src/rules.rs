//! rules.json as the window changes it. It stays JSON inside: keys that this program doesn't know are kept.

use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Protect,
    Monitor,
    /// Protect, and questions about folders that the user may want to open
    Ask,
    Off,
}

/// The answer for one place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    KeepClosed,
    Read,
    Change,
    Never,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Rules(pub Value);

impl Default for Rules {
    fn default() -> Self {
        Rules(json!({ "version": 1, "apps": [] }))
    }
}

/// Is `path` this folder, or inside it?
pub fn inside(path: &str, folder: &str) -> bool {
    let (p, f) = (path.to_lowercase(), folder.trim_end_matches('\\').to_lowercase());
    p == f || p.strip_prefix(&f).is_some_and(|r| r.starts_with('\\'))
}

fn paths(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str().or(x["path"].as_str())).map(String::from).collect()
}

impl Rules {
    pub fn apps(&self) -> &[Value] {
        self.0["apps"].as_array().map_or(&[], |a| a)
    }

    pub fn app(&self, id: u64) -> Option<&Value> {
        self.apps().iter().find(|a| a["id"].as_u64() == Some(id))
    }

    pub fn app_mut(&mut self, id: u64) -> Option<&mut Value> {
        self.0["apps"].as_array_mut()?.iter_mut().find(|a| a["id"].as_u64() == Some(id))
    }

    /// Adds an app, protected at once, with these folders to read and change. It gives it a number that no other app had: `next-id` remembers the numbers of removed apps, and the log those
    /// of apps that were removed before there was a `next-id`.
    pub fn add(&mut self, name: &str, program: &str, folders: &[String], never: &[String], used: u64) -> u64 {
        // `last-id` is the service's own count: it refuses a number that another app had before
        let last = self.0["last-id"].as_u64().unwrap_or(0);
        let top = self.apps().iter().filter_map(|a| a["id"].as_u64()).max().unwrap_or(0).max(used).max(last);
        let id = self.0["next-id"].as_u64().unwrap_or(1).max(top + 1);
        let app = json!({ "id": id, "name": name, "program": program, "enabled": true, "monitor": false, "notify": false,
            "folders": folders.iter().map(|p| json!({ "path": p, "write": true })).collect::<Vec<_>>(), "never": never, "network": { "mode": "open", "allow": [] } });
        if !self.0["apps"].is_array() {
            self.0["apps"] = json!([]);
        }
        self.0["apps"].as_array_mut().unwrap().push(app);
        self.0["next-id"] = json!(id + 1);
        id
    }

    pub fn remove(&mut self, id: u64) {
        if let Some(a) = self.0["apps"].as_array_mut() {
            a.retain(|x| x["id"].as_u64() != Some(id));
        }
    }

    /// Whose rules count for facts about this PC. Empty: the region Windows is set to.
    pub fn region(&self) -> &str {
        self.0["region"].as_str().unwrap_or("")
    }

    /// Empty: as Windows again. The service keeps a key that is left out, so that is written as null.
    pub fn set_region(&mut self, name: &str) {
        self.0["region"] = if name.is_empty() { Value::Null } else { json!(name) };
    }

    /// How many single things differ from `old`, for "3 changes not saved".
    pub fn changes(&self, old: &Rules) -> usize {
        let mut n = (self.region() != old.region()) as usize;
        n += old.apps().iter().filter(|a| self.app(a["id"].as_u64().unwrap_or(0)).is_none()).count();
        for a in self.apps() {
            let Some(b) = old.app(a["id"].as_u64().unwrap_or(0)) else {
                n += 1;
                continue;
            };
            n += ["name", "program", "notify"].iter().filter(|k| a[**k] != b[**k]).count();
            n += (mode(a) != mode(b)) as usize + (net_mode(a) != net_mode(b)) as usize;
            let (fa, fb) = (folders(a), folders(b));
            n += fa.iter().filter(|x| !fb.contains(x)).count() + fb.iter().filter(|x| !fa.iter().any(|y| y.0 == x.0)).count();
            n += consents(a).iter().filter(|(k, v)| consent(b, k) != Some(*v)).count() + consents(b).iter().filter(|(k, _)| consent(a, k).is_none()).count();
            for (x, y) in [(never(a), never(b)), (closed(a), closed(b)), (addresses(a), addresses(b))] {
                n += x.iter().filter(|p| !y.contains(p)).count() + y.iter().filter(|p| !x.contains(p)).count();
            }
        }
        n
    }
}

pub fn id(a: &Value) -> u64 {
    a["id"].as_u64().unwrap_or(0)
}

pub fn name(a: &Value) -> &str {
    a["name"].as_str().unwrap_or("?")
}

pub fn program(a: &Value) -> &str {
    a["program"].as_str().unwrap_or("")
}

pub fn mode(a: &Value) -> Mode {
    match (a["enabled"] != false, a["monitor"] == true) {
        (false, _) => Mode::Off,
        (_, true) => Mode::Monitor,
        _ if a["ask"] == true => Mode::Ask,
        _ => Mode::Protect,
    }
}

pub fn set_mode(a: &mut Value, m: Mode) {
    a["enabled"] = json!(m != Mode::Off);
    a["monitor"] = json!(m == Mode::Monitor);
    // while it monitors or is off, it remembers what to go back to
    if m == Mode::Ask || m == Mode::Protect {
        a["ask"] = json!(m == Mode::Ask);
    }
}

pub fn notify(a: &Value) -> bool {
    a["notify"] == true
}

/// (path, may change)
pub fn folders(a: &Value) -> Vec<(String, bool)> {
    a["folders"].as_array().into_iter().flatten().filter_map(|f| Some((f["path"].as_str()?.to_string(), f["write"] == true))).collect()
}

pub fn never(a: &Value) -> Vec<String> {
    paths(&a["never"])
}

/// Places that the user answered with "Keep closed": not asked again.
pub fn closed(a: &Value) -> Vec<String> {
    paths(&a["closed"])
}

pub fn net_mode(a: &Value) -> &str {
    a["network"]["mode"].as_str().unwrap_or("open")
}

pub fn set_net_mode(a: &mut Value, mode: &str) {
    if !a["network"].is_object() {
        a["network"] = json!({ "allow": [] });
    }
    a["network"]["mode"] = json!(mode);
}

pub fn addresses(a: &Value) -> Vec<String> {
    paths(&a["network"]["allow"])
}

pub fn set_addresses(a: &mut Value, list: &[String]) {
    if !a["network"].is_object() {
        a["network"] = json!({ "mode": "open" });
    }
    a["network"]["allow"] = json!(list);
}

fn consents(a: &Value) -> Vec<(String, bool)> {
    a["consent"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_bool()?))).collect()
}

/// The user's word for a fact or a group of facts: yes, no, or none.
pub fn consent(a: &Value, key: &str) -> Option<bool> {
    a["consent"][key].as_bool()
}

/// None takes the answer back. The object stays, also when it is empty: what is left out the service keeps.
pub fn set_consent(a: &mut Value, key: &str, word: Option<bool>) {
    if !a["consent"].is_object() {
        a["consent"] = json!({});
    }
    match word {
        Some(w) => a["consent"][key] = json!(w),
        None => {
            a["consent"].as_object_mut().unwrap().shift_remove(key);
        }
    }
}

/// Takes a place out of every list, then puts it into the one that fits the answer. Paths as in the file, with `%...%`.
pub fn answer(a: &mut Value, path: &str, what: Answer) {
    let same = |x: &Value| x.as_str().or(x["path"].as_str()).is_some_and(|p| p.eq_ignore_ascii_case(path));
    for list in ["folders", "never", "closed"] {
        if let Some(l) = a[list].as_array_mut() {
            l.retain(|x| !same(x));
        }
    }
    let (list, entry) = match what {
        Answer::KeepClosed => ("closed", json!(path)),
        Answer::Never => ("never", json!(path)),
        Answer::Read | Answer::Change => ("folders", json!({ "path": path, "write": what == Answer::Change })),
    };
    if !a[list].is_array() {
        a[list] = json!([]);
    }
    a[list].as_array_mut().unwrap().push(entry);
}

/// Takes a place out of every list: it is closed because nothing opens it, and it will be asked about again.
pub fn forget(a: &mut Value, path: &str) {
    answer(a, path, Answer::KeepClosed);
    a["closed"].as_array_mut().unwrap().pop();
}

/// A name that can stand in the address list: `api.example.com` or `*.example.com`.
pub fn good_address(s: &str) -> bool {
    let s = s.strip_prefix("*.").unwrap_or(s);
    s.len() <= 253 && s.contains('.') && s.split('.').all(|p| !p.is_empty() && p.len() <= 63 && !p.starts_with('-') && !p.ends_with('-')
        && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_app_gets_a_number_that_the_service_accepts() {
        // an app was removed, and the log that remembered its number is gone
        let mut r = Rules(json!({ "version": 1, "apps": [], "last-id": 4, "revision": 2 }));
        assert_eq!(r.add("New", "C:\\New", &[], &[], 0), 5);
        assert_eq!(r.add("Newer", "C:\\Newer", &[], &[], 0), 6);
    }

    #[test]
    fn inside_stops_at_folder_names() {
        assert!(inside("C:\\Users\\Sam\\Documents\\a.txt", "c:\\users\\sam\\documents"));
        assert!(inside("C:\\x", "C:\\x\\"));
        assert!(inside("C:\\x", "C:\\"));
        assert!(!inside("C:\\Users\\sam\\Documents2", "C:\\Users\\sam\\Documents"));
    }

    #[test]
    fn unknown_keys_stay() {
        let mut r = Rules(json!({ "version": 1, "future": 7, "apps": [{ "id": 3, "name": "A", "program": "C:\\A", "odd": [1] }] }));
        answer(r.app_mut(3).unwrap(), "%USERPROFILE%\\x", Answer::Read);
        set_mode(r.app_mut(3).unwrap(), Mode::Monitor);
        assert_eq!(r.0["future"], 7);
        assert_eq!(r.app(3).unwrap()["odd"], json!([1]));
    }

    #[test]
    fn consent_is_given_and_taken_back() {
        let old = Rules(json!({ "version": 1, "region": "EU", "apps": [{ "id": 1, "name": "A", "program": "C:\\A", "odd": 5, "consent": { "later": "x", "bios": true } }, { "id": 2, "name": "B", "program": "C:\\B" }] }));
        let mut r = old.clone();
        let a = r.app_mut(1).unwrap();
        set_consent(a, "id", Some(true));
        set_consent(a, "bios", Some(false));
        assert_eq!((consent(a, "id"), consent(a, "bios"), consent(a, "disks"), consent(a, "later")), (Some(true), Some(false), None, None));
        assert_eq!(r.changes(&old), 2);
        let a = r.app_mut(1).unwrap();
        set_consent(a, "id", None);
        set_consent(a, "bios", None);
        assert_eq!((&a["consent"], &a["odd"]), (&json!({ "later": "x" }), &json!(5)), "what we don't know stays");
        assert_eq!(r.changes(&old), 1);
        let b = r.app_mut(2).unwrap();
        set_consent(b, "id", None);
        assert_eq!(b["consent"], json!({}), "sent empty, else the service would keep the old one");
        r.set_region("UK");
        assert_eq!((r.region(), r.changes(&old)), ("UK", 2));
        r.set_region("");
        assert_eq!((r.region(), &r.0["region"]), ("", &Value::Null));
        assert!(r.0.as_object().unwrap().contains_key("region"), "left out would be kept");
    }

    #[test]
    fn a_number_is_never_used_again() {
        let mut r = Rules::default();
        let a = r.add("A", "C:\\A", &[], &[], 0);
        r.remove(a);
        assert_eq!(r.add("B", "C:\\B", &[], &[], 0), a + 1);
        assert_eq!(r.add("C", "C:\\C", &[], &[], 40), 41);
    }

    #[test]
    fn an_answer_moves_a_place() {
        let mut r = Rules::default();
        let id = r.add("A", "C:\\A", &[], &["C:\\k".into()], 0);
        let old = r.clone();
        let a = r.app_mut(id).unwrap();
        answer(a, "c:\\K", Answer::Change);
        assert!(never(a).is_empty());
        assert_eq!(folders(a), [("c:\\K".to_string(), true)]);
        answer(a, "C:\\k", Answer::Never);
        assert!(folders(a).is_empty());
        assert_eq!(r.changes(&old), 0);
        answer(r.app_mut(id).unwrap(), "C:\\z", Answer::Read);
        set_mode(r.app_mut(id).unwrap(), Mode::Off);
        assert_eq!(r.changes(&old), 2);
        forget(r.app_mut(id).unwrap(), "C:\\z");
        assert_eq!(r.changes(&old), 1);
    }

    #[test]
    fn addresses_are_names() {
        for ok in ["api.example.com", "*.example.com", "a-b.co"] {
            assert!(good_address(ok), "{ok}");
        }
        for bad in ["https://a.com", "a.com/x", "localhost", "", "*", "a..b", "*.*.com", "a b.com"] {
            assert!(!good_address(bad), "{bad}");
        }
    }
}
