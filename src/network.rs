//! The network filter: an app, and every program it starts, connects only to the names in its list. For the service, as SYSTEM or an
//! administrator. Uses the Windows Filtering Platform (WFP) from user mode; no driver of its own.
//!
//! How it is used:
//! ```no_run
//! let rules = serde_json::from_str(r#"{"apps":[{"id":1,"name":"Codex","program":"C:\\Codex","network":{"mode":"allow-list","allow":["api.openai.com"]}}]}"#).unwrap();
//! let n = pcbash::network::Network::start(&rules).unwrap(); // the filters go when `n` goes, and when this process ends, however it ends
//! for line in n.log() { println!("{}", line.json()); }      // about once a second
//! ```
//!
//! # What it can't do
//! WFP in user mode knows a program by its file, its user or its Store package. There is no condition for "this process" or "started by".
//! So:
//! - **The app's own programs** are filtered by file before they start. This part has no gap.
//! - **What the app starts** (git, npm) is found by looking at the process list ten times a second (about three times with
//!   600 programs running, where one look took 58 ms), and its file is then filtered. In its first
//!   moments a new program is not filtered yet. `Network::fence` before it runs closes this gap, for programs that the service starts itself.
//! - **The same file run by the user**: a filter for git.exe would also count for the user's own git. Programs that are not listed must not be
//!   affected, so while the user runs the same file it is left open, also for the app; `Status::left_open` names it. When the user starts his
//!   while the app's runs, his can be refused until the next look.
//! - An app that wants to get around this can. The full answer is a callout in our driver: it is given the process number with every
//!   connection (FWPS_METADATA_FIELD_PROCESS_ID), and the driver already knows which processes belong to which app.
//!
//! # Names and addresses
//! - WFP sees addresses, not names. The names are looked up through Windows, kept current, and their addresses allowed.
//! - **Shared hosts: allowing a name allows its address, and with it every other site on that address.** Big hosts (Cloudflare, Google,
//!   Amazon) put thousands of sites on one. An app could reach those too.
//! - The app can get an address that we haven't seen yet. It is refused once; then the name is looked up again and the next try goes through.
//!   `*.example.com` can't be looked up at all: it works only for names that Windows' own resolver was asked for, and the first try often fails.
//! - Looking names up always works: Windows' DNS service does it, or the app itself at port 53 of this PC's name servers. So data can leave
//!   inside a looked-up name.
//! - Behind a proxy the app only connects to the proxy; the names it asks for there are not seen.
//!
//! # Also not covered
//! Connections inside this PC (127.0.0.1) stay open, because apps talk to their own parts that way; another program there could pass data on.
//! What another process sends for the app isn't seen either: Windows' services (BITS downloads, network shares), virtual machines, WSL, a
//! browser that already runs, and commands that `pcbash` runs for the agent, because the service starts those.

mod names;
mod programs;
mod wfp;

use crate::filter::Res;
use crate::resolver::{clean, look_up, Verdict};
use names::{listed, Names};
use programs::Family;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::IpAddr;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use wfp::{Engine, Event, Group};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Open,
    /// Nothing is refused; what the list doesn't have is written down.
    Monitor,
    AllowList,
}

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub id: u32,
    pub name: String,
    /// A file, or a folder: every program in it. Small letters, links followed.
    pub program: String,
    pub mode: Mode,
    /// `api.example.com`, or `*.example.com`.
    pub allow: Vec<String>,
}

impl App {
    pub(crate) fn owns(&self, path: &str) -> bool {
        path == self.program || path.strip_prefix(&self.program).is_some_and(|x| x.starts_with('\\'))
    }
}

/// Reads the apps out of `rules.json`. `%...%` must be expanded already, with the user's environment. An app in monitor mode
/// (`"monitor": true`) is only written down here too.
pub fn apps(rules: &Value) -> Res<Vec<App>> {
    let mut all = vec![];
    for a in rules["apps"].as_array().ok_or("the rules have no \"apps\"")? {
        let name = a["name"].as_str().unwrap_or("").to_string();
        if a["enabled"] == false {
            continue;
        }
        let id = a["id"].as_u64().filter(|n| (1..=0xFFFF).contains(n)).ok_or(format!("{name}: its \"id\" must be a number from 1 to 65535"))? as u32;
        let program = a["program"].as_str().filter(|p| p.contains('\\')).ok_or(format!("{name}: has no \"program\""))?;
        let n = &a["network"];
        let mode = match n["mode"].as_str() {
            None if n["mode"].is_null() => Mode::Open,
            Some("open") => Mode::Open,
            Some("monitor") => Mode::Monitor,
            Some("allow-list") if a["monitor"] == true => Mode::Monitor,
            Some("allow-list") => Mode::AllowList,
            _ => return Err(format!("{name}: \"mode\" is open, monitor or allow-list, not {}", n["mode"])),
        };
        let mut allow = vec![];
        for x in n["allow"].as_array().into_iter().flatten() {
            let x = x.as_str().ok_or(format!("{name}: \"allow\" is a list of names"))?;
            allow.push(match x.trim().strip_prefix("*.") {
                Some(d) => format!("*.{}", clean(d)?),
                None => clean(x)?,
            });
        }
        all.push(App { id, name, program: programs::real(program), mode, allow });
    }
    Ok(all)
}

/// One refused connection, or in monitor mode one that the list doesn't have.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Milliseconds since 1970.
    pub time: i64,
    pub app: u32,
    pub name: String,
    /// None: several programs with this file ran, and Windows doesn't say which it was.
    pub pid: Option<u32>,
    pub program: String,
    pub address: IpAddr,
    pub port: u16,
    /// The name last looked up with this address. On a shared address it can be another one than the app used.
    pub host: Option<String>,
    pub leads_to: Option<String>,
    pub refused: bool,
    pub times: u32,
}

impl Line {
    /// As in docs/DESIGN.md, without `n`, which the service gives.
    pub fn json(&self) -> Value {
        let mut v = json!({ "time": utc(self.time), "app": self.app, "name": self.name, "part": "network", "what": "connect",
            "address": self.address.to_string(), "port": self.port, "refused": self.refused, "times": self.times });
        for (key, x) in [("host", self.host.clone().map(Value::from)), ("leads-to", self.leads_to.clone().map(Value::from)), ("pid", self.pid.map(Value::from))] {
            if let Some(x) = x {
                v[key] = x;
            }
        }
        v
    }
}

/// The resolver check's answer for one allowed name.
#[derive(Clone, Debug)]
pub struct Check {
    pub app: u32,
    pub name: String,
    /// The names it goes through, to its end.
    pub chain: Vec<String>,
    pub verdict: Verdict,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    /// Running programs that the filter counts for.
    pub programs: usize,
    /// Program files that an app started and that are not filtered, because the user runs the same file.
    pub left_open: Vec<String>,
    /// Incoming connections that were refused. They are not in the log.
    pub incoming: u64,
    /// Windows' network log is off: refusals are not written down.
    pub no_log: bool,
    /// The last thing that went wrong while it ran.
    pub problem: Option<String>,
}

struct State {
    engine: Engine,
    start: Instant,
    apps: Vec<App>,
    family: Family,
    names: Names,
    servers: BTreeSet<IpAddr>,
    /// The apps' own program files, also those that don't run.
    own: BTreeMap<String, BTreeSet<u32>>,
    /// The filters that are in, by the apps they stand for.
    groups: BTreeMap<BTreeSet<u32>, (Group, Vec<(u64, bool)>)>,
    /// Filters that were taken out a moment ago: their last refusals can still come.
    old: Vec<(Instant, u64, bool, u32)>,
    /// Windows' name of a program file, and ours.
    files: HashMap<String, String>,
    lines: Vec<Line>,
    status: Status,
    seen_cache: Instant,
    seen_files: Instant,
}

struct Shared {
    state: Mutex<State>,
    stop: Mutex<bool>,
    wake: Condvar,
}

/// The running network filter. When it is dropped, the PC's network is as it was.
pub struct Network {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

const LOOK: Duration = Duration::from_millis(100);
const SECOND: Duration = Duration::from_secs(1);

impl Network {
    /// Puts the rules in place. Waits until the allowed names are looked up: some seconds without a network.
    pub fn start(rules: &Value) -> Res<Network> {
        let now = Instant::now();
        let state = State {
            engine: Engine::open()?,
            start: now,
            apps: vec![],
            family: Family::default(),
            names: Names::default(),
            servers: names::servers(),
            own: BTreeMap::new(),
            groups: BTreeMap::new(),
            old: vec![],
            files: HashMap::new(),
            lines: vec![],
            status: Status::default(),
            seen_cache: now,
            seen_files: now,
        };
        let shared = Arc::new(Shared { state: Mutex::new(state), stop: Mutex::new(false), wake: Condvar::new() });
        let mut n = Network { shared, threads: vec![] };
        n.set_rules(rules)?;
        for (every, work) in [(LOOK, (|s| lock(s).step(false)) as fn(&Shared)), (SECOND, ask_names as fn(&Shared))] {
            let s = n.shared.clone();
            n.threads.push(std::thread::spawn(move || loop {
                let t = Instant::now();
                work(&s);
                // on a PC with hundreds of programs one look takes long: at most a fifth of one processor core
                let every = if every == LOOK { every.max(t.elapsed() * 4) } else { every };
                let stop = s.stop.lock().unwrap_or_else(|e| e.into_inner());
                if *s.wake.wait_timeout_while(stop, every, |stop| !*stop).unwrap_or_else(|e| e.into_inner()).0 {
                    return;
                }
            }));
        }
        Ok(n)
    }

    /// Other rules, from now on, also for apps that already run. With an error the old ones stay.
    pub fn set_rules(&self, rules: &Value) -> Res<()> {
        let apps = apps(rules)?;
        let own = own_files(&apps);
        let due = lock(&self.shared).due(&apps);
        let found = look_up_all(&due);
        let mut s = lock(&self.shared);
        let now = s.start.elapsed().as_secs();
        for (name, answer) in &found {
            s.names.learn(name, answer, now);
        }
        let old = s.take(apps, own);
        if let Some(e) = s.status.problem.clone() {
            s.take(old.0, old.1);
            return Err(e);
        }
        Ok(())
    }

    /// This process belongs to the app, with all it starts. For a program that was started paused: after this it may run, its file is
    /// filtered (unless the user runs the same file: `Status::left_open`).
    pub fn fence(&self, pid: u32, app: u32) -> Res<()> {
        let (born, path) = programs::about(pid).ok_or(format!("there is no program {pid}"))?;
        let mut s = lock(&self.shared);
        if !s.apps.iter().any(|a| a.id == app) {
            return Err(format!("there is no app {app}"));
        }
        s.family.tell(pid, app, born, path);
        s.status.problem = None;
        s.step(true);
        s.status.problem.clone().map_or(Ok(()), Err)
    }

    /// What came since the last time; the same connection again and again is one line.
    pub fn log(&self) -> Vec<Line> {
        group(std::mem::take(&mut lock(&self.shared).lines))
    }

    /// Where the allowed names lead. A known tracker is refused; another company is "worth a look".
    pub fn checks(&self) -> Vec<Check> {
        let s = lock(&self.shared);
        let of = |a: &App| s.names.checks(&a.allow).into_iter().map(|(name, chain, verdict)| Check { app: a.id, name, chain, verdict }).collect::<Vec<_>>();
        s.apps.iter().filter(|a| a.mode != Mode::Open).flat_map(of).collect()
    }

    pub fn status(&self) -> Status {
        let s = lock(&self.shared);
        let on = s.apps.iter().filter(|a| a.mode != Mode::Open).map(|a| a.id).collect();
        Status { programs: s.family.count(&on), no_log: !s.engine.log_is_on(), ..s.status.clone() }
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        *self.shared.stop.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.shared.wake.notify_all();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn lock(s: &Shared) -> MutexGuard<'_, State> {
    s.state.lock().unwrap_or_else(|e| e.into_inner())
}

fn look_up_all(names: &BTreeSet<String>) -> Vec<(String, Res<crate::resolver::Answer>)> {
    std::thread::scope(|t| {
        let all: Vec<_> = names.iter().map(|n| (n, t.spawn(move || look_up(n)))).collect();
        all.into_iter().map(|(n, h)| (n.clone(), h.join().unwrap_or_else(|_| Err(format!("{n} could not be looked up"))))).collect()
    })
}

/// The second thread: looking a name up can take seconds, and must not stop the watching.
fn ask_names(shared: &Shared) {
    let (due, apps) = {
        let s = lock(shared);
        (s.due(&s.apps), (s.seen_files.elapsed() > 60 * SECOND).then(|| s.apps.clone()))
    };
    let own = apps.map(|a| (own_files(&a), a));
    let (found, servers) = (look_up_all(&due), names::servers());
    let mut s = lock(shared);
    let now = s.start.elapsed().as_secs();
    for (name, answer) in &found {
        s.names.learn(name, answer, now);
    }
    s.servers = servers;
    if let Some((own, _)) = own.filter(|x| x.1 == s.apps) {
        (s.own, s.seen_files) = (own, Instant::now());
        let all: Vec<String> = s.apps.iter().flat_map(|a| a.allow.clone()).collect();
        s.names.clean_up(now, &all);
    }
}

fn own_files(apps: &[App]) -> BTreeMap<String, BTreeSet<u32>> {
    let mut own: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    for a in apps.iter().filter(|a| a.mode != Mode::Open) {
        for f in programs::files(&a.program) {
            own.entry(f).or_default().insert(a.id);
        }
    }
    own
}

/// Which files get a filter, by the apps they run for. Two apps that run the same git.exe can't be told apart: it may go where either may.
/// A file is left open if one of its apps is not on an allow list, or if the user runs it too.
fn wanted(files: BTreeMap<String, BTreeSet<u32>>, shared: &BTreeSet<String>, apps: &[App]) -> BTreeMap<BTreeSet<u32>, BTreeSet<String>> {
    let strict = |id: &u32| apps.iter().any(|a| a.id == *id && a.mode == Mode::AllowList);
    let mut out: BTreeMap<BTreeSet<u32>, BTreeSet<String>> = BTreeMap::new();
    for (path, ids) in files {
        if !shared.contains(&path) && ids.iter().all(strict) {
            out.entry(ids).or_default().insert(path);
        }
    }
    out
}

impl State {
    fn due(&self, apps: &[App]) -> BTreeSet<String> {
        self.names.due(apps.iter().filter(|a| a.mode != Mode::Open).flat_map(|a| &a.allow), self.start.elapsed().as_secs())
    }

    /// Other apps from now on; gives the old ones back.
    fn take(&mut self, apps: Vec<App>, own: BTreeMap<String, BTreeSet<u32>>) -> (Vec<App>, BTreeMap<String, BTreeSet<u32>>) {
        let old = (std::mem::replace(&mut self.apps, apps), std::mem::replace(&mut self.own, own));
        self.family.sort(&self.apps);
        self.status.problem = None;
        self.step(true);
        old
    }

    fn step(&mut self, must: bool) {
        if !must && self.apps.iter().all(|a| a.mode == Mode::Open) {
            return;
        }
        let now = self.start.elapsed().as_secs();
        self.family.update(&programs::running(), &self.apps, programs::about);
        let events = self.engine.events();
        self.hear(&events, now);

        let (mut files, shared) = self.family.paths();
        for (path, ids) in &self.own {
            files.entry(path.clone()).or_default().extend(ids);
        }
        for path in files.keys() {
            if !self.files.values().any(|p| p == path) {
                if let Some(id) = wfp::app_id(path) {
                    self.files.insert(id, path.clone());
                }
            }
        }
        let strict = |p: &String| files[p].iter().any(|id| self.apps.iter().any(|a| a.id == *id && a.mode == Mode::AllowList));
        self.status.left_open = shared.iter().filter(|p| strict(p)).cloned().collect();
        let mut new = BTreeMap::new();
        for (ids, programs) in wanted(files, &shared, &self.apps) {
            let allow = self.apps.iter().filter(|a| ids.contains(&a.id)).flat_map(|a| self.names.allowed(&a.allow, now)).collect();
            new.insert(ids, Group { programs, allow, names: self.servers.clone() });
        }
        if let Err(e) = self.put(new) {
            self.status.problem = Some(e);
        }
        if let Err(e) = self.engine.tell_allowed(self.apps.iter().any(|a| a.mode == Mode::Monitor)) {
            self.status.problem = Some(e);
        }
    }

    /// Changes only the groups that are different.
    fn put(&mut self, new: BTreeMap<BTreeSet<u32>, Group>) -> Res<()> {
        let gone: Vec<BTreeSet<u32>> = self.groups.iter().filter(|(k, g)| new.get(*k) != Some(&g.0)).map(|(k, _)| k.clone()).collect();
        let fresh: Vec<(BTreeSet<u32>, Group)> = new.into_iter().filter(|(k, g)| self.groups.get(k).is_none_or(|x| x.0 != *g)).collect();
        if gone.is_empty() && fresh.is_empty() {
            return Ok(());
        }
        let out: Vec<u64> = gone.iter().flat_map(|k| self.groups[k].1.iter().map(|x| x.0)).collect();
        let groups: Vec<Group> = fresh.iter().map(|x| x.1.clone()).collect();
        let ids = self.engine.change(&out, &groups)?;
        for k in gone {
            let app = first(&k);
            self.old.extend(self.groups.remove(&k).unwrap().1.iter().map(|x| (Instant::now(), x.0, x.1, app)));
        }
        for ((k, g), i) in fresh.into_iter().zip(ids) {
            self.groups.insert(k, (g, i));
        }
        self.old.retain(|x| x.0.elapsed() < 10 * SECOND);
        Ok(())
    }

    /// The app, and whether the connection went out, for one of our filters.
    fn filter(&self, id: u64) -> Option<(u32, bool)> {
        let now = self.groups.iter().find_map(|(k, g)| g.1.iter().find(|x| x.0 == id).map(|x| (first(k), x.1)));
        now.or_else(|| self.old.iter().find(|x| x.1 == id).map(|x| (x.3, x.2)))
    }

    fn hear(&mut self, events: &[Event], now: u64) {
        let mut mine = vec![];
        for e in events {
            let path = self.files.get(&e.program).cloned();
            let found = match e.refused_by {
                Some(f) => match self.filter(f) {
                    Some((_, false)) => {
                        self.status.incoming += 1;
                        None
                    }
                    found => found.map(|x| x.0),
                },
                None if e.inbound || e.loopback || e.port == 53 && self.servers.contains(&e.address) => None,
                None => path.as_ref().and_then(|p| self.monitored(p)),
            };
            if let Some(app) = found {
                mine.push((e, app, path.unwrap_or_else(|| e.program.clone())));
            }
        }
        // what the app has just looked up is in Windows' cache: allow it now, so the next try goes through, and name it in the log
        let entries: Vec<String> = self.apps.iter().filter(|a| a.mode != Mode::Open).flat_map(|a| a.allow.clone()).collect();
        let stars = entries.iter().any(|e| e.starts_with("*."));
        let unknown = mine.iter().any(|(e, ..)| self.names.host(&e.address).is_none());
        if !mine.is_empty() || stars && self.seen_cache.elapsed() > SECOND / 2 {
            self.seen_cache = Instant::now();
            self.names.learn_from_windows(now, |n| unknown || entries.iter().any(|e| listed(e, n)));
        }
        for (e, app, program) in mine {
            let Some(a) = self.apps.iter().find(|a| a.id == app) else { continue };
            if e.refused_by.is_none() && self.names.allowed(&a.allow, now).contains(&e.address) {
                continue;
            }
            let host = self.names.host(&e.address).cloned();
            self.lines.push(Line {
                time: (e.time / 10_000) as i64 - 11_644_473_600_000,
                app,
                name: a.name.clone(),
                pid: self.family.pid(&program, e.time),
                program,
                address: e.address,
                port: e.port,
                leads_to: host.as_ref().and_then(|h| h.1.clone()),
                host: host.map(|h| h.0),
                refused: e.refused_by.is_some(),
                times: 1,
            });
        }
        if self.lines.len() > 10_000 {
            self.lines = group(std::mem::take(&mut self.lines)).into_iter().take(5_000).collect();
        }
    }

    /// The app in monitor mode that this file runs for.
    fn monitored(&self, path: &str) -> Option<u32> {
        let (files, shared) = self.family.paths();
        let ids = self.own.get(path).or_else(|| files.get(path).filter(|_| !shared.contains(path)))?;
        ids.iter().copied().find(|id| self.apps.iter().any(|a| a.id == *id && a.mode == Mode::Monitor))
    }
}

fn first(ids: &BTreeSet<u32>) -> u32 {
    ids.first().copied().unwrap_or(0)
}

fn group(lines: Vec<Line>) -> Vec<Line> {
    let (mut out, mut at): (Vec<Line>, HashMap<_, usize>) = (vec![], HashMap::new());
    for l in lines {
        match at.entry((l.app, l.pid, l.program.clone(), l.address, l.port, l.refused)) {
            std::collections::hash_map::Entry::Occupied(e) => out[*e.get()].times += l.times,
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(out.len());
                out.push(l);
            }
        }
    }
    out
}

/// 2027-01-01T03:41:00Z
fn utc(ms: i64) -> String {
    let (days, s) = (ms.div_euclid(86_400_000), ms.div_euclid(1000).rem_euclid(86_400));
    // days to a date (Howard Hinnant, "chrono-Compatible Low-Level Date Algorithms")
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(network: &str) -> Value {
        serde_json::from_str(&format!(r#"{{"apps":[{{"id":1,"name":"A","program":"C:\\No-such-app\\","network":{network}}}]}}"#)).unwrap()
    }

    #[test]
    fn rules_are_read() {
        let a = &apps(&rules(r#"{"mode":"allow-list","allow":["API.Example.com.","*.example.org"]}"#)).unwrap()[0];
        assert_eq!((a.mode, &a.allow[..], a.program.as_str()), (Mode::AllowList, &["api.example.com".to_string(), "*.example.org".into()][..], r"c:\no-such-app"));
        assert_eq!(apps(&rules("null")).unwrap()[0].mode, Mode::Open);
        assert_eq!(apps(&rules(r#"{"mode":"monitor"}"#)).unwrap()[0].mode, Mode::Monitor);
        let mut r = rules(r#"{"mode":"allow-list"}"#);
        r["apps"][0]["monitor"] = true.into();
        assert_eq!(apps(&r).unwrap()[0].mode, Mode::Monitor);
        r["apps"][0]["enabled"] = false.into();
        assert!(apps(&r).unwrap().is_empty());
    }

    #[test]
    fn rules_that_are_wrong_are_an_error_not_open() {
        for bad in [r#"{"mode":"allowlist"}"#, r#"{"mode":7}"#, r#"{"mode":"allow-list","allow":["https://example.com"]}"#, r#"{"mode":"allow-list","allow":["*.com"]}"#, r#"{"mode":"allow-list","allow":[1]}"#] {
            assert!(apps(&rules(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_app_owns_its_folder_only() {
        let a = &apps(&rules("null")).unwrap()[0];
        assert!(a.owns(r"c:\no-such-app\x\a.exe") && !a.owns(r"c:\no-such-app-2\a.exe"));
    }

    #[test]
    fn a_shared_file_is_not_filtered() {
        let app = |id, mode| App { id, name: String::new(), program: String::new(), mode, allow: vec![] };
        let apps = [app(1, Mode::AllowList), app(2, Mode::AllowList), app(3, Mode::Monitor)];
        let files = || BTreeMap::from([("a".to_string(), BTreeSet::from([1])), ("git".into(), BTreeSet::from([1, 2])), ("npm".into(), BTreeSet::from([1, 3]))]);
        let w = wanted(files(), &BTreeSet::new(), &apps);
        assert_eq!(w, BTreeMap::from([(BTreeSet::from([1]), BTreeSet::from(["a".to_string()])), (BTreeSet::from([1, 2]), BTreeSet::from(["git".to_string()]))]));
        assert_eq!(wanted(files(), &BTreeSet::from(["git".to_string()]), &apps).len(), 1);
    }

    #[test]
    fn a_log_line_is_as_in_the_design() {
        let l = Line { time: 1_798_774_860_123, app: 1, name: "Claude".into(), pid: Some(4711), program: "x".into(), address: "34.54.194.141".parse().unwrap(), port: 443,
            host: Some("s-cdn.anthropic.com".into()), leads_to: Some("b-0.hexagon-cdn.com".into()), refused: true, times: 1 };
        let all = group(vec![l.clone(), l.clone(), Line { port: 80, ..l }]);
        assert_eq!(all.len(), 2);
        let want: Value = serde_json::from_str(r#"{"time":"2027-01-01T03:41:00Z","app":1,"name":"Claude","pid":4711,"part":"network","what":"connect","host":"s-cdn.anthropic.com",
            "leads-to":"b-0.hexagon-cdn.com","address":"34.54.194.141","port":443,"refused":true,"times":2}"#).unwrap();
        assert_eq!(all[0].json(), want);
    }

    #[test]
    fn dates() {
        assert_eq!(utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc(951_827_696_000), "2000-02-29T12:34:56Z");
    }
}
