//! Telling facts about this PC, as the service tells them ("facts" in docs/DESIGN.md): which ones there are, what each app asked for,
//! and the user's consent. The names come with the service's answer: no fact is named in this program.
//!
//! In the user's own file at the service: `"facts": { "1": { "hosts-file": "told", "disks": "kept" } }`. told: the user saw that it was
//! refused. kept: the user said "Keep refused". Nothing in it allows a fact.

use crate::log::Row;
use crate::rules::{self, Mode, Rules};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// Files, keys and browser data: a yes for these is always asked about once more.
const PERSONAL: &str = "personal";
/// Seconds without a new refusal before everything is told together.
const CALM: i64 = 10;
/// Seconds between two notifications for one app.
const BETWEEN: i64 = 60 * 60;

/// The region's rules for a group.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rating {
    Ok,
    Tell,
    Ask,
    No,
}

/// What an app gets when it asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Allowed,
    Told,
    NoConsent,
    NotAcceptable,
    SaidNo,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusable {
    Yes,
    /// also asked in ways that nobody can refuse
    Partly,
    No,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Ordinary,
    Noticeable,
    DeviceCheck,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Group {
    pub id: String,
    name: String,
    arabic: String,
    pub rating: Rating,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Fact {
    pub id: String,
    pub group: String,
    name: String,
    arabic: String,
    /// false: nearly every app asks for it
    pub counts: bool,
    pub refusable: Refusable,
}

/// How an app asked for one fact.
#[derive(Clone, PartialEq, Debug)]
pub struct Asked {
    pub times: u64,
    /// seconds since 1970; None: the service didn't say
    pub first: Option<i64>,
    pub refused: u64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct OfApp {
    pub id: u64,
    pub count: u64,
    pub level: Level,
    verdicts: HashMap<String, Verdict>,
    asked: HashMap<String, Asked>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Facts {
    pub region: String,
    /// the user chose the region; else it comes from Windows
    pub chosen: bool,
    /// by Windows' setting; empty: not in the list
    pub suggested: String,
    pub regions: Vec<String>,
    /// "loaded", or why nothing is refused
    pub state: String,
    pub levels: (u64, u64),
    pub groups: Vec<Group>,
    pub facts: Vec<Fact>,
    pub apps: Vec<OfApp>,
}

fn in_language<'a>(name: &'a str, arabic: &'a str) -> &'a str {
    if crate::text::rtl() && !arabic.is_empty() { arabic } else { name }
}

impl Group {
    pub fn name(&self) -> &str {
        in_language(&self.name, &self.arabic)
    }
}

impl Fact {
    pub fn name(&self) -> &str {
        in_language(&self.name, &self.arabic)
    }
}

impl Verdict {
    fn parse(v: &Value) -> Option<Verdict> {
        Some(match v.as_str()? {
            "allowed" => Verdict::Allowed,
            "told" => Verdict::Told,
            "no-consent" => Verdict::NoConsent,
            "not-acceptable" => Verdict::NotAcceptable,
            "said-no" => Verdict::SaidNo,
            _ => return None,
        })
    }

    pub fn refused(self) -> bool {
        !matches!(self, Verdict::Allowed | Verdict::Told)
    }
}

impl OfApp {
    pub fn asked(&self, fact: &str) -> Option<&Asked> {
        self.asked.get(fact)
    }
}

impl Facts {
    /// None: that is no answer to "facts".
    pub fn parse(v: &Value) -> Option<Facts> {
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        let groups = v["groups"].as_array()?.iter().map(|g| Group {
            id: s(&g["id"]), name: s(&g["name"]), arabic: s(&g["ar"]),
            // what isn't known is never the mildest
            rating: match g["rating"].as_str() {
                Some("ok") => Rating::Ok,
                Some("tell") => Rating::Tell,
                Some("ask") => Rating::Ask,
                _ => Rating::No,
            },
        }).collect();
        let facts = v["facts"].as_array()?.iter().map(|f| Fact {
            id: s(&f["id"]), group: s(&f["group"]), name: s(&f["name"]), arabic: s(&f["ar"]), counts: f["counts"] != false,
            refusable: match f["refusable"].as_str() {
                Some("yes") => Refusable::Yes,
                Some("partly") => Refusable::Partly,
                _ => Refusable::No,
            },
        }).collect();
        let time = |v: &Value| chrono::DateTime::parse_from_rfc3339(v.as_str()?).ok().map(|t| t.timestamp());
        let apps = v["apps"].as_array().into_iter().flatten().filter_map(|a| {
            let of: Vec<&Value> = a["facts"].as_array().into_iter().flatten().collect();
            Some(OfApp {
                id: a["id"].as_u64()?,
                count: a["count"].as_u64().unwrap_or(0),
                level: match a["level"].as_str() {
                    Some("device-check") => Level::DeviceCheck,
                    Some("noticeable") => Level::Noticeable,
                    _ => Level::Ordinary,
                },
                verdicts: of.iter().filter_map(|f| Some((s(&f["id"]), Verdict::parse(&f["answer"])?))).collect(),
                asked: of.iter().filter_map(|f| Some((s(&f["id"]), Asked { times: f["times"].as_u64().filter(|n| *n > 0)?, first: time(&f["first"]), refused: f["refused"].as_u64().unwrap_or(0) }))).collect(),
            })
        }).collect();
        Some(Facts {
            region: s(&v["region"]), chosen: v["chosen"] == true, suggested: s(&v["suggested"]), state: s(&v["state"]),
            regions: v["regions"].as_array().into_iter().flatten().filter_map(|r| r.as_str()).map(String::from).collect(),
            levels: (v["levels"][0].as_u64().unwrap_or(4), v["levels"][1].as_u64().unwrap_or(15)), groups, facts, apps,
        })
    }

    pub fn app(&self, id: u64) -> Option<&OfApp> {
        self.apps.iter().find(|a| a.id == id)
    }

    pub fn fact(&self, id: &str) -> Option<&Fact> {
        self.facts.iter().find(|f| f.id == id)
    }

    fn rating(&self, f: &Fact) -> Rating {
        self.groups.iter().find(|g| g.id == f.group).map_or(Rating::No, |g| g.rating)
    }

    /// The region's rules are in the list, not the strictest of all in their place.
    pub fn region_known(&self) -> bool {
        self.regions.iter().any(|r| r.eq_ignore_ascii_case(&self.region))
    }

    /// Saying yes to this fact or group needs a second look.
    pub fn delicate(&self, key: &str) -> bool {
        let group = self.fact(key).map_or(key, |f| f.group.as_str());
        group == PERSONAL || self.groups.iter().any(|g| g.id == group && g.rating == Rating::No)
    }

    /// What this app gets with these rules. `saved`: the rules in force, which the service judged itself.
    pub fn verdict(&self, f: &Fact, app: &Value, saved: Option<&Value>) -> Verdict {
        let word = own_word(app, f);
        if let (Some(s), Some(a)) = (saved, self.app(rules::id(app))) {
            if let Some(v) = a.verdicts.get(&f.id).filter(|_| own_word(s, f) == word) {
                return *v;
            }
        }
        match (word, self.rating(f)) {
            (Some(true), _) => Verdict::Allowed,
            (Some(false), _) => Verdict::SaidNo,
            // Windows' own libraries ask for it in every app; only the facts of a group that isn't simply allowed can be such an exception
            (_, _) if !f.counts && self.facts.iter().any(|x| x.group == f.group && x.counts) => Verdict::Allowed,
            (_, Rating::Ok) => Verdict::Allowed,
            (_, Rating::Tell) => Verdict::Told,
            (_, Rating::Ask) => Verdict::NoConsent,
            (_, Rating::No) => Verdict::NotAcceptable,
        }
    }

    /// Refused facts that wait for the user's answer: none in the rules, and not "Keep refused".
    pub fn unanswered(&self, app: &Value, mine: &Value) -> Vec<&Fact> {
        let id = rules::id(app);
        let Some(a) = self.app(id) else { return vec![] };
        if !matches!(rules::mode(app), Mode::Protect | Mode::Ask) {
            return vec![];
        }
        let refused = |f: &&Fact| a.asked(&f.id).is_some_and(|x| x.refused > 0) && a.verdicts.get(&f.id).is_some_and(|v| matches!(v, Verdict::NoConsent | Verdict::NotAcceptable));
        self.facts.iter().filter(refused).filter(|f| own_word(app, f).is_none() && mark_of(mine, id, &f.id) != Some("kept")).collect()
    }

    /// The rows of the log know only a fact's short name.
    pub fn name_rows(&self, rows: &mut [Row]) {
        for r in rows.iter_mut().filter(|r| r.fact) {
            if let Some(f) = self.fact(&r.place.path) {
                r.place.name = f.name().into();
            }
        }
    }
}

/// The user's own word for a fact: its own, else its group's. What nearly every app needs is refused only by its own name (the service does the same).
fn own_word(app: &Value, f: &Fact) -> Option<bool> {
    let group = rules::consent(app, &f.group).filter(|yes| *yes || f.counts || f.group == "basic");
    rules::consent(app, &f.id).or(group)
}

fn mark_of<'a>(mine: &'a Value, app: u64, fact: &str) -> Option<&'a str> {
    mine["facts"][app.to_string()][fact].as_str()
}

pub fn is_marked(mine: &Value, app: u64, fact: &str) -> bool {
    mark_of(mine, app, fact).is_some()
}

/// Puts "told" or "kept" into the user's own file. "kept" stays when the same fact is only told again.
pub fn mark(mine: &Value, app: u64, facts: &[String], word: &str) -> Value {
    let mut m = if mine.is_object() { mine.clone() } else { json!({}) };
    if !m["facts"].is_object() {
        m["facts"] = json!({});
    }
    let of = &mut m["facts"][app.to_string()];
    if !of.is_object() {
        *of = json!({});
    }
    for f in facts {
        if word == "kept" || of[f].as_str() != Some("kept") {
            of[f] = word.into();
        }
    }
    m
}

/// Decides when to tell that facts were refused: all new ones of an app together, each only once, whatever was told, seen or answered never again.
#[derive(Default)]
pub struct News {
    told: HashSet<(u64, String)>,
    /// for each app: how many are new, and since when it is that many
    waiting: HashMap<u64, (usize, i64)>,
    last: HashMap<u64, i64>,
}

impl News {
    /// App and facts.
    pub fn look(&mut self, facts: &Facts, r: &Rules, mine: &Value, now: i64) -> Vec<(u64, Vec<String>)> {
        let mut out = vec![];
        for a in r.apps() {
            let id = rules::id(a);
            let new: Vec<String> = facts.unanswered(a, mine).iter().map(|f| f.id.clone()).filter(|f| !is_marked(mine, id, f) && !self.told.contains(&(id, f.clone()))).collect();
            if new.is_empty() {
                self.waiting.remove(&id);
                continue;
            }
            let w = self.waiting.entry(id).or_insert((0, now));
            if w.0 != new.len() {
                *w = (new.len(), now);
            }
            if now - w.1 < CALM || self.last.get(&id).is_some_and(|t| now - t < BETWEEN) {
                continue;
            }
            self.last.insert(id, now);
            self.told.extend(new.iter().map(|f| (id, f.clone())));
            out.push((id, new));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::Demo;

    const T: i64 = 1_800_000_000;

    fn of(d: &mut Demo) -> (Facts, Rules) {
        (Facts::parse(&d.answer(&json!({ "do": "facts" }))).unwrap(), Rules(d.rules.clone()))
    }

    fn quiet_demo() -> Demo {
        let mut d = Demo::new(T);
        d.lines.clear();
        d
    }

    #[test]
    fn the_answer_of_the_contract() {
        let (f, r) = of(&mut Demo::new(T));
        assert_eq!((f.region.as_str(), f.chosen, f.suggested.as_str(), f.levels, f.groups.len()), ("Saudi Arabia", false, "Saudi Arabia", (4, 15), 8));
        assert!(f.region_known() && f.facts.len() > 40 && f.regions.len() == 8);
        let a = f.app(1).unwrap();
        assert_eq!(a.verdicts.len(), f.facts.len(), "an answer for every fact");
        assert_eq!(a.level, Level::Noticeable);
        let asked = a.asked("machine-guid").unwrap();
        assert!(asked.times > 0 && asked.first.is_some() && asked.refused == 0);
        assert!(a.asked("printers").is_none());
        // our own reckoning, for what isn't saved yet, comes to the same as the service's
        for app in r.apps() {
            for x in &f.facts {
                assert_eq!(f.verdict(x, app, None), f.verdict(x, app, Some(app)), "{}", x.id);
            }
        }
        assert_eq!(Facts::parse(&json!({ "ok": true })), None);
    }

    #[test]
    fn what_a_change_will_do() {
        let (f, r) = of(&mut Demo::new(T));
        let mut new = r.clone();
        let (a, saved) = (new.app_mut(3).unwrap(), r.app(3));
        let v = |a: &Value, id: &str| f.verdict(f.fact(id).unwrap(), a, saved);
        assert_eq!((v(a, "bios"), v(a, "hosts-file"), v(a, "documents")), (Verdict::Told, Verdict::NoConsent, Verdict::NotAcceptable));
        rules::set_consent(a, "network", Some(true));
        rules::set_consent(a, "hosts-file", Some(false));
        assert_eq!((v(a, "network-cards"), v(a, "hosts-file")), (Verdict::Allowed, Verdict::SaidNo), "one fact counts more than its group");
        rules::set_consent(a, "hosts-file", None);
        assert_eq!(v(a, "hosts-file"), Verdict::Allowed, "as the group again");
        rules::set_consent(a, "network", None);
        assert_eq!(v(a, "hosts-file"), Verdict::NoConsent, "as the region's rules say");
        assert!(f.delicate("personal") && f.delicate("keys") && !f.delicate("network") && !f.delicate("bios"));
    }

    #[test]
    fn one_notification_for_all_that_is_new() {
        let (mut d, mut n, mine) = (quiet_demo(), News::default(), json!({}));
        let mut look = |d: &mut Demo, mine: &Value, now: i64| {
            let (f, r) = of(d);
            n.look(&f, &r, mine, now)
        };
        assert!(look(&mut d, &mine, T).is_empty());
        d.fact(T, 1, "hosts-file", "", true, 1);
        d.fact(T, 1, "machine-guid", "", false, 1);
        assert!(look(&mut d, &mine, T).is_empty(), "perhaps there is more");
        d.fact(T + 5, 1, "installed-programs", "", true, 2);
        assert!(look(&mut d, &mine, T + 9).is_empty(), "there was");
        assert_eq!(look(&mut d, &mine, T + 20), [(1, vec!["hosts-file".to_string(), "installed-programs".into()])], "together, and nothing that was allowed");
        d.fact(T + 30, 1, "hosts-file", "", true, 9);
        assert!(look(&mut d, &mine, T + 9000).is_empty(), "told once");
        d.fact(T + 9001, 1, "connections", "", true, 1);
        look(&mut d, &mine, T + 9001);
        assert_eq!(look(&mut d, &mine, T + 9020), [(1, vec!["connections".to_string()])]);
        d.fact(T + 9100, 1, "known-networks", "", true, 1);
        look(&mut d, &mine, T + 9100);
        assert!(look(&mut d, &mine, T + 9200).is_empty(), "once an hour");
        assert_eq!(look(&mut d, &mine, T + 9020 + BETWEEN).len(), 1);
    }

    #[test]
    fn nothing_that_was_seen_or_answered() {
        let mut d = quiet_demo();
        for f in ["hosts-file", "connections", "known-networks", "installed-programs"] {
            d.fact(T, 1, f, "", true, 1);
        }
        // an app that is only monitored, and one that is switched off
        d.fact(T, 2, "hosts-file", "", false, 1);
        d.fact(T, 3, "hosts-file", "", true, 1);
        let mine = mark(&mark(&json!({ "seen": 1 }), 1, &["hosts-file".into()], "told"), 1, &["connections".into()], "kept");
        assert_eq!(mine["seen"], 1, "other keys stay");
        rules::set_consent(&mut d.rules["apps"][0], "known-networks", Some(false));
        let told = |d: &mut Demo, mine: &Value| {
            // the program started again: it remembers nothing itself
            let (mut n, (f, r)) = (News::default(), of(d));
            n.look(&f, &r, mine, T);
            n.look(&f, &r, mine, T + CALM)
        };
        assert_eq!(told(&mut d, &mine), [(1, vec!["installed-programs".to_string()])]);
        rules::set_consent(&mut d.rules["apps"][0], "programs", Some(true));
        assert!(told(&mut d, &mine).is_empty(), "the group's answer is one too");
        // in the window a fact stands there until it has an answer
        let (f, r) = of(&mut d);
        assert_eq!(f.unanswered(r.app(1).unwrap(), &mine).iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["hosts-file"]);
        assert_eq!(mark(&mine, 1, &["connections".into()], "told"), mine, "an answer isn't forgotten");
    }

    #[test]
    fn names_come_from_the_service() {
        let mut d = quiet_demo();
        d.fact(T, 1, "hosts-file", "C:\\Windows\\System32\\drivers\\etc\\hosts", true, 2);
        d.fact(T + 1, 1, "something-later", "", false, 1);
        let lines: Vec<_> = d.lines.iter().filter_map(crate::log::Line::parse).collect();
        let mut rows = crate::log::rows(&lines, &crate::places::Env::demo(), &HashMap::new());
        of(&mut d).0.name_rows(&mut rows);
        assert_eq!(rows.iter().map(|r| r.place.name.as_str()).collect::<Vec<_>>(), ["something-later", "The hosts file (your own address list)"]);
        crate::text::set_language_here("ar");
        of(&mut d).0.name_rows(&mut rows);
        assert_eq!(rows[1].place.name, "ملف hosts (قائمة العناوين الخاصة بك)");
    }
}
