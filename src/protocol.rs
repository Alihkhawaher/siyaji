//! What the programs say to the service: the pipe's requests, answers and the log line (docs/DESIGN.md). One JSON object per line, UTF-8.
//!
//!   let mut c = Client::connect(PIPE)?;
//!   let answer = c.ask(&Request::Status)?;      // the whole answer, or the service's "error"
//!
//! Open the pipe with `open()`, not with plain read and write: users may not make a pipe of the same name, and Windows counts the
//! right for that as a part of "write".
use serde_json::{json, Map, Value};
use std::fs::File;
use std::io::{BufRead, BufReader, Write};

pub const PIPE: &str = r"\\.\pipe\pcbash";
/// The way of the `pcbash` command, for agents behind the filter. It runs commands and nothing else.
pub const COMMAND_PIPE: &str = r"\\.\pipe\pcbash-command";
pub const NEEDS_ADMIN: &str = "needs-admin";
/// The answer to `set-rules` when the rules have a "revision" and somebody saved others meanwhile. Read them again first.
pub const CHANGED: &str = "changed";
/// The most one request or answer may be.
pub const MAX_LINE: usize = 4 * 1024 * 1024;
/// The most a user's own file may be (`mine`), as text.
pub const MAX_MINE: usize = 64 * 1024;
/// App numbers from here on belong to single runs ("Run in sandbox"); rules.json may not use them.
pub const FIRST_RUN_ID: u64 = 60000;

#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    Status,
    Rules,
    SetRules(Value),
    /// What may each app know about this PC, and what did it ask for?
    Facts,
    /// The caller's own small things: seen log lines, the language. Never rules; nothing in it opens a folder. {} if there is nothing yet.
    Mine,
    /// Replaces them. Needs no administrator.
    SetMine(Value),
    /// Lines with this number or a higher one.
    Log { since: u64, max: usize },
    Watch,
    Run { program: String, args: Vec<String>, app: Option<u64> },
}

impl Request {
    pub fn to_json(&self) -> Value {
        match self {
            Request::Status => json!({"do": "status"}),
            Request::Rules => json!({"do": "rules"}),
            Request::Facts => json!({"do": "facts"}),
            Request::SetRules(r) => json!({"do": "set-rules", "rules": r}),
            Request::Mine => json!({"do": "mine"}),
            Request::SetMine(m) => json!({"do": "set-mine", "mine": m}),
            Request::Log { since, max } => json!({"do": "log", "since": since, "max": max}),
            Request::Watch => json!({"do": "watch"}),
            Request::Run { program, args, app } => json!({"do": "run", "program": program, "args": args, "app": app}),
        }
    }

    pub fn from_json(v: &Value) -> Result<Request, String> {
        Ok(match v["do"].as_str().ok_or("the request has no \"do\"")? {
            "status" => Request::Status,
            "rules" => Request::Rules,
            "facts" => Request::Facts,
            "set-rules" => Request::SetRules(v.get("rules").ok_or("\"set-rules\" has no \"rules\"")?.clone()),
            "mine" => Request::Mine,
            "set-mine" => Request::SetMine(v.get("mine").filter(|m| m.is_object()).ok_or("\"set-mine\" needs \"mine\": { ... }")?.clone()),
            "log" => Request::Log { since: v["since"].as_u64().unwrap_or(0), max: v["max"].as_u64().unwrap_or(500).clamp(1, 5000) as usize },
            "watch" => Request::Watch,
            "run" => Request::Run {
                program: v["program"].as_str().ok_or("\"run\" has no \"program\"")?.into(),
                args: match &v["args"] {
                    Value::Null => vec![],
                    a => strings(a).ok_or("\"args\" must be a list of texts")?,
                },
                app: match &v["app"] {
                    Value::Null => None,
                    a => Some(a.as_u64().ok_or("\"app\" must be an app's number, or null")?),
                },
            },
            other => return Err(format!("\"{other}\" is not a request the service knows")),
        })
    }
}

pub fn strings(v: &Value) -> Option<Vec<String>> {
    v.as_array()?.iter().map(|x| x.as_str().map(String::from)).collect()
}

/// The answer to `status`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Status {
    /// "loaded", or why not, in plain words
    pub filter: String,
    /// The same as a fixed word: loaded, not-installed, not-signed, error
    pub code: String,
    pub network: String,
    pub fenced: u32,
    pub version: String,
    /// What in rules.json could not be used, in plain words. Empty: all of it is in force.
    pub problems: Vec<String>,
    /// For each app that is switched on: how many of its own programs run now, fenced in or not. (id, number)
    pub running: Vec<(u64, u32)>,
    /// When the app's program file last changed, like a log line's time. (id, time)
    pub changed: Vec<(u64, String)>,
}

impl Status {
    pub fn to_json(&self) -> Value {
        let running: Vec<Value> = self.running.iter().map(|(id, n)| match self.changed.iter().find(|c| c.0 == *id) {
            Some(c) => json!({"id": id, "running": n, "changed": c.1}),
            None => json!({"id": id, "running": n}),
        }).collect();
        json!({"ok": true, "filter": self.filter, "filter-code": self.code, "apps": running, "network": self.network, "fenced": self.fenced, "version": self.version, "problems": self.problems})
    }
    pub fn from_json(v: &Value) -> Status {
        let t = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let running = v["apps"].as_array().into_iter().flatten().filter_map(|a| Some((a["id"].as_u64()?, a["running"].as_u64()? as u32))).collect();
        let changed = v["apps"].as_array().into_iter().flatten().filter_map(|a| Some((a["id"].as_u64()?, a["changed"].as_str()?.to_string()))).collect();
        Status { changed, filter: t("filter"), code: t("filter-code"), running, network: t("network"), fenced: v["fenced"].as_u64().unwrap_or(0) as u32, version: t("version"), problems: strings(&v["problems"]).unwrap_or_default() }
    }
    pub fn loaded(&self) -> bool {
        self.filter == "loaded"
    }
}

pub fn failed(why: impl Into<String>) -> Value {
    json!({"ok": false, "error": why.into()})
}

/// One line of the log. `part`: fact (a telling fact was asked for, its name is in `fact`), file, network, command (something the `pcbash` command ran; its text is in `command`), or run ("Run in
/// sandbox": started, ended; `app` and `name` are those of this run, also in its file lines).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LogLine {
    pub n: u64,
    pub time: String,
    pub app: u64,
    pub name: String,
    pub pid: u32,
    pub part: String,
    pub what: String,
    pub path: String,
    pub refused: bool,
    pub times: u32,
    /// Everything else: host, address, port, leads-to, command, and what later versions add.
    pub more: Map<String, Value>,
}

impl LogLine {
    /// `n` comes first, so a file can be searched without reading whole lines.
    pub fn to_text(&self) -> String {
        let mut m = self.more.clone();
        for (k, v) in [("time", json!(self.time)), ("app", json!(self.app)), ("name", json!(self.name)), ("pid", json!(self.pid)), ("part", json!(self.part)),
            ("what", json!(self.what)), ("path", json!(self.path)), ("refused", json!(self.refused)), ("times", json!(self.times))] {
            m.insert(k.into(), v);
        }
        m.remove("n");
        format!("{{\"n\":{},{}", self.n, &Value::Object(m).to_string()[1..])
    }

    pub fn from_json(v: &Value) -> Option<LogLine> {
        let mut m = v.as_object()?.clone();
        let n = m.remove("n")?.as_u64()?;
        let mut num = |k: &str| m.remove(k).and_then(|x| x.as_u64()).unwrap_or(0);
        let (app, pid, times) = (num("app"), num("pid") as u32, num("times").max(1) as u32);
        let refused = m.remove("refused").and_then(|x| x.as_bool()).unwrap_or(false);
        let mut t = |k: &str| m.remove(k).and_then(|x| x.as_str().map(String::from)).unwrap_or_default();
        Some(LogLine { n, time: t("time"), name: t("name"), part: t("part"), what: t("what"), path: t("path"), app, pid, refused, times, more: m })
    }
}

/// Opens one of the service's pipes.
#[cfg(windows)]
pub fn open(pipe: &str) -> Result<File, String> {
    use std::os::windows::fs::OpenOptionsExt;
    for _ in 0..50 {
        // read and write, without the right to make another pipe of this name
        match std::fs::OpenOptions::new().access_mode(0x0012_019B).open(pipe) {
            Ok(f) => return Ok(f),
            Err(e) if e.raw_os_error() == Some(231) => std::thread::sleep(std::time::Duration::from_millis(40)), // busy
            Err(e) if e.raw_os_error() == Some(2) => return Err("The Siyaji service is not running.".into()),
            Err(e) if e.raw_os_error() == Some(5) => return Err("Windows does not let this program talk to the Siyaji service.".into()),
            Err(e) => return Err(format!("The Siyaji service can't be reached: {e}")),
        }
    }
    Err("The Siyaji service is busy. Try again.".into())
}

/// A connection to the service. After `Watch`, call `next()` for each new line.
#[cfg(windows)]
pub struct Client(BufReader<File>);

#[cfg(windows)]
impl Client {
    pub fn connect(pipe: &str) -> Result<Client, String> {
        open(pipe).map(|f| Client(BufReader::new(f)))
    }

    pub fn ask(&mut self, r: &Request) -> Result<Value, String> {
        let gone = |e: std::io::Error| format!("The Siyaji service stopped answering: {e}");
        self.0.get_mut().write_all(format!("{}\n", r.to_json()).as_bytes()).map_err(gone)?;
        let v = self.next()?.ok_or("The Siyaji service closed the connection without an answer.")?;
        if v["ok"] == false {
            return Err(v["error"].as_str().unwrap_or("The Siyaji service refused without a reason.").into());
        }
        Ok(v)
    }

    pub fn next(&mut self) -> Result<Option<Value>, String> {
        let mut t = String::new();
        match self.0.read_line(&mut t) {
            Ok(0) => Ok(None),
            Ok(_) => serde_json::from_str(&t).map(Some).map_err(|e| format!("The Siyaji service's answer can't be read: {e}")),
            Err(e) => Err(format!("The Siyaji service stopped answering: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_survives_the_pipe() {
        for r in [Request::Status, Request::Rules, Request::Facts, Request::Watch, Request::SetRules(json!({"version": 1, "apps": []})), Request::Mine, Request::SetMine(json!({"a": [1]})), Request::Log { since: 7, max: 20 },
            Request::Run { program: "C:\\a b\\x.exe".into(), args: vec!["ä \"q\"".into()], app: None }, Request::Run { program: "C:\\x.exe".into(), args: vec![], app: Some(3) }] {
            let t = r.to_json().to_string();
            assert!(!t.contains('\n'));
            assert_eq!(Request::from_json(&serde_json::from_str(&t).unwrap()).unwrap(), r);
        }
        for bad in [json!({}), json!({"do": "format"}), json!({"do": "run"}), json!({"do": "set-rules"}), json!({"do": "set-mine"}), json!({"do": "set-mine", "mine": [1]}), json!({"do": "run", "program": "x", "app": "1"}), json!({"do": "run", "program": "x", "args": [1]})] {
            assert!(Request::from_json(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_status_survives_the_pipe() {
        let s = Status { filter: "loaded".into(), code: "loaded".into(), running: vec![(1, 3), (4, 0)], changed: vec![(4, "2027-01-01T00:00:00Z".into())], problems: vec!["x".into()], fenced: 2, ..Default::default() };
        assert_eq!(Status::from_json(&s.to_json()), s);
    }

    #[test]
    fn a_log_line_survives_and_starts_with_its_number() {
        let mut l = LogLine { n: 123, time: "2027-01-01T03:41:00Z".into(), app: 1, name: "Claude".into(), pid: 4711, part: "network".into(), what: "connect".into(), refused: true, times: 3, ..Default::default() };
        l.more.insert("host".into(), json!("a.example"));
        let t = l.to_text();
        assert!(t.starts_with("{\"n\":123,"), "{t}");
        assert_eq!(LogLine::from_json(&serde_json::from_str(&t).unwrap()).unwrap(), l);
    }
}
