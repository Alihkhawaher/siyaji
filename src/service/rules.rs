//! rules.json: reading, checking, keeping, and turning it into what the filter wants.
use super::win::{wide, why, Env, Res};
use crate::filter;
use crate::protocol::{CHANGED, FIRST_RUN_ID};
use serde_json::{json, Map, Value};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};

const TOP: &[&str] = &["version", "apps", "last-id", "revision"];
const APP: &[&str] = &["id", "name", "program", "enabled", "monitor", "notify", "folders", "never", "network"];
const NETWORK: &[&str] = &["mode", "allow"];

pub fn load(file: &Path) -> Res<Value> {
    match fs::read_to_string(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({"version": 1, "apps": []})),
        Err(e) => Err(format!("{}: {e}", file.display())),
        Ok(t) => serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| format!("{} can't be read: {e}", file.display())),
    }
}

/// The whole file or the old one, never half: a new file beside it, then Windows swaps them.
pub fn save(file: &Path, v: &Value) -> Res<()> {
    let new = file.with_extension("json.new");
    let e = |e: std::io::Error| format!("{}: {e}", new.display());
    let mut f = File::create(&new).map_err(e)?;
    f.write_all((serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n").as_bytes()).and_then(|_| f.sync_all()).map_err(e)?;
    drop(f);
    let w = |p: &Path| wide(&p.to_string_lossy());
    match unsafe { MoveFileExW(w(&new).as_ptr(), w(file).as_ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) } {
        0 => Err(why(&file.display().to_string())),
        _ => Ok(()),
    }
}

/// Checks new rules and prepares them for the file: numbers for new apps, and what this version doesn't know stays.
pub fn take(old: &Value, mut new: Value) -> Res<Value> {
    if new["version"].as_u64().unwrap_or(1) != 1 {
        return Err("these rules are for another version of Siyaji".into());
    }
    let revision = old["revision"].as_u64().unwrap_or(0);
    if new.get("revision").is_some_and(|r| r.as_u64() != Some(revision)) {
        return Err(CHANGED.into());
    }
    super::facts::check(&new)?;
    let none = vec![];
    let old_apps = old["apps"].as_array().unwrap_or(&none);
    let id = |a: &Value| a["id"].as_u64().unwrap_or(0);
    let mut last = old["last-id"].as_u64().unwrap_or(0).max(old_apps.iter().map(id).max().unwrap_or(0));
    let mut used = vec![];
    for a in new.get_mut("apps").and_then(Value::as_array_mut).ok_or("the rules have no \"apps\"")? {
        let name = a["name"].as_str().or(a["program"].as_str()).unwrap_or("an app").to_string();
        let bad = |t: &str| Err(format!("{name}: {t}"));
        if !a.is_object() {
            return bad("an app must be { ... }");
        }
        let before = old_apps.iter().find(|o| a.get("id").is_some() && id(o) == id(a));
        if a.get("id").is_none_or(Value::is_null) {
            last += 1;
            a["id"] = json!(last);
        } else if before.is_none() && id(a) != 0 && id(a) <= last {
            return bad(&format!("number {} belonged to another app before; leave \"id\" out to get a new one", id(a)));
        }
        if id(a) == 0 || id(a) >= FIRST_RUN_ID || used.contains(&id(a)) {
            return bad(&format!("\"id\" must be a number of its own, 1 to {}", FIRST_RUN_ID - 1));
        }
        used.push(id(a));
        last = last.max(id(a));
        match a["program"].as_str().map(|p| p.replace('/', "\\")) {
            None => return bad("\"program\" is missing"),
            // its folder can always be read, and that would be the whole drive
            Some(p) if p.trim_end_matches('\\').matches('\\').count() < 1 || p.to_lowercase().ends_with(".exe") && p.matches('\\').count() < 2 => {
                return bad("a program directly on a drive can't be added, because its folder would be the whole drive")
            }
            Some(p) => path(&p).map_err(|e| format!("{name}: {e}"))?,
        }
        for (k, v) in [("enabled", true), ("monitor", false), ("notify", false)] {
            if !a.get(k).unwrap_or(&json!(v)).is_boolean() {
                return bad(&format!("\"{k}\" must be true or false"));
            }
        }
        for (k, field) in [("folders", Some("path")), ("never", None)] {
            let Some(list) = a.get(k) else { continue };
            for f in list.as_array().ok_or(format!("{name}: \"{k}\" must be a list"))? {
                let p = field.map_or(f, |x| &f[x]).as_str().ok_or(format!("{name}: a folder in \"{k}\" has no path"))?;
                path(p).map_err(|e| format!("{name}: {e}"))?;
                if field.is_some() && !f.get("write").unwrap_or(&json!(false)).is_boolean() {
                    return bad("\"write\" must be true or false");
                }
            }
        }
        if let Some(n) = a.get("network") {
            if !matches!(n["mode"].as_str(), None | Some("open" | "monitor" | "allow-list")) || !matches!(&n["allow"], Value::Null) && crate::protocol::strings(&n["allow"]).is_none() {
                return bad("\"network\" has a \"mode\" (open, monitor or allow-list) and a list of names, \"allow\"");
            }
        }
        if let Some(o) = before {
            keep(o, a, APP);
            if a["network"].is_object() {
                keep(&o["network"], &mut a["network"], NETWORK);
            }
        }
    }
    keep(old, &mut new, TOP);
    new["version"] = json!(1);
    new["last-id"] = json!(last);
    new["revision"] = json!(revision + 1);
    Ok(new)
}

/// What an old program left out because it doesn't know it.
fn keep(old: &Value, new: &mut Value, known: &[&str]) {
    let none = Map::new();
    for (k, v) in old.as_object().unwrap_or(&none) {
        if !known.contains(&k.as_str()) && new.get(k).is_none() {
            new[k] = v.clone();
        }
    }
}

/// C:\folder or %NAME%\folder
fn path(p: &str) -> Res<()> {
    let p = p.replace('/', "\\");
    let b = p.as_bytes();
    let full = b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' || b.first() == Some(&b'%') && p[1..].contains('%');
    if !full || p.split('\\').any(|x| x == ".." || x == ".") {
        return Err(format!("\"{p}\" is not a full path like C:\\folder or %APPDATA%\\folder"));
    }
    Ok(())
}

/// %NAME% in this user's words.
pub fn expand(t: &str, env: &Env) -> Res<String> {
    let mut out = String::new();
    let mut rest = t;
    while let Some((before, more)) = rest.split_once('%') {
        let (name, after) = more.split_once('%').ok_or(format!("{t}: one % is alone"))?;
        out = out + before + env.get(&name.to_uppercase()).ok_or(format!("{t}: Windows doesn't know %{name}%"))?;
        rest = after;
    }
    Ok(out + rest)
}

pub struct Known {
    pub id: u64,
    pub name: String,
    /// As the kernel names it
    pub program: String,
    /// As in the rules, for this user
    pub file: String,
    pub monitor: bool,
}

#[derive(Default)]
pub struct Built {
    pub bytes: Vec<u8>,
    pub apps: Vec<Known>,
    pub problems: Vec<String>,
    /// For the network filter: the apps that have a network list, `%...%` expanded for each user
    pub network: Vec<Value>,
}

/// What every app can read: Windows and the programs. Also the programs of Windows' virus check: it runs inside an app, for example in every PowerShell, and
/// would be missing there.
fn always() -> Vec<String> {
    let v = |k: &str, d: &str| std::env::var(k).unwrap_or(d.into());
    let data = v("ProgramData", "C:\\ProgramData");
    vec![v("SystemRoot", "C:\\Windows"), v("ProgramW6432", "C:\\Program Files"), v("ProgramFiles(x86)", "C:\\Program Files (x86)"), format!("{data}\\Microsoft\\Windows Defender\\Platform")]
}

/// An app from the Microsoft Store doesn't start without what Windows keeps about its package. Only its own: the folder above lists all Store apps.
fn store(program: &str) -> Option<String> {
    let low = program.to_lowercase();
    let at = low.find("\\windowsapps\\")? + "\\windowsapps\\".len();
    let package = program[at..].split('\\').next().filter(|p| p.contains("__"))?;
    Some(format!("{}\\Microsoft\\Windows\\AppRepository\\Packages\\{package}", std::env::var("ProgramData").unwrap_or("C:\\ProgramData".into())))
}

/// The rules for the filter, for everyone who is signed in. What can't be used is left out, closed, and told.
pub fn build(rules: &Value, users: &[Env]) -> Built {
    let mut b = Built::default();
    let none = vec![];
    for a in rules["apps"].as_array().unwrap_or(&none).iter().filter(|a| a["enabled"] != false) {
        let id = a["id"].as_u64().unwrap_or(0);
        let name = a["name"].as_str().or(a["program"].as_str()).unwrap_or("an app").to_string();
        let program = a["program"].as_str().unwrap_or("");
        if users.is_empty() && a.to_string().contains('%') {
            b.problems.push(format!("{name}: waits until a user signs in"));
        }
        let nobody = [Env::new()];
        for env in if users.is_empty() { &nobody } else { users } {
            let mut say = |e: String| {
                let t = format!("{name}: {e}");
                if !users.is_empty() && !b.problems.contains(&t) {
                    b.problems.push(t);
                }
            };
            let full = |p: &str| expand(p, env).and_then(|p| filter::kernel_path(&p).map(|_| p));
            let program = match full(program) {
                Ok(p) => p,
                Err(e) => {
                    say(format!("is not protected: {e}"));
                    continue;
                }
            };
            let mut folders: Vec<Value> = always().into_iter().chain(store(&program)).map(|p| json!({"path": p})).collect();
            for f in a["folders"].as_array().unwrap_or(&none) {
                match full(f["path"].as_str().unwrap_or("")) {
                    Ok(p) => folders.push(json!({"path": p, "write": f["write"] == true})),
                    Err(e) => say(e),
                }
            }
            let mut never = vec![];
            for p in a["never"].as_array().unwrap_or(&none) {
                match full(p.as_str().unwrap_or("")) {
                    Ok(p) => never.push(p),
                    Err(e) => say(format!("a \"never\" folder is not in force: {e}")),
                }
            }
            let one = json!({"apps": [{"id": id, "program": program, "monitor": a["monitor"] == true, "folders": folders, "never": never}]});
            match filter::rules(&one.to_string()).and_then(|r| Ok((r, filter::real_path(&program)?))) {
                Ok((r, kernel)) => {
                    b.bytes.extend(r);
                    if !matches!(a["network"]["mode"].as_str(), None | Some("open")) {
                        let one = json!({"id": id, "name": name, "program": program, "monitor": a["monitor"] == true, "network": a["network"]});
                        // one app with a mistake must not take the others' lists away
                        match crate::network::apps(&json!({"apps": [one]})) {
                            Ok(_) if b.network.contains(&one) => {}
                            Ok(_) => b.network.push(one),
                            Err(e) => b.problems.push(format!("its network list is not in force: {e}")),
                        }
                    }
                    b.apps.push(Known { id, name: name.clone(), program: kernel, file: program.clone(), monitor: a["monitor"] == true });
                }
                Err(e) => say(format!("is not protected: {e}")),
            }
        }
    }
    b
}

/// Rules for one run of a program that is not in the list: `own`, its folder or only its file, and what is always readable, nothing to write.
pub fn for_run(id: u64, own: &str) -> Res<Vec<u8>> {
    let windows = always();
    let folders: Vec<Value> = [own].into_iter().chain(windows.iter().map(String::as_str)).map(|p| json!({"path": p})).collect();
    let r = filter::rules(&json!({"apps": [{"id": id, "program": windows[0], "folders": folders}]}).to_string())?;
    // the first rule says "fence in whatever starts from here"; this is for one run only
    let first = 8 + u16::from_le_bytes([r[4], r[5]]) as usize;
    Ok(r[first..].to_vec())
}

/// When the app's program last changed (seconds since 1970); for a folder, the newest program directly in it.
pub fn changed(program: &str) -> Option<i64> {
    let when = |p: &Path| Some(fs::metadata(p).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64);
    let p = Path::new(program);
    if p.is_file() {
        return when(p);
    }
    fs::read_dir(p).ok()?.flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))).filter_map(|f| when(&f)).max()
}

/// Is `name` the folder or in it? Both as the kernel names them.
pub fn below(folder: &str, name: &str) -> bool {
    let (f, n) = (folder.to_lowercase(), name.to_lowercase());
    n.strip_prefix(&f).is_some_and(|r| r.is_empty() || r.starts_with('\\'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user() -> Env {
        Env::from([("APPDATA".into(), "C:\\Users\\made-up\\AppData\\Roaming".into())])
    }

    /// (app, kind, path) of each rule
    fn parts(b: &[u8]) -> Vec<(u16, u16, String)> {
        let w: Vec<u16> = b.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let (mut at, mut out) = (0, vec![]);
        while at < w.len() {
            let n = w[at + 2] as usize / 2;
            out.push((w[at], w[at + 1], String::from_utf16_lossy(&w[at + 4..at + 4 + n])));
            at += 4 + n;
        }
        out
    }

    #[test]
    fn new_rules_are_checked() {
        let app = |v: Value| json!({"version": 1, "apps": [v]});
        for bad in [json!({}), json!({"version": 2, "apps": []}), app(json!("x")), app(json!({"name": "x"})), app(json!({"program": "x.exe"})), app(json!({"program": "C:\\x.exe"})),
            app(json!({"program": "C:\\"})), app(json!({"program": "C:\\a\\..\\b"})), app(json!({"program": "C:\\a\\b", "id": 60000})), app(json!({"program": "C:\\a\\b", "id": 0})),
            app(json!({"program": "C:\\a\\b", "folders": [{"write": true}]})), app(json!({"program": "C:\\a\\b", "never": ["x"]})), app(json!({"program": "C:\\a\\b", "monitor": "no"})),
            app(json!({"program": "C:\\a\\b", "network": {"mode": "closed"}})), json!({"apps": [{"id": 1, "program": "C:\\a\\b"}, {"id": 1, "program": "C:\\a\\c"}]})] {
            assert!(take(&json!({}), bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn unknown_keys_stay_and_numbers_are_never_used_again() {
        let old = json!({"version": 1, "later": 5, "apps": [{"id": 4, "program": "C:\\a\\b", "colour": "red", "monitor": true, "network": {"mode": "open", "x": 1}}]});
        let new = take(&old, json!({"apps": [{"id": 4, "program": "C:\\a\\b", "network": {"mode": "monitor"}}, {"program": "C:\\a\\c"}]})).unwrap();
        assert_eq!((&new["later"], &new["apps"][0]["colour"], &new["apps"][0]["network"]["x"]), (&json!(5), &json!("red"), &json!(1)));
        assert!(new["apps"][0].get("monitor").is_none(), "a known key that was taken out stays out");
        assert_eq!(new["apps"][1]["id"], 5);
        let gone = take(&new, json!({"apps": []})).unwrap();
        assert!(take(&gone, json!({"apps": [{"id": 5, "program": "C:\\other\\b"}]})).is_err());
        assert_eq!(take(&gone, json!({"apps": [{"program": "C:\\other\\b"}]})).unwrap()["apps"][0]["id"], 6);
    }

    #[test]
    fn two_windows_do_not_overwrite_each_other() {
        let one = take(&json!({"apps": []}), json!({"apps": []})).unwrap();
        let two = take(&one, one.clone()).unwrap();
        assert_eq!((&one["revision"], &two["revision"]), (&json!(1), &json!(2)));
        assert_eq!(take(&two, one).unwrap_err(), CHANGED);
        assert!(take(&two, json!({"apps": []})).is_ok(), "without a revision it isn't checked");
    }

    #[test]
    fn the_file_is_swapped_whole() {
        let d = std::env::temp_dir().join(format!("pcbash-rules-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let f = d.join("rules.json");
        assert_eq!(load(&f).unwrap()["apps"], json!([]));
        save(&f, &json!({"apps": [], "a": 1})).unwrap();
        save(&f, &json!({"apps": [], "a": 2})).unwrap();
        assert_eq!(load(&f).unwrap()["a"], 2);
        fs::write(&f, "{ half").unwrap();
        assert!(load(&f).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn each_user_gets_their_own_folders() {
        let r = json!({"apps": [{"id": 3, "name": "A", "program": "C:\\No-such\\a.exe", "folders": [{"path": "%APPDATA%\\A", "write": true}, {"path": "%NOT_THERE%\\x"}], "never": ["%appdata%\\A\\keys"]},
            {"id": 4, "program": "C:\\No-such\\b.exe", "enabled": false}]});
        let other = Env::from([("APPDATA".into(), "C:\\Users\\second\\AppData\\Roaming".into())]);
        let b = build(&r, &[user(), other]);
        let p = parts(&b.bytes);
        assert!(p.iter().all(|x| x.0 == 3));
        for (kind, end) in [(3, "\\made-up\\AppData\\Roaming\\A"), (3, "\\second\\AppData\\Roaming\\A"), (5, "\\made-up\\AppData\\Roaming\\A\\keys"), (2, "\\Windows"), (2, "\\Program Files"), (1, "\\No-such\\a.exe")] {
            assert!(p.iter().any(|x| x.1 == kind && x.2.ends_with(end)), "{kind} {end}: {p:?}");
        }
        assert_eq!(b.problems.len(), 1, "{:?}", b.problems);
        // nobody signed in: nothing is open by mistake, and it says so
        let b = build(&r, &[]);
        assert!(!parts(&b.bytes).iter().any(|x| x.1 == 3) && b.problems.len() == 1);
    }

    #[test]
    fn a_store_app_reads_its_own_package_and_no_other() {
        let of = |p: &str| store(p);
        assert!(of("C:\\Program Files\\WindowsApps\\A.B_1.0_x64__xyz\\app\\a.exe").unwrap().ends_with("\\AppRepository\\Packages\\A.B_1.0_x64__xyz"));
        assert!(of("C:\\Program Files\\WindowsApps\\A.B_1.0_x64__xyz").is_some());
        for no in ["C:\\Program Files\\WindowsApps", "C:\\Program Files\\WindowsApps\\", "C:\\Program Files\\App\\a.exe", "C:\\x\\WindowsApps\\..\\y"] {
            assert!(of(no).is_none(), "{no}");
        }
        let b = build(&json!({"apps": [{"id": 3, "program": "C:\\Program Files\\WindowsApps\\A.B_1.0_x64__xyz"}]}), &[user()]);
        let p = parts(&b.bytes);
        for end in ["\\Packages\\A.B_1.0_x64__xyz", "\\Windows Defender\\Platform"] {
            assert!(p.iter().any(|x| x.1 == 2 && x.2.ends_with(end)), "{end}: {p:?}"); // read only
        }
    }

    #[test]
    fn a_single_run_fences_in_nothing_else() {
        let p = parts(&for_run(60001, "C:\\No-such\\tool").unwrap());
        assert!(p.iter().all(|x| x.0 == 60001 && x.1 == 2) && p.iter().any(|x| x.2.ends_with("\\No-such\\tool")) && p.len() == 6, "{p:?}");
        // the file alone: not the folder it lies in
        let p = parts(&for_run(60001, "C:\\No-such\\tool.exe").unwrap());
        assert!(!p.iter().any(|x| x.2.ends_with("\\No-such")), "{p:?}");
    }

    #[test]
    fn below_means_the_folder_itself_or_in_it() {
        assert!(below("\\D\\a", "\\d\\A") && below("\\D\\a", "\\D\\a\\b") && !below("\\D\\a", "\\D\\ab"));
    }
}
