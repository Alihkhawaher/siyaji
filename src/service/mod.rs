//! The service: gives rules.json to the filter, writes its log, and answers on the pipe (docs/DESIGN.md).
pub mod command;
pub mod facts;
pub mod files;
pub mod host;
pub mod link;
pub mod log;
pub mod rules;
pub mod win;

use crate::filter::{Asked, Filter, Line};
use crate::network::{self, Network};
use crate::protocol::{failed, LogLine, Request, Status, COMMAND_PIPE, FIRST_RUN_ID, MAX_MINE, NEEDS_ADMIN, PIPE};
use facts::{Facts, ONLY_FACTS};
use rules::{below, Built};
use serde_json::{json, Value};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use win::{Caller, Duplex, Env, Job, Res};

/// The filter, or a stand-in for the tests.
pub trait Gate: Send {
    fn set_rules(&self, rules: &[u8]) -> Res<()>;
    /// Fenced programs, lost log lines.
    fn status(&self) -> Res<(u32, u32)>;
    fn log(&self) -> Res<Vec<Line>>;
    fn fence(&self, pid: u32, app: u32) -> Res<()>;
    /// Which app a program is fenced in as; an error if this filter can't say.
    fn app_of(&self, pid: u32) -> Res<Option<u32>>;
    /// The telling facts of each app; an error if this filter doesn't know them.
    fn set_facts(&self, rules: &[u8]) -> Res<()>;
    fn asked(&self) -> Res<Vec<Asked>>;
    /// For which app do this program's facts count: also a command that runs for it outside the fence.
    fn facts_of(&self, pid: u32) -> Res<Option<u32>>;
}

/// The network filter, or a stand-in for the tests. When it is dropped, the lists stay in the driver; without the driver they go.
pub trait Wire: Send + Sync {
    fn set_rules(&self, rules: &Value) -> Res<()>;
    fn fence(&self, pid: u32, app: u32) -> Res<()>;
    fn log(&self) -> Vec<network::Line>;
    /// What went wrong since the last rules.
    fn problem(&self) -> Option<String>;
}

impl Wire for Network {
    fn set_rules(&self, r: &Value) -> Res<()> {
        Network::set_rules(self, r)
    }
    fn fence(&self, pid: u32, app: u32) -> Res<()> {
        Network::fence(self, pid, app)
    }
    fn log(&self) -> Vec<network::Line> {
        Network::log(self)
    }
    fn problem(&self) -> Option<String> {
        self.status().problem
    }
}

pub fn real_network(rules: &Value) -> Res<Arc<dyn Wire>> {
    Ok(Arc::new(Network::start(rules)?))
}

struct Real(Filter);
unsafe impl Send for Real {} // one handle, used under a lock
impl Gate for Real {
    fn set_rules(&self, r: &[u8]) -> Res<()> {
        self.0.set_rules(r)
    }
    fn status(&self) -> Res<(u32, u32)> {
        self.0.status().map(|s| (s[1], s[2]))
    }
    fn log(&self) -> Res<Vec<Line>> {
        self.0.log()
    }
    fn fence(&self, pid: u32, app: u32) -> Res<()> {
        self.0.fence(pid, app)
    }
    fn app_of(&self, pid: u32) -> Res<Option<u32>> {
        self.0.app_of(pid)
    }
    fn set_facts(&self, r: &[u8]) -> Res<()> {
        self.0.set_facts(r)
    }
    fn asked(&self) -> Res<Vec<Asked>> {
        self.0.facts_log()
    }
    fn facts_of(&self, pid: u32) -> Res<Option<u32>> {
        self.0.facts_of(pid)
    }
}

/// The real filter; loads it if it is installed.
pub fn real_filter() -> Res<Box<dyn Gate>> {
    host::load_driver()?;
    Ok(Box::new(Real(Filter::open()?)))
}

pub struct Setup {
    pub dir: PathBuf,
    pub pipe: String,
    pub command_pipe: String,
    /// pcbash.exe, which the service starts outside the filter
    pub pcbash: PathBuf,
    pub filter: fn() -> Res<Box<dyn Gate>>,
    pub network: fn(&Value) -> Res<Arc<dyn Wire>>,
    /// No app has a list: takes out also what an earlier service left.
    pub network_off: fn() -> Res<()>,
    pub users: fn() -> Vec<Env>,
    /// Where Windows says this PC is, two letters: whose rules count until the user chooses.
    pub country: fn() -> String,
}

impl Setup {
    pub fn real() -> Res<Setup> {
        let data = std::env::var("ProgramData").map_err(|_| "Windows doesn't say where ProgramData is")?;
        let own = std::env::current_exe().map_err(|e| e.to_string())?;
        Ok(Setup { dir: Path::new(&data).join("pcbash"), pipe: PIPE.into(), command_pipe: COMMAND_PIPE.into(), pcbash: own.with_file_name("pcbash.exe"), filter: real_filter, network: real_network, network_off: network::off, users: win::signed_in, country: win::country })
    }
}

struct Run {
    id: u64,
    name: String,
    program: String,
    pid: u32,
    own: Option<Vec<u8>>, // its rules, when it has no app
    job: Job,
}

#[derive(Default)]
struct Inner {
    gate: Option<Box<dyn Gate>>,
    reason: String,
    built: Built,
    /// The file could be read since the start. Before that, the filter keeps what it has: an earlier service's rules.
    good: bool,
    /// What the filter has now
    sent: Option<Vec<u8>>,
    /// The rules as they were read, and the region in force
    rules: Value,
    region: String,
    /// The facts that the filter has now, or why it has none
    facts: Option<Vec<u8>>,
    facts_reason: String,
    runs: Vec<Run>,
    next_run: u64,
    lost: u32,
}

/// The network filter and the lists it has. It has a lock of its own: looking names up can take seconds, and nobody should wait for that.
#[derive(Default)]
struct Net {
    wire: Option<Arc<dyn Wire>>,
    /// None: not tried yet, or it failed
    sent: Option<Vec<Value>>,
    tried: Option<Instant>,
    reason: String,
}

pub struct Server {
    setup: Setup,
    pub log: log::Log,
    inner: Mutex<Inner>,
    net: Mutex<Net>,
    /// Taken after `inner`, never before it
    facts: Mutex<Facts>,
    callers: AtomicUsize,
}

impl Server {
    pub fn new(setup: Setup) -> Res<Arc<Server>> {
        let log = log::Log::open(&setup.dir.join("log"))?;
        // not always the same start: a program of an earlier service may still have its number
        let inner = Inner { next_run: FIRST_RUN_ID + log::now() as u64 % 4000, ..Default::default() };
        let facts = Mutex::new(Facts::open(&setup.dir));
        Ok(Arc::new(Server { setup, log, facts, inner: Mutex::new(inner), net: Mutex::default(), callers: AtomicUsize::new(0) }))
    }

    fn rules_file(&self) -> PathBuf {
        self.setup.dir.join("rules.json")
    }

    /// Finds the filter, gives it the rules if they changed (also by hand, or because somebody signed in), and lets go of ended runs.
    pub fn refresh(&self) {
        let mut i = self.inner.lock().unwrap();
        self.apply(&mut i);
    }

    fn apply(&self, i: &mut Inner) {
        match rules::load(&self.rules_file()) {
            Ok(r) => {
                let f = self.facts.lock().unwrap();
                i.region = f.region(&r, &(self.setup.country)()).name;
                (i.built, i.good) = (rules::build(&f.close_files(&r, &i.region), &(self.setup.users)()), true);
                i.rules = r;
            }
            // the last good ones stay in force
            Err(e) => {
                i.built.problems.retain(|p| !p.contains("rules.json"));
                i.built.problems.insert(0, e);
            }
        }
        let (ended, runs) = std::mem::take(&mut i.runs).into_iter().partition(|r| r.job.empty());
        i.runs = runs;
        for r in ended {
            self.note(&r, "ended");
        }
        if i.gate.as_ref().is_none_or(|g| g.status().is_err()) {
            (i.gate, i.sent, i.facts) = (None, None, None);
            match (self.setup.filter)() {
                Ok(g) => i.gate = Some(g),
                Err(e) => i.reason = e,
            }
        }
        if let Err(e) = Self::send(i) {
            i.reason = e;
            (i.gate, i.sent, i.facts) = (None, None, None);
        }
        self.send_facts(i);
    }

    /// What each app may know about this PC. Without this part of the filter, files and connections are guarded as before.
    fn send_facts(&self, i: &mut Inner) {
        let Some(g) = i.gate.as_ref().filter(|_| i.good) else { return };
        // a run with an app's rules has that app's number
        let runs: Vec<(u64, String)> = i.runs.iter().filter(|r| r.own.is_some()).map(|r| (r.id, r.name.clone())).collect();
        let want = self.facts.lock().unwrap().for_driver(&i.rules, &i.region, &runs);
        if i.facts.as_ref() != Some(&want) {
            (i.facts, i.facts_reason) = match g.set_facts(&want) {
                Ok(()) => (Some(want), String::new()),
                Err(e) => {
                    let _ = g.set_facts(&[]); // then nothing is in force, as the service says
                    (None, e)
                }
            };
        }
    }

    /// "started" and "ended" of a run in the log. Ended: also everything that it started.
    fn note(&self, r: &Run, what: &str) {
        let l = LogLine { time: log::time(log::now()), app: r.id, name: r.name.clone(), pid: r.pid, part: "run".into(), what: what.into(), path: r.program.clone(), times: 1, ..Default::default() };
        if let Err(e) = self.log.add(vec![l]) {
            eprintln!("{e}");
        }
    }

    fn send(i: &mut Inner) -> Res<()> {
        let Some(g) = i.gate.as_ref().filter(|_| i.good) else { return Ok(()) };
        let mut all = i.built.bytes.clone();
        all.extend(i.runs.iter().filter_map(|r| r.own.as_ref()).flatten());
        if i.sent.as_ref() != Some(&all) {
            g.set_rules(&all)?;
            i.sent = Some(all);
        }
        Ok(())
    }

    /// Fetches what the filter refused and writes it down.
    pub fn collect(&self) {
        let lines = {
            let mut i = self.inner.lock().unwrap();
            let Some(g) = &i.gate else { return };
            let (got, lost) = (g.log(), g.status().map_or(0, |s| s.1));
            let asked = if i.facts.is_some() { g.asked().unwrap_or_default() } else { vec![] };
            let Ok(got) = got else {
                (i.gate, i.sent, i.facts) = (None, None, None); // the next refresh looks for it again
                return;
            };
            let mut l = log::from_filter(&got, |id| Self::name(&i, id));
            {
                let mut f = self.facts.lock().unwrap();
                f.files(&mut l);
                l.extend(f.asked(&asked, |id| Self::name(&i, id)));
                if let Err(e) = f.save(&i.rules) {
                    eprintln!("{e}");
                }
            }
            if lost > i.lost {
                l.push(LogLine { time: log::time(log::now()), part: "file".into(), what: "lost".into(), times: lost - i.lost, ..Default::default() });
            }
            i.lost = lost;
            l
        };
        if let Err(e) = self.log.add(lines) {
            eprintln!("{e}");
        }
    }

    fn name(i: &Inner, id: u64) -> String {
        let app = i.built.apps.iter().find(|a| a.id == id).map(|a| a.name.clone());
        app.or_else(|| i.runs.iter().find(|r| r.id == id).map(|r| r.name.clone())).unwrap_or_default()
    }

    // ------------------------------------------------------------ the network

    /// Gives the network filter its lists if they changed, and writes down what it refused. Once a second, in a thread of its own.
    /// Without any list there is no network filter at all.
    pub fn network(&self) {
        let (want, good) = {
            let i = self.inner.lock().unwrap();
            (i.built.network.clone(), i.good)
        };
        let (wire, due) = {
            let n = self.net.lock().unwrap();
            // what failed is tried again every ten seconds
            (n.wire.clone(), good && n.sent.as_ref() != Some(&want) && (n.sent.is_some() || n.tried.is_none_or(|t| t.elapsed() > Duration::from_secs(10))))
        };
        if due {
            let rules = json!({"apps": want});
            let got = match wire {
                w if want.is_empty() => {
                    // it first: it could put a list back
                    drop((w, self.net.lock().unwrap().wire.take()));
                    (self.setup.network_off)().map(|_| None)
                }
                Some(w) => w.set_rules(&rules).map(|_| Some(w)), // with an error the old lists stay
                None => (self.setup.network)(&rules).map(Some),
            };
            let mut n = self.net.lock().unwrap();
            n.tried = Some(Instant::now());
            match got {
                Ok(w) => (n.wire, n.sent, n.reason) = (w, Some(want), String::new()),
                Err(e) => (n.sent, n.reason) = (None, e),
            }
        }
        if let Some(w) = &self.net.lock().unwrap().wire.clone() {
            if let Err(e) = self.log.add(w.log().iter().map(log::from_network).collect()) {
                eprintln!("{e}");
            }
        }
    }

    /// "loaded", also when no app has a list and there is nothing to do; or why connections are not limited.
    fn network_state(&self, want: &[Value]) -> String {
        let n = self.net.lock().unwrap();
        match &n.sent {
            _ if want.is_empty() => "loaded".into(),
            Some(s) if s == want => match n.wire.as_ref().and_then(|w| w.problem()) {
                None => "loaded".into(),
                Some(e) => format!("Connections may not be limited: {e}"),
            },
            _ if n.reason.is_empty() => "The network lists are being put in place.".into(),
            _ => format!("The network lists are not in force: {}", n.reason),
        }
    }

    /// Before a program of this app runs on: its connections are limited from the first moment, or it doesn't run.
    fn fence_network(&self, i: &Inner, pid: u32, app: u64) -> Res<()> {
        let Some(a) = i.built.network.iter().find(|a| a["id"] == app) else { return Ok(()) };
        let wire = {
            let n = self.net.lock().unwrap();
            n.wire.clone().filter(|_| n.sent.as_ref() == Some(&i.built.network))
        };
        match wire.ok_or("its network list is not in force yet. Try again in a moment.".to_string()).and_then(|w| w.fence(pid, app as u32)) {
            // here nothing would be refused anyway
            Err(_) if a["monitor"] == true || a["network"]["mode"] == "monitor" => Ok(()),
            r => r,
        }
    }

    /// The app that a command's caller belongs to: fenced in, or itself a command that runs for an app.
    fn calls_for(&self, i: &Inner, pid: u32) -> Option<u64> {
        match i.gate.as_ref().map(|g| g.facts_of(pid)) {
            Some(Ok(a)) => a.map(u64::from),
            _ => self.fenced(i, pid),
        }
    }

    /// A command for an app runs outside the fence, but what it asks about this PC counts as the app's question, and is refused like it.
    fn fence_command(&self, pid: u32, app: u64) -> Res<()> {
        let i = self.inner.lock().unwrap();
        match &i.gate {
            Some(g) if i.facts.is_some() => {
                // a run's rules stay until its commands have ended too
                if let Some(r) = i.runs.iter().find(|r| r.id == app) {
                    r.job.add(pid);
                }
                g.fence(pid, app as u32 | ONLY_FACTS)
            }
            _ => Ok(()), // nothing of this is refused now, for the app neither
        }
    }

    /// Which app is this program fenced in as? The filter knows. One from before it could be asked, or that doesn't answer just now: is it an app's program, or one of
    /// a run, or was it started by such a program? That misses one whose parent has ended.
    fn fenced(&self, i: &Inner, pid: u32) -> Option<u64> {
        if let Some(Ok(a)) = i.gate.as_ref().map(|g| g.app_of(pid)) {
            return a.map(u64::from);
        }
        win::line_up(pid).into_iter().find_map(|p| {
            if let Some(r) = i.runs.iter().find(|r| r.job.has(p)) {
                return Some(r.id);
            }
            let exe = crate::filter::real_path(&win::program_of(p)?).ok()?;
            i.built.apps.iter().find(|a| below(&a.program, &exe)).map(|a| a.id)
        })
    }

    // ------------------------------------------------------------ the pipe

    /// Waits for callers for ever, on both pipes.
    pub fn listen(self: &Arc<Self>) -> Res<()> {
        for (pipe, command) in [(self.setup.pipe.clone(), false), (self.setup.command_pipe.clone(), true)] {
            let (me, mut next) = (self.clone(), Duplex::new(&pipe, true)?);
            std::thread::spawn(move || loop {
                let there = next.connect();
                // the next end is there before this caller is served: nobody is turned away, and nobody else can take the name
                let new = loop {
                    match Duplex::new(&pipe, false) {
                        Ok(d) => break d,
                        Err(_) => std::thread::sleep(Duration::from_millis(200)),
                    }
                };
                let d = std::mem::replace(&mut next, new);
                if !there || me.callers.load(SeqCst) >= 200 {
                    continue;
                }
                me.callers.fetch_add(1, SeqCst);
                let me = me.clone();
                std::thread::spawn(move || {
                    if command { command::serve(&me, d) } else { me.serve(&d) }
                    me.callers.fetch_sub(1, SeqCst);
                });
            });
        }
        Ok(())
    }

    fn serve(&self, d: &Duplex) {
        let mut r = BufReader::new(d);
        let mut caller: Option<Caller> = None;
        while let Ok(Some(line)) = win::read_line(&mut r, crate::protocol::MAX_LINE) {
            let answer = (|| {
                let v: Value = serde_json::from_str(&line).map_err(|e| format!("the request can't be read: {e}"))?;
                let q = Request::from_json(&v)?;
                if caller.is_none() {
                    caller = Some(Caller::of(d)?);
                }
                let c = caller.as_ref().unwrap();
                if !c.runs() || self.fenced(&self.inner.lock().unwrap(), c.pid).is_some() {
                    return Err("A program in the sandbox may not talk to the service.".to_string());
                }
                if q == Request::Watch {
                    self.watch(d);
                    return Ok(Value::Null);
                }
                self.answer(q, c)
            })();
            let answer = match answer {
                Ok(Value::Null) => break,
                Ok(v) => v,
                Err(e) => failed(e),
            };
            if (&mut &*d).write_all(format!("{answer}\n").as_bytes()).is_err() {
                break;
            }
        }
        d.finish();
    }

    fn watch(&self, mut d: &Duplex) {
        let lines = self.log.watch();
        if d.write_all(b"{\"ok\":true}\n").is_err() {
            return;
        }
        loop {
            match lines.recv_timeout(Duration::from_secs(3)) {
                Ok(l) if d.write_all(l.as_bytes()).is_ok() => {}
                Err(RecvTimeoutError::Timeout) if !d.closed() => {}
                _ => return,
            }
        }
    }

    fn answer(&self, q: Request, c: &Caller) -> Res<Value> {
        Ok(match q {
            Request::Status => self.status().to_json(),
            Request::Rules => json!({"ok": true, "rules": rules::load(&self.rules_file())?}),
            Request::Facts => {
                let i = self.inner.lock().unwrap();
                let f = self.facts.lock().unwrap();
                let state = match (&i.gate, &i.facts) {
                    (None, _) => format!("Nothing is refused: {}", i.reason),
                    (_, Some(_)) => "loaded".into(),
                    _ => format!("Nothing is refused, because this version of the file filter doesn't know these facts: {}", i.facts_reason),
                };
                f.answer(&i.rules, &f.region(&i.rules, &(self.setup.country)()), &state)
            }
            Request::SetRules(new) => {
                if !c.admin {
                    return Err(NEEDS_ADMIN.into());
                }
                let mut i = self.inner.lock().unwrap();
                let new = rules::take(&rules::load(&self.rules_file())?, new)?;
                rules::save(&self.rules_file(), &new)?;
                self.apply(&mut i);
                json!({"ok": true, "rules": new, "problems": i.built.problems})
            }
            Request::Mine => {
                let _one = self.inner.lock().unwrap();
                match std::fs::read(self.own_file(c)?) {
                    Ok(b) => json!({"ok": true, "mine": serde_json::from_slice::<Value>(&b).map_err(|e| format!("your own settings can't be read: {e}"))?}),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({"ok": true, "mine": {}}),
                    Err(e) => return Err(format!("your own settings can't be read: {e}")),
                }
            }
            Request::SetMine(m) => {
                if serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?.len() > MAX_MINE {
                    return Err(format!("your own settings are larger than {} KB; nothing was saved", MAX_MINE / 1024));
                }
                let _one = self.inner.lock().unwrap();
                rules::save(&self.own_file(c)?, &m)?;
                json!({"ok": true})
            }
            Request::Log { since, max } => {
                let (lines, next) = self.log.read(since, max);
                json!({"ok": true, "lines": lines, "next": next})
            }
            Request::Watch => Value::Null,
            Request::Run { program, args, app } => json!({"ok": true, "pid": self.run(c, &program, &args, app)?}),
        })
    }

    /// users\<account number>.json. Whose it is comes from Windows, not from the request. Other users can't look into the folder.
    fn own_file(&self, c: &Caller) -> Res<PathBuf> {
        let d = self.setup.dir.join("users");
        if !d.is_dir() {
            win::private_folder(&d)?;
        }
        Ok(d.join(format!("{}.json", c.sid)))
    }

    pub fn status(&self) -> Status {
        let running = win::running();
        let i = self.inner.lock().unwrap();
        let (mut count, mut changed): (Vec<(u64, u32)>, Vec<(u64, String)>) = (vec![], vec![]);
        for a in &i.built.apps {
            let n = running.iter().filter(|p| below(&a.program, p)).count() as u32;
            // the same app for two users is one app; their programs may be the same files
            match count.iter_mut().find(|c| c.0 == a.id) {
                Some(c) if i.built.apps.iter().filter(|b| b.id == a.id && b.program == a.program).count() == 1 => c.1 += n,
                Some(_) => {}
                None => {
                    count.push((a.id, n));
                    changed.extend(rules::changed(&a.file).map(|t| (a.id, log::time(t))));
                }
            }
        }
        let s = i.gate.as_ref().map(|g| g.status());
        Status {
            filter: match &s {
                Some(Ok(_)) => "loaded".into(),
                Some(Err(e)) => format!("Files are not protected: {e}"),
                None => format!("Files are not protected: {}", i.reason),
            },
            code: match &s {
                Some(Ok(_)) => "loaded",
                None if i.reason == host::NOT_INSTALLED => "not-installed",
                None if i.reason == host::NOT_SIGNED => "not-signed",
                _ => "error",
            }.into(),
            running: count,
            changed,
            network: self.network_state(&i.built.network),
            fenced: s.and_then(|s| s.ok()).map_or(0, |s| s.0),
            version: env!("CARGO_PKG_VERSION").into(),
            problems: i.built.problems.clone(),
        }
    }

    // ------------------------------------------------------------ run in sandbox

    /// Starts a program fenced in. If that can't be done, it doesn't run.
    fn run(&self, c: &Caller, program: &str, args: &[String], app: Option<u64>) -> Res<u32> {
        if c.system {
            return Err("Only a signed-in user can start a program.".into());
        }
        if !program.to_lowercase().ends_with(".exe") || program.as_bytes().get(1..3) != Some(b":\\") {
            return Err(format!("{program} is not a program (.exe) with its full path."));
        }
        let program = std::fs::canonicalize(program).map_err(|e| format!("{program}: {e}"))?.to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let (own, file) = program.rsplit_once('\\').ok_or("no folder")?;
        let mut guard = self.inner.lock().unwrap();
        let i = &mut *guard;
        if i.gate.is_none() {
            self.apply(i);
        }
        if i.gate.is_none() {
            return Err(format!("It was not started, because it can't be fenced in: {}", i.reason));
        }
        if !i.good {
            return Err(format!("It was not started: {}", i.built.problems.join(" ")));
        }
        let (id, rules, name) = match app {
            Some(a) => (a, None, i.built.apps.iter().find(|x| x.id == a).ok_or(format!("It was not started: there is no app {a} that is switched on."))?.name.clone()),
            None => {
                while i.runs.iter().any(|r| r.id == i.next_run) || i.next_run > 65535 {
                    i.next_run = if i.next_run >= 65535 { FIRST_RUN_ID } else { i.next_run + 1 };
                }
                let id = i.next_run;
                i.next_run += 1;
                let personal = win::personal_folders(c.token()?);
                // from Downloads or the desktop: the program itself, not everything that lies beside it
                let alone = own.len() < 3 || personal.iter().any(|p| p.trim_end_matches('\\').eq_ignore_ascii_case(own));
                (id, Some(rules::for_run(id, if alone { &program } else { own })?), format!("{file} (run in sandbox)"))
            }
        };
        let paused = win::start_paused(c.token()?, &program, args, Some(own), None)?;
        let pid = paused.pid;
        i.runs.push(Run { id, name, program: program.clone(), pid, own: rules, job: Job::new()? });
        let gate = i.gate.as_ref().unwrap();
        let mut all = i.built.bytes.clone();
        all.extend(i.runs.iter().filter_map(|r| r.own.as_ref()).flatten());
        let fenced = gate.set_rules(&all);
        i.sent = Some(all);
        self.send_facts(i);
        let gate = i.gate.as_ref().unwrap();
        let fenced = fenced.and_then(|_| gate.fence(pid, id as u32));
        let gone = fenced.and_then(|_| self.fence_network(i, pid, id)).and_then(|_| paused.go(&i.runs.last().unwrap().job));
        if let Err(e) = gone {
            i.runs.pop();
            i.sent = None;
            return Err(format!("It was not started, because it can't be fenced in: {e}"));
        }
        self.note(i.runs.last().unwrap(), "started");
        Ok(pid)
    }

    /// Runs until `stop` says so: the log every second, the rules and the filter every five, or when `wake` is called.
    pub fn work(&self, wait: impl Fn(Duration) -> Wake) {
        self.refresh();
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                while !stop.load(SeqCst) {
                    self.network();
                    std::thread::sleep(Duration::from_secs(1));
                }
                *self.net.lock().unwrap() = Net::default(); // with the driver the lists stay, as the file rules do
            });
            self.files(wait);
            stop.store(true, SeqCst);
        });
    }

    fn files(&self, wait: impl Fn(Duration) -> Wake) {
        for n in 1u64.. {
            match wait(Duration::from_secs(1)) {
                Wake::Stop => break,
                Wake::Look => self.refresh(),
                Wake::Time if n % 5 == 0 => self.refresh(),
                Wake::Time => {}
            }
            self.collect();
        }
    }
}

pub enum Wake {
    Time,
    Look,
    Stop,
}
