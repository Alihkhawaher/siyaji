//! Log lines: what the service tells, and how the window shows them: one row for the same app, place and day.

use crate::places::{Env, Place, Worth};
use crate::text::{f, t};
use chrono::{DateTime, Local, TimeZone};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Line {
    pub n: u64,
    /// seconds since 1970
    pub time: i64,
    pub app: u64,
    pub name: String,
    pub net: bool,
    /// something that the `pcbash` command ran
    pub command: bool,
    /// not a request: a run of "Run in sandbox" started or ended
    pub run: bool,
    /// a telling fact about this PC
    pub fact: bool,
    pub what: String,
    /// path, address or command; of a fact its short name
    pub target: String,
    /// of a fact: the key or program through which it was asked for
    pub address: String,
    /// of a connection; 0 if the line has none
    pub port: u16,
    /// a refused file that is a telling fact too: the fact's short name
    pub also_fact: Option<String>,
    pub leads_to: Option<String>,
    pub refused: bool,
    pub times: u64,
}

impl Line {
    pub fn parse(v: &Value) -> Option<Line> {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        // what later versions add is skipped
        let part = v["part"].as_str().filter(|p| ["file", "network", "command", "run", "fact"].contains(p))?;
        let (net, command, run, fact) = (part == "network", part == "command", part == "run", part == "fact");
        let target = if fact { s("fact") } else if command { s("command") } else if !net { s("path") } else if s("host").is_empty() { s("address") } else { s("host") };
        Some(Line {
            n: v["n"].as_u64()?,
            time: DateTime::parse_from_rfc3339(v["time"].as_str()?).ok()?.timestamp(),
            app: v["app"].as_u64().unwrap_or(0),
            name: s("name"),
            net,
            command,
            run,
            fact,
            what: s("what"),
            target,
            address: if fact { s("path") } else { s("address") },
            port: v["port"].as_u64().and_then(|p| p.try_into().ok()).unwrap_or(0),
            also_fact: v["fact"].as_str().filter(|_| !fact).map(String::from),
            leads_to: v["leads-to"].as_str().filter(|x| !x.is_empty()).map(String::from),
            refused: v["refused"] != false,
            times: v["times"].as_u64().unwrap_or(1).max(1),
        })
    }
}

/// One row of the log.
#[derive(Clone, Debug)]
pub struct Row {
    /// the newest line of it
    pub n: u64,
    pub time: i64,
    pub app: u64,
    pub name: String,
    pub net: bool,
    pub run: bool,
    pub fact: bool,
    pub what: String,
    pub place: Place,
    pub refused: bool,
    pub times: u64,
    pub worth: Option<Worth>,
    /// the user marked this app and place as seen, and the app had no update since
    pub seen: bool,
    pub leads_to: Option<String>,
    pub address: String,
    /// the single paths, at most `PATHS`
    pub paths: Vec<String>,
}

const PATHS: usize = 200;

pub fn day(time: i64) -> i64 {
    Local.timestamp_opt(time, 0).single().map_or(time / 86400, |d| d.date_naive().signed_duration_since(chrono::NaiveDate::default()).num_days())
}

/// "today, 03:41"
pub fn when(time: i64, now: i64) -> String {
    let Some(d) = Local.timestamp_opt(time, 0).single() else { return String::new() };
    let clock = d.format("%H:%M").to_string();
    match day(now) - day(time) {
        0 => f("today-at", &[("time", &clock)]),
        1 => f("yesterday-at", &[("time", &clock)]),
        _ => format!("{}, {clock}", d.format("%Y-%m-%d")),
    }
}

/// The rows, newest first. `updated`: for each app when its program file last changed, if known.
pub fn rows<'a>(lines: impl IntoIterator<Item = &'a Line>, env: &Env, updated: &HashMap<u64, i64>) -> Vec<Row> {
    let mut known: HashMap<(u64, &str), Place> = HashMap::new();
    let mut out: Vec<Row> = vec![];
    let mut at: HashMap<(u64, String, i64, bool, bool, &str), usize> = HashMap::new();
    let mut first: HashMap<(u64, String), i64> = HashMap::new();
    let mut before: HashSet<u64> = HashSet::new();
    let mut minute: HashMap<(u64, i64), HashSet<&str>> = HashMap::new();
    for l in lines {
        let place = known.entry((l.app, &l.target)).or_insert_with(|| if l.net || l.command || l.run || l.fact { Place::address(&l.target) } else { env.place(&l.target, &l.name) });
        let key = place.path.to_lowercase();
        if updated.get(&l.app).is_some_and(|u| l.time < *u) {
            before.insert(l.app);
        }
        let start = *first.entry((l.app, key.clone())).or_insert(l.time);
        if !l.net && !l.run && !l.fact && place.group < 5 && env.in_user(&l.target) {
            minute.entry((l.app, l.time / 60)).or_default().insert(l.target.rsplit_once('\\').map_or("", |x| x.0));
        }
        let many = minute.get(&(l.app, l.time / 60)).is_some_and(|s| s.len() >= 50);
        let new = updated.get(&l.app).is_some_and(|u| before.contains(&l.app) && start >= *u && start < u + 7 * 86400);
        let worth = if l.command || l.run || l.fact { None } else { Worth::of(l, place, new, many) };
        let what: &str = &l.what;
        let path = if l.fact { &l.address } else { &l.target };
        match at.get(&(l.app, key.clone(), day(l.time), l.net, l.refused, what)) {
            Some(&i) => {
                let r = &mut out[i];
                (r.n, r.time, r.times) = (l.n, l.time, r.times + l.times);
                r.worth = match (r.worth, worth) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                if r.paths.len() < PATHS && !r.paths.contains(path) {
                    r.paths.push(path.clone());
                }
            }
            None => {
                // each row is for one day, so the same place can stand there again
                at.insert((l.app, key, day(l.time), l.net, l.refused, what), out.len());
                out.push(Row { n: l.n, time: l.time, app: l.app, name: l.name.clone(), net: l.net, run: l.run, fact: l.fact, what: l.what.clone(), place: place.clone(),
                    refused: l.refused, times: l.times, worth, seen: false, leads_to: l.leads_to.clone(), address: l.address.clone(), paths: vec![path.clone()] });
            }
        }
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.n));
    out
}

/// The row that this line went into.
pub fn row_of<'a>(rows: &'a [Row], l: &Line, env: &Env) -> Option<&'a Row> {
    let place = if l.net || l.command || l.run || l.fact { l.target.clone() } else { env.place(&l.target, &l.name).path };
    rows.iter().find(|r| (r.app, r.net, r.refused) == (l.app, l.net, l.refused) && r.what == l.what && r.place.path.eq_ignore_ascii_case(&place) && day(r.time) == day(l.time))
}

/// The user's own file at the service: `"seen": { "1": { "c:\\users\\sam\\.ssh": 1798774860 } }`, and keys for later.
pub fn apply_seen(rows: &mut [Row], mine: &Value, updated: &HashMap<u64, i64>) {
    for r in rows {
        let at = mine["seen"][r.app.to_string()][r.place.path.to_lowercase()].as_i64();
        r.seen = at.is_some_and(|t| updated.get(&r.app).is_none_or(|u| *u <= t));
    }
}

/// The service takes at most 64 KB for each user: the oldest marks go first.
const MARKS: usize = 400;

pub fn mark_seen(mine: &Value, places: &[(u64, String)], now: i64) -> Value {
    let mut m = if mine.is_object() { mine.clone() } else { serde_json::json!({}) };
    for (app, path) in places {
        if !m["seen"].is_object() {
            m["seen"] = serde_json::json!({});
        }
        let of = &mut m["seen"][app.to_string()];
        if !of.is_object() {
            *of = serde_json::json!({});
        }
        of[path.to_lowercase()] = now.into();
    }
    let mut all: Vec<i64> = m["seen"].as_object().into_iter().flatten().flat_map(|(_, a)| a.as_object().into_iter().flatten()).filter_map(|(_, t)| t.as_i64()).collect();
    if all.len() > MARKS {
        all.sort();
        let oldest = all[all.len() - MARKS];
        drop_marks(&mut m, |t| t >= oldest);
    }
    fit(&mut m);
    m
}

fn drop_marks(m: &mut Value, keep: impl Fn(i64) -> bool) {
    for (_, a) in m["seen"].as_object_mut().into_iter().flatten() {
        if let Some(a) = a.as_object_mut() {
            a.retain(|_, t| t.as_i64().is_some_and(&keep));
        }
    }
}

/// Lets go of the oldest marks until the whole file is small enough for the service, also with the user's notes in it. The service takes
/// 64 KB and counts the file as it writes it, with its indents.
pub fn fit(m: &mut Value) {
    while serde_json::to_string_pretty(m).map_or(0, |s| s.len()) > 62_000 {
        let mut all: Vec<i64> = m["seen"].as_object().into_iter().flatten().flat_map(|(_, a)| a.as_object().into_iter().flatten()).filter_map(|(_, t)| t.as_i64()).collect();
        if all.is_empty() {
            return;
        }
        all.sort();
        let limit = all[all.len() / 10];
        drop_marks(m, |t| t > limit);
    }
}

/// "asked to open", in the words of the log.
pub fn did(what: &str) -> &'static str {
    match what {
        "read" => t("did-read"),
        "change" => t("did-change"),
        "move" => t("did-move"),
        "connect" => t("did-connect"),
        "run" => t("did-run"),
        "asked" => t("did-fact"),
        "started" => t("run-started"),
        "ended" => t("run-ended"),
        _ => t("did-unknown"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    All,
    Worth,
    Files,
    Network,
    Facts,
}

pub struct Filter {
    pub tab: Tab,
    pub app: Option<u64>,
    /// 1 = today, 7 = last 7 days, 0 = all
    pub days: i64,
    pub search: String,
}

impl Filter {
    pub fn fits(&self, r: &Row, now: i64) -> bool {
        let s = self.search.trim().to_lowercase();
        (match self.tab {
            Tab::All => true,
            Tab::Worth => r.worth.is_some() && !r.seen,
            Tab::Files => !r.net && !r.run && !r.fact,
            Tab::Network => r.net,
            Tab::Facts => r.fact,
        }) && self.app.is_none_or(|a| a == r.app)
            && (self.days == 0 || day(now) - day(r.time) < self.days)
            && (s.is_empty() || [&r.place.name, &r.place.path, &r.name].iter().any(|x| x.to_lowercase().contains(&s))
                || r.leads_to.as_ref().is_some_and(|x| x.to_lowercase().contains(&s)) || r.paths.iter().any(|x| x.to_lowercase().contains(&s)))
    }
}

/// The text of the file that "Save as a file" writes.
pub fn export(rows: &[&Row]) -> String {
    let mut s = String::from("time\tapp\tasked\tplace\tpath or address\tleads to\trefused\ttimes\r\n");
    for r in rows {
        let time = Local.timestamp_opt(r.time, 0).single().map_or(String::new(), |d| d.format("%Y-%m-%d %H:%M:%S").to_string());
        for p in &r.paths {
            s += &format!("{time}\t{}\t{}\t{}\t{p}\t{}\t{}\t{}\r\n", r.name, r.what, r.place.name, r.leads_to.as_deref().unwrap_or(""), r.refused, r.times);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(n: u64, time: i64, path: &str) -> Line {
        Line { n, time, app: 1, name: "Claude".into(), what: "read".into(), target: path.into(), refused: true, times: 1, ..Default::default() }
    }
    const T: i64 = 1_800_000_000;

    #[test]
    fn a_line_of_the_contract() {
        let v: Value = serde_json::from_str(r#"{"n":123,"time":"2027-01-01T03:41:00Z","app":1,"name":"Claude","pid":4711,"part":"file","what":"read","path":"C:\\Users\\x\\.ssh","refused":true,"times":3}"#).unwrap();
        let l = Line::parse(&v).unwrap();
        assert_eq!((l.n, l.times, l.refused, l.target.as_str(), l.time), (123, 3, true, "C:\\Users\\x\\.ssh", 1798774860));
    }

    #[test]
    fn a_run_is_no_request() {
        let v = |part: &str, what: &str| serde_json::json!({ "n": 5, "time": "2027-01-01T03:41:00Z", "app": 60001, "name": "setup.exe", "part": part, "what": what, "path": "", "refused": false, "times": 1 });
        assert_eq!(Line::parse(&v("something-later", "x")), None);
        let l = ["started", "ended"].map(|w| Line::parse(&v("run", w)).unwrap());
        let r = rows(&l, &Env::demo(), &HashMap::new());
        assert_eq!(r.len(), 2, "started and ended stay apart");
        for (tab, n) in [(Tab::All, 2), (Tab::Files, 0), (Tab::Network, 0), (Tab::Worth, 0)] {
            assert_eq!(r.iter().filter(|x| Filter { tab, app: None, days: 0, search: String::new() }.fits(x, T)).count(), n);
        }
        assert!(crate::places::asked(l.iter(), &Env::demo(), &[]).is_empty());
    }

    #[test]
    fn a_fact_is_one_row_a_day() {
        let v = |n: u64, path: &str, refused: bool| serde_json::json!({ "n": n, "time": "2027-01-01T03:41:00Z", "app": 1, "name": "Claude", "part": "fact", "fact": "bios", "what": "asked", "path": path, "refused": refused, "times": 2 });
        let l: Vec<Line> = [v(1, "HKLM\\A", true), v(2, "HKLM\\B", true), v(3, "HKLM\\A", false)].iter().map(|v| Line::parse(v).unwrap()).collect();
        let r = rows(&l, &Env::demo(), &HashMap::new());
        assert_eq!(r.iter().map(|x| (x.refused, x.times, x.place.path.as_str(), x.paths.len())).collect::<Vec<_>>(), [(false, 2, "bios", 1), (true, 4, "bios", 2)]);
        for (tab, n) in [(Tab::All, 2), (Tab::Facts, 2), (Tab::Files, 0), (Tab::Network, 0), (Tab::Worth, 0)] {
            assert_eq!(r.iter().filter(|x| Filter { tab, app: None, days: 0, search: String::new() }.fits(x, T)).count(), n, "{tab:?}");
        }
        assert!(crate::places::asked(l.iter(), &Env::demo(), &[]).is_empty(), "no folder to open");
        assert!(export(&r.iter().collect::<Vec<_>>()).contains("HKLM\\B"));
    }

    #[test]
    fn same_place_is_one_row() {
        let d = "C:\\Users\\sam\\Documents\\";
        let l = [line(1, T, &format!("{d}a.txt")), line(2, T + 5, "C:\\Users\\sam\\.ssh"), line(3, T + 9, &format!("{d}b\\c.txt"))];
        let r = rows(&l, &Env::demo(), &HashMap::new());
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].n, r[0].times, r[0].paths.len()), (3, 2, 2));
        assert_eq!(r[0].worth, Some(Worth::Personal));
        assert_eq!(r[1].worth, Some(Worth::Keys));
        // an older line leads to its own row, not to the next newer one
        assert_eq!(l.each_ref().map(|l| row_of(&r, l, &Env::demo()).unwrap().n), [3, 2, 3]);
        assert!(row_of(&r, &Line { refused: false, ..l[0].clone() }, &Env::demo()).is_none());
    }

    #[test]
    fn new_since_an_update_needs_an_older_time() {
        let odd = "C:\\Users\\sam\\AppData\\Roaming\\Other\\x";
        let up = HashMap::from([(1, T)]);
        assert_eq!(rows(&[line(1, T + 5, odd)], &Env::demo(), &up)[0].worth, None, "nothing known from before the update");
        let old = "C:\\Users\\sam\\AppData\\Roaming\\Old\\x";
        let r = rows(&[line(1, T - 9, old), line(2, T + 5, odd), line(3, T + 6, old)], &Env::demo(), &up);
        let of = |p: &str| r.iter().find(|x| x.paths[0] == p && x.n > 1).unwrap().worth;
        assert_eq!(of(odd), Some(Worth::New));
        assert_eq!(of(old), None);
    }

    #[test]
    fn many_folders_in_a_minute() {
        let l: Vec<Line> = (0..60).map(|i| line(i + 1, T - T % 60 + i as i64 / 2, &format!("C:\\Users\\sam\\stuff{i}\\a.txt"))).collect();
        assert!(rows(&l, &Env::demo(), &HashMap::new()).iter().any(|r| r.worth == Some(Worth::Many)));
        assert!(rows(&l[..40], &Env::demo(), &HashMap::new()).iter().all(|r| r.worth.is_none()));
    }

    #[test]
    fn seen_until_the_next_update() {
        let l = [line(1, T, "C:\\Users\\sam\\.ssh\\id"), line(2, T, "C:\\Users\\sam\\.gnupg")];
        let mine = mark_seen(&serde_json::json!({ "language": "ar" }), &[(1, "C:\\Users\\sam\\.ssh".into())], T + 5);
        assert_eq!(mine["language"], "ar", "other keys stay");
        let worth = |updated: &HashMap<u64, i64>| {
            let mut r = rows(&l, &Env::demo(), &HashMap::new());
            apply_seen(&mut r, &mine, updated);
            let f = |tab| Filter { tab, app: None, days: 0, search: String::new() };
            (r.iter().filter(|x| f(Tab::Worth).fits(x, T)).count(), r.iter().filter(|x| f(Tab::All).fits(x, T)).count())
        };
        assert_eq!(worth(&HashMap::new()), (1, 2), "still in All");
        assert_eq!(worth(&HashMap::from([(1, T + 9)])), (2, 2), "new again after an update");
        let many: Vec<(u64, String)> = (0..3000).map(|i| (i % 7, format!("C:\\Users\\sam\\AppData\\Roaming\\A rather long name of a program {i}"))).collect();
        let mut m = mine.clone();
        for (i, c) in many.chunks(100).enumerate() {
            m = mark_seen(&m, c, T + 10 + i as i64);
        }
        assert!(m.to_string().len() < 60_000, "{}", m.to_string().len());
    }

    #[test]
    fn filters() {
        let l = [line(1, T, "C:\\Users\\sam\\.ssh\\id"), line(2, T, "C:\\Work\\x")];
        let r = rows(&l, &Env::demo(), &HashMap::new());
        let n = |tab, search: &str, days, now| r.iter().filter(|x| Filter { tab, app: None, days, search: search.into() }.fits(x, now)).count();
        assert_eq!(n(Tab::All, "", 1, T), 2);
        assert_eq!(n(Tab::Worth, "", 1, T), 1);
        assert_eq!(n(Tab::Network, "", 1, T), 0);
        assert_eq!(n(Tab::All, "ID", 0, T), 1);
        assert_eq!(n(Tab::All, "", 1, T + 3 * 86400), 0);
        assert_eq!(n(Tab::All, "", 7, T + 3 * 86400), 2);
    }
}
