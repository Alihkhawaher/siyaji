//! The way to the service: one question, one answer, each a line of JSON. A thread asks again and again and keeps what it heard.

use crate::{demo::Demo, facts::Facts, log::Line, rules::Rules};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const PIPE: &str = r"\\.\pipe\pcbash";
/// More lines than this are not kept: the oldest go first. For the tray, which runs all day, and for the window.
pub const KEEP: usize = 50_000;
pub const KEEP_WINDOW: usize = 200_000;
/// As many lines as one answer has.
const PART: usize = 500;

/// The log's lines, oldest first, in parts that are shared: a copy for the window costs nearly nothing, however long the log is.
#[derive(Default, Clone)]
pub struct Lines {
    parts: VecDeque<Arc<Vec<Line>>>,
    len: usize,
}

impl Lines {
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Line> + Clone {
        self.parts.iter().flat_map(|p| p.iter())
    }
    /// The line with this number.
    pub fn get(&self, n: u64) -> Option<&Line> {
        let p = self.parts.get(self.parts.partition_point(|p| p.last().is_some_and(|l| l.n < n)))?;
        p.binary_search_by_key(&n, |l| l.n).ok().map(|i| &p[i])
    }
    fn clear(&mut self) {
        *self = Lines::default();
    }
    /// Adds new lines, and lets go of the oldest parts that are more than `keep`.
    pub fn add(&mut self, mut new: Vec<Line>, keep: usize) {
        self.len += new.len();
        match self.parts.back_mut().filter(|p| p.len() + new.len() <= PART) {
            Some(p) => Arc::make_mut(p).append(&mut new),
            None if new.is_empty() => {}
            None => self.parts.push_back(Arc::new(new)),
        }
        while self.parts.front().is_some_and(|p| self.len - p.len() >= keep) {
            self.len -= self.parts.pop_front().map_or(0, |p| p.len());
        }
    }
}

impl<'a> IntoIterator for &'a Lines {
    type Item = &'a Line;
    type IntoIter = Box<dyn Iterator<Item = &'a Line> + 'a>;
    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}

#[derive(Clone)]
pub enum Link {
    Pipe(String),
    Demo(Arc<Mutex<Demo>>),
}

impl Link {
    /// The `"ok": true` answer, or the reason in words.
    pub fn ask(&self, question: &Value) -> Result<Value, String> {
        let answer = match self {
            Link::Demo(d) => d.lock().unwrap().answer(question),
            Link::Pipe(name) => ask_pipe(name, question)?,
        };
        if answer["ok"] == true { Ok(answer) } else { Err(answer["error"].as_str().unwrap_or("no reason given").into()) }
    }
}

impl Link {
    /// Changes the user's own file at the service. It is read again right before, because window, tray and question all write it.
    pub fn change_mine(&self, change: impl FnOnce(&Value) -> Value) -> Result<(), String> {
        let old = self.ask(&json!({ "do": "mine" }))?["mine"].take();
        self.ask(&json!({ "do": "set-mine", "mine": change(&old) })).map(|_| ())
    }
}

fn open(name: &str) -> Result<std::fs::File, String> {
    use std::os::windows::fs::OpenOptionsExt;
    let began = Instant::now();
    loop {
        // read and write, without the right to make another pipe of this name, which users don't have
        // the other end may know who asks (it has to check for an administrator), but not act as the user
        match std::fs::OpenOptions::new().access_mode(0x0012_019B).security_qos_flags(0x10000).open(name) {
            Ok(f) if name == PIPE && !crate::win::owned_by_windows(&f) => return Err("another program answers in the name of the service".into()),
            Ok(f) => return Ok(f),
            // 231: every end of the pipe is in use. 2: no such pipe, which is also so for a moment between two callers
            Err(e) if e.raw_os_error() == Some(231) && began.elapsed() < Duration::from_secs(4) => std::thread::sleep(Duration::from_millis(30)),
            Err(e) if e.raw_os_error() == Some(2) && began.elapsed() < Duration::from_millis(500) => std::thread::sleep(Duration::from_millis(30)),
            Err(e) if e.raw_os_error() == Some(2) => return Err("the service isn't running".into()),
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn ask_pipe(name: &str, question: &Value) -> Result<Value, String> {
    let mut f = open(name)?;
    f.write_all(format!("{question}\n").as_bytes()).map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(f).read_line(&mut line).map_err(|e| e.to_string())?;
    serde_json::from_str(&line).map_err(|e| format!("the answer can't be read: {e}"))
}

#[derive(Clone, PartialEq, Debug)]
pub enum NoFacts {
    /// an older service that doesn't know the question
    Old,
    Error(String),
}

/// What the service last said.
#[derive(Default, Clone)]
pub struct Known {
    /// None until the first answer, then the service's status or why there is none
    pub status: Option<Result<Value, String>>,
    pub rules: Option<Rules>,
    pub rules_error: Option<String>,
    /// the user's own small file at the service; None: this service has none
    pub mine: Option<Value>,
    /// the telling facts, or why the service doesn't say. None: not asked yet
    pub facts: Option<Result<Facts, NoFacts>>,
    pub lines: Lines,
    /// the log is longer: older lines were let go
    pub cut: bool,
    /// counts up with every change, so the window knows when to work things out again
    pub turn: u64,
    /// the log was read to its end at least once
    pub caught_up: bool,
}

impl Known {
    pub fn filter_loaded(&self) -> bool {
        matches!(&self.status, Some(Ok(s)) if loaded(&s["filter"]))
    }
    /// How many programs of this app run, if the service says so.
    pub fn running(&self, app: u64) -> Option<u64> {
        self.of_app(app)?["running"].as_u64()
    }
    /// When the app's program file last changed, if the service says so.
    pub fn updated(&self, app: u64) -> Option<i64> {
        Some(chrono::DateTime::parse_from_rfc3339(self.of_app(app)?["changed"].as_str()?).ok()?.timestamp())
    }
    fn of_app(&self, app: u64) -> Option<&Value> {
        self.status.as_ref()?.as_ref().ok()?["apps"].as_array()?.iter().find(|a| a["id"] == app)
    }
    /// "loaded", "not-installed", "not-signed" or "error"; empty from an older service.
    pub fn filter_code(&self) -> &str {
        self.status.as_ref().and_then(|s| s.as_ref().ok()).and_then(|s| s["filter-code"].as_str()).unwrap_or("")
    }
    pub fn answering(&self) -> bool {
        matches!(&self.status, Some(Ok(_)))
    }
    pub fn facts(&self) -> Option<&Facts> {
        self.facts.as_ref()?.as_ref().ok()
    }
    pub fn details(&self) -> String {
        match &self.status {
            Some(Ok(s)) => s["filter"].as_str().map_or(s["filter"].to_string(), String::from),
            Some(Err(e)) => e.clone(),
            None => String::new(),
        }
    }
    pub fn network_loaded(&self) -> bool {
        matches!(&self.status, Some(Ok(s)) if loaded(&s["network"]))
    }
}

/// `"filter": true`, `"loaded"`, or the reason why not.
fn loaded(v: &Value) -> bool {
    *v == true || v == "loaded"
}

pub struct Watch {
    pub link: Link,
    keep: usize,
    known: Mutex<Known>,
}

impl Watch {
    /// Starts asking. `keep`: how many lines of the log. `changed` is called after every change.
    pub fn start(link: Link, keep: usize, changed: impl Fn() + Send + 'static) -> Arc<Watch> {
        let w = Arc::new(Watch { link, keep, known: Default::default() });
        let me = Arc::downgrade(&w);
        std::thread::spawn(move || {
            let (mut since, mut round) = (0, 0u32);
            while let Some(w) = me.upgrade() {
                let mut new = false;
                if round % 3 == 0 {
                    new |= w.look();
                }
                if w.known().answering() {
                    new |= w.read_log(&mut since);
                }
                if new {
                    w.known().turn += 1;
                    changed();
                }
                drop(w);
                round += 1;
                std::thread::sleep(Duration::from_millis(1500));
            }
        });
        w
    }

    pub fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Status and rules. True if something changed.
    pub fn look(&self) -> bool {
        let status = self.link.ask(&json!({ "do": "status" }));
        let rules = if status.is_ok() { Some(self.link.ask(&json!({ "do": "rules" }))) } else { None };
        let mine = if status.is_ok() { self.link.ask(&json!({ "do": "mine" })).ok().map(|mut v| v["mine"].take()) } else { None };
        let facts = status.is_ok().then(|| match self.link.ask(&json!({ "do": "facts" })) {
            Ok(v) => Facts::parse(&v).ok_or(NoFacts::Old),
            // as a service from before says it
            Err(e) if e.contains("is not a request the service knows") => Err(NoFacts::Old),
            Err(e) => Err(NoFacts::Error(e)),
        });
        let mut k = self.known();
        let mut new = k.status.as_ref() != Some(&status);
        k.status = Some(status);
        if mine.is_some() {
            new |= k.mine != mine;
            k.mine = mine;
        }
        if facts.is_some() {
            new |= k.facts != facts;
            k.facts = facts;
        }
        match rules {
            Some(Ok(mut v)) => {
                let r = Rules(v["rules"].take());
                new |= k.rules.as_ref() != Some(&r) || k.rules_error.is_some();
                (k.rules, k.rules_error) = (Some(r), None);
            }
            Some(Err(e)) => {
                new |= k.rules_error.as_ref() != Some(&e);
                k.rules_error = Some(e);
            }
            None => {}
        }
        new
    }

    fn read_log(&self, since: &mut u64) -> bool {
        let mut new = false;
        loop {
            let Ok(v) = self.link.ask(&json!({ "do": "log", "since": *since, "max": PART })) else { return new };
            let next = v["next"].as_u64().unwrap_or(*since);
            let mut k = self.known();
            if next < *since {
                // the log began again
                *since = 0;
                k.lines.clear();
                k.cut = false;
                return true;
            }
            let lines: Vec<Line> = v["lines"].as_array().into_iter().flatten().filter_map(Line::parse).collect();
            new |= !lines.is_empty();
            let all = k.lines.len() + lines.len();
            k.lines.add(lines, self.keep);
            k.cut |= k.lines.len() < all;
            if next == *since {
                new |= !k.caught_up;
                k.caught_up = true;
                return new;
            }
            *since = next;
        }
    }
}
