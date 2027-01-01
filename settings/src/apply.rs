//! Changing the rules needs an administrator. The window itself never runs as one: it starts this program a second time, elevated,
//! for this one change, and that one ends at once.
//!
//! The change lies in a file that the window keeps open, so that nobody else can change it between the click and the question.
//! It also holds the rules that the user saw: if they changed since, nothing is saved.

use crate::{link::Link, rules::Rules};
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub enum Saved {
    Yes,
    /// the user said no to Windows' question
    NotAllowed,
    /// someone else changed the rules
    Changed,
    Error(String),
}

/// Does it with the rights this program has now.
pub fn change(link: &Link, was: &Value, rules: &Value) -> Saved {
    match link.ask(&json!({ "do": "rules" })) {
        Err(e) => return Saved::Error(e),
        Ok(v) if v["rules"] != *was => return Saved::Changed,
        Ok(_) => {}
    }
    match link.ask(&json!({ "do": "set-rules", "rules": rules })) {
        Ok(_) => Saved::Yes,
        // somebody saved between our question and our change: the service compares the "revision" in the rules
        Err(e) if e == "changed" => Saved::Changed,
        Err(e) => Saved::Error(e),
    }
}

/// `--apply FILE`, elevated. The exit code is the answer: an elevated program writes nothing into a folder of the user.
pub fn apply_file(file: &str) -> i32 {
    let Some(v) = std::fs::read_to_string(file).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { return 11 };
    match change(&Link::Pipe(crate::link::PIPE.into()), &v["was"], &v["rules"]) {
        Saved::Yes => 0,
        Saved::Changed => 10,
        _ => 12,
    }
}

/// From the window: asks Windows, waits for the second program. Call it on a thread of its own.
pub fn save(link: &Link, was: &Rules, rules: &Rules) -> Saved {
    if let Link::Demo(_) = link {
        return change(link, &was.0, &rules.0);
    }
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;
    let file = std::env::temp_dir().join(format!("pcbash-change-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let text = json!({ "was": was.0, "rules": rules.0 }).to_string();
    // others may only read it while this handle is open
    let held = std::fs::OpenOptions::new().write(true).create_new(true).share_mode(1).open(&file);
    let out = match held {
        Err(e) => Saved::Error(e.to_string()),
        Ok(mut f) => match f.write_all(text.as_bytes()).and_then(|_| f.flush()) {
            Err(e) => Saved::Error(e.to_string()),
            Ok(()) => match crate::win::run_elevated(&format!("--apply \"{}\"", file.display())) {
                Ok(0) => Saved::Yes,
                Ok(10) => Saved::Changed,
                Ok(_) => Saved::Error(crate::text::t("saving-refused").into()),
                Err(None) => Saved::NotAllowed,
                Err(Some(e)) => Saved::Error(e),
            },
        },
    };
    let _ = std::fs::remove_file(&file);
    out
}

/// `--start-service`, elevated.
pub fn start_service() -> i32 {
    use std::os::windows::process::CommandExt;
    let sc = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()) + "\\System32\\sc.exe";
    std::process::Command::new(sc).args(["start", "pcbash-service"]).creation_flags(0x0800_0000).status().ok().and_then(|s| s.code()).unwrap_or(1)
}
