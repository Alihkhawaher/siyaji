//! A stand-in for the service, with a made-up user, made-up apps and made-up log lines. For `--demo` and for the tests.

use serde_json::{json, Value};

pub struct Demo {
    pub rules: Value,
    pub lines: Vec<Value>,
    pub filter: String,
    /// the user's own file
    pub mine: Value,
    /// false: a change is answered with "needs-admin"
    pub admin: bool,
    /// true: nobody answers
    pub dead: bool,
}

pub const U: &str = "C:\\Users\\sam";

impl Default for Demo {
    fn default() -> Self {
        Demo::new(chrono::Utc::now().timestamp())
    }
}

impl Demo {
    pub fn empty() -> Demo {
        Demo { rules: json!({ "version": 1, "apps": [] }), lines: vec![], filter: "loaded".into(), mine: json!({}), admin: true, dead: false }
    }

    pub fn new(now: i64) -> Demo {
        let mut d = Demo::empty();
        d.rules = json!({ "version": 1, "revision": 1, "next-id": 4, "apps": [
            { "id": 1, "name": "Claude", "program": format!("{U}\\AppData\\Local\\AnthropicClaude"), "enabled": true, "monitor": false, "notify": true,
              "folders": [ { "path": "%APPDATA%\\Claude", "write": true }, { "path": "%LOCALAPPDATA%\\Claude", "write": true }, { "path": "%TEMP%", "write": true },
                { "path": "C:\\Work\\shared", "write": false } ],
              "never": [ "%USERPROFILE%\\.ssh", "%USERPROFILE%\\.gnupg", "%LOCALAPPDATA%\\Google\\Chrome\\User Data", "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data" ],
              "network": { "mode": "allow-list", "allow": [ "api.anthropic.com", "claude.ai" ] } },
            { "id": 2, "name": "Codex", "program": "C:\\Program Files\\WindowsApps\\OpenAI.Codex", "enabled": true, "monitor": true, "notify": false,
              "folders": [], "never": [ "%USERPROFILE%\\.ssh", "%USERPROFILE%\\.gnupg" ], "network": { "mode": "open", "allow": [] } },
            { "id": 3, "name": "Notes", "program": "D:\\Tools\\Notes\\notes.exe", "enabled": false, "monitor": false, "notify": false, "folders": [], "never": [] }
        ] });
        // minutes ago, app, what, path, refused, times
        let u = |p: &str| format!("{U}\\{p}");
        for (ago, app, what, path, refused, times) in [
            (2900, 1, "read", u("Documents"), true, 1),
            (2890, 1, "read", u(".bashrc"), true, 1),
            (1500, 1, "read", u(".gitconfig"), true, 2),
            (1480, 2, "read", "C:\\".into(), false, 3),
            (1479, 2, "read", U.into(), false, 2),
            (1478, 2, "change", u("AppData\\Roaming\\Codex\\state.json"), false, 41),
            (1478, 2, "change", u("AppData\\Local\\Codex\\Cache\\index"), false, 118),
            (1477, 2, "change", u("AppData\\Local\\Temp\\codex-1\\a.tmp"), false, 22),
            (1476, 2, "read", u(".codex\\config.toml"), false, 6),
            (1475, 2, "read", u(".ssh\\config"), true, 2),
            (1474, 2, "read", u("AppData\\Local\\Google\\Chrome\\User Data\\Default\\Extensions"), false, 4),
            (1473, 2, "read", u("AppData\\Local\\Microsoft\\Edge\\User Data\\Default\\Extensions"), false, 4),
            (1470, 2, "read", u("Documents\\Taxes 2026.pdf"), false, 1),
            (1470, 2, "read", u("Documents\\Letters\\Landlord.docx"), false, 1),
            (1470, 2, "read", u("Documents\\budget.xlsx"), false, 1),
            (1469, 2, "read", u("Desktop"), false, 2),
            (1469, 2, "read", u("Downloads\\setup.exe"), false, 1),
            (1468, 2, "read", u(".bashrc"), false, 1),
            (1468, 2, "read", u(".bash_profile"), false, 1),
            (1467, 2, "read", u(".gitconfig"), false, 9),
            (1466, 2, "read", u("AppData\\Roaming\\Code\\User\\settings.json"), false, 1),
            (1300, 2, "change", "C:\\Work\\website\\index.html".into(), false, 7),
            (1299, 2, "read", "C:\\Work\\website\\css\\main.css".into(), false, 3),
            (90, 2, "read", "D:\\Backup\\2026".into(), false, 1),
            (61, 1, "read", "C:\\".into(), true, 2),
            (60, 1, "read", u("AppData\\Local\\Microsoft\\Edge\\User Data\\Default\\Extensions"), true, 4),
            (60, 1, "read", u("AppData\\Local\\Google\\Chrome\\User Data\\Default\\Extensions"), true, 4),
            (44, 1, "read", u(".ssh"), true, 3),
            (43, 1, "read", u(".gnupg"), true, 1),
            (42, 1, "read", u(".bash_profile"), true, 1),
            (30, 1, "read", u("Desktop"), true, 2),
            (29, 1, "read", u("Downloads"), true, 2),
            (12, 1, "change", "C:\\Work\\shared\\plan.txt".into(), true, 1),
            (9, 1, "read", u("Documents"), true, 2),
            (3, 1, "not-recognised", u("AppData\\Roaming\\Example\\pipe"), true, 1),
        ] {
            d.file(now - ago * 60, app, what, &path, refused, times);
        }
        for (ago, app, host, end, address, refused, times) in [
            (1465, 2, "api.openai.com", None, "192.0.2.10", false, 30),
            (1464, 2, "cdn.example.com", Some("edge.other-company.example"), "198.51.100.4", false, 2),
            (58, 1, "api.anthropic.com", None, "192.0.2.20", false, 12),
            (57, 1, "s-cdn.example.com", Some("b-0.hexagon-cdn.com"), "203.0.113.7", true, 2),
        ] {
            d.net(now - ago * 60, app, host, end, address, refused, times);
        }
        for (ago, what) in [(200, "started"), (196, "ended")] {
            d.lines.push(json!({ "n": 0, "time": Demo::time(now - ago * 60), "app": 60001, "name": "setup.exe", "pid": 812, "part": "run", "what": what, "path": "", "refused": false, "times": 1 }));
        }
        d.lines.push(json!({ "n": 0, "time": Demo::time(now - 198 * 60), "app": 60001, "name": "setup.exe", "pid": 812, "part": "file", "what": "read", "path": u("Documents"), "refused": true, "times": 1 }));
        d.sort();
        d
    }

    fn name(&self, app: u64) -> String {
        self.rules["apps"].as_array().unwrap().iter().find(|a| a["id"] == app).map_or("?".into(), |a| a["name"].as_str().unwrap().into())
    }

    fn time(t: i64) -> String {
        chrono::DateTime::from_timestamp(t, 0).unwrap().format("%Y-%m-%dT%H:%M:%SZ").to_string()
    }

    pub fn file(&mut self, time: i64, app: u64, what: &str, path: &str, refused: bool, times: u64) {
        let n = self.lines.len() + 1;
        self.lines.push(json!({ "n": n, "time": Demo::time(time), "app": app, "name": self.name(app), "pid": 4711, "part": "file", "what": what, "path": path, "refused": refused, "times": times }));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn net(&mut self, time: i64, app: u64, host: &str, end: Option<&str>, address: &str, refused: bool, times: u64) {
        let n = self.lines.len() + 1;
        let mut l = json!({ "n": n, "time": Demo::time(time), "app": app, "name": self.name(app), "pid": 4711, "part": "network", "what": "connect", "path": "", "host": host, "address": address,
            "port": 443, "refused": refused, "times": times });
        if let Some(e) = end {
            l["leads-to"] = json!(e);
        }
        self.lines.push(l);
    }

    /// By time, and numbered again.
    fn sort(&mut self) {
        self.lines.sort_by_key(|l| l["time"].as_str().unwrap().to_string());
        for (i, l) in self.lines.iter_mut().enumerate() {
            l["n"] = json!(i + 1);
        }
    }

    pub fn answer(&mut self, q: &Value) -> Value {
        let no = |e: &str| json!({ "ok": false, "error": e });
        if self.dead {
            return no("the service isn't running");
        }
        match q["do"].as_str() {
            Some("status") => json!({ "ok": true, "filter": self.filter, "filter-code": if self.filter == "loaded" { "loaded" } else { "not-signed" }, "apps": [{ "id": 1, "running": 3 }, { "id": 2, "running": 2 }], "network": "loaded", "fenced": 9, "version": "demo", "problems": [] }),
            Some("rules") => json!({ "ok": true, "rules": self.rules }),
            Some("mine") => json!({ "ok": true, "mine": self.mine }),
            Some("set-mine") => {
                self.mine = q["mine"].clone();
                json!({ "ok": true })
            }
            Some("set-rules") if !self.admin => no("needs-admin"),
            Some("set-rules") if q["rules"]["revision"].is_u64() && q["rules"]["revision"] != self.rules["revision"] => no("changed"),
            Some("set-rules") => {
                let n = self.rules["revision"].as_u64().unwrap_or(0) + 1;
                self.rules = q["rules"].clone();
                self.rules["revision"] = json!(n);
                json!({ "ok": true })
            }
            Some("log") => {
                let (since, max) = (q["since"].as_u64().unwrap_or(0), q["max"].as_u64().unwrap_or(500) as usize);
                let lines: Vec<&Value> = self.lines.iter().filter(|l| l["n"].as_u64() >= Some(since)).take(max).collect();
                // the next line after the last one given, as the service does it
                let next = lines.last().map_or((self.lines.len() as u64 + 1).min(since.max(1)), |l| l["n"].as_u64().unwrap() + 1);
                json!({ "ok": true, "lines": lines, "next": next })
            }
            _ => no("unknown request"),
        }
    }
}

/// Answers at a real pipe, one line in, one line out, like the service. Comes back when the pipe is there.
pub fn serve(pipe: &str, demo: std::sync::Arc<std::sync::Mutex<Demo>>) {
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::io::FromRawHandle;
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, NAMED_PIPE_MODE};
    let p = windows::core::HSTRING::from(pipe);
    let (ready, go) = std::sync::mpsc::channel();
    std::thread::spawn(move || loop {
        let f = unsafe {
            let h = CreateNamedPipeW(&p, PIPE_ACCESS_DUPLEX, NAMED_PIPE_MODE(0), 8, 65536, 65536, 0, None);
            if h.is_invalid() {
                return;
            }
            let _ = ready.send(());
            // an error here means that somebody was faster than we were: also connected
            let _ = ConnectNamedPipe(h, None);
            std::fs::File::from_raw_handle(h.0)
        };
        let mut f = BufReader::new(f);
        let mut line = String::new();
        if f.read_line(&mut line).is_ok() {
            let Ok(q) = serde_json::from_str::<Value>(&line) else { continue };
            let a = demo.lock().unwrap().answer(&q);
            let _ = f.get_mut().write_all(format!("{a}\n").as_bytes());
            // until the other end has read it
            let _ = f.read_line(&mut String::new());
        }
    });
    let _ = go.recv();
}
