//! One app's requests along the time: the same rules as the test report on the site (`tools/timeline.py`), for the user's own log.
//!
//! One event = the same thing asked for again and again without a pause of more than `GAP` seconds. Nothing is left out without being
//! counted (`rest`, `pieces`). What the log doesn't say stands nowhere as a fact: the log has no line for a changed mode, so the stretches
//! of `files` and `net` reach only from one entry that shows the mode to the next.
//!
//! The user's notes are in the user's own file at the service: `"notes": { "1": [[1798774860, "I gave it a task"]] }`.

use crate::log::Line;
use crate::places::{Env, Place};
use crate::rules::{self, inside, Mode};
use chrono::{Local, NaiveDate, NaiveTime, TimeZone};
use serde_json::{json, Value};
use std::collections::HashMap;

/// Seconds without the same request that end an event.
pub const GAP: i64 = 8;
/// No closer than this many seconds on the whole width.
pub const CLOSEST: f64 = 20.0;
/// Events nearer to each other than this, in points, are one mark.
pub const APART: f64 = 46.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Kind {
    /// in a folder that the user opened for the app
    Opened,
    Others,
    Programs,
    Own,
    Browser,
    Keys,
    Personal,
    Net,
    Fact,
}

impl Kind {
    pub const FILES: [Kind; 7] = [Kind::Opened, Kind::Others, Kind::Programs, Kind::Own, Kind::Browser, Kind::Keys, Kind::Personal];

    /// Its name in the report's data and in the names of the texts.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Opened => "opened",
            Kind::Others => "others",
            Kind::Programs => "programs",
            Kind::Own => "own",
            Kind::Browser => "browser",
            Kind::Keys => "keys",
            Kind::Personal => "personal",
            Kind::Net => "net",
            Kind::Fact => "fact",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// seconds since 1970
    pub a: i64,
    pub b: i64,
    pub kind: Kind,
    /// in plain words; of a fact its short name
    pub name: String,
    /// the path, or "" where the name says it all
    pub path: String,
    /// "change", "move", or "" for everything else
    pub did: &'static str,
    pub times: u64,
    pub refused: bool,
    /// its first line in the log
    pub n: u64,
}

/// What the entries show about how Siyaji was set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Set {
    /// nothing refused, all written down that the rules don't allow
    Monitor,
    /// only what was refused is written down
    Closed,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Span {
    pub a: i64,
    pub b: i64,
    pub set: Set,
}

#[derive(Clone, Default, Debug)]
pub struct Timeline {
    pub app: u64,
    pub name: String,
    /// by their start
    pub events: Vec<Event>,
    /// the first and the last line of this app
    pub first: i64,
    pub last: i64,
    /// all requests, and how many of them are not drawn: Windows, programs' folders, folders on the way, commands through pcbash
    pub asked: u64,
    pub rest: u64,
    /// pieces of a command that a program took for a file name
    pub pieces: u64,
    pub files: Vec<Span>,
    pub net: Vec<Span>,
    /// "Run in sandbox": when, and true for started
    pub runs: Vec<(i64, bool)>,
    /// what is not drawn: when, how often, and true for a piece of a command
    left: Vec<(i64, u64, bool)>,
    /// some of it is from before the app was removed and added again
    pub again: bool,
}

impl Timeline {
    /// Only what lies between these times, counted anew. An event that reaches over an edge is in it as a whole.
    pub fn part(&self, from: i64, to: i64) -> Timeline {
        let spans = |l: &[Span]| l.iter().filter(|s| s.b >= from && s.a <= to).map(|s| Span { a: s.a.max(from), b: s.b.min(to), set: s.set }).collect();
        let left: Vec<_> = self.left.iter().filter(|l| (from..=to).contains(&l.0)).copied().collect();
        let events: Vec<Event> = self.events.iter().filter(|e| e.b >= from && e.a <= to).cloned().collect();
        let sum = |piece: bool| left.iter().filter(|l| l.2 == piece).map(|l| l.1).sum::<u64>();
        let (rest, pieces) = (sum(false), sum(true));
        Timeline { app: self.app, name: self.name.clone(), first: from, last: to, asked: events.iter().map(|e| e.times).sum::<u64>() + rest + pieces, rest, pieces, files: spans(&self.files), net: spans(&self.net),
            runs: self.runs.iter().filter(|r| (from..=to).contains(&r.0)).copied().collect(), left, events, again: self.again }
    }
}

/// A piece of a command that Windows tried as a file name: with signs that no file name can have, also in the disguise that Git Bash gives
/// them, or with a second drive in it. Brackets, & and ' are in the names of real files, so they stay.
fn is_piece(path: &str) -> bool {
    let p = path.trim_start_matches(r"\\?\");
    let b = p.as_bytes();
    let again = p.to_ascii_lowercase().match_indices("\\users\\").any(|(i, _)| i > 2 && b[i - 2] == b'\\' && b[i - 1].is_ascii_alphabetic());
    again || p.contains(|c: char| matches!(c, '"' | '?' | '*' | '<' | '>' | '|') || ('\u{F000}'..='\u{F0FF}').contains(&c))
}

enum Fits {
    Row(Kind),
    Rest,
    Piece,
}

struct Sorter<'a> {
    env: &'a Env,
    opened: Vec<String>,
    never: Vec<String>,
    /// readable for every app, without being listed
    windows: Vec<String>,
}

impl Sorter<'_> {
    fn fits(&self, l: &Line, p: &Place) -> Fits {
        let path = &l.target;
        if is_piece(path) {
            return Fits::Piece;
        }
        let in_any = |list: &[String]| list.iter().any(|f| inside(path, f));
        if p.group != 5 && in_any(&self.opened) {
            return Fits::Row(Kind::Opened);
        }
        let low = path.to_lowercase();
        Fits::Row(match p.group {
            1 if low.contains("\\user data") || low.contains("\\mozilla") => Kind::Browser,
            1 => Kind::Keys,
            // another drive or another PC is a place, not a kind of file
            2 if p.path.starts_with(r"\\") || p.path.len() <= 3 => Kind::Others,
            2 => Kind::Personal,
            // ~\.codex for Codex
            3 if p.what == crate::text::t("command-folder-what") => Kind::Own,
            3 => Kind::Programs,
            5 => Kind::Own,
            // a file of Windows that tells something about the PC, like the list of names
            _ if l.also_fact.is_some() => Kind::Fact,
            6 => return Fits::Rest,
            _ if !l.refused && in_any(&self.windows) => return Fits::Rest,
            // ~\.cursor: where tools keep their settings
            _ if self.env.in_user(path) && p.path.rsplit('\\').next().is_some_and(|n| n.starts_with('.')) => Kind::Programs,
            _ => Kind::Others,
        })
    }

    /// Does this refusal show that the app was closed off? Keys and the folders marked "never" are refused also in monitor mode.
    fn shows_closed(&self, l: &Line, p: &Place) -> bool {
        p.group != 1 && !p.path.starts_with(r"\\") && !l.target.is_empty() && !self.never.iter().any(|f| inside(&l.target, f))
    }
}

/// By time, not by the order of the lines: a clock that was set back would lay one stretch over another.
fn spans(mut seen: Vec<(i64, Set)>) -> Vec<Span> {
    seen.sort_by_key(|s| s.0);
    let mut list: Vec<Span> = vec![];
    for (t, set) in seen {
        match list.last_mut() {
            Some(s) if s.set == set => s.b = t,
            _ => list.push(Span { a: t, b: t, set }),
        }
    }
    list
}

/// `before`: numbers that the same app had before it was removed and added again. `rule`: the app as it stands in the rules now, if it still does.
pub fn build<'a>(lines: impl IntoIterator<Item = &'a Line>, app: u64, before: &[u64], env: &Env, rule: Option<&Value>, now: i64) -> Timeline {
    let full = |list: Vec<String>| list.iter().map(|p| env.full(p)).collect::<Vec<_>>();
    let drive = env.user.get(..2).unwrap_or("C:");
    let mut windows: Vec<String> = ["Windows", "Program Files", "Program Files (x86)"].map(|x| format!("{drive}\\{x}")).into();
    windows.extend(rule.map(|r| env.full(rules::program(r))).filter(|p| !p.is_empty()));
    // the rules are those of now, the lines may be older. A whole drive, or all of the user's folder, says nothing about a file: it would put everything into one row
    let wide = |f: &String| f.trim_end_matches('\\').len() <= 2 || rules::inside(&env.user, f);
    let opened = full(rule.map(|r| rules::folders(r).into_iter().map(|x| x.0).collect()).unwrap_or_default()).into_iter().filter(|f| !wide(f)).collect();
    let s = Sorter { env, opened, never: full(rule.map(rules::never).unwrap_or_default()), windows };
    let mut t = Timeline { app, name: rule.map(rules::name).unwrap_or("").into(), first: i64::MAX, ..Default::default() };
    let mut places: HashMap<&str, Place> = HashMap::new();
    let mut open: HashMap<(Kind, String, &str, bool), usize> = HashMap::new();
    let (mut seen_files, mut seen_net) = (vec![], vec![]);
    for l in lines.into_iter().filter(|l| l.app == app || before.contains(&l.app)) {
        t.again |= l.app != app;
        if t.name.is_empty() {
            t.name.clone_from(&l.name);
        }
        (t.first, t.last) = (t.first.min(l.time), t.last.max(l.time));
        if l.run {
            t.runs.push((l.time, l.what == "started"));
            continue;
        }
        t.asked += l.times;
        if l.command {
            t.left.push((l.time, l.times, false));
            t.rest += l.times;
            continue;
        }
        let did = match l.what.as_str() {
            "change" => "change",
            "move" => "move",
            _ => "",
        };
        // what it is, what makes it the same thing, its name and its path
        let (kind, same, name, path) = if l.net {
            seen_net.push((l.time, if l.refused { Set::Closed } else { Set::Monitor }));
            let name = if l.port == 443 || l.port == 0 { l.target.clone() } else { format!("{}:{}", l.target, l.port) };
            (Kind::Net, name.to_lowercase(), name, if l.address == l.target { "" } else { &l.address })
        } else if l.fact {
            (Kind::Fact, l.target.clone(), l.target.clone(), "")
        } else {
            let p = places.entry(&l.target).or_insert_with(|| s.env.place(&l.target, &l.name));
            if !l.refused {
                seen_files.push((l.time, Set::Monitor));
            } else if s.shows_closed(l, p) {
                seen_files.push((l.time, Set::Closed));
            }
            match s.fits(l, p) {
                Fits::Piece => {
                    t.left.push((l.time, l.times, true));
                    t.pieces += l.times;
                    continue;
                }
                Fits::Rest => {
                    t.left.push((l.time, l.times, false));
                    t.rest += l.times;
                    continue;
                }
                Fits::Row(Kind::Fact) => {
                    let f = l.also_fact.clone().unwrap_or_default();
                    (Kind::Fact, f.clone(), f, "")
                }
                // files of the user's own: each by itself. Of a program or a key folder the folder says enough, and the log has the files
                Fits::Row(k @ (Kind::Opened | Kind::Others | Kind::Personal)) => (k, l.target.to_lowercase(), l.target.trim_end_matches('\\').rsplit('\\').next().unwrap_or("").to_string(), l.target.as_str()),
                Fits::Row(k) => (k, p.path.to_lowercase(), p.name.clone(), p.path.as_str()),
            }
        };
        let key = (kind, same, did, l.refused);
        if let Some(e) = open.get(&key).map(|i| &mut t.events[*i]).filter(|e| l.time <= e.b + GAP && l.time >= e.a - GAP) {
            (e.a, e.b, e.times) = (e.a.min(l.time), e.b.max(l.time), e.times + l.times);
            continue;
        }
        open.insert(key, t.events.len());
        t.events.push(Event { a: l.time, b: l.time, kind, name, path: path.into(), did, times: l.times, refused: l.refused, n: l.n });
    }
    (t.files, t.net) = (spans(seen_files), spans(seen_net));
    t.events.sort_by_key(|e| e.a);
    t.runs.sort();
    if t.first == i64::MAX {
        t.first = 0;
    }
    // the last stretch goes on until now if the rules still say the same
    if let Some(r) = rule {
        let files = match rules::mode(r) {
            Mode::Monitor => Some(Set::Monitor),
            Mode::Protect | Mode::Ask => Some(Set::Closed),
            Mode::Off => None,
        };
        let net = match rules::net_mode(r) {
            _ if files.is_none() => None,
            "monitor" => Some(Set::Monitor),
            "allow-list" => files,
            _ => None,
        };
        for (list, set) in [(&mut t.files, files), (&mut t.net, net)] {
            if let Some(s) = list.last_mut().filter(|s| Some(s.set) == set) {
                s.b = s.b.max(now);
            }
        }
    }
    t
}

/// Events that would touch each other in the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub a: i64,
    /// the start of its last event, and the end of the one that went on longest
    pub last: i64,
    pub end: i64,
    pub kind: Kind,
    /// places in `Timeline::events`
    pub list: Vec<u32>,
    pub refused: usize,
}

/// `per`: points for a second. Worked out from the first event on, so moving doesn't change the groups.
pub fn gather(events: &[Event], per: f64) -> Vec<Mark> {
    let mut out: Vec<Mark> = vec![];
    let mut open: [Option<usize>; 9] = [None; 9];
    for (i, e) in events.iter().enumerate() {
        let at = &mut open[e.kind as usize];
        match at.map(|m| &mut out[m]).filter(|m| (e.a - m.a) as f64 * per < APART) {
            Some(m) => {
                m.list.push(i as u32);
                (m.last, m.end, m.refused) = (m.last.max(e.a), m.end.max(e.b), m.refused + e.refused as usize);
            }
            None => {
                *at = Some(out.len());
                out.push(Mark { a: e.a, last: e.a, end: e.b, kind: e.kind, list: vec![i as u32], refused: e.refused as usize });
            }
        }
    }
    out
}

/// The same thing in one mark again: (the first event, how often, its last end).
pub fn joined<'a>(events: &'a [Event], mark: &Mark) -> Vec<(&'a Event, u64, i64)> {
    let mut at: HashMap<(&str, &str, bool, &str), usize> = HashMap::new();
    let mut out: Vec<(&Event, u64, i64)> = vec![];
    for e in mark.list.iter().filter_map(|i| events.get(*i as usize)) {
        match at.get(&(&e.name, &e.path, e.refused, e.did)) {
            Some(i) => (out[*i].1, out[*i].2) = (out[*i].1 + e.times, out[*i].2.max(e.b)),
            None => {
                at.insert((&e.name, &e.path, e.refused, e.did), out.len());
                out.push((e, e.times, e.b));
            }
        }
    }
    out
}

/// The stretch of time that is on the screen, in seconds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub from: f64,
    pub to: f64,
    pub full: (f64, f64),
}

impl View {
    /// Everything from the first line to the last or to now, with a little room.
    pub fn whole(first: i64, last: i64) -> View {
        let pad = (last - first) as f64 * 0.015 + 2.0;
        let (a, b) = (first as f64 - pad, last as f64 + pad);
        let b = b.max(a + CLOSEST);
        View { from: a, to: b, full: (a, b) }
    }

    pub fn span(&self) -> f64 {
        self.to - self.from
    }

    pub fn is_whole(&self) -> bool {
        self.span() >= (self.full.1 - self.full.0) * 0.999
    }

    pub fn is_closest(&self) -> bool {
        self.span() <= CLOSEST * 1.01
    }

    /// Shows this stretch, moved and cut so that it lies in the whole.
    pub fn set(&mut self, from: f64, to: f64) {
        let all = self.full.1 - self.full.0;
        let span = (to - from).clamp(CLOSEST.min(all), all);
        let from = ((from + to - span) / 2.0).clamp(self.full.0, self.full.1 - span);
        (self.from, self.to) = (from, from + span);
    }

    /// `at`: 0 to 1, the place on the screen that stays where it is.
    pub fn zoom(&mut self, by: f64, at: f64) {
        let all = self.full.1 - self.full.0;
        let (t, span) = (self.from + self.span() * at, (self.span() / by).clamp(CLOSEST.min(all), all));
        self.set(t - span * at, t - span * at + span);
    }

    /// Moves by a part of what is on the screen.
    pub fn shift(&mut self, part: f64) {
        let d = self.span() * part;
        self.set(self.from + d, self.to + d);
    }

    /// New lines came: who looks at everything goes on doing so, everybody else stays where they are.
    pub fn grow(&mut self, first: i64, last: i64) {
        let new = View::whole(first, last);
        if self.is_whole() {
            *self = new;
        } else {
            self.full = new.full;
            self.set(self.from, self.to);
        }
    }
}

const TICKS: [i64; 21] = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14400, 21600, 43200, 86400, 2 * 86400, 7 * 86400, 28 * 86400];

/// The times under the picture, by this PC's clock: (when, true for the start of a day). `room`: seconds that one label needs.
pub fn ticks(v: &View, room: f64) -> (i64, Vec<(i64, bool)>) {
    let every = TICKS.into_iter().find(|t| *t as f64 >= room).unwrap_or(TICKS[20] * (room / TICKS[20] as f64).ceil() as i64);
    let mut out = vec![];
    let Some(start) = Local.timestamp_opt(v.from as i64, 0).single() else { return (every, out) };
    let mut day = start.date_naive();
    if every >= 86400 {
        let n = every / 86400;
        day -= chrono::Duration::days(day.signed_duration_since(NaiveDate::default()).num_days().rem_euclid(n));
        loop {
            // some countries change the clock at midnight: then the day begins at one
            let Some(t) = at(day, 0).or(at(day, 3600)) else { break };
            if t as f64 > v.to {
                break;
            }
            if t as f64 >= v.from {
                out.push((t, true));
            }
            day += chrono::Duration::days(n);
        }
        return (every, out);
    }
    // by each day's own clock: when the clock is changed, a day has 23 or 25 hours
    let midnight = day.and_time(NaiveTime::MIN);
    let mut s = (start.naive_local() - midnight).num_seconds() / every * every;
    loop {
        if s >= 86400 {
            (day, s) = (day + chrono::Duration::days(1), 0);
        }
        // None: an hour that the clock jumps over
        if let Some(t) = at(day, s as u32) {
            if t as f64 > v.to {
                break;
            }
            if t as f64 >= v.from && out.last().is_none_or(|l| l.0 < t) {
                out.push((t, s == 0));
            }
        } else if out.len() > 2000 {
            break;
        }
        s += every;
    }
    (every, out)
}

/// The second `s` of this day, by this PC's clock.
fn at(day: NaiveDate, s: u32) -> Option<i64> {
    let t = NaiveTime::from_num_seconds_from_midnight_opt(s, 0)?;
    Local.from_local_datetime(&day.and_time(t)).earliest().map(|d| d.timestamp())
}

pub fn midnight(now: i64) -> i64 {
    Local.timestamp_opt(now, 0).single().and_then(|d| at(d.date_naive(), 0).or(at(d.date_naive(), 3600))).unwrap_or(now - now.rem_euclid(86400))
}

/// "14:30" (of the day of `now`) or "2027-01-02 14:30", also with seconds.
pub fn read_time(s: &str, now: i64) -> Option<i64> {
    let s = s.trim();
    let (day, clock) = match s.split_once(' ') {
        Some((d, c)) => (NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?, c.trim()),
        None => (Local.timestamp_opt(now, 0).single()?.date_naive(), s),
    };
    let t = NaiveTime::parse_from_str(clock, "%H:%M:%S").or(NaiveTime::parse_from_str(clock, "%H:%M")).ok()?;
    Local.from_local_datetime(&day.and_time(t)).earliest().map(|d| d.timestamp())
}

pub fn write_time(t: i64) -> String {
    Local.timestamp_opt(t, 0).single().map_or(String::new(), |d| d.format("%Y-%m-%d %H:%M:%S").to_string())
}

// ------------------------------------------------------------ the user's notes

/// Letters of one note.
pub const NOTE: usize = 200;
/// Notes for all apps together: the service takes at most 64 KB for each user.
pub const NOTES: usize = 100;

pub type Note = (i64, String);

/// By their time.
pub fn notes(mine: &Value, app: u64) -> Vec<Note> {
    let mut all: Vec<Note> = mine["notes"][app.to_string()].as_array().into_iter().flatten().filter_map(|n| Some((n[0].as_i64()?, n[1].as_str()?.to_string()))).collect();
    all.sort();
    all
}

pub fn has_room(mine: &Value) -> bool {
    mine["notes"].as_object().into_iter().flatten().map(|(_, l)| l.as_array().map_or(0, Vec::len)).sum::<usize>() < NOTES
}

pub fn add_note(mine: &Value, app: u64, time: i64, text: &str) -> Value {
    let mut m = if mine.is_object() { mine.clone() } else { json!({}) };
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NOTE).collect();
    if text.is_empty() || !has_room(&m) {
        return m;
    }
    if !m["notes"].is_object() {
        m["notes"] = json!({});
    }
    let list = &mut m["notes"][app.to_string()];
    if !list.is_array() {
        *list = json!([]);
    }
    let note = json!([time, text]);
    let list = list.as_array_mut().unwrap();
    if !list.contains(&note) {
        list.push(note);
    }
    crate::log::fit(&mut m);
    m
}

pub fn remove_note(mine: &Value, app: u64, note: &Note) -> Value {
    let mut m = mine.clone();
    if let Some(l) = m["notes"][app.to_string()].as_array_mut() {
        l.retain(|n| *n != json!([note.0, note.1]));
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_800_000_000;
    const U: &str = "C:\\Users\\sam\\";

    fn line(time: i64, what: &str, path: &str, refused: bool) -> Line {
        Line { n: (time - T + 1000) as u64, time, app: 1, name: "Claude".into(), what: what.into(), target: path.into(), refused, times: 1, ..Default::default() }
    }
    fn app() -> Value {
        json!({ "id": 1, "name": "Claude", "program": "C:\\Apps\\Claude", "folders": [{ "path": "C:\\Work\\site" }], "never": ["%USERPROFILE%\\Documents\\Secret"] })
    }
    fn made(l: &[Line]) -> Timeline {
        build(l, 1, &[], &Env::demo(), Some(&app()), T + 5000)
    }

    #[test]
    fn the_same_again_without_a_pause_is_one_event() {
        let p = format!("{U}Documents\\a.txt");
        let t = made(&[line(T, "read", &p, true), line(T + 8, "read", &p.to_uppercase(), true), line(T + 16, "read", &p, true), line(T + 25, "read", &p, true)]);
        assert_eq!(t.events.iter().map(|e| (e.a - T, e.b - T, e.times, e.n)).collect::<Vec<_>>(), [(0, 16, 3, 1000), (25, 25, 1, 1025)], "a pause of 9 seconds ends it");
        // refused and not refused, opened and changed stay apart
        let t = made(&[line(T, "read", &p, true), line(T, "read", &p, false), line(T, "change", &p, true), line(T, "move", &p, true)]);
        assert_eq!(t.events.iter().map(|e| (e.did, e.refused)).collect::<Vec<_>>(), [("", true), ("", false), ("change", true), ("move", true)]);
        // a line that comes a little late
        let t = made(&[line(T + 5, "read", &p, true), line(T, "read", &p, true)]);
        assert_eq!((t.events.len(), t.events[0].a, t.events[0].b), (1, T, T + 5));
    }

    #[test]
    fn every_kind_has_its_row() {
        for (path, kind) in [
            ("C:\\Work\\site\\index.html".to_string(), Some(Kind::Opened)),
            ("C:\\Work\\other\\index.html".into(), Some(Kind::Others)),
            ("D:\\Backup\\x".into(), Some(Kind::Others)),
            (r"\\server\share\x".into(), Some(Kind::Others)),
            (format!("{U}.vscode\\x"), Some(Kind::Programs)),
            (format!("{U}.cursor\\mcp.json"), Some(Kind::Programs)),
            (format!("{U}.claude\\settings.json"), Some(Kind::Own)),
            (format!("{U}AppData\\Roaming\\Claude\\x"), Some(Kind::Own)),
            (format!("{U}AppData\\Local\\Google\\Chrome\\User Data\\Default"), Some(Kind::Browser)),
            (format!("{U}AppData\\Local\\Island\\Island\\User Data\\Default"), Some(Kind::Browser)),
            (format!("{U}AppData\\Roaming\\Mozilla\\Firefox\\x"), Some(Kind::Browser)),
            (format!("{U}.ssh\\id"), Some(Kind::Keys)),
            (format!("{U}Documents\\Taxes (1) & more, Tom's.pdf"), Some(Kind::Personal)),
            ("C:\\Users\\kim\\x".into(), Some(Kind::Personal)),
            ("C:\\Windows\\System32\\x.dll".into(), None),
            ("C:\\Apps\\Claude\\x.dll".into(), None),
            ("C:\\".into(), None),
            (U.into(), None),
        ] {
            let t = made(&[line(T, "read", &path, false)]);
            assert_eq!(t.events.first().map(|e| e.kind), kind, "{path}");
            assert_eq!((t.asked, t.rest), (1, kind.is_none() as u64), "{path}: nothing is left out without being counted");
        }
        // what an app may always read is only there when it was refused, for example when it wanted to change it
        assert_eq!(made(&[line(T, "change", "C:\\Windows\\x", true)]).events[0].kind, Kind::Others);
        let hosts = Line { also_fact: Some("hosts-file".into()), ..line(T, "read", "C:\\Windows\\System32\\drivers\\etc\\hosts", true) };
        assert_eq!((made(std::slice::from_ref(&hosts)).events[0].kind, made(&[hosts]).events[0].name.as_str()), (Kind::Fact, "hosts-file"));
    }

    #[test]
    fn a_clock_that_was_set_back_lays_no_stretch_over_another() {
        let p = format!("{U}Documents\\x");
        let t = made(&[line(T, "read", &p, false), line(T + 900, "read", &p, false), line(T + 300, "read", &p, true), line(T + 1000, "read", &p, true)]);
        assert!(t.files.len() == 4 && t.files.windows(2).all(|w| w[0].b <= w[1].a), "{:?}", t.files);
    }

    #[test]
    fn an_app_that_was_added_again_keeps_its_past() {
        let p = format!("{U}Documents\\x");
        let l = [Line { app: 7, ..line(T, "read", &p, false) }, line(T + 100, "read", &p, true), Line { app: 8, name: "Other".into(), ..line(T, "read", &p, true) }];
        let t = build(&l, 1, &[7], &Env::demo(), Some(&app()), T + 200);
        assert_eq!((t.events.len(), t.first, t.again, t.part(T, T + 1).again), (2, T, true, true));
        assert!(!made(&l).again);
    }

    #[test]
    fn a_folder_that_holds_everything_is_no_row() {
        for wide in ["C:\\", "C:", "C:\\Users", "%USERPROFILE%"] {
            let mut a = app();
            a["folders"] = json!([{ "path": wide }]);
            let l = [line(T, "read", &format!("{U}.ssh\\id"), true), line(T, "read", &format!("{U}Documents\\x"), true)];
            assert_eq!(build(&l, 1, &[], &Env::demo(), Some(&a), T + 9).events.iter().map(|e| e.kind).collect::<Vec<_>>(), [Kind::Keys, Kind::Personal], "{wide}");
        }
    }

    #[test]
    fn pieces_of_commands_are_counted_apart() {
        for p in ["C:\\Work\\$x | Select \"a\"", "C:\\Work\\c\\Users\\sam\\x", "C:\\Work\\a\u{F03A}b", "C:\\Work\\*.txt"] {
            let t = made(&[line(T, "read", p, true)]);
            assert_eq!((t.events.len(), t.pieces), (0, 1), "{p}");
        }
        assert_eq!(made(&[line(T, "read", r"\\?\C:\Work\x", true)]).pieces, 0);
    }

    #[test]
    fn addresses_have_their_name_and_their_port() {
        let net = |host: &str, port| Line { net: true, address: "192.0.2.1".into(), port, ..line(T, "connect", host, false) };
        let t = made(&[net("api.example.com", 443), net("api.example.com", 80), net("192.0.2.1", 443)]);
        assert_eq!(t.events.iter().map(|e| (e.name.as_str(), e.path.as_str())).collect::<Vec<_>>(), [("api.example.com", "192.0.2.1"), ("api.example.com:80", "192.0.2.1"), ("192.0.2.1", "")]);
    }

    #[test]
    fn the_mode_is_shown_only_where_the_log_shows_it() {
        let (doc, key) = (format!("{U}Documents\\x"), format!("{U}.ssh"));
        let t = made(&[line(T, "read", &doc, false), line(T + 50, "read", &key, true), line(T + 60, "read", &format!("{U}Documents\\Secret\\x"), true), line(T + 100, "read", &doc, false), line(T + 300, "read", &doc, true)]);
        let s = |a, b, set| Span { a, b, set };
        // keys and "never" are refused in monitor mode too, so they show nothing; between the two modes nothing is known
        assert_eq!(t.files, [s(T, T + 100, Set::Monitor), s(T + 300, T + 5000, Set::Closed)], "protected now, so the last one goes on");
        let t = build(&[line(T, "read", &doc, false)], 1, &[], &Env::demo(), Some(&app()), T + 5000);
        assert_eq!(t.files, [s(T, T, Set::Monitor)], "the rules say something else now");
        assert!(build(&[line(T, "read", &key, true)], 1, &[], &Env::demo(), None, T).files.is_empty());
    }

    #[test]
    fn a_part_is_counted_anew() {
        let p = format!("{U}Documents\\a.txt");
        let l = [line(T, "read", &p, true), line(T + 5, "read", &p, true), line(T + 50, "read", "C:\\", true), line(T + 100, "read", &p, true), line(T + 101, "read", "C:\\Work\\*.x", true), line(T + 300, "read", "C:\\", true)];
        let t = made(&l);
        assert_eq!((t.asked, t.rest, t.pieces, t.events.len()), (6, 2, 1, 2));
        let all = t.part(t.first, t.last);
        assert_eq!((all.asked, all.rest, all.pieces, all.events.len()), (6, 2, 1, 2), "the whole time is the same");
        let some = t.part(T + 4, T + 60);
        assert_eq!((some.asked, some.rest, some.pieces), (3, 1, 0), "the event at its edge is there as a whole");
        assert_eq!((some.events.len(), some.first, some.last), (1, T + 4, T + 60));
        assert_eq!(some.files, [Span { a: T + 4, b: T + 60, set: Set::Closed }]);
        assert_eq!(t.part(T + 110, T + 120).asked, 0);
    }

    #[test]
    fn a_run_is_no_request() {
        let run = |t, what: &str| Line { run: true, ..line(t, what, "", false) };
        let t = made(&[run(T, "started"), run(T + 9, "ended")]);
        assert_eq!((t.asked, t.runs.clone(), t.events.len(), t.files.len()), (0, vec![(T, true), (T + 9, false)], 0, 0));
    }

    fn events(at: &[i64]) -> Vec<Event> {
        at.iter().map(|a| Event { a: T + a, b: T + a, kind: Kind::Keys, name: "k".into(), path: String::new(), did: "", times: 2, refused: a % 2 == 1, n: 1 }).collect()
    }

    #[test]
    fn marks_part_when_zooming_in() {
        let e = events(&[0, 1, 2, 100, 101]);
        let lists = |per: f64| gather(&e, per).iter().map(|m| (m.list.len(), m.refused)).collect::<Vec<_>>();
        assert_eq!(lists(0.001), [(5, 2)]);
        assert_eq!(lists(1.0), [(3, 1), (2, 1)]);
        assert_eq!(lists(46.0), [(1, 0), (1, 1), (1, 0), (1, 0), (1, 1)], "46 points apart");
        for per in [0.001, 0.3, 5.0, 100.0] {
            assert_eq!(gather(&e, per).iter().map(|m| m.list.len()).sum::<usize>(), 5, "none lost, none twice");
        }
        let m = &gather(&e, 0.001)[0];
        assert_eq!(joined(&e, m).iter().map(|x| (x.0.refused, x.1, x.2 - T)).collect::<Vec<_>>(), [(false, 6, 100), (true, 4, 101)]);
        // another row isn't drawn in
        let mut two = events(&[0, 1]);
        two[1].kind = Kind::Net;
        assert_eq!(gather(&two, 0.001).len(), 2);
    }

    #[test]
    fn zooming_keeps_the_place_under_the_mouse() {
        let mut v = View::whole(T, T + 10_000);
        let all = v;
        let t = v.from + v.span() * 0.3;
        v.zoom(8.0, 0.3);
        assert!((v.from + v.span() * 0.3 - t).abs() < 1e-3 && (v.span() * 8.0 - all.span()).abs() < 1e-3);
        for _ in 0..40 {
            v.zoom(2.0, 0.9);
        }
        assert!(v.is_closest() && (v.span() - CLOSEST).abs() < 1e-3);
        for _ in 0..40 {
            v.shift(-5.0);
        }
        assert!((v.from - all.from).abs() < 1e-6, "it stops at the start");
        for _ in 0..60 {
            v.zoom(0.5, 0.0);
        }
        assert!(v.is_whole() && (v.to - all.to).abs() < 1e-3);
    }

    #[test]
    fn new_lines_dont_move_who_looks_closer() {
        let mut v = View::whole(T, T + 1000);
        v.grow(T, T + 2000);
        assert!(v.is_whole() && v.to > (T + 2000) as f64);
        v.zoom(4.0, 0.5);
        let was = (v.from, v.to);
        v.grow(T, T + 9000);
        assert_eq!((v.from, v.to), was);
        // one line only: still something to look at
        assert!(View::whole(T, T).span() >= CLOSEST);
    }

    #[test]
    fn times_under_the_picture() {
        let mut v = View::whole(T, T + 40 * 86400);
        for _ in 0..30 {
            let (every, list) = ticks(&v, v.span() / 9.0);
            assert!(every as f64 >= v.span() / 9.0 && list.len() <= 11, "{every} {}", list.len());
            assert!(list.windows(2).all(|w| w[0].0 < w[1].0) && list.iter().all(|t| t.0 as f64 >= v.from && t.0 as f64 <= v.to));
            for (t, day) in list {
                assert_eq!(day, midnight(t) == t);
            }
            v.zoom(1.7, 0.4);
        }
        assert_eq!(read_time(&write_time(T), 0), Some(T));
        assert_eq!(read_time("00:00", T), Some(midnight(T)));
        for bad in ["", "25:00", "yesterday", "2027-13-01 10:00"] {
            assert_eq!(read_time(bad, T), None);
        }
    }

    #[test]
    fn notes_stay_in_the_users_own_file() {
        let m = json!({ "language": "ar", "seen": { "1": { "c:\\x": 5 } } });
        let m = add_note(&m, 1, T + 5, "  I gave it\na task ");
        let m = add_note(&add_note(&m, 1, T, "Started"), 2, T, "other app");
        assert_eq!(notes(&m, 1), [(T, "Started".into()), (T + 5, "I gave it a task".into())]);
        assert_eq!((m["language"].as_str(), m["seen"]["1"]["c:\\x"].as_i64()), (Some("ar"), Some(5)), "other keys stay");
        let m = remove_note(&m, 1, &(T, "Started".into()));
        assert_eq!((notes(&m, 1).len(), notes(&m, 2).len()), (1, 1));
        assert_eq!(add_note(&m, 1, T, "   "), m);
        // full of notes and marks, in letters of two bytes, it still fits at the service
        let mut m = m;
        for i in 0..150 {
            m = add_note(&m, 1, T + i, &"ملاحظة ".repeat(60));
        }
        assert!(!has_room(&m) && notes(&m, 1).len() == NOTES - 1);
        let many: Vec<(u64, String)> = (0..400).map(|i| (i % 7, format!("C:\\Users\\sam\\AppData\\Roaming\\A rather long name of a program {i}"))).collect();
        for (i, c) in many.chunks(100).enumerate() {
            m = crate::log::mark_seen(&m, c, T + i as i64);
        }
        let size = serde_json::to_string_pretty(&m).unwrap().len();
        assert!(size < 64 * 1024, "{size}");
        assert_eq!(notes(&m, 1).len(), NOTES - 1, "old marks go, notes stay");
    }
}
