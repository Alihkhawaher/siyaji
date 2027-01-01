//! "Ask me": Protect, plus a question after a refusal. This file decides when to ask, so that it stays rare. The request was refused
//! before the question, so nothing waits and no answer is always safe.
//!
//! In the user's own file at the service: `"ask": { "1": { "kept": ["c:\\x"], "unanswered": { "c:\\y": 1 }, "quiet-until": 1798774860 } }`.
//! Nothing in it opens a folder.

use crate::log::Line;
use crate::places::{Env, Place};
use crate::rules::{self, inside, Mode, Rules};
use serde_json::{json, Value};
use std::collections::HashMap;

/// Seconds without a new request before everything is asked together.
const CALM: i64 = 10;
/// Seconds between two windows for one app.
const BETWEEN: i64 = 30 * 60;
/// The user clicked or typed in the app at most this many seconds before its request.
const WANTED: i64 = 3;
/// Questions at once in an hour, for one app.
const AT_ONCE: usize = 3;
/// So often closed without an answer: not asked again.
const ENOUGH: u64 = 2;
/// Places in one window.
pub const MOST: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub app: u64,
    pub places: Vec<String>,
}

struct Waiting {
    place: Place,
    paths: Vec<String>,
    wanted: bool,
}

#[derive(Default)]
struct One {
    waiting: Vec<Waiting>,
    last_new: i64,
    last_window: Option<i64>,
    at_once: Vec<i64>,
}

#[derive(Default)]
pub struct Asker {
    /// lines up to this one are old
    seen: Option<u64>,
    apps: HashMap<u64, One>,
}

/// What a person can answer: personal files, folders on other drives, folders we don't know. Never a whole drive.
fn askable(env: &Env, path: &str, app: &str) -> Option<Place> {
    let p = env.place(path, app);
    match p.group {
        2 if env.too_wide(&p.path) => env.first_folder(&p, path),
        2 | 4 if !env.too_wide(&p.path) => Some(p),
        _ => None,
    }
}

/// Places that need no question: the rules answer them, or the user did.
fn answered(a: &Value, mine: &Value, env: &Env) -> Vec<String> {
    let own = &mine["ask"][rules::id(a).to_string()];
    let kept = own["kept"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from));
    let enough = own["unanswered"].as_object().into_iter().flatten().filter(|(_, n)| n.as_u64() >= Some(ENOUGH)).map(|(p, _)| p.clone());
    rules::folders(a).into_iter().map(|x| x.0).chain(rules::never(a)).chain(rules::closed(a)).map(|p| env.full(&p)).chain(kept).chain(enough).collect()
}

impl Asker {
    /// `input`: the app in front and when the user last clicked or typed. `may`: no other question is open and Windows isn't quiet.
    #[allow(clippy::too_many_arguments)]
    pub fn look(&mut self, lines: &[Line], env: &Env, r: &Rules, mine: &Value, input: Option<(u64, i64)>, now: i64, may: bool) -> Option<Question> {
        let top = lines.last().map_or(0, |l| l.n);
        let seen = self.seen.replace(top)?;
        self.apps.retain(|id, _| r.app(*id).is_some_and(|a| rules::mode(a) == Mode::Ask));
        for a in r.apps().iter().filter(|a| rules::mode(a) == Mode::Ask) {
            let id = rules::id(a);
            let one = self.apps.entry(id).or_default();
            if mine["ask"][id.to_string()]["quiet-until"].as_i64() > Some(now) {
                one.waiting.clear();
                continue;
            }
            for l in lines.iter().rev().take_while(|l| l.n > seen).filter(|l| l.app == id && l.refused && !l.net && !l.command && !l.run && !l.fact) {
                let Some(place) = askable(env, &l.target, &l.name) else { continue };
                one.last_new = one.last_new.max(l.time);
                let wanted = input.is_some_and(|(app, t)| app == id && (l.time - t).abs() <= WANTED);
                match one.waiting.iter_mut().find(|w| w.place.path.eq_ignore_ascii_case(&place.path)) {
                    Some(w) => {
                        w.wanted |= wanted;
                        if w.paths.len() < 200 {
                            w.paths.push(l.target.clone());
                        }
                    }
                    None => one.waiting.push(Waiting { place, paths: vec![l.target.clone()], wanted }),
                }
            }
            let done = answered(a, mine, env);
            one.waiting.retain_mut(|w| {
                w.paths.retain(|p| !done.iter().any(|d| inside(p, d)));
                !w.paths.is_empty()
            });
        }
        if !may {
            return None;
        }
        let mut ids: Vec<u64> = self.apps.keys().copied().collect();
        ids.sort();
        ids.into_iter().find_map(|id| self.apps.get_mut(&id)?.ask(id, env, now))
    }
}

impl One {
    fn ask(&mut self, app: u64, env: &Env, now: i64) -> Option<Question> {
        self.at_once.retain(|t| now - t < 3600);
        let at_once = self.at_once.len() < AT_ONCE && self.waiting.iter().any(|w| w.wanted);
        if at_once {
            self.at_once.push(now);
        } else if !self.waiting.is_empty() && now - self.last_new >= CALM && self.last_window.is_none_or(|t| now - t >= BETWEEN) {
            self.last_window = Some(now);
        } else {
            return None;
        }
        let (now_, later): (Vec<Waiting>, Vec<Waiting>) = std::mem::take(&mut self.waiting).into_iter().partition(|w| !at_once || w.wanted);
        self.waiting = later;
        let mut places: Vec<String> = now_.iter().map(|w| if w.place.group == 4 { env.narrow(&w.place.path, &w.paths) } else { w.place.path.clone() }).collect();
        places.truncate(MOST);
        Some(Question { app, places })
    }
}

fn own(mine: &Value, app: u64, change: impl FnOnce(&mut Value)) -> Value {
    let mut m = if mine.is_object() { mine.clone() } else { json!({}) };
    for key in ["ask", &app.to_string()] {
        // the second one lies in the first
        let at = if key == "ask" { &mut m } else { &mut m["ask"] };
        if !at[key].is_object() {
            at[key] = json!({});
        }
    }
    change(&mut m["ask"][app.to_string()]);
    m
}

/// The user said "Keep closed": never asked again for these and what is inside them.
pub fn keep(mine: &Value, app: u64, places: &[String]) -> Value {
    own(mine, app, |o| {
        let mut list: Vec<Value> = o["kept"].as_array().cloned().unwrap_or_default();
        for p in places.iter().map(|p| json!(p.to_lowercase())) {
            list.retain(|x| *x != p);
            list.push(p);
        }
        // the service takes at most 64 KB for each user
        let extra = list.len().saturating_sub(100);
        o["kept"] = list.split_off(extra).into();
    })
}

/// The window was closed without an answer.
pub fn not_answered(mine: &Value, app: u64, places: &[String]) -> Value {
    own(mine, app, |o| {
        if !o["unanswered"].is_object() || o["unanswered"].as_object().is_some_and(|x| x.len() > 100) {
            o["unanswered"] = json!({});
        }
        for p in places {
            let n = &mut o["unanswered"][p.to_lowercase()];
            *n = json!(n.as_u64().unwrap_or(0) + 1);
        }
    })
}

pub fn quiet(mine: &Value, app: u64, until: i64) -> Value {
    own(mine, app, |o| o["quiet-until"] = json!(until))
}

#[cfg(test)]
mod tests {
    use super::*;

    const U: &str = "C:\\Users\\sam";
    struct Try {
        asker: Asker,
        lines: Vec<Line>,
        rules: Rules,
        mine: Value,
    }

    impl Try {
        fn new() -> Try {
            let mut rules = Rules::default();
            let id = rules.add("Claude", "C:\\Claude", &["%APPDATA%\\Claude".into()], &["%USERPROFILE%\\.ssh".into()], 0);
            rules::set_mode(rules.app_mut(id).unwrap(), Mode::Ask);
            let mut t = Try { asker: Asker::default(), lines: vec![], rules, mine: json!({}) };
            t.line(1, "C:\\old");
            assert_eq!(t.look(2, None), None, "the old log is not asked about");
            t
        }
        fn line(&mut self, time: i64, path: &str) {
            self.lines.push(Line { n: self.lines.len() as u64 + 1, time, app: 1, name: "Claude".into(), net: false, command: false, run: false, fact: false, what: "read".into(), target: path.into(),
                address: String::new(), leads_to: None, refused: true, times: 1 });
        }
        fn look(&mut self, now: i64, input: Option<i64>) -> Option<Vec<String>> {
            self.asker.look(&self.lines, &Env::demo(), &self.rules, &self.mine, input.map(|t| (1, t)), now, true).map(|q| q.places)
        }
    }

    #[test]
    fn many_files_are_one_question_when_it_is_calm() {
        let mut t = Try::new();
        for i in 0..40 {
            t.line(100 + i / 10, &format!("{U}\\Documents\\{i}.txt"));
        }
        t.line(104, "C:\\Work\\site\\a.html");
        t.line(104, "C:\\Work\\site\\css\\b.css");
        assert_eq!(t.look(105, None), None, "still asking");
        assert_eq!(t.look(114, None), Some(vec!["C:\\Work\\site".into(), format!("{U}\\Documents")]));
        assert_eq!(t.look(200, None), None, "asked once");
        t.line(300, &format!("{U}\\Desktop"));
        assert_eq!(t.look(400, None), None, "one window in 30 minutes");
        assert_eq!(t.look(114 + BETWEEN, None), Some(vec![format!("{U}\\Desktop")]));
    }

    #[test]
    fn only_what_a_person_can_answer() {
        let mut t = Try::new();
        for p in [".ssh\\id", ".gitconfig", "AppData\\Roaming\\Slack\\x", "AppData\\Roaming\\Claude\\x", "", "AppData\\Local"] {
            t.line(100, format!("{U}\\{p}").trim_end_matches('\\'));
        }
        t.line(100, "C:\\");
        t.line(100, "D:\\");
        t.line(100, "D:\\notes.txt");
        t.line(100, "C:\\claude.exe");
        assert_eq!(t.look(200, None), None);
        t.line(201, "D:\\Work\\a\\b.txt");
        assert_eq!(t.look(300, None), Some(vec!["D:\\Work\\a".into()]), "a folder of a drive, never the drive");
    }

    #[test]
    fn at_once_after_a_click_but_not_too_often() {
        let mut t = Try::new();
        t.line(90, &format!("{U}\\Music"));
        t.line(100, &format!("{U}\\Documents\\a"));
        assert_eq!(t.look(101, Some(98)), Some(vec![format!("{U}\\Documents")]), "only what was wanted");
        for (i, p) in ["Pictures", "Videos"].iter().enumerate() {
            t.line(200 + i as i64 * 10, &format!("{U}\\{p}\\a"));
            assert!(t.look(200 + i as i64 * 10, Some(200 + i as i64 * 10)).is_some());
        }
        t.line(300, &format!("{U}\\Desktop\\a"));
        assert_eq!(t.look(301, Some(300)), None, "the fourth within the hour waits");
        assert_eq!(t.look(311, Some(300)).map(|p| p.len()), Some(2), "with what was collected");
    }

    #[test]
    fn an_answer_lasts() {
        let docs = format!("{U}\\Documents");
        let mut t = Try::new();
        t.mine = keep(&json!({ "seen": 1 }), 1, &[docs.clone()]);
        assert_eq!(t.mine["seen"], 1);
        t.line(100, &format!("{docs}\\deep\\a.txt"));
        assert_eq!(t.look(200, Some(100)), None);
        // closed without an answer: asked once more, then never
        t.mine = not_answered(&t.mine, 1, &["C:\\Work".into()]);
        t.line(300, "C:\\Work\\");
        assert_eq!(t.look(400, None), Some(vec!["C:\\Work".into()]));
        t.mine = not_answered(&t.mine, 1, &["C:\\Work".into()]);
        t.line(9000, "C:\\Work\\");
        assert_eq!(t.look(9999, None), None);
        t.mine = quiet(&t.mine, 1, 30_000);
        t.line(20_000, &format!("{U}\\Desktop"));
        assert_eq!(t.look(20_100, None), None, "not today");
        t.line(40_000, &format!("{U}\\Desktop"));
        assert!(t.look(40_100, None).is_some());
    }

    #[test]
    fn nothing_in_the_other_modes_or_while_it_may_not() {
        for m in [Mode::Protect, Mode::Monitor, Mode::Off] {
            let mut t = Try::new();
            rules::set_mode(t.rules.app_mut(1).unwrap(), m);
            t.line(100, &format!("{U}\\Documents"));
            assert_eq!(t.look(200, Some(100)), None, "{m:?}");
        }
        let mut t = Try::new();
        t.line(100, &format!("{U}\\Documents"));
        assert_eq!(t.asker.look(&t.lines, &Env::demo(), &t.rules, &t.mine, None, 200, false), None);
        assert!(t.look(201, None).is_some(), "the question waited");
    }
}
