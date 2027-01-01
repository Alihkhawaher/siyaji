//! The program against a stand-in for the service on a real named pipe: made-up apps, made-up log lines.

use pcbash_settings::apply::{change, Saved};
use pcbash_settings::demo::Demo;
use pcbash_settings::link::{Link, Watch};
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
    let w = Watch::start(Link::Pipe(serve("read", d.clone())), || {});
    until("the whole log", || w.known().caught_up);
    {
        let k = w.known();
        assert_eq!(k.lines.len(), n);
        assert!(k.lines.windows(2).all(|x| x[0].n + 1 == x[1].n), "none twice, none missing");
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
    let w = Watch::start(Link::Pipe(serve("again", d.clone())), || {});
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
    let w = Watch::start(Link::Pipe(r"\\.\pipe\pcbash-test-nobody".into()), || {});
    until("an answer", || w.known().status.is_some());
    assert!(!w.known().answering() && !w.known().filter_loaded());
    assert!(!w.known().details().is_empty());
}

#[test]
fn marks_are_kept_for_the_user() {
    let d = Arc::new(Mutex::new(Demo::new(1_800_000_000)));
    let w = Watch::start(Link::Pipe(serve("mine", d.clone())), || {});
    until("the user's file", || w.known().mine == Some(json!({})));
    let m = pcbash_settings::log::mark_seen(&json!({}), &[(1, "C:\\X".into())], 5);
    assert!(w.link.ask(&json!({ "do": "set-mine", "mine": m })).is_ok());
    assert_eq!(d.lock().unwrap().mine, json!({ "seen": { "1": { "c:\\x": 5 } } }));
    until("the mark", || w.known().mine.as_ref() == Some(&m));
}
