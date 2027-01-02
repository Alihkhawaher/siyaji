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
    /// true: a service from before, which doesn't know the telling facts
    pub old: bool,
    /// whose rules count by Windows' setting
    pub suggested: String,
    /// "loaded", or why no fact is refused
    pub facts: String,
}

pub const U: &str = "C:\\Users\\sam";

impl Default for Demo {
    fn default() -> Self {
        Demo::new(chrono::Utc::now().timestamp())
    }
}

impl Demo {
    pub fn empty() -> Demo {
        Demo { rules: json!({ "version": 1, "apps": [] }), lines: vec![], filter: "loaded".into(), mine: json!({}), admin: true, dead: false, old: false, suggested: "Saudi Arabia".into(), facts: "loaded".into() }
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
        const NT: &str = "HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
        const TCP: &str = "HKLM\\SYSTEM\\CurrentControlSet\\Services\\Tcpip\\Parameters";
        for (ago, app, fact, path, refused, times) in [
            (1502, 1, "windows-version", format!("{NT} > CurrentBuild"), false, 6),
            (1502, 1, "graphics", "HKLM\\SOFTWARE\\Microsoft\\DirectX".into(), false, 2),
            (1501, 1, "machine-guid", "HKLM\\SOFTWARE\\Microsoft\\Cryptography > MachineGuid".into(), false, 2),
            (1501, 1, "bios", "HKLM\\HARDWARE\\DESCRIPTION\\System\\BIOS > SystemManufacturer".into(), false, 1),
            (1500, 1, "antivirus", "HKLM\\SOFTWARE\\Microsoft\\Windows Defender".into(), false, 1),
            (1473, 2, "network-cards", format!("{TCP}\\Interfaces\\{{1}}"), false, 8),
            (59, 1, "machine-guid", "HKLM\\SOFTWARE\\Microsoft\\Cryptography > MachineGuid".into(), false, 1),
            (26, 1, "network-cards", format!("{TCP}\\Interfaces\\{{1}}"), true, 12),
            (25, 1, "installed-programs", "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall".into(), true, 1),
            (24, 1, "system-report", "C:\\Windows\\System32\\systeminfo.exe".into(), true, 1),
        ] {
            d.fact(now - ago * 60, app, fact, &path, refused, times);
        }
        for (ago, what) in [(200, "started"), (196, "ended")] {
            d.lines.push(json!({ "n": 0, "time": Demo::time(now - ago * 60), "app": 60001, "name": "setup.exe", "pid": 812, "part": "run", "what": what, "path": "", "refused": false, "times": 1 }));
        }
        d.lines.push(json!({ "n": 0, "time": Demo::time(now - 198 * 60), "app": 60001, "name": "setup.exe", "pid": 812, "part": "file", "what": "read", "path": u("Documents"), "refused": true, "times": 1 }));
        d.sort();
        d
    }

    /// A made-up working day with Codex in monitor mode, for the timeline: starts, tasks, notes.
    pub fn day(now: i64) -> Demo {
        let mut d = Demo::new(now);
        let u = |p: &str| format!("{U}\\{p}");
        for start in [520, 300, 131, 48] {
            let at = now - start * 60;
            for (s, what, path, times) in [(0, "change", u("AppData\\Roaming\\Codex\\state.json"), 40), (1, "read", u(".codex\\config.toml"), 6), (2, "read", u(".vscode\\extensions"), 1), (2, "read", u(".cursor\\mcp.json"), 2),
                (3, "read", u("AppData\\Local\\Microsoft\\Edge\\User Data\\Default\\Preferences"), 2), (4, "read", u("Documents"), 2), (4, "read", u("Desktop"), 1), (5, "read", "C:\\Work\\website\\.git\\config".into(), 4)] {
                d.file(at + s, 2, what, &path, false, times);
            }
            for (s, host, times) in [(2, "app.example.com", 9), (3, "api.openai.com", 4), (40, "app.example.com", 3)] {
                d.net(at + s, 2, host, None, "192.0.2.10", false, times);
            }
            d.fact(at + 1, 2, "machine-guid", "HKLM\\SOFTWARE\\Microsoft\\Cryptography > MachineGuid", false, 2);
            d.fact(at + 2, 2, "bios", "HKLM\\HARDWARE\\DESCRIPTION\\System\\BIOS > SystemManufacturer", false, 1);
        }
        for (start, files) in [(290, 14), (122, 26), (41, 9)] {
            let at = now - start * 60;
            for i in 0..files {
                let what = if i % 5 == 4 { "change" } else { "read" };
                d.file(at + i * 9, 2, what, &format!("C:\\Work\\website\\src\\page{}.html", i % 11), false, 1 + i as u64 % 3);
            }
            d.file(at + 20, 2, "read", "C:\\Work\\invoices", false, 1);
            d.file(at + 21, 2, "read", &u(".ssh\\config"), true, 1);
            d.net(at + 4, 2, "api.example.com", None, "192.0.2.10", false, 12);
            d.net(at + 90, 2, "cdn.example.com", None, "198.51.100.4", false, 2);
        }
        for (start, text, arabic) in [(520, "Started, nothing typed", "شغّلته ولم أكتب شيئًا"), (290, "Task: change one price", "المهمة: تغيير سعر واحد"), (122, "Task: check the whole site", "المهمة: فحص الموقع كله"),
            (41, "Task: fix the menu", "المهمة: إصلاح القائمة")] {
            let text = if crate::text::rtl() { arabic } else { text };
            d.mine = crate::timeline::add_note(&d.mine, 2, now - start * 60, text);
        }
        d.sort();
        d
    }

    /// A long log: `n` lines of 30 days, to measure with.
    pub fn busy(now: i64, n: usize) -> Demo {
        let mut d = Demo::new(now);
        let places = ["Documents\\Letters", ".vscode", "AppData\\Roaming\\Codex", "AppData\\Local\\Google\\Chrome\\User Data\\Default", ".ssh", "Desktop", "AppData\\Roaming\\Zed"];
        d.lines.reserve(n);
        for i in 0..n {
            // busy for a while, then quiet
            let time = now - 30 * 86400 + (i as i64 * 30 * 86400 / n as i64) / 7200 * 7200 + (i as i64 * 7 / 10) % 5400;
            match i % 10 {
                0 => d.net(time, 2, ["api.openai.com", "app.example.com", "cdn.example.com"][i / 10 % 3], None, "192.0.2.10", false, 1),
                1 => d.fact(time, 2, ["bios", "machine-guid", "graphics"][i / 10 % 3], "", false, 1),
                2 | 3 => d.file(time, 2, "read", &format!("C:\\Work\\site{}\\src\\file{}.ts", i % 7, i % 977), false, 1),
                x => d.file(time, 2, if x == 4 { "change" } else { "read" }, &format!("{U}\\{}\\file{}.txt", places[i / 10 % 7], i % 1301), false, 1),
            }
        }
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

    pub fn fact(&mut self, time: i64, app: u64, fact: &str, path: &str, refused: bool, times: u64) {
        let n = self.lines.len() + 1;
        self.lines.push(json!({ "n": n, "time": Demo::time(time), "app": app, "name": self.name(app), "pid": 4711, "part": "fact", "what": "asked", "fact": fact, "path": path, "refused": refused, "times": times }));
    }

    /// The answer to "facts", from the service's own list and the made-up log.
    fn facts(&self) -> Value {
        static LIST: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
        let list = LIST.get_or_init(|| serde_json::from_str(include_str!("../../src/facts/points.json")).expect("points.json"));
        const GROUPS: [&str; 8] = ["basic", "id", "print", "security", "account", "network", "programs", "personal"];
        let law: Vec<(&str, Vec<&str>)> = list["law"].as_object().unwrap().iter().filter(|l| l.0 != "about").map(|(r, l)| (r.as_str(), l.as_str().unwrap().split(' ').collect())).collect();
        let chosen = self.rules["region"].as_str();
        let region = chosen.unwrap_or(&self.suggested);
        let strict = |i: usize| ["no", "ask", "tell", "ok"].into_iter().find(|w| law.iter().any(|l| l.1[i] == *w)).unwrap();
        let rating = |group: &str| {
            let i = GROUPS.iter().position(|g| *g == group).unwrap();
            law.iter().find(|l| l.0 == region).map_or(strict(i), |l| l.1[i])
        };
        let points = list["points"].as_array().unwrap();
        let counts = |p: &Value| p["group"] != "basic" && p["common"] != true;
        let text = |v: &Value| v.as_str().unwrap().to_string();
        let mut asked: std::collections::HashMap<(u64, &str), Vec<&Value>> = Default::default();
        for l in self.lines.iter().filter(|l| l["part"] == "fact") {
            asked.entry((l["app"].as_u64().unwrap(), l["fact"].as_str().unwrap())).or_default().push(l);
        }
        let apps: Vec<Value> = self.rules["apps"].as_array().unwrap().iter().map(|a| {
            let mut count = 0;
            let facts: Vec<Value> = points.iter().map(|p| {
                let (id, group) = (text(&p["id"]), text(&p["group"]));
                let word = a["consent"][&id].as_bool().or(a["consent"][&group].as_bool());
                let answer = match (word, rating(&group)) {
                    (Some(true), _) => "allowed",
                    (Some(false), _) => "said-no",
                    _ if p["common"] == true => "allowed",
                    (_, "ok") => "allowed",
                    (_, "tell") => "told",
                    (_, "ask") => "no-consent",
                    _ => "not-acceptable",
                };
                let mut f = json!({ "id": id, "answer": answer });
                let mine = asked.get(&(a["id"].as_u64().unwrap(), p["id"].as_str().unwrap())).cloned().unwrap_or_default();
                if let (Some(first), Some(last)) = (mine.first(), mine.last()) {
                    let sum = |all: bool| mine.iter().filter(|l| all || l["refused"] == true).map(|l| l["times"].as_u64().unwrap()).sum::<u64>();
                    (f["times"], f["first"], f["last"], f["refused"]) = (json!(sum(true)), first["time"].clone(), last["time"].clone(), json!(sum(false)));
                    count += counts(p) as u64;
                }
                f
            }).collect();
            json!({ "id": a["id"], "count": count, "level": if count >= 15 { "device-check" } else if count >= 4 { "noticeable" } else { "ordinary" }, "facts": facts })
        }).collect();
        let facts: Vec<Value> = points.iter().map(|p| {
            // questions to WMI and looks into another program can't be refused
            let (all, no) = p["match"].as_array().unwrap().iter().fold((0, 0), |(all, no), m| (all + 1, no + ["wmi:", "program:"].iter().any(|k| text(m).starts_with(k)) as usize));
            json!({ "id": p["id"], "group": p["group"], "name": p["name"], "ar": p["ar"], "counts": counts(p), "refusable": if no == 0 { "yes" } else if no < all { "partly" } else { "no" } })
        }).collect();
        json!({ "ok": true, "region": region, "chosen": chosen.is_some(), "suggested": self.suggested, "regions": law.iter().map(|l| l.0).collect::<Vec<_>>(), "state": self.facts, "levels": [4, 15],
            "groups": GROUPS.iter().map(|g| json!({ "id": g, "name": list["groups"][g], "ar": list["groups-ar"][g], "rating": rating(g) })).collect::<Vec<_>>(), "facts": facts, "apps": apps })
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
            Some("facts") if !self.old => self.facts(),
            Some("mine") => json!({ "ok": true, "mine": self.mine }),
            Some("set-mine") => {
                self.mine = q["mine"].clone();
                json!({ "ok": true })
            }
            Some("set-rules") if !self.admin => no("needs-admin"),
            Some("set-rules") if q["rules"]["revision"].is_u64() && q["rules"]["revision"] != self.rules["revision"] => no("changed"),
            Some("set-rules") => {
                let n = self.rules["revision"].as_u64().unwrap_or(0) + 1;
                let old = std::mem::replace(&mut self.rules, q["rules"].clone());
                // what a program leaves out because it doesn't know it stays, as at the service
                let keep = |old: &Value, new: &mut Value| {
                    for (k, v) in old.as_object().into_iter().flatten().filter(|(k, _)| !["apps", "folders", "never", "network"].contains(&k.as_str())) {
                        if new.get(k).is_none() {
                            new[k] = v.clone();
                        }
                    }
                };
                keep(&old, &mut self.rules);
                for a in self.rules["apps"].as_array_mut().into_iter().flatten() {
                    if let Some(o) = old["apps"].as_array().into_iter().flatten().find(|o| o["id"] == a["id"]) {
                        keep(o, a);
                    }
                }
                self.rules["revision"] = json!(n);
                json!({ "ok": true })
            }
            Some("log") => {
                let (since, max) = (q["since"].as_u64().unwrap_or(0), q["max"].as_u64().unwrap_or(500) as usize);
                let lines: Vec<&Value> = self.lines[self.lines.partition_point(|l| l["n"].as_u64() < Some(since))..].iter().take(max).collect();
                // the next line after the last one given, as the service does it
                let next = lines.last().map_or((self.lines.len() as u64 + 1).min(since.max(1)), |l| l["n"].as_u64().unwrap() + 1);
                json!({ "ok": true, "lines": lines, "next": next })
            }
            other => no(&format!("\"{}\" is not a request the service knows", other.unwrap_or(""))),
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
