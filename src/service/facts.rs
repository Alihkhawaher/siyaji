//! Telling facts about this PC: whose rules count, what each app may know, and what it asked for in its whole life (docs/COLLECTION-THRESHOLD.md).
use super::log;
use super::rules;
use super::win::Res;
use crate::facts::Points;
use crate::filter::Asked;
use crate::protocol::{LogLine, FIRST_RUN_ID};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Added to an app's number in Gate::fence: a command that runs outside the fence for this app. Only its facts count.
pub const ONLY_FACTS: u32 = 0x1_0000;
/// The same app and fact is a new line in the log only after this time; the count goes on.
const AGAIN: Duration = Duration::from_secs(3600);

pub struct Facts {
    points: Points,
    file: PathBuf,
    /// {"1": {"bios": {"first":..,"last":..,"times":..,"refused":..,"own":true,"by":".."}}}, by the app's number
    life: Map<String, Value>,
    changed: bool,
    /// When it was last in the log, and how often it was asked for since
    told: HashMap<(u64, usize, bool), (Option<Instant>, u32)>,
}

/// The region in force, whether the user chose it, and what Windows' setting suggests.
pub struct Region {
    pub name: String,
    pub chosen: bool,
    pub suggested: String,
}

impl Facts {
    pub fn open(dir: &Path) -> Facts {
        let file = dir.join("facts.json");
        Facts { points: Points::new(), life: crate::facts::load(&file), file, changed: false, told: HashMap::new() }
    }

    pub fn region(&self, rules: &Value, country: &str) -> Region {
        let suggested = self.points.region_of(country).to_string();
        match rules["region"].as_str() {
            Some(r) if !r.is_empty() => Region { name: r.into(), chosen: true, suggested },
            _ => Region { name: suggested.clone(), chosen: false, suggested },
        }
    }

    /// For the driver: all apps that are switched on, and single runs, which have given no consent to anything.
    pub fn for_driver(&self, rules: &Value, region: &str, runs: &[(u64, String)]) -> Vec<u8> {
        let mut out = vec![];
        for a in apps(rules) {
            if let Some(id) = a["id"].as_u64().filter(|i| (1..FIRST_RUN_ID).contains(i)) {
                out.extend(self.points.for_driver(id as u16, name(a), region, &a["consent"], a["monitor"] == true));
            }
        }
        for (id, name) in runs {
            out.extend(self.points.for_driver(*id as u16, name, region, &Value::Null, false));
        }
        out
    }

    /// Files of Windows that are such a fact: into the app's "never" list. Not in monitor mode, where nothing of this is refused; and not for an app
    /// with a folder on a network drive, because "never" closes the network too.
    pub fn close_files(&self, rules: &Value, region: &str) -> Value {
        let mut r = rules.clone();
        for a in r["apps"].as_array_mut().into_iter().flatten().filter(|a| a.is_object() && a["monitor"] != true) {
            let files = self.points.closed_files(region, &a["consent"]);
            if files.is_empty() || a["folders"].as_array().into_iter().flatten().any(|f| f["path"].as_str().is_some_and(super::win::on_the_network)) {
                continue;
            }
            let mut never = a["never"].as_array().cloned().unwrap_or_default();
            never.extend(files.into_iter().map(Value::from));
            a["never"] = never.into();
        }
        r
    }

    fn add(&mut self, app: u64, fact: usize, time: &str, by: &str, times: u32, refused: bool) {
        if app == 0 || app >= FIRST_RUN_ID {
            return; // a single run has no life to remember
        }
        let (app, id) = (app.to_string(), self.points.list[fact].id.clone());
        self.points.add(&mut self.life, &app, fact, time, by, true, times);
        if refused {
            let r = &mut self.life[&app][&id]["refused"];
            *r = json!(r.as_u64().unwrap_or(0) + times as u64);
        }
        self.changed = true;
    }

    /// What the driver wrote down: into the lives, and as lines for the log.
    pub fn asked(&mut self, got: &[Asked], name: impl Fn(u64) -> String) -> Vec<LogLine> {
        let mut out: Vec<LogLine> = vec![];
        for l in got {
            let (app, fact, times, refused) = (l.app as u64, l.fact as usize, l.more.saturating_add(1), l.refused());
            let Some(id) = self.points.list.get(fact).map(|p| p.id.clone()) else { continue };
            let time = log::time(l.time / 10_000_000 - 11_644_473_600); // Windows counts from 1601
            let by = super::win::program_of(l.pid).map(|p| p.rsplit('\\').next().unwrap_or("").to_string()).unwrap_or_default();
            self.add(app, fact, &time, &by, times, refused);
            let told = self.told.entry((app, fact, refused)).or_insert((None, 0)); // not "an hour ago": a PC that just started has no such time
            told.1 = told.1.saturating_add(times);
            if told.0.is_some_and(|t| t.elapsed() < AGAIN) {
                continue;
            }
            let mut line = LogLine { time, app, name: name(app), pid: l.pid, part: "fact".into(), what: "asked".into(), path: l.name(), refused, times: told.1, ..Default::default() };
            *told = (Some(Instant::now()), 0);
            line.more.insert("fact".into(), id.into());
            out.push(line);
        }
        out
    }

    /// Refused files can be such a fact too: keys, documents, a browser's data.
    pub fn files(&mut self, lines: &mut [LogLine]) {
        for l in lines.iter_mut().filter(|l| l.part == "file" && l.refused && !l.path.is_empty()) {
            if let Some(i) = self.points.find(&l.name, "file", &l.path) {
                l.more.insert("fact".into(), self.points.list[i].id.clone().into());
                let (app, time, times) = (l.app, l.time.clone(), l.times);
                self.add(app, i, &time, "", times, true);
            }
        }
    }

    /// Forgets apps that are gone: their numbers are never used again.
    pub fn save(&mut self, rules: &Value) -> Res<()> {
        if !std::mem::take(&mut self.changed) {
            return Ok(());
        }
        // rules that couldn't be read say nothing about which apps there are
        if rules["apps"].is_array() {
            let there: Vec<String> = all(rules).filter_map(|a| a["id"].as_u64()).map(|i| i.to_string()).collect();
            self.life.retain(|a, _| there.contains(a));
        }
        rules::save(&self.file, &Value::Object(self.life.clone()))
    }

    /// The answer to {"do":"facts"}.
    pub fn answer(&self, rules: &Value, region: &Region, state: &str) -> Value {
        let (p, none) = (&self.points, Value::Null);
        let groups: Vec<Value> = p.groups.iter().zip(&p.groups_arabic).map(|(g, ar)| json!({"id": g.0, "name": g.1, "ar": ar, "rating": p.word(&region.name, &g.0)})).collect();
        let facts: Vec<Value> = p.list.iter().map(|f| json!({"id": f.id, "group": f.group, "name": f.name, "ar": f.arabic, "counts": f.counts(), "refusable": f.refusable()})).collect();
        let apps: Vec<Value> = all(rules).map(|a| {
            let id = a["id"].as_u64().unwrap_or(0);
            let seen = self.life.get(&id.to_string()).unwrap_or(&none);
            let facts: Vec<Value> = p.list.iter().enumerate().map(|(i, f)| {
                let mut v = json!({"id": f.id, "answer": p.answer(&region.name, &a["consent"], i).word()});
                for k in ["times", "first", "last", "refused"] {
                    if !seen[&f.id][k].is_null() {
                        v[k] = seen[&f.id][k].clone();
                    }
                }
                v
            }).collect();
            let count = p.count(seen);
            json!({"id": id, "count": count, "level": p.level(count), "facts": facts})
        }).collect();
        json!({"ok": true, "region": region.name, "chosen": region.chosen, "suggested": region.suggested, "regions": p.regions(), "state": state, "levels": [p.levels.0, p.levels.1],
            "groups": groups, "facts": facts, "apps": apps})
    }
}

fn all(rules: &Value) -> impl Iterator<Item = &Value> {
    rules["apps"].as_array().into_iter().flatten()
}

fn apps(rules: &Value) -> impl Iterator<Item = &Value> {
    all(rules).filter(|a| a["enabled"] != false)
}

fn name(a: &Value) -> &str {
    a["name"].as_str().or(a["program"].as_str()).unwrap_or("")
}

/// "region" and "consent" in new rules.
pub fn check(rules: &Value) -> Res<()> {
    if !matches!(&rules["region"], Value::Null | Value::String(_)) || rules["region"].as_str().is_some_and(|r| r.len() > 60) {
        return Err("\"region\" must be a name".into());
    }
    for a in all(rules) {
        let ok = match &a["consent"] {
            Value::Null => true,
            Value::Object(c) => c.values().all(|v| v.is_boolean() || v.is_null()),
            _ => false,
        };
        if !ok {
            return Err(format!("{}: \"consent\" has true or false for each fact", name(a)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(app: u16, fact: usize, kind: u16, more: u32) -> Asked {
        Asked { time: 134_432_484_600_000_000, pid: 0, more, app, fact: fact as u16, kind, length: 1, name: [65; 260] }
    }

    fn facts(name: &str) -> (Facts, PathBuf) {
        let d = std::env::temp_dir().join(format!("pcbash-facts-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        (Facts::open(&d), d)
    }

    #[test]
    fn a_life_goes_on_after_a_restart_and_the_log_is_not_flooded() {
        let (mut f, d) = facts("life");
        let bios = f.points.list.iter().position(|p| p.id == "bios").unwrap();
        let rules = json!({"apps": [{"id": 1, "name": "A", "program": "C:\\a\\b"}]});
        let l = f.asked(&[line(1, bios, 1, 4), line(1, bios, 1, 0), line(2, bios, 11, 0), line(60001, bios, 1, 0), line(1, 9999, 1, 0)], |_| "A".into());
        assert_eq!(l.iter().map(|l| (l.app, l.refused, l.times)).collect::<Vec<_>>(), [(1, true, 5), (2, false, 1), (60001, true, 1)]);
        assert_eq!((l[0].part.as_str(), &l[0].more["fact"]), ("fact", &json!("bios")));
        assert!(f.asked(&[line(1, bios, 1, 0)], |_| "A".into()).is_empty(), "the same again");
        f.save(&Value::Null).unwrap();
        assert_eq!(Facts::open(&d).life.len(), 2, "rules that can't be read take nothing away");
        f.changed = true;
        f.save(&rules).unwrap();
        let f = Facts::open(&d);
        assert_eq!((&f.life["1"]["bios"]["times"], &f.life["1"]["bios"]["refused"]), (&json!(7), &json!(7)));
        assert!(f.life.get("2").is_none() && f.life.get("60001").is_none(), "an app that is gone, and a single run");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_answer_has_every_fact_for_every_app() {
        let (mut f, d) = facts("answer");
        let rules = json!({"region": "EU", "apps": [{"id": 1, "name": "A", "program": "C:\\a\\b", "consent": {"id": true, "bios": false}}, {"id": 2, "name": "B", "program": "C:\\a\\c", "enabled": false}]});
        let guid = f.points.list.iter().position(|p| p.id == "machine-guid").unwrap();
        f.asked(&[line(1, guid, 11, 0)], |_| "A".into());
        let r = f.region(&rules, "SA");
        let a = f.answer(&rules, &r, "loaded");
        assert_eq!((&a["region"], &a["chosen"], &a["suggested"], &a["levels"]), (&json!("EU"), &json!(true), &json!("Saudi Arabia"), &json!([4, 15])));
        assert!(a["apps"].as_array().unwrap().iter().all(|x| x["facts"].as_array().unwrap().len() == f.points.list.len()));
        let of = |app: usize, id: &str| a["apps"][app]["facts"].as_array().unwrap().iter().find(|x| x["id"] == id).unwrap().clone();
        assert_eq!((of(0, "machine-guid")["answer"].clone(), of(0, "bios")["answer"].clone(), of(1, "machine-guid")["answer"].clone()), (json!("allowed"), json!("said-no"), json!("no-consent")));
        assert_eq!((&of(0, "machine-guid")["times"], &a["apps"][0]["count"], &a["apps"][0]["level"]), (&json!(1), &json!(1), &json!("ordinary")));
        // not chosen: Windows' setting; a country that isn't in the list: no name, so the strictest
        assert_eq!((f.region(&json!({}), "SA").name.as_str(), f.region(&json!({"region": null}), "JP").name.as_str()), ("Saudi Arabia", ""));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_hosts_file_is_closed_only_where_it_is_refused() {
        let (f, d) = facts("hosts");
        let never = |a: Value, region: &str| f.close_files(&json!({"apps": [a]}), region)["apps"][0]["never"].as_array().map_or(0, |n| n.len());
        assert_eq!(never(json!({"never": ["C:\\x"]}), "EU"), 2);
        assert_eq!((never(json!({}), "California"), never(json!({"monitor": true}), "EU"), never(json!({"consent": {"hosts-file": true}}), "EU")), (0, 0, 0));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_wrong_consent_is_not_saved() {
        for bad in [json!({"region": 5}), json!({"apps": [{"consent": true}]}), json!({"apps": [{"consent": {"bios": "yes"}}]})] {
            assert!(check(&bad).is_err(), "{bad}");
        }
        assert!(check(&json!({"region": null, "apps": [{"consent": {"bios": true, "id": null}}, {}]})).is_ok());
    }
}
