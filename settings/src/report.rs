//! "Save as a report": one app's timeline as one HTML file that works without the internet. The page may load nothing from anywhere, which its
//! own first lines tell the browser. Nothing is sent: the file is written where the user wants it.

use crate::log::day;
use crate::places::Env;
use crate::rules::inside;
use crate::text::{f, rtl, t};
use crate::timeline::{Kind, Note, Set, Span, Timeline, View};
use crate::ui::timeline::cannot;
use chrono::{Local, TimeZone};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::Arc;

pub struct Source {
    pub data: Arc<Timeline>,
    pub name: String,
    pub env: Env,
    pub notes: Vec<Note>,
    /// short name of a fact, and how it is called
    pub facts: HashMap<String, String>,
    /// how many lines the window has, if the log is longer
    pub cut: Option<usize>,
    /// with names of files and folders taken out
    pub short: bool,
    /// only this stretch of time, as it stands in `data` already
    pub part: bool,
    pub now: i64,
}

/// For the name of the file.
pub fn file_name(app: &str) -> String {
    let s: String = app.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    s.split('-').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-")
}

/// A new file in this folder. One that is there already stays: then the name gets a number.
pub fn write_new(folder: &std::path::Path, name: &str, page: &str) -> Result<std::path::PathBuf, String> {
    use std::io::Write;
    for n in 1..1000 {
        let p = folder.join(if n == 1 { format!("{name}.html") } else { format!("{name} ({n}).html") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(mut file) => return file.write_all(page.as_bytes()).map(|_| p).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", p.display())),
        }
    }
    Err(format!("{}: too many reports", folder.display()))
}

/// Takes the names out that only the user's own files and folders have. The same name gets the same number everywhere in one report.
struct Short {
    user: String,
    names: Vec<String>,
    numbers: HashMap<String, usize>,
}

impl Short {
    fn new(env: &Env) -> Short {
        let folder = env.user.rsplit('\\').next().unwrap_or("").to_string();
        // a second account of the same name has a folder like sam.PC
        let mut names = vec![folder.split('.').next().unwrap_or("").to_string(), folder];
        names.retain(|n| n.chars().count() > 1);
        names.sort_by_key(|n| std::cmp::Reverse(n.len()));
        Short { user: env.user.clone(), names, numbers: HashMap::new() }
    }

    fn number(&mut self, whole: &str, word: &str) -> String {
        let n = self.numbers.len() + 1;
        format!("{word}-{}", self.numbers.entry(whole.to_lowercase()).or_insert(n))
    }

    /// The user's name, also in the middle of a name or a note: "sam-notes", "\\sam-pc".
    fn text(&self, s: &str) -> String {
        let mut out = s.to_string();
        for name in &self.names {
            let want: Vec<char> = name.to_lowercase().chars().collect();
            let have: Vec<char> = out.chars().collect();
            let same = |i: usize| have.len() >= i + want.len() && have[i..i + want.len()].iter().zip(&want).all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()));
            let (mut i, mut new) = (0, String::new());
            while i < have.len() {
                let end = i + want.len();
                if same(i) && (i == 0 || !have[i - 1].is_alphabetic()) && have.get(end).is_none_or(|c| !c.is_alphabetic()) {
                    new += "user";
                    i = end;
                } else {
                    new.push(have[i]);
                    i += 1;
                }
            }
            out = new;
        }
        out
    }

    /// `C:\Users\sam\Documents\Taxes\2026.pdf` as `C:\Users\user\Documents\folder-1\file-2.pdf`.
    fn path(&mut self, p: &str) -> String {
        let users = self.user.rsplit_once('\\').map_or("C:\\Users", |x| x.0).to_string();
        let parts: Vec<&str> = p.split('\\').collect();
        let count = |s: &str| s.split('\\').count();
        // how many names stay
        let keep = if p.starts_with(r"\\") {
            2
        } else if inside(p, &self.user) {
            let n = count(&self.user);
            let is = |i: usize, s: &str| parts.get(n + i).is_some_and(|x| x.eq_ignore_ascii_case(s));
            if is(0, "AppData") { n + 3 + ["Microsoft", "Packages", "Programs", "Google"].iter().any(|x| is(2, x)) as usize } else { n + 1 }
        } else if inside(p, &users) {
            count(&users)
        } else {
            2
        };
        let mut out: Vec<String> = vec![];
        for (i, part) in parts.iter().enumerate() {
            let whole = parts[..=i].join("\\");
            let file = part.rsplit_once('.').filter(|(a, b)| i + 1 == parts.len() && !a.is_empty() && (1..=5).contains(&b.len()) && b.chars().all(|c| c.is_ascii_alphanumeric()));
            out.push(match file {
                _ if part.is_empty() => String::new(),
                _ if i < keep && file.is_none() => part.to_string(),
                Some((_, end)) => format!("{}.{end}", self.number(&whole, "file")),
                None => self.number(&whole, "folder"),
            });
        }
        if inside(p, &self.user) {
            out[count(&self.user) - 1] = "user".into();
        }
        self.text(&out.join("\\"))
    }
}

/// As text in the page.
fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// This PC's clock, as if it were UTC: a reader elsewhere sees the same times.
fn clock(time: i64) -> i64 {
    time + Local.timestamp_opt(time, 0).single().map_or(0, |d| d.offset().local_minus_utc() as i64)
}

const WORDS: [&str; 44] = ["timeline", "timeline-hint", "timeline-files", "timeline-net", "timeline-facts", "timeline-rules", "timeline-monitor", "timeline-closed", "notes", "months", "zoom-in", "zoom-out", "whole-time", "close",
    "zoom-here", "entries", "requests", "refused", "refused-n", "once", "times", "times-2", "times-few", "comma", "no-name", "more-files", "show-more", "wanted-change", "wanted-move", "row-opened", "row-others", "row-programs",
    "row-own", "row-browser", "row-keys", "row-personal", "row-net", "row-fact", "legend-asked", "legend-refused", "legend-many", "legend-part", "run-started", "run-ended"];

fn data(s: &Source) -> Value {
    let mut short = Short::new(&s.env);
    let d = &s.data;
    let (mut names, mut at): (Vec<String>, HashMap<String, usize>) = (vec![], HashMap::new());
    let mut put = |x: String| *at.entry(x).or_insert_with_key(|x| {
        names.push(x.clone());
        names.len() - 1
    });
    let all = [Kind::Opened, Kind::Others, Kind::Programs, Kind::Own, Kind::Browser, Kind::Keys, Kind::Personal, Kind::Net, Kind::Fact];
    let mut done: HashMap<(Kind, &str, &str), (usize, usize)> = HashMap::new();
    let events: Vec<Value> = d.events.iter().map(|e| {
        let (name, path) = *done.entry((e.kind, &e.name, &e.path)).or_insert_with(|| {
            let (mut name, mut path) = (e.name.clone(), e.path.clone());
            if e.kind == Kind::Fact {
                name = s.facts.get(&name).cloned().unwrap_or(name);
            } else if s.short && e.kind == Kind::Net {
                name = short.text(&name);
            } else if s.short {
                let own = matches!(e.kind, Kind::Opened | Kind::Others | Kind::Personal);
                // the folder of a program or of keys says which one it is; a file there is the user's own
                path = if own || path.to_lowercase().ends_with(".kdbx") { short.path(&path) } else { short.text(&path) };
                name = if own { path.rsplit('\\').next().unwrap_or("").into() } else { short.text(&name) };
            }
            (put(name), put(path))
        });
        json!([clock(e.a), clock(e.b), all.iter().position(|k| *k == e.kind), name, path, e.did, e.times, e.refused as u8])
    }).collect();
    let spans = |list: &[Span]| list.iter().map(|x| json!([clock(x.a), clock(x.b), if x.set == Set::Monitor { "monitor" } else { "closed" }])).collect::<Vec<_>>();
    let mut notes: Vec<(i64, String)> = s.notes.iter().map(|n| (clock(n.0), if s.short { short.text(&n.1) } else { n.1.clone() })).collect();
    notes.extend(d.runs.iter().map(|r| (clock(r.0), t(if r.1 { "run-started" } else { "run-ended" }).to_string())));
    notes.sort();
    // from the first entry or note to the last, not to now: the file doesn't grow any more
    let (first, last) = (notes.first().map_or(i64::MAX, |n| n.0), notes.last().map_or(0, |n| n.0));
    let mut v = View::whole(first.min(clock(d.first)), last.max(clock(d.last)));
    if s.part {
        // exactly what the user saw
        v.full = (clock(d.first) as f64, clock(d.last) as f64);
        v.set(v.full.0, v.full.1);
    }
    let mut words: Map<String, Value> = WORDS.iter().filter(|w| !matches!(**w, "times-2" | "times-few") || rtl()).map(|w| (w.to_string(), t(w).into())).collect();
    for w in WORDS.iter().filter(|w| w.starts_with("legend")) {
        words.remove(*w);
    }
    json!({ "app": if s.short { short.text(&s.name) } else { s.name.clone() }, "made": Local.timestamp_opt(s.now, 0).single().map_or(String::new(), |d| d.format("%Y-%m-%d").to_string()), "version": env!("CARGO_PKG_VERSION"), "short": s.short, "part": s.part, "file": file_name(&s.name),
        "language": if rtl() { "ar" } else { "en" }, "full": [v.from, v.to], "kinds": all.map(Kind::key), "groups": [["timeline-files", Kind::FILES.map(Kind::key)], ["timeline-net", ["net"]], ["timeline-facts", ["fact"]]],
        "names": names, "events": events, "files": spans(&d.files), "net": spans(&d.net), "notes": notes, "words": words })
}

pub fn make(s: &Source) -> String {
    let d = &s.data;
    let app = if s.short { Short::new(&s.env).text(&s.name) } else { s.name.clone() };
    let date = |x: i64| Local.timestamp_opt(x, 0).single().map_or(String::new(), |d| d.format("%Y-%m-%d").to_string());
    let days = if day(d.first) == day(d.last) { date(d.first) } else { format!("{} – {}", date(d.first), date(d.last)) };
    let list = |items: Vec<String>| items.iter().map(|x| format!("<li>{}</li>", html(x))).collect::<String>();
    let mut how = vec![f("how-made", &[("version", env!("CARGO_PKG_VERSION")), ("date", &date(s.now))]), t("how-log").into(), t("how-one").into(), t("how-clock").into()];
    if s.part {
        how.push(f("how-part", &[("time", &crate::ui::timeline::stretch(d.first, d.last))]));
    }
    how.push(t(if s.short { "how-short" } else { "how-full" }).into());
    how.extend([t("how-proof").into(), t("how-sent").into()]);
    // nothing in the data can end the script it stands in
    let json = data(s).to_string().replace('<', "\\u003c");
    let legend: String = [("", "", "legend-asked"), (" no", "", "legend-refused"), (" sum", "12", "legend-many"), (" part", "", "legend-part")].iter().map(|(c, x, w)| format!("<li><i class=\"key{c}\">{x}</i>{}</li>", html(t(w)))).collect();
    let (language, direction) = if rtl() { ("ar", "rtl") } else { ("en", "ltr") };
    format!(
        r#"<!doctype html>
<html lang="{language}" dir="{direction}">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; form-action 'none'; base-uri 'none'">
<meta name="referrer" content="no-referrer">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
{css}</style>
</head>
<body>
<main>
<h1>{title}</h1>
<p class="soft">{days}</p>
<p>{text}</p>
<ul class="legend">{legend}</ul>
<div class="timeline" id="timeline"><noscript>{noscript}</noscript></div>
<p class="soft hint">{hint}</p>
<p class="data"><button type="button" id="json" hidden>{json_button}</button> <span class="soft">{json_text}</span></p>
<details class="whole"><summary>{table}</summary><table><thead><tr><th scope="col">{col1}</th><th scope="col">{col2}</th><th scope="col">{col3}</th><th scope="col">{col4}</th></tr></thead><tbody></tbody></table></details>
<h2>{cannot_title}</h2>
<ul class="plain">{cannot_list}</ul>
<h2>{how_title}</h2>
<ul class="plain">{how_list}</ul>
</main>
<script type="application/json" id="data">{json}</script>
<script>
{js}</script>
</body>
</html>
"#,
        title = html(&f("report-title", &[("app", &app)])), css = include_str!("report/report.css"), js = include_str!("report/report.js"), text = html(t("timeline-text")), noscript = html(t("report-no-script")),
        hint = html(t("timeline-hint")), json_button = html(t("report-json")), json_text = html(t("report-json-text")), table = html(t("report-table")), col1 = html(t("col-time")), col2 = html(t("col-kind")), col3 = html(t("col-what")), col4 = html(t("col-times")),
        cannot_title = html(t("cannot")), cannot_list = list(cannot(d, s.cut)), how_title = html(t("how")), how_list = list(how)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::Line;
    use crate::timeline::build;

    fn source(short: bool) -> Source {
        let now = 1_800_000_000;
        let u = "C:\\Users\\sam\\";
        let file = |i: i64, path: String| Line { n: i as u64, time: now + i * 60, app: 1, name: "Claude".into(), what: "read".into(), target: path, refused: i % 2 == 0, times: 2, ..Default::default() };
        let net = Line { net: true, target: "sam-pc.example.com".into(), address: "192.0.2.1".into(), port: 443, ..file(20, String::new()) };
        let lines = vec![file(1, format!("{u}Documents\\Divorce\\Letter to Kim.docx")), file(2, format!("{u}Documents\\Divorce\\Costs.xlsx")), file(3, "C:\\Work\\Secret client\\sam\\plan.txt".into()),
            file(4, format!("{u}.ssh\\id_sam")), file(5, "D:\\Will of Sam.pdf".into()), file(6, "C:\\Users\\kim\\diary.txt".into()), file(7, r"\\homeserver\family\x.txt".into()),
            file(8, format!("{u}AppData\\Roaming\\Zed\\x")), file(9, "C:\\Work\\</script><script>alert(1)</script>\\a".replace(['<', '>'], "(")), net, Line { fact: true, target: "bios".into(), ..file(30, String::new()) }];
        Source { data: Arc::new(build(&lines, 1, &[], &Env::demo(), None, now + 9999)), name: "Claude".into(), env: Env::demo(), notes: vec![(now + 5, "Sam gave it a task </script>".into())],
            facts: HashMap::from([("bios".into(), "Maker and model".into())]), cut: None, short, part: false, now }
    }

    fn data_of(page: &str) -> Value {
        let s = page.split("id=\"data\">").nth(1).unwrap().split("</script>").next().unwrap();
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn nothing_comes_from_outside_or_goes_there() {
        for language in ["en", "ar"] {
            crate::text::set_language_here(language);
            let page = make(&source(false));
            assert!(page.contains("default-src 'none'") && page.contains(&format!("<html lang=\"{language}\"")));
            for bad in ["http://", "https://", "//www", "fetch(", "XMLHttpRequest", "sendBeacon", "WebSocket", "import(", "src=", "href=", "innerHTML", "insertAdjacentHTML", "eval("] {
                assert!(!page.contains(bad), "{bad}");
            }
            // text in the data can't end the script: two scripts, two ends
            assert_eq!((page.matches("<script").count(), page.matches("</script>").count()), (2, 2));
            let d = data_of(&page);
            assert!(d["notes"][0][1].as_str().unwrap().contains("</script>"), "the note itself is whole");
            // every word that the script uses is there
            let js = include_str!("report/report.js");
            for part in js.split("W['").skip(1).chain(js.split("fill('").skip(1)) {
                let name = part.split('\'').next().unwrap();
                if !name.ends_with('-') && (language == "ar" || name != "times-2") {
                    assert!(d["words"][name].is_string(), "{language}: no word {name}");
                }
            }
            for part in js.split(" W.").skip(1).chain(js.split("(W.").skip(1)) {
                let name: String = part.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                assert!(d["words"][&name].is_string(), "{language}: no word {name}");
            }
        }
    }

    #[test]
    fn short_names_keep_the_first_folder_and_nothing_private() {
        let full = make(&source(false));
        for name in ["Divorce", "Letter to Kim.docx", "Secret client", "Will of Sam.pdf", "diary.txt", "homeserver"] {
            assert!(full.contains(name), "{name}: the test looks for the right thing");
        }
        let page = make(&source(true));
        let d = data_of(&page);
        let names: Vec<&str> = d["names"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
        for name in ["Divorce", "Letter", "Costs", "Secret", "plan", "Will", "diary", "kim", "homeserver", "family", "sam", "Sam"] {
            assert!(!names.iter().any(|n| n.split(|c: char| !c.is_alphanumeric()).any(|w| w == name)), "{name} in {names:?}");
        }
        assert!(!d["notes"].to_string().contains("Sam"));
        // the first folder and programs stay, and the same folder has the same number
        for name in ["C:\\Users\\user\\Documents\\folder-1\\file-2.docx", "C:\\Users\\user\\Documents\\folder-1\\file-3.xlsx", "C:\\Users\\user\\.ssh", "C:\\Users\\user\\AppData\\Roaming\\Zed", "user-pc.example.com", "Maker and model"] {
            assert!(names.contains(&name), "{name} not in {names:?}");
        }
        assert!(names.iter().any(|n| n.starts_with("C:\\Work\\folder-")) && names.iter().any(|n| n.starts_with("D:\\file-")));
    }

    #[test]
    fn only_a_part_of_the_time() {
        let mut s = source(false);
        let now = s.now;
        s.data = Arc::new(s.data.part(now + 50, now + 130));
        s.notes.retain(|n| n.0 >= now + 50);
        s.part = true;
        let page = make(&s);
        let d = data_of(&page);
        assert!(page.contains("Letter to Kim.docx") && page.contains("Costs.xlsx"));
        for not in ["Secret client", "diary.txt", "Sam gave it"] {
            assert!(!page.contains(not), "{not} is from another time");
        }
        assert_eq!((d["full"][0].as_f64().unwrap() as i64, d["full"][1].as_f64().unwrap() as i64), (clock(now + 50), clock(now + 130)));
        assert!(page.contains("is a part of the timeline"));
    }

    #[test]
    fn a_name_for_the_file() {
        assert_eq!((file_name("Example Chat (beta)"), file_name("..\\x:y")), ("example-chat-beta".into(), "x-y".into()));
        let folder = std::env::temp_dir().join(format!("siyaji-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let made: Vec<String> = ["first", "second"].iter().map(|p| write_new(&folder, "siyaji-x", p).unwrap().file_name().unwrap().to_string_lossy().into()).collect();
        assert_eq!(made, ["siyaji-x.html", "siyaji-x (2).html"]);
        assert_eq!(std::fs::read_to_string(folder.join("siyaji-x.html")).unwrap(), "first", "the first one stays");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
