//! The service with a stand-in for the driver: no administrator rights, nothing installed. Its pipes have names of their own.
#![cfg(windows)]
use pcbash::filter::{Asked, Line, Res};
use pcbash::protocol::{self, Client, LogLine, Request, Status};
use pcbash::service::{command, win, Gate, Server, Setup, Wire};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

static FENCED: AtomicU32 = AtomicU32::new(0);
static FAILS: AtomicBool = AtomicBool::new(false);
static RULES: Mutex<Vec<u8>> = Mutex::new(vec![]);
static RUNS: Mutex<()> = Mutex::new(()); // the stand-in is there once

static FACTS: Mutex<Vec<u8>> = Mutex::new(vec![]);
static QUESTIONS: Mutex<Vec<Asked>> = Mutex::new(vec![]);
static FENCED_AS: AtomicU32 = AtomicU32::new(0);
/// The program that the stand-in says is a command for app 8
static COMMAND_OF: AtomicU32 = AtomicU32::new(0);

struct Fake;
impl Gate for Fake {
    fn set_rules(&self, r: &[u8]) -> Res<()> {
        *RULES.lock().unwrap() = r.to_vec();
        Ok(())
    }
    fn status(&self) -> Res<(u32, u32)> {
        Ok((7, 0))
    }
    fn log(&self) -> Res<Vec<Line>> {
        Ok(vec![])
    }
    fn fence(&self, pid: u32, app: u32) -> Res<()> {
        FENCED.store(pid, SeqCst);
        FENCED_AS.store(app, SeqCst);
        if FAILS.load(SeqCst) { Err("made-up refusal".into()) } else { Ok(()) }
    }
    fn app_of(&self, pid: u32) -> Res<Option<u32>> {
        match ASKED.load(SeqCst) {
            0 => Err("a filter that doesn't know the question".into()),
            p => Ok(Some(9).filter(|_| p == pid)),
        }
    }
    fn set_facts(&self, r: &[u8]) -> Res<()> {
        *FACTS.lock().unwrap() = r.to_vec();
        Ok(())
    }
    fn asked(&self) -> Res<Vec<Asked>> {
        Ok(std::mem::take(&mut *QUESTIONS.lock().unwrap()))
    }
    fn facts_of(&self, pid: u32) -> Res<Option<u32>> {
        match COMMAND_OF.load(SeqCst) {
            0 => self.app_of(pid),
            p => Ok(Some(8).filter(|_| p == pid)),
        }
    }
}

/// The program that the stand-in says is fenced in; 0: it can't be asked
static ASKED: AtomicU32 = AtomicU32::new(0);

/// A stand-in for the network filter: knows its lists, and reports one connection.
#[derive(Default)]
struct FakeNet(Mutex<Vec<serde_json::Value>>, Mutex<bool>);
static NET_FENCED: AtomicU32 = AtomicU32::new(0);
static NET_FAILS: AtomicBool = AtomicBool::new(false);
static NET_RUNS: AtomicBool = AtomicBool::new(false);
impl Wire for FakeNet {
    fn set_rules(&self, r: &serde_json::Value) -> Res<()> {
        self.0.lock().unwrap().push(r.clone());
        Ok(())
    }
    fn fence(&self, pid: u32, _: u32) -> Res<()> {
        NET_FENCED.store(pid, SeqCst);
        if NET_FAILS.load(SeqCst) { Err("made-up network refusal".into()) } else { Ok(()) }
    }
    fn log(&self) -> Vec<pcbash::network::Line> {
        if std::mem::replace(&mut *self.1.lock().unwrap(), true) {
            return vec![];
        }
        vec![pcbash::network::Line { time: 1_798_774_860_000, app: 1, name: "Cmd".into(), pid: None, program: "c:\\x\\git.exe".into(), address: "203.0.113.7".parse().unwrap(), port: 443,
            host: Some("s.example.com".into()), leads_to: Some("edge.other.example".into()), refused: true, times: 2 }]
    }
    fn problem(&self) -> Option<String> {
        None
    }
}
impl Drop for FakeNet {
    fn drop(&mut self) {
        NET_RUNS.store(false, SeqCst);
    }
}
fn net(r: &serde_json::Value) -> Res<Arc<dyn Wire>> {
    if NET_FAILS.load(SeqCst) {
        return Err("made-up: no network filter".into());
    }
    NET_RUNS.store(true, SeqCst);
    let n = FakeNet::default();
    n.set_rules(r)?;
    Ok(Arc::new(n))
}

struct Box1(Arc<Server>, String, PathBuf);
impl Drop for Box1 {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.2);
    }
}

fn server(name: &str, filter: fn() -> Res<Box<dyn Gate>>) -> Box1 {
    let id = format!("pcbash-test-{name}-{}", std::process::id());
    let dir = std::env::temp_dir().join(&id);
    let pipe = format!(r"\\.\pipe\{id}");
    let users = || vec![std::env::vars().map(|(k, v)| (k.to_uppercase(), v)).collect()];
    let s = Server::new(Setup { dir: dir.clone(), pipe: pipe.clone(), command_pipe: pipe.clone() + "-c", pcbash: env!("CARGO_BIN_EXE_pcbash").into(), filter, network: net, network_off: || Ok(()), users, country: || "SA".into() }).unwrap();
    s.refresh();
    s.listen().unwrap();
    Box1(s, pipe, dir)
}

fn no_filter() -> Res<Box<dyn Gate>> {
    Err("the file filter is not installed.".into())
}

#[test]
fn without_the_filter_it_answers_and_says_why() {
    let b = server("none", no_filter);
    let mut c = Client::connect(&b.1).unwrap();
    let s = Status::from_json(&c.ask(&Request::Status).unwrap());
    assert_eq!(s.code, "not-installed");
    assert!(!s.loaded() && s.filter.contains("not installed"), "{}", s.filter);
    assert_eq!(c.ask(&Request::Rules).unwrap()["rules"]["apps"], json!([]));
    let e = c.ask(&Request::Run { program: "C:\\Windows\\System32\\rundll32.exe".into(), args: vec![], app: None }).unwrap_err();
    assert!(e.contains("not started"), "{e}");
    // who calls is Windows' answer: these tests normally run without administrator rights
    match c.ask(&Request::SetRules(json!({"version": 1, "apps": []}))) {
        Err(e) => assert_eq!(e, protocol::NEEDS_ADMIN),
        Ok(_) => assert!(b.2.join("rules.json").exists()),
    }
}

#[test]
fn a_bad_request_gets_an_answer_and_the_next_one_works() {
    use std::io::{BufRead, BufReader, Write};
    let b = server("bad", no_filter);
    let mut f = BufReader::new(protocol::open(&b.1).unwrap());
    for bad in ["x\n", "{}\n", "{\"do\":\"format\"}\n"] {
        f.get_mut().write_all(bad.as_bytes()).unwrap();
        let mut t = String::new();
        f.read_line(&mut t).unwrap();
        assert!(t.starts_with("{\"error\""), "{t}");
    }
    f.get_mut().write_all(b"{\"do\":\"status\"}\n").unwrap();
    let mut t = String::new();
    f.read_line(&mut t).unwrap();
    assert!(t.contains("\"ok\":true"), "{t}");
}

#[test]
fn each_user_has_a_small_file_of_their_own() {
    let b = server("mine", no_filter);
    let mut c = Client::connect(&b.1).unwrap();
    assert_eq!(c.ask(&Request::Mine).unwrap()["mine"], json!({}));
    let m = json!({"seen": [3, 4], "language": "de"});
    c.ask(&Request::SetMine(m.clone())).unwrap();
    assert!(c.ask(&Request::SetMine(json!({"big": "x".repeat(protocol::MAX_MINE)}))).unwrap_err().contains("64 KB"));
    assert_eq!(Client::connect(&b.1).unwrap().ask(&Request::Mine).unwrap()["mine"], m, "what was too large replaced nothing");
    let files: Vec<String> = std::fs::read_dir(b.2.join("users")).unwrap().flatten().map(|f| f.file_name().into_string().unwrap()).collect();
    assert!(files.len() == 1 && files[0].starts_with("S-1-") && files[0].ends_with(".json"), "{files:?}");
    // rules in it are just text
    c.ask(&Request::SetMine(json!({"apps": [{"id": 1, "program": "C:\\a\\b", "folders": [{"path": "C:\\"}]}]}))).unwrap();
    b.0.refresh();
    assert_eq!(c.ask(&Request::Rules).unwrap()["rules"]["apps"], json!([]));
}

#[test]
fn a_caller_may_keep_the_service_from_acting_as_it() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::fs::OpenOptionsExt;
    let b = server("who", no_filter);
    // the settings program does this: the service can see who asks, and no more
    let mut f = BufReader::new(std::fs::OpenOptions::new().access_mode(0x0012_019B).security_qos_flags(0x10000).open(&b.1).unwrap());
    for (q, want) in [(json!({"do": "status"}), "\"ok\":true"), (json!({"do": "set-mine", "mine": {"a": 1}}), "\"ok\":true"), (json!({"do": "mine"}), "\"a\":1"), (json!({"do": "rules"}), "\"ok\":true"),
        (json!({"do": "run", "program": "C:\\Windows\\System32\\rundll32.exe"}), "\"ok\":false")] {
        f.get_mut().write_all(format!("{q}\n").as_bytes()).unwrap();
        let mut t = String::new();
        f.read_line(&mut t).unwrap();
        assert!(t.contains(want), "{q}: {t}");
    }
}

#[test]
fn a_watcher_sees_new_lines() {
    let b = server("watch", no_filter);
    let mut c = Client::connect(&b.1).unwrap();
    c.ask(&Request::Watch).unwrap();
    let line = |p: &str| LogLine { path: p.into(), part: "file".into(), what: "read".into(), times: 1, ..Default::default() };
    b.0.log.add(vec![line("C:\\a"), line("C:\\b")]).unwrap();
    assert_eq!(c.next().unwrap().unwrap()["path"], "C:\\a");
    assert_eq!(c.next().unwrap().unwrap()["path"], "C:\\b");
    let v = Client::connect(&b.1).unwrap().ask(&Request::Log { since: 2, max: 10 }).unwrap();
    assert_eq!((&v["lines"][0]["path"], &v["next"]), (&json!("C:\\b"), &json!(3)));
}

#[test]
fn a_program_is_fenced_in_before_it_runs_or_it_does_not_run() {
    let _one = RUNS.lock().unwrap();
    let b = server("run", || Ok(Box::new(Fake)));
    let mut c = Client::connect(&b.1).unwrap();
    let made = b.2.join("it ran.txt");
    let run = |args: Vec<String>| Request::Run { program: "C:\\Windows\\System32\\cmd.exe".into(), args, app: None };

    FAILS.store(true, SeqCst);
    let e = c.ask(&run(vec!["/c".into(), "echo".into(), "x".into(), ">".into(), made.to_str().unwrap().into()])).unwrap_err();
    assert!(e.contains("made-up refusal"), "{e}");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!made.exists() && win::program_of(FENCED.load(SeqCst)).is_none());

    FAILS.store(false, SeqCst);
    // rundll32 without arguments ends by itself and shows nothing
    let pid = c.ask(&Request::Run { program: "C:\\Windows\\System32\\rundll32.exe".into(), args: vec![], app: None }).unwrap()["pid"].as_u64().unwrap();
    assert_eq!(pid, FENCED.load(SeqCst) as u64);
    let t = String::from_utf16_lossy(&RULES.lock().unwrap().chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
    assert!(t.contains("\\Windows\\System32") && t.contains("\\Program Files"), "{t}");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    b.0.refresh();
    assert!(RULES.lock().unwrap().is_empty(), "the rules of an ended run stay");
    let (l, _) = b.0.log.read(0, 10);
    assert_eq!(l.iter().map(|l| (l["part"].as_str().unwrap(), l["what"].as_str().unwrap(), l["pid"].as_u64().unwrap())).collect::<Vec<_>>(), [("run", "started", pid), ("run", "ended", pid)]);
    assert!(l[0]["name"].as_str().unwrap().starts_with("rundll32.exe") && l[0]["app"] == l[1]["app"]);
    for (program, app) in [("C:\\Windows\\win.ini", None), ("cmd.exe", None), ("C:\\Windows\\System32\\rundll32.exe", Some(9))] {
        assert!(c.ask(&Request::Run { program: program.into(), args: vec![], app }).is_err(), "{program}");
    }
}

fn pcbash(b: &Box1, args: &[&str], input: &'static [u8]) -> (Res<i32>, String, String) {
    let (mut o, mut e) = (vec![], vec![]);
    let r = command::ask_on(&(b.1.clone() + "-c"), &args.iter().map(|x| x.to_string()).collect::<Vec<_>>(), input, &mut o, &mut e);
    (r, String::from_utf8(o).unwrap(), String::from_utf8(e).unwrap())
}

#[test]
fn the_command_runs_and_is_written_down() {
    let b = server("command", no_filter);
    let (code, o, e) = pcbash(&b, &["--ps", "[Console]::Out.Write('ä out'); [Console]::Error.Write('err'); exit 3"], b"");
    assert_eq!((code, o.as_str(), e.as_str()), (Ok(3), "ä out", "err"));
    let f = b.2.join("a b.txt");
    let f = f.to_str().unwrap();
    assert_eq!(pcbash(&b, &["write", f], "one \"two\"\n".as_bytes()).0, Ok(0));
    assert_eq!(pcbash(&b, &["edit", f, "\"two\"", "\\2\\ "], b"").0, Ok(0));
    assert_eq!(pcbash(&b, &["read", f], b"").1, "one \\2\\ \n");
    let (code, _, e) = pcbash(&b, &["read", "no-such-file"], b"");
    assert!(code == Ok(2) && e.contains("no-such-file"), "{e}");
    let (lines, _) = b.0.log.read(0, 100);
    assert_eq!(lines.iter().map(|l| l["what"].as_str().unwrap()).collect::<Vec<_>>(), ["run", "write", "edit", "read", "read"]);
    assert!(lines[0]["command"].as_str().unwrap().contains("ä out") && lines[1]["path"] == f && !lines[2]["command"].as_str().unwrap().contains("two"));
}

/// What the stand-in was told to do with a fact: 1 write down, 2 refuse. Empty: it has no rule for it.
fn told(value: &str) -> Vec<u16> {
    let w: Vec<u16> = FACTS.lock().unwrap().chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let (mut at, mut out) = (0, vec![]);
    while at < w.len() {
        let (k, v) = (w[at + 3] as usize / 2, w[at + 4] as usize / 2);
        if String::from_utf16_lossy(&w[at + 6 + k..at + 6 + k + v]) == value {
            out.push(w[at + 2]);
        }
        at += 6 + k + v;
    }
    out.dedup();
    out
}

#[test]
fn region_and_consent_decide_what_the_filter_refuses() {
    let _one = RUNS.lock().unwrap();
    let b = server("facts", || Ok(Box::new(Fake)));
    let rules = |r: serde_json::Value| {
        std::fs::write(b.2.join("rules.json"), r.to_string()).unwrap();
        b.0.refresh();
    };
    let app = |consent: serde_json::Value| json!([{"id": 1, "name": "A", "program": "C:\\No-such\\a.exe", "consent": consent}]);
    rules(json!({"apps": app(json!(null))}));
    assert_eq!(told("MACHINEGUID"), [1], "Windows says Saudi Arabia: it must be told");
    rules(json!({"region": "EU", "apps": app(json!(null))}));
    assert_eq!(told("MACHINEGUID"), [2]);
    rules(json!({"region": "EU", "apps": app(json!({"machine-guid": true}))}));
    assert_eq!(told("MACHINEGUID"), [1]);

    let mut name = [0u16; 260];
    "KEY".encode_utf16().enumerate().for_each(|(i, c)| name[i] = c);
    let bios = pcbash::facts::Points::new().list.iter().position(|p| p.id == "bios").unwrap() as u16;
    QUESTIONS.lock().unwrap().push(Asked { time: 134_432_484_600_000_000, pid: 0, more: 2, app: 1, fact: bios, kind: 1, length: 3, name });
    b.0.collect();
    let (l, _) = b.0.log.read(0, 10);
    assert_eq!((&l[0]["part"], &l[0]["fact"], &l[0]["refused"], &l[0]["times"], &l[0]["path"], &l[0]["name"]), (&json!("fact"), &json!("bios"), &json!(true), &json!(3), &json!("KEY"), &json!("A")));
    let f = Client::connect(&b.1).unwrap().ask(&Request::Facts).unwrap();
    assert_eq!((&f["region"], &f["chosen"], &f["suggested"], &f["state"]), (&json!("EU"), &json!(true), &json!("Saudi Arabia"), &json!("loaded")));
    let one = f["apps"][0]["facts"].as_array().unwrap().iter().find(|x| x["id"] == "bios").unwrap();
    assert_eq!((&one["answer"], &one["refused"], &f["apps"][0]["count"]), (&json!("no-consent"), &json!(3), &json!(1)));
    rules(json!({"apps": []}));
    assert!(FACTS.lock().unwrap().is_empty());
}

#[test]
fn a_command_counts_for_the_app_that_asked() {
    let _one = RUNS.lock().unwrap();
    let b = server("for-app", || Ok(Box::new(Fake)));
    FENCED_AS.store(0, SeqCst);
    assert_eq!(pcbash(&b, &["--ps", "exit 4"], b"").0, Ok(4));
    assert_eq!(FENCED_AS.load(SeqCst), 0, "nobody is fenced in: nothing to mark");
    ASKED.store(std::process::id(), SeqCst);
    assert_eq!(pcbash(&b, &["--ps", "exit 5"], b"").0, Ok(5));
    assert_eq!(FENCED_AS.load(SeqCst), 0x1_0009);
    // a command that calls pcbash again: it is not fenced in, but it still asks for the app
    COMMAND_OF.store(std::process::id(), SeqCst);
    assert_eq!(pcbash(&b, &["--ps", "exit 7"], b"").0, Ok(7));
    COMMAND_OF.store(0, SeqCst);
    assert_eq!(FENCED_AS.load(SeqCst), 0x1_0008);
    FAILS.store(true, SeqCst);
    let r = pcbash(&b, &["--ps", "exit 6"], b"").0;
    FAILS.store(false, SeqCst);
    ASKED.store(0, SeqCst);
    assert!(r.as_ref().is_err_and(|e| e.contains("made-up refusal")), "it ran without the mark: {r:?}");
}

#[test]
fn without_the_filter_the_facts_say_why() {
    let b = server("facts-none", no_filter);
    let f = Client::connect(&b.1).unwrap().ask(&Request::Facts).unwrap();
    assert!(f["state"].as_str().unwrap().contains("not installed") && f["regions"].as_array().unwrap().len() == 8 && f["apps"] == json!([]));
}

#[test]
fn a_large_output_and_input_arrive_whole() {
    let b = server("large", no_filter);
    let big: &'static [u8] = Box::leak((0..3_000_000u32).map(|i| b'a' + (i % 26) as u8).collect::<Vec<_>>().into_boxed_slice());
    let f = b.2.join("big");
    assert_eq!(pcbash(&b, &["write", f.to_str().unwrap()], big).0, Ok(0));
    let (code, o, e) = pcbash(&b, &["read", f.to_str().unwrap()], b"");
    assert!(o.as_bytes() == big, "{code:?} {} of {} {e}", o.len(), big.len());
}

#[test]
fn a_command_without_administrator_rights() {
    let b = server("rights", no_filter);
    let (_, o, _) = pcbash(&b, &["--ps", "([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators')"], b"");
    assert_eq!(o.trim(), "False");
}

#[test]
fn a_broken_rules_file_does_not_empty_the_filter() {
    let _one = RUNS.lock().unwrap();
    let id = format!("pcbash-test-broken-{}", std::process::id());
    let dir = std::env::temp_dir().join(&id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("rules.json"), "{ half").unwrap();
    *RULES.lock().unwrap() = b"of an earlier service".to_vec();
    let s = Server::new(Setup { dir: dir.clone(), pipe: String::new(), command_pipe: String::new(), pcbash: PathBuf::new(), filter: || Ok(Box::new(Fake)), network: net, network_off: || Ok(()), users: Vec::new, country: String::new }).unwrap();
    s.refresh();
    assert_eq!(*RULES.lock().unwrap(), b"of an earlier service");
    assert!(s.status().problems[0].contains("can't be read"), "{:?}", s.status().problems);
    std::fs::write(dir.join("rules.json"), r#"{"version":1,"apps":[]}"#).unwrap();
    s.refresh();
    assert!(RULES.lock().unwrap().is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

fn rules(mode: &str) -> String {
    json!({"version": 1, "apps": [{"id": 1, "name": "Cmd", "program": "C:\\Windows\\System32\\rundll32.exe", "network": {"mode": mode, "allow": ["s.example.com"]}}]}).to_string()
}

#[test]
fn the_network_filter_gets_its_lists_and_its_refusals_are_written_down() {
    let _one = RUNS.lock().unwrap();
    let b = server("net", || Ok(Box::new(Fake)));
    NET_RUNS.store(false, SeqCst); // another test's server never ends
    b.0.network();
    assert!(!NET_RUNS.load(SeqCst) && b.0.status().network == "loaded", "without a list there is nothing to do: {}", b.0.status().network);

    std::fs::write(b.2.join("rules.json"), rules("allow-list")).unwrap();
    b.0.refresh();
    assert_ne!(b.0.status().network, "loaded", "said before the lists are in place");
    b.0.network();
    assert!(NET_RUNS.load(SeqCst));
    assert_eq!(b.0.status().network, "loaded");
    let (l, _) = b.0.log.read(0, 10);
    assert_eq!(l.len(), 1);
    let want = json!({"part": "network", "what": "connect", "app": 1, "name": "Cmd", "host": "s.example.com", "address": "203.0.113.7", "port": 443, "leads-to": "edge.other.example", "refused": true, "times": 2, "path": "c:\\x\\git.exe"});
    for (k, v) in want.as_object().unwrap() {
        assert_eq!(&l[0][k], v, "{k}");
    }
    assert!(l[0]["n"].as_u64().unwrap() > 0);

    // a wrong name is told, and the file filter keeps the app closed
    std::fs::write(b.2.join("rules.json"), rules("allow-list").replace("s.example.com", "not a name")).unwrap();
    b.0.refresh();
    assert!(b.0.status().problems.iter().any(|p| p.contains("network list is not in force")), "{:?}", b.0.status().problems);

    std::fs::write(b.2.join("rules.json"), rules("open")).unwrap();
    b.0.refresh();
    b.0.network();
    assert!(!NET_RUNS.load(SeqCst), "the filter stays although no app has a list");
}

#[test]
fn an_app_with_a_list_does_not_run_if_its_connections_can_not_be_limited() {
    let _one = RUNS.lock().unwrap();
    let b = server("netrun", || Ok(Box::new(Fake)));
    std::fs::write(b.2.join("rules.json"), rules("allow-list")).unwrap();
    b.0.refresh();
    let mut c = Client::connect(&b.1).unwrap();
    let run = Request::Run { program: "C:\\Windows\\System32\\rundll32.exe".into(), args: vec![], app: Some(1) };

    NET_FAILS.store(true, SeqCst);
    b.0.network();
    assert!(b.0.status().network.contains("made-up: no network filter"), "{}", b.0.status().network);
    let e = c.ask(&run).unwrap_err();
    assert!(e.contains("not started") && e.contains("network list"), "{e}");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(win::program_of(FENCED.load(SeqCst)).is_none(), "it runs");

    NET_FAILS.store(false, SeqCst);
    std::fs::write(b.2.join("rules.json"), rules("allow-list").replace("s.example.com", "t.example.com")).unwrap();
    b.0.refresh();
    // the first try failed a moment ago, and the next one waits ten seconds
    std::thread::sleep(std::time::Duration::from_millis(10_100));
    b.0.network();
    let pid = c.ask(&run).unwrap()["pid"].as_u64().unwrap();
    assert_eq!((pid, pid), (FENCED.load(SeqCst) as u64, NET_FENCED.load(SeqCst) as u64));

    // the filter in place refuses this one program
    NET_FAILS.store(true, SeqCst);
    let e = c.ask(&run).unwrap_err();
    NET_FAILS.store(false, SeqCst);
    assert!(e.contains("made-up network refusal"), "{e}");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(win::program_of(NET_FENCED.load(SeqCst)).is_none(), "it runs");
}

#[test]
fn the_filter_says_who_is_fenced_in() {
    let _one = RUNS.lock().unwrap();
    let b = server("asked", || Ok(Box::new(Fake)));
    ASKED.store(1, SeqCst); // somebody else is
    assert!(Client::connect(&b.1).unwrap().ask(&Request::Status).is_ok());
    ASKED.store(std::process::id(), SeqCst);
    let e = Client::connect(&b.1).unwrap().ask(&Request::Status).unwrap_err();
    ASKED.store(0, SeqCst);
    assert!(e.contains("in the sandbox may not"), "{e}");
}
