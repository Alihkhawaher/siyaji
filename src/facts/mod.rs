//! Telling facts about this PC and its user: which ones are there (points.json), may this app have one (consent.rs), how does the driver
//! recognise a question (driver.rs), and which did an app ask for in its whole life. Each fact counts once per app.
pub mod consent;
pub mod driver;
pub use consent::Answer;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::Path;

const LIST: &str = include_str!("points.json");

pub struct Point {
    pub id: String,
    pub group: String,
    pub name: String,
    pub arabic: String,
    pub check: bool, // the device check of December 2026 asked for it
    pub common: bool, // Windows' own libraries ask for it in nearly every app
    direct: bool, // also told through a call that can't be refused
    want: Vec<(String, String)>, // kind, pattern in small letters
    not: Vec<String>,
    except: Vec<String>,
}

pub struct Points {
    pub list: Vec<Point>,
    pub groups: Vec<(String, String)>,
    pub groups_arabic: Vec<String>, // in the same order
    countries: Vec<(String, String)>,
    pub law: Vec<(String, Vec<String>)>, // country, a rating for each group
    pub levels: (u64, u64),
    never: Vec<String>,
    known: HashMap<(String, String), Option<usize>>, // what was looked for before
}

/// `*` stands for anything; both in small letters.
pub fn fits(pattern: &str, s: &str) -> bool {
    let (p, t) = (pattern.as_bytes(), s.as_bytes());
    let (mut i, mut j, mut star) = (0, 0, None);
    while j < t.len() {
        if i < p.len() && p[i] == b'*' {
            star = Some((i, j));
            i += 1;
        } else if i < p.len() && p[i] == t[j] {
            (i, j) = (i + 1, j + 1);
        } else if let Some((a, b)) = star {
            star = Some((a, b + 1));
            (i, j) = (a + 1, b + 1);
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == b'*')
}

impl Point {
    /// Can Siyaji refuse it? "partly": not every way of asking. "no": none.
    pub fn refusable(&self) -> &'static str {
        let has = |k: &str| self.want.iter().any(|w| w.0 == k);
        match (has("reg") || has("reg-list") || has("start") || has("file"), self.direct || has("wmi")) {
            (false, _) => "no",
            (true, true) => "partly",
            (true, false) => "yes",
        }
    }

    pub fn counts(&self) -> bool {
        self.group != "basic" && !self.common
    }
}

impl Default for Points {
    fn default() -> Self {
        Self::new()
    }
}

impl Points {
    pub fn new() -> Points {
        let v: Value = serde_json::from_str(LIST).expect("points.json");
        let texts = |v: &Value| -> Vec<String> { v.as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(|x| x.replace('/', "\\").to_lowercase()).collect()).unwrap_or_default() };
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let list = v["points"].as_array().expect("points").iter().map(|p| Point {
            id: text(&p["id"]), group: text(&p["group"]), name: text(&p["name"]), arabic: text(&p["ar"]), check: p["check"] == true, common: p["common"] == true, direct: p["direct"] == true,
            want: texts(&p["match"]).iter().map(|m| m.split_once(':').map(|(k, w)| (k.to_string(), w.to_string())).expect("kind:pattern")).collect(),
            not: texts(&p["not"]), except: texts(&p["except"]),
        }).collect();
        let groups = ["basic", "id", "print", "security", "account", "network", "programs", "personal"].iter().map(|g| (g.to_string(), text(&v["groups"][*g]))).collect();
        let groups: Vec<(String, String)> = groups;
        let groups_arabic = groups.iter().map(|g| text(&v["groups-ar"][&g.0])).collect();
        let countries = v["countries"].as_object().expect("countries").iter().filter(|c| c.0 != "about").map(|(r, c)| (r.clone(), text(c))).collect();
        let law = v["law"].as_object().expect("law").iter().filter(|l| l.0 != "about").map(|(c, r)| (c.clone(), text(r).split(' ').map(String::from).collect())).collect();
        let level = |k: &str| v["levels"][k].as_u64().expect("levels");
        Points { list, groups, groups_arabic, countries, law, never: texts(&v["never"]).iter().filter_map(|n| n.split_once(':').map(|x| x.1.to_string())).collect(), levels: (level("noticeable"), level("fingerprint")), known: HashMap::new() }
    }

    /// Which point is this, as FenceSense writes it down: kind and what.
    pub fn find(&mut self, app: &str, kind: &str, what: &str) -> Option<usize> {
        let key = (kind.to_string(), what.to_lowercase());
        let found = match self.known.get(&key) {
            Some(f) => *f,
            None => {
                let f = self.look(&key.0, &key.1);
                if self.known.len() > 100_000 {
                    self.known.clear();
                }
                self.known.insert(key, f);
                f
            }
        };
        let app = app.to_lowercase();
        found.filter(|i| !self.list[*i].except.iter().any(|e| app.contains(e.as_str())))
    }

    fn look(&self, kind: &str, what: &str) -> Option<usize> {
        let mut what = what.to_string();
        if kind == "file" {
            // the user's own folder is ~: only what lies directly there is meant, not a folder of the same name in a project
            if let Some((_, rest)) = what.strip_prefix("c:\\users\\").and_then(|r| r.split_once('\\')) {
                what = format!("~\\{rest}");
            }
            what.truncate(what.trim_end_matches('\\').len()); // a folder itself, not something in it
        }
        let what = what.as_str();
        let short = match kind {
            "reg-open" | "reg-read" | "reg-list" => "reg",
            "starts" => "start",
            "opens-program" => "program",
            k => k,
        };
        if short == "reg" && self.never.iter().any(|n| fits(n, what)) {
            return None;
        }
        // a value's pattern has " > "; a key that is only opened must not count as its values
        self.list.iter().position(|p| p.want.iter().any(|(k, w)| (k == short || k == kind) && (fits(w, what) || kind == "reg-read" && !w.contains(" > ") && what.split_once(" > ").is_some_and(|(key, _)| fits(w, key)))) && !p.not.iter().any(|n| fits(n, what)))
    }

    /// Adds one sighting to the app's life: {"Codex": {"bios": {"first":..,"last":..,"times":..,"own":true,"by":".."}}}
    pub fn add(&self, life: &mut Map<String, Value>, app: &str, i: usize, time: &str, program: &str, own: bool, times: u32) {
        let a = life.entry(app).or_insert(json!({}));
        let p = &mut a[&self.list[i].id];
        if p.is_null() {
            *p = json!({"first": time, "last": time, "times": 0, "own": own, "by": program});
        }
        if own && p["own"] == false {
            (p["own"], p["by"]) = (json!(true), json!(program));
        }
        p["times"] = json!(p["times"].as_u64().unwrap_or(0) + times as u64);
        if p["last"].as_str().is_none_or(|l| l < time) {
            p["last"] = json!(time);
        }
    }

    /// How many counted facts are in an app's life?
    pub fn count(&self, seen: &Value) -> u64 {
        self.list.iter().filter(|p| p.counts() && !seen[&p.id].is_null()).count() as u64
    }

    pub fn level(&self, n: u64) -> &'static str {
        if n >= self.levels.1 { "device-check" } else if n >= self.levels.0 { "noticeable" } else { "ordinary" }
    }

    pub fn report(&self, life: &Map<String, Value>, only: Option<&str>) -> String {
        let mut out = String::new();
        let all = self.list.iter().filter(|p| p.counts()).count();
        let check = self.list.iter().filter(|p| p.counts() && p.check).count();
        for (app, seen) in life.iter().filter(|(a, _)| only.is_none_or(|o| a.eq_ignore_ascii_case(o))) {
            let has = |p: &&Point, own: bool| seen[&p.id]["own"] == own;
            let count = |own| self.list.iter().filter(|p| p.counts()).filter(|p| has(p, own)).count();
            let like = self.list.iter().filter(|p| p.counts() && p.check).filter(|p| has(p, true)).count();
            out += &format!("{app}: {} of {all} telling facts asked for by the app itself, {} more by programs it started. Of the {check} that the device check of December 2026 asked for: {like}\n", count(true), count(false));
            let all_own = self.count(seen);
            out += &format!("  Level: {} ({all_own} counted; noticeable from {}, like a device check from {})\n", self.level(all_own), self.levels.0, self.levels.1);
            if all_own > 0 {
                out += "  Asking is not collecting. If it sends them to its maker, by our reading of the law:\n";
            }
            for (country, ratings) in &self.law {
                let n = |want: &str| self.list.iter().filter(|p| p.counts() && !seen[&p.id].is_null() && self.groups.iter().position(|g| g.0 == p.group).is_some_and(|i| ratings[i] == want)).count();
                if all_own > 0 {
                    out += &format!("  {country:<13} must be told: {:>2}   needs your consent: {:>2}   not acceptable: {:>2}\n", n("tell"), n("ask"), n("no"));
                }
            }
            for (g, title) in &self.groups {
                let l: Vec<_> = self.list.iter().filter(|p| p.group == *g && !seen[&p.id].is_null()).collect();
                if !l.is_empty() {
                    out += &format!("  {title}\n");
                }
                for p in l {
                    let s = &seen[&p.id];
                    let t = |k: &str| s[k].as_str().unwrap_or("").to_string();
                    out += &format!("    {:<58} {:>6}x  {}  {}{}\n", p.name, s["times"], t("first"), t("by"), if p.common { " (so does nearly every app: not counted)" } else if s["own"] == true { "" } else { " (started by it)" });
                }
            }
        }
        out
    }
}

/// The file with the apps' lives; an unreadable one is kept aside, never overwritten.
pub fn load(file: &Path) -> Map<String, Value> {
    match std::fs::read_to_string(file) {
        Err(_) => Map::new(),
        Ok(t) => serde_json::from_str(&t).unwrap_or_else(|_| {
            let _ = std::fs::rename(file, file.with_extension("unreadable"));
            Map::new()
        }),
    }
}

pub fn save(file: &Path, life: &Map<String, Value>) -> std::io::Result<()> {
    let new = file.with_extension("new");
    std::fs::write(&new, serde_json::to_string_pretty(life).unwrap_or_default())?;
    std::fs::rename(new, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_stand_for_anything() {
        for (p, s, ok) in [("a*c", "abbc", true), ("a*c", "abbd", false), ("*b*", "abc", true), ("abc", "abcd", false), ("abc*", "abc", true), ("*a*b", "xaab", true), ("", "", true), ("", "a", false)] {
            assert_eq!(fits(p, s), ok, "{p} {s}");
        }
    }

    #[test]
    fn every_point_can_be_used() {
        let p = Points::new();
        let mut ids: Vec<_> = p.list.iter().map(|x| &x.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), p.list.len(), "a name is there twice");
        for x in &p.list {
            assert!(p.law.len() == 8 && p.law.iter().all(|l| l.1.len() == p.groups.len() && l.1.iter().all(|r| ["ok", "tell", "ask", "no"].contains(&r.as_str()))));
            assert!(p.groups.iter().any(|g| g.0 == x.group && !g.1.is_empty()), "{}", x.id);
            assert!(!x.name.is_empty() && !x.arabic.is_empty() && !x.want.is_empty());
            assert!(x.want.iter().all(|w| ["reg", "reg-list", "wmi", "file", "start", "program"].contains(&w.0.as_str())), "{}", x.id);
        }
    }

    #[test]
    fn known_lookups_are_the_right_points() {
        let mut p = Points::new();
        for (app, kind, what, want) in [
            ("X", "reg-read", "HKLM\\SOFTWARE\\Microsoft\\Cryptography > MachineGuid", Some("machine-guid")),
            ("X", "reg-open", "HKLM\\SOFTWARE\\Microsoft\\Cryptography", None),
            ("X", "reg-open", "HKLM\\SYSTEM\\CurrentControlSet\\Services\\VBoxGuest", Some("virtual-machine")),
            ("X", "reg-read", "HKLM\\HARDWARE\\DESCRIPTION\\System\\BIOS > SystemManufacturer", Some("bios")),
            ("X", "reg-open", "HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts", None),
            ("X", "reg-list", "HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts", Some("fonts")),
            ("X", "wmi", "Start IWbemServices::ExecQuery - root\\cimv2 : SELECT SerialNumber FROM Win32_BIOS", Some("bios")),
            ("X", "starts", "C:\\Windows\\System32\\systeminfo.exe", Some("system-report")),
            ("X", "opens-program", "chrome.exe to read its memory (0x410)", Some("other-programs-memory")),
            ("X", "opens-program", "chrome.exe (0x1000)", None),
            ("Codex", "file", "C:\\Users\\a\\.claude\\projects", Some("other-ai-tools")),
            ("Claude", "file", "C:\\Users\\a\\.claude\\projects", None),
            ("X", "file", "C:\\Users\\a\\Documents\\contract.txt", Some("documents")),
            ("X", "file", "C:\\Users\\a\\.ssh", Some("keys")),
            ("X", "file", "C:\\Users\\a\\.aws\\credentials", Some("keys")),
            ("X", "file", "C:\\Users\\a\\Projects\\shop\\.aws", None),
            ("X", "reg-read", "HKLM\\SOFTWARE\\Microsoft\\Windows Defender > PassiveMode", None),
            // Windows' virus check asks for these in every PowerShell. Refused, it lets everything through (tests/vm/virus_check.ps1)
            ("X", "reg-open", "HKLM\\SOFTWARE\\Microsoft\\Windows Defender\\Real-Time Protection", None),
            ("X", "reg-read", "HKLM\\SOFTWARE\\Microsoft\\Windows Defender\\Real-Time Protection > DisableRealtimeMonitoring", None),
            ("X", "reg-read", "HKLM\\SOFTWARE\\Microsoft\\Windows Defender\\Features > TamperProtection", Some("antivirus")),
            ("X", "file", "C:\\Users\\a\\Documents", None),
            ("X", "file", "C:\\Users\\a\\Documents\\", None),
            ("X", "file", "C:\\Users\\a\\Documents\\desktop.ini\\", None),
            ("X", "file", "C:\\Users\\a\\Documents\\desktop.ini", None),
            ("X", "reg-read", "HKLM\\SOFTWARE\\Something > Else", None),
            ("X", "reg-open", "HKLM\\SYSTEM\\CurrentControlSet\\Services\\WinDefend\\Performance", None),
            ("X", "reg-open", "HKLM\\SYSTEM\\CurrentControlSet\\Services\\WinDefend", Some("antivirus")),
        ] {
            assert_eq!(p.find(app, kind, what).map(|i| p.list[i].id.clone()).as_deref(), want, "{kind} {what}");
        }
    }

    #[test]
    fn a_life_counts_each_point_once() {
        let p = Points::new();
        let (mut life, bios) = (Map::new(), p.list.iter().position(|x| x.id == "bios").unwrap());
        p.add(&mut life, "A", bios, "2027-01-02", "git.exe", false, 1);
        p.add(&mut life, "A", bios, "2027-01-03", "a.exe", true, 1);
        p.add(&mut life, "A", 0, "2027-01-03", "a.exe", true, 1); // a basic fact: shown, not counted
        assert_eq!((life["A"]["bios"]["times"].as_u64(), life["A"]["bios"]["first"].as_str(), life["A"]["bios"]["by"].as_str()), (Some(2), Some("2027-01-02"), Some("a.exe")));
        let r = p.report(&life, None);
        assert!(r.contains("Level: ordinary (1 counted") && r.contains("EU            must be told:  0   needs your consent:  1"), "{r}");
        assert_eq!((p.level(3), p.level(4), p.level(14), p.level(15)), ("ordinary", "noticeable", "noticeable", "device-check"));
        assert!(r.starts_with("A: 1 of ") && r.contains(", 0 more by programs it started"), "{r}");
    }
}
