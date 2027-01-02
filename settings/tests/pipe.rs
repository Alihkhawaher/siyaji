//! The program against a stand-in for the service on a real named pipe: made-up apps, made-up log lines.

use pcbash_settings::apply::{change, Saved};
use pcbash_settings::demo::Demo;
use pcbash_settings::facts::{Level, Verdict};
use pcbash_settings::link::{Link, NoFacts, Watch, KEEP};
use pcbash_settings::rules::{self, Answer, Mode, Rules};
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Serves `demo` at a pipe of its own.
fn serve(name: &str, demo: Arc<Mutex<Demo>>) -> String {
    let pipe = format!(r"\\.\pipe\pcbash-test-{}-{name}", std::process::id());
    pcbash_settings::demo::serve(&pipe, demo);
    pipe
}

fn until(what: &str, ok: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !ok() {
        assert!(Instant::now() < end, "too long: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn it_reads_everything_and_then_what_is_new() {
    let now = 1_800_000_000;
    let mut d = Demo::new(now);
    for i in 0..1200 {
        d.file(now + i, 2, "read", &format!("C:\\Work\\many\\{i}.txt"), false, 1);
    }
    let n = d.lines.len();
    let d = Arc::new(Mutex::new(d));
    let w = Watch::start(Link::Pipe(serve("read", d.clone())), KEEP, || {});
    until("the whole log", || w.known().caught_up);
    {
        let k = w.known();
        assert_eq!(k.lines.len(), n);
        assert!(k.lines.iter().zip(k.lines.iter().skip(1)).all(|(a, b)| a.n + 1 == b.n), "none twice, none missing");
        assert!(k.filter_loaded() && k.network_loaded());
        assert_eq!(k.rules.as_ref().unwrap().apps().len(), 3);
    }
    d.lock().unwrap().file(now + 5000, 1, "read", "C:\\Users\\sam\\.ssh", true, 1);
    until("the new line", || w.known().lines.len() == n + 1);
    d.lock().unwrap().filter = "stopped".into();
    until("the filter's end", || !w.known().filter_loaded());
    assert_eq!(w.known().details(), "stopped");
}

#[test]
fn a_log_that_began_again_is_read_again() {
    let d = Arc::new(Mutex::new(Demo::new(1_800_000_000)));
    let w = Watch::start(Link::Pipe(serve("again", d.clone())), KEEP, || {});
    until("the log", || w.known().caught_up);
    {
        let mut d = d.lock().unwrap();
        d.lines.clear();
        d.file(1_800_000_100, 1, "read", "C:\\x", true, 1);
    }
    until("the new log", || w.known().lines.len() == 1);
}

#[test]
fn a_change_is_saved_only_over_what_the_user_saw() {
    let d = Arc::new(Mutex::new(Demo::new(1_800_000_000)));
    let link = Link::Pipe(serve("save", d.clone()));
    let was = Rules(link.ask(&json!({ "do": "rules" })).unwrap()["rules"].clone());
    let mut new = was.clone();
    rules::answer(new.app_mut(1).unwrap(), "%USERPROFILE%\\Documents", Answer::Read);
    rules::set_mode(new.app_mut(2).unwrap(), Mode::Protect);

    d.lock().unwrap().admin = false;
    assert_eq!(change(&link, &was.0, &new.0), Saved::Error("needs-admin".into()));
    assert_eq!(d.lock().unwrap().rules, was.0, "nothing changed");

    d.lock().unwrap().admin = true;
    assert_eq!(change(&link, &was.0, &new.0), Saved::Yes);
    new.0["revision"] = json!(2);
    assert_eq!(d.lock().unwrap().rules, new.0, "saved, and the service counted");
    assert_eq!(change(&link, &was.0, &was.0), Saved::Changed, "someone else was faster");
    // and if it happens just between our question and our change, the service sees it
    let late = link.ask(&json!({ "do": "set-rules", "rules": was.0 }));
    assert_eq!(late, Err("changed".into()));
    assert_eq!(d.lock().unwrap().rules, new.0);
}

#[test]
fn nobody_there_is_not_protected() {
    let w = Watch::start(Link::Pipe(r"\\.\pipe\pcbash-test-nobody".into()), KEEP, || {});
    until("an answer", || w.known().status.is_some());
    assert!(!w.known().answering() && !w.known().filter_loaded());
    assert!(!w.known().details().is_empty());
}

#[test]
fn marks_are_kept_for_the_user() {
    let d = Arc::new(Mutex::new(Demo::new(1_800_000_000)));
    let w = Watch::start(Link::Pipe(serve("mine", d.clone())), KEEP, || {});
    until("the user's file", || w.known().mine == Some(json!({})));
    let m = pcbash_settings::log::mark_seen(&json!({}), &[(1, "C:\\X".into())], 5);
    assert!(w.link.ask(&json!({ "do": "set-mine", "mine": m })).is_ok());
    assert_eq!(d.lock().unwrap().mine, json!({ "seen": { "1": { "c:\\x": 5 } } }));
    until("the mark", || w.known().mine.as_ref() == Some(&m));
}

#[test]
fn region_and_consent_are_saved_and_taken_back() {
    let mut d = Demo::new(1_800_000_000);
    // what a later version may add
    d.rules["later"] = json!(7);
    d.rules["apps"][0]["consent"] = json!({ "something-new": "x" });
    d.rules["apps"][0]["odd"] = json!([1]);
    let d = Arc::new(Mutex::new(d));
    let w = Watch::start(Link::Pipe(serve("consent", d.clone())), KEEP, || {});
    until("the facts", || w.known().facts().is_some());
    let verdict = |app: u64, fact: &str| {
        w.look();
        let k = w.known();
        let (f, a) = (k.facts().unwrap(), k.rules.as_ref().unwrap().app(app).unwrap());
        f.verdict(f.fact(fact).unwrap(), a, Some(a))
    };
    let save = |change: &dyn Fn(&mut Rules)| {
        let was = Rules(w.link.ask(&json!({ "do": "rules" })).unwrap()["rules"].clone());
        let mut new = was.clone();
        change(&mut new);
        assert_eq!(change_(&w.link, &was, &new), Saved::Yes);
        assert_eq!(change_(&w.link, &was, &new), Saved::Changed, "not over what the user didn't see");
    };
    let consent = || d.lock().unwrap().rules["apps"][0]["consent"].clone();

    assert_eq!((verdict(1, "bios"), verdict(1, "hosts-file")), (Verdict::Told, Verdict::NoConsent), "consent is off");
    save(&|r| r.set_region("EU"));
    assert_eq!(verdict(1, "bios"), Verdict::NoConsent);
    assert!(w.known().facts().unwrap().chosen);

    save(&|r| {
        rules::set_consent(r.app_mut(1).unwrap(), "id", Some(true));
        rules::set_consent(r.app_mut(1).unwrap(), "bios", Some(false));
    });
    assert_eq!(consent(), json!({ "something-new": "x", "id": true, "bios": false }));
    assert_eq!((verdict(1, "disks"), verdict(1, "bios"), verdict(3, "disks")), (Verdict::Allowed, Verdict::SaidNo, Verdict::NoConsent), "only for this app");

    save(&|r| {
        rules::set_consent(r.app_mut(1).unwrap(), "id", None);
        rules::set_consent(r.app_mut(1).unwrap(), "bios", None);
        r.set_region("");
    });
    assert_eq!(consent(), json!({ "something-new": "x" }));
    assert_eq!(verdict(1, "bios"), Verdict::Told, "as Windows is set again");
    assert!(!w.known().facts().unwrap().chosen);

    save(&|r| rules::set_consent(r.app_mut(3).unwrap(), "id", Some(true)));
    save(&|r| rules::set_consent(r.app_mut(3).unwrap(), "id", None));
    let d = d.lock().unwrap();
    assert_eq!(d.rules["apps"][2]["consent"], json!({}), "the last answer is really gone");
    assert_eq!((&d.rules["later"], &d.rules["apps"][0]["odd"]), (&json!(7), &json!([1])));
}

fn change_(link: &Link, was: &Rules, new: &Rules) -> Saved {
    change(link, &was.0, &new.0)
}

#[test]
fn an_older_service_says_nothing_about_facts() {
    let mut d = Demo::new(1_800_000_000);
    d.old = true;
    let d = Arc::new(Mutex::new(d));
    let w = Watch::start(Link::Pipe(serve("old", d.clone())), KEEP, || {});
    until("the log", || w.known().caught_up);
    assert_eq!(w.known().facts, Some(Err(NoFacts::Old)));
    assert!(w.known().answering() && w.known().filter_loaded() && w.known().rules.is_some());
    d.lock().unwrap().old = false;
    until("the service after its update", || w.known().facts().is_some());
    assert_eq!(w.known().facts().unwrap().app(1).unwrap().level, Level::Noticeable);
}
