//! What a path is, in plain words, and how careful the user should be with it. The known places are in `places.json`.
//!
//! Groups: 1 passwords and keys, 2 personal files, 3 folders of other programs, 4 not known, 5 the app's own folders, 6 on the way to
//! other folders. Group 5 is a guess by name, and an app could choose its name to fit: so only under AppData and ProgramData, and only
//! if nothing else fits.

use crate::log::Line;
use crate::rules::{inside, Answer};
use crate::text::{self, f, t};
use std::collections::HashMap;
use serde::Entry;
use std::sync::OnceLock;

mod serde {
    use serde_json::Value;
    pub struct Entry {
        pub at: String,
        pub name: String,
        pub what: String,
        pub group: u8,
        pub harmless: Option<String>,
        pub together: bool,
    }
    pub fn read() -> (Vec<Entry>, Vec<String>) {
        let v: Value = serde_json::from_str(include_str!("places.json")).expect("places.json");
        let s = |x: &Value| x.as_str().unwrap_or_default().to_string();
        let mut out = vec![];
        for p in v["places"].as_array().unwrap() {
            let at = s(&p["at"]);
            let all = if at.contains('*') { vec!["Local", "Roaming", "LocalLow"] } else { vec![""] };
            for folder in all {
                out.push(Entry { at: at.replace('*', folder), name: s(&p["name"]), what: s(&p["what"]), group: p["group"].as_u64().unwrap() as u8,
                    harmless: p["harmless"].as_str().map(String::from), together: p["together"] == true });
            }
        }
        (out, v["trackers"].as_array().unwrap().iter().map(s).collect())
    }
}

fn table() -> &'static (Vec<Entry>, Vec<String>) {
    static T: OnceLock<(Vec<Entry>, Vec<String>)> = OnceLock::new();
    T.get_or_init(serde::read)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// the folder that a rule for this place names
    pub path: String,
    pub name: String,
    pub what: String,
    pub group: u8,
    pub harmless: Option<String>,
    /// stands in one row with the other places of this name
    pub together: bool,
}

/// The real folders of this user.
#[derive(Clone, Debug)]
pub struct Env {
    pub user: String,
    pub temp: String,
    /// name of a text, path
    pub personal: Vec<(&'static str, String)>,
}

/// The folder names of a path below `folder`.
fn below<'a>(path: &'a str, folder: &str) -> Vec<&'a str> {
    path.get(folder.trim_end_matches('\\').len()..).unwrap_or("").split('\\').filter(|x| !x.is_empty()).collect()
}

fn looks_like_a_file(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(a, b)| !a.is_empty() && (1..=5).contains(&b.len()) && b.chars().all(|c| c.is_ascii_alphanumeric()))
}

impl Place {
    fn new(path: impl Into<String>, name: impl Into<String>, what: impl Into<String>, group: u8) -> Place {
        Place { path: path.into(), name: name.into(), what: what.into(), group, harmless: None, together: false }
    }

    pub fn address(name: &str) -> Place {
        Place::new(name, name, "", 4)
    }

    /// The answer that is right for somebody who changes nothing.
    pub fn suggested(&self) -> Answer {
        match self.group {
            1 => Answer::Never,
            5 => Answer::Change,
            _ => Answer::KeepClosed,
        }
    }
}

impl Env {
    pub fn demo() -> Env {
        let u = "C:\\Users\\sam";
        let p = |n| format!("{u}\\{n}");
        Env {
            user: u.into(),
            temp: p("AppData\\Local\\Temp"),
            personal: vec![("documents", p("Documents")), ("desktop", p("Desktop")), ("downloads", p("Downloads")), ("pictures", p("Pictures")),
                ("videos", p("Videos")), ("music", p("Music")), ("onedrive", p("OneDrive"))],
        }
    }

    pub fn real() -> Env {
        let var = |k: &str| std::env::var(k).unwrap_or_default();
        let mut personal = crate::win::personal_folders();
        if !var("OneDrive").is_empty() {
            personal.push(("onedrive", var("OneDrive")));
        }
        // the short form (C:\Users\LONGNA~1) never fits a path of the log
        let temp = std::fs::canonicalize(var("TEMP")).map(|p| p.display().to_string().trim_start_matches(r"\\?\").to_string());
        Env { user: var("USERPROFILE"), temp: temp.unwrap_or(var("TEMP")), personal }
    }

    fn vars(&self) -> [(&'static str, String); 3] {
        [("%LOCALAPPDATA%", format!("{}\\AppData\\Local", self.user)), ("%APPDATA%", format!("{}\\AppData\\Roaming", self.user)), ("%USERPROFILE%", self.user.clone())]
    }

    /// `%APPDATA%\x` as a full path.
    pub fn full(&self, path: &str) -> String {
        for (k, v) in self.vars().into_iter().chain([("%TEMP%", self.temp.clone())]) {
            if path.get(..k.len()).is_some_and(|p| p.eq_ignore_ascii_case(k)) {
                return v + &path[k.len()..];
            }
        }
        path.into()
    }

    /// A full path as it stands in rules.json.
    pub fn short(&self, path: &str) -> String {
        let path = if path.len() > 3 { path.trim_end_matches('\\') } else { path };
        self.vars().iter().find(|(_, v)| inside(path, v)).map_or(path.into(), |(k, v)| format!("{k}{}", &path[v.len()..]))
    }

    pub fn in_user(&self, path: &str) -> bool {
        inside(path, &self.user)
    }

    /// A folder that holds too much to open it as a whole. Its plain name.
    pub fn too_wide(&self, path: &str) -> bool {
        let p = path.trim_end_matches('\\');
        // also a folder that holds the user's folder or one of the personal ones by another way
        p.len() <= 2 || self.on_the_way(p).is_some() || inside(&self.user, p) || p.starts_with(r"\\") && below(p, "").len() <= 2
    }

    /// An app can always open its own program folder, so that may not be a folder with the user's files.
    pub fn too_wide_for_a_program(&self, folder: &str) -> bool {
        let p = folder.trim_end_matches('\\');
        self.too_wide(p) || self.personal.iter().any(|(_, x)| p.eq_ignore_ascii_case(x))
    }

    fn on_the_way(&self, p: &str) -> Option<String> {
        let same = |x: &str| p.eq_ignore_ascii_case(x);
        let (drive, users) = (self.user.get(..2).unwrap_or("C:"), self.user.rsplit_once('\\').map_or("C:\\Users", |x| x.0));
        let data = format!("{}\\AppData", self.user);
        if same(drive) {
            Some(f("top-of-drive", &[("drive", drive)]))
        } else if same(users) {
            Some(t("all-users").into())
        } else if same(&self.user) {
            Some(t("your-folder").into())
        } else if same(&data) || same(&format!("{drive}\\ProgramData"))
            || ["Local", "Roaming", "LocalLow"].iter().any(|x| same(&format!("{data}\\{x}")) || same(&format!("{data}\\{x}\\Microsoft")) || same(&format!("{data}\\{x}\\Packages")))
        {
            Some(t("programs-data").into())
        } else {
            None
        }
    }

    /// The place that holds `path`, for the app with this name.
    pub fn place(&self, path: &str, app: &str) -> Place {
        let path = path.trim_start_matches(r"\\?\").trim_start_matches(r"\??\").trim_end_matches('\\');
        let drive = self.user.get(..2).unwrap_or("C:");
        // "Example Chat" often calls its folder ExampleChat; one or two letters would fit too much
        let plain = |s: &str| s.to_lowercase().replace([' ', '-', '_'], "");
        let app_l = plain(app);
        let is_app = |s: &str| app_l.chars().count() > 2 && plain(s).starts_with(&app_l);
        if path.to_lowercase().ends_with(".kdbx") {
            return Place::new(path, t("password-manager"), t("saved-passwords"), 1);
        }
        if let Some(name) = self.on_the_way(path) {
            return Place::new(if path.len() == 2 { format!("{path}\\") } else { path.into() }, name, "", 6);
        }
        if let Some((text, p)) = self.personal.iter().filter(|(_, p)| inside(path, p)).max_by_key(|(_, p)| p.len()) {
            let powershell = below(path, p).first().is_some_and(|x| x.eq_ignore_ascii_case("PowerShell") || x.eq_ignore_ascii_case("WindowsPowerShell"));
            if *text == "documents" && powershell {
                let p = path[..p.len()].to_string() + "\\" + below(path, p)[0];
                return Place::new(p, t("powershell-start"), t("powershell-start-what"), 3);
            }
            return Place::new(p, t(text), t(&format!("{text}-what")), 2);
        }
        if inside(path, &self.temp) {
            return Place::new(&self.temp, t("temporary"), t("temporary-what"), 5);
        }
        if self.in_user(path) {
            return self.in_user_place(path, app, &is_app);
        }
        if path.starts_with(r"\\") {
            let b = below(path, "");
            let root = format!(r"\\{}", b.iter().take(2).copied().collect::<Vec<_>>().join("\\"));
            return Place::new(root, f("other-pc", &[("name", b.first().unwrap_or(&"?"))]), t("other-pc-what"), 2);
        }
        let users = self.user.rsplit_once('\\').map_or("C:\\Users", |x| x.0);
        if inside(path, users) {
            let who = below(path, users)[0];
            return Place::new(format!("{users}\\{who}"), f("other-user", &[("name", who)]), t("other-user-what"), 2);
        }
        if path.get(1..2) == Some(":") && !path[..2].eq_ignore_ascii_case(drive) {
            return Place::new(format!("{}\\", &path[..2]), f("drive", &[("drive", &path[..2].to_uppercase())]), t("drive-what"), 2);
        }
        let b = below(path, drive);
        if b.len() == 1 && looks_like_a_file(b[0]) {
            return Place::new(format!("{drive}\\"), f("top-of-drive", &[("drive", drive)]), "", 6);
        }
        if b.len() > 1 && b[0].eq_ignore_ascii_case("ProgramData") {
            return self.program_folder(&format!("{drive}\\{}", b[0]), &b[1..], app, &is_app);
        }
        self.unknown(path)
    }

    fn in_user_place(&self, path: &str, app: &str, is_app: &dyn Fn(&str) -> bool) -> Place {
        let b = below(path, &self.user);
        let hit = table().0.iter().filter(|e| inside(path, &format!("{}{}", self.user, &e.at[1..]))).max_by_key(|e| e.at.len());
        if let Some(e) = hit {
            let mut p = Place::new(format!("{}{}", self.user, &e.at[1..]), text::place(&e.name), text::place(&e.what), e.group);
            p.harmless = e.harmless.as_deref().map(|h| text::place(h).into());
            p.together = e.together;
            return p;
        }
        if b[0].eq_ignore_ascii_case("AppData") && b.len() > 2 {
            return self.program_folder(&format!("{}\\{}\\{}", self.user, b[0], b[1]), &b[2..], app, is_app);
        }
        if let Some(n) = b[0].strip_prefix('.').filter(|n| is_app(n)) {
            let _ = n;
            return Place::new(format!("{}\\{}", self.user, b[0]), f("command-folder", &[("app", app)]), t("command-folder-what"), 3);
        }
        self.unknown(path)
    }

    /// `AppData\Local` or ProgramData, and what is below it.
    fn program_folder(&self, root: &str, b: &[&str], app: &str, is_app: &dyn Fn(&str) -> bool) -> Place {
        if let Some(i) = b.iter().position(|x| x.eq_ignore_ascii_case("User Data")).filter(|i| *i > 0 && !is_app(b[0])) {
            let mut p = Place::new(format!("{root}\\{}", b[..=i].join("\\")), f("browser-data", &[("name", b[i - 1])]), t("browser-data-what"), 1);
            p.harmless = Some(t("browser-harmless").into());
            return p;
        }
        // one folder deeper where many programs share one
        let deep = b.len() > 1 && ["microsoft", "packages", "programs"].contains(&b[0].to_lowercase().as_str());
        let (name, path) = (b[deep as usize], format!("{root}\\{}", b[..=deep as usize].join("\\")));
        if is_app(name) {
            return Place::new(path, f("program-folder", &[("name", app)]), t("own-folder-what"), 5);
        }
        let plain = name.split('_').next().unwrap_or(name);
        Place::new(path, f("program-folder", &[("name", plain)]), t("program-folder-what"), 3)
    }

    /// The first folder below the drive or the user. `ask::places` narrows it to what was really asked for.
    fn unknown(&self, path: &str) -> Place {
        let root = if self.in_user(path) { self.user.clone() } else { path.get(..2).unwrap_or(path).into() };
        let first = below(path, &root).first().copied().unwrap_or(path);
        Place::new(format!("{root}\\{first}"), first, t("unknown-what"), 4)
    }

    /// The folders under AppData and ProgramData that carry the app's name, and the temporary folder: what a new app can open from the
    /// start. As they stand in rules.json. An app from the Microsoft Store also gets the two that belong to its package, whatever it is called here:
    /// Codex doesn't start when it may not look into `ProgramData\OpenAI\Codex`, even if nothing is there.
    pub fn own_folders(&self, app: &str, program: &str) -> Vec<String> {
        let drive = self.user.get(..2).unwrap_or("C:");
        let roots = ["Roaming", "Local", "LocalLow"].map(|x| format!("{}\\AppData\\{x}", self.user));
        let mut out = vec![];
        for root in roots.iter().chain([&format!("{drive}\\ProgramData")]) {
            let names = std::fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
            let mut names: Vec<String> = names.map(|e| format!("{root}\\{}", e.file_name().to_string_lossy())).filter(|p| self.place(p, app).group == 5 && !inside(p, &self.temp)).collect();
            names.sort();
            out.extend(names.iter().map(|p| self.short(p)));
        }
        for p in self.package_folders(program) {
            let p = self.short(&p);
            if !out.iter().any(|o| o.eq_ignore_ascii_case(&p)) {
                out.push(p);
            }
        }
        out.push("%TEMP%".into());
        out
    }

    /// `…\WindowsApps\OpenAI.Codex_26.1_x64__2p2n\…`: its data is in `AppData\Local\Packages\OpenAI.Codex_2p2n`, and for all users in `ProgramData\OpenAI\Codex`.
    fn package_folders(&self, program: &str) -> Vec<String> {
        const STORE: &str = "\\windowsapps\\";
        let Some(at) = program.to_ascii_lowercase().find(STORE) else { return vec![] };
        let package = program[at + STORE.len()..].split('\\').next().unwrap_or("");
        let (Some((name, _)), Some((_, maker))) = (package.split_once('_'), package.rsplit_once("__")) else { return vec![] };
        if name.is_empty() || maker.is_empty() {
            return vec![];
        }
        let mut out = vec![format!("{}\\AppData\\Local\\Packages\\{name}_{maker}", self.user)];
        // Microsoft's folder holds parts of Windows
        if let Some((company, app)) = name.split_once('.').filter(|(c, a)| !c.is_empty() && !a.is_empty() && !c.to_ascii_lowercase().starts_with("microsoft")) {
            out.push(format!("{}\\ProgramData\\{company}\\{app}", self.user.get(..2).unwrap_or("C:")));
        }
        out
    }

    /// For a place that is too wide, like another drive: the first folder in it on the way to `path`.
    pub fn first_folder(&self, wide: &Place, path: &str) -> Option<Place> {
        let root = wide.path.trim_end_matches('\\');
        let first = *below(path, root).first()?;
        let p = format!("{root}\\{first}");
        (!looks_like_a_file(first) && !self.too_wide(&p)).then(|| Place::new(p, first, t("unknown-what"), 4))
    }

    /// The deepest folder that holds all of them, unless that is too wide.
    pub fn narrow(&self, top: &str, paths: &[String]) -> String {
        let p = self.common(top, paths);
        if self.too_wide(&p) { top.into() } else { p }
    }

    /// A place with exactly this path, as a question shows it.
    pub fn exactly(&self, path: &str, app: &str) -> Place {
        let p = self.place(path, app);
        if p.path.eq_ignore_ascii_case(path) {
            return p;
        }
        Place::new(path, path.trim_end_matches('\\').rsplit('\\').next().unwrap_or(path), t("unknown-what"), if p.group == 2 && !self.too_wide(&p.path) { 2 } else { 4 })
    }

    /// The deepest folder that holds all of these files, but never above `top`.
    pub fn common(&self, top: &str, paths: &[String]) -> String {
        let folder = |p: &str| match p.trim_end_matches('\\').rsplit_once('\\') {
            Some((a, last)) if looks_like_a_file(last) => a.to_string(),
            _ => p.trim_end_matches('\\').to_string(),
        };
        let mut out = paths.first().map_or(top.into(), |p| folder(p));
        for p in paths {
            while !inside(p, &out) {
                out = out.rsplit_once('\\').map_or(String::new(), |x| x.0.into());
            }
        }
        if inside(&out, top) { out } else { top.into() }
    }
}

/// Why a request is worth a look. The order is the order of importance.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Worth {
    Keys,
    Tracker,
    Leads,
    New,
    Personal,
    Drive,
    Many,
}

/// The part of a name that somebody buys: example.com, example.co.uk.
pub fn owner(host: &str) -> String {
    let h = host.trim_end_matches('.').to_lowercase();
    let p: Vec<&str> = h.split('.').collect();
    let two = p.len() > 2 && p[p.len() - 1].len() == 2 && ["co", "com", "org", "net", "gov", "ac", "edu"].contains(&p[p.len() - 2]);
    p[p.len().saturating_sub(2 + two as usize)..].join(".")
}

impl Worth {
    pub fn of(l: &Line, p: &Place, new: bool, many: bool) -> Option<Worth> {
        if l.net {
            let end = l.leads_to.as_deref().unwrap_or(&l.target);
            return if table().1.contains(&owner(end)) || table().1.contains(&owner(&l.target)) {
                Some(Worth::Tracker)
            } else {
                (owner(end) != owner(&l.target)).then_some(Worth::Leads)
            };
        }
        match p.group {
            6 => None,
            1 => Some(Worth::Keys),
            _ if new => Some(Worth::New),
            2 if p.path.starts_with(r"\\") || p.path.len() <= 3 => Some(Worth::Drive),
            2 => Some(Worth::Personal),
            _ => many.then_some(Worth::Many),
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Worth::Keys => t("worth-keys"),
            Worth::Tracker => t("worth-tracker"),
            Worth::Leads => t("worth-leads"),
            Worth::New => t("worth-new"),
            Worth::Personal => t("worth-personal"),
            Worth::Drive => t("worth-drive"),
            Worth::Many => t("worth-many"),
        }
    }

    /// One sentence: why it is shown.
    pub fn why(self) -> &'static str {
        match self {
            Worth::Keys => t("why-keys"),
            Worth::Tracker => t("why-tracker"),
            Worth::Leads => t("why-leads"),
            Worth::New => t("why-new"),
            Worth::Personal => t("why-personal"),
            Worth::Drive => t("why-drive"),
            Worth::Many => t("why-many"),
        }
    }
}

/// One row of "What did it ask for?".
#[derive(Clone, Debug)]
pub struct Ask {
    pub place: Place,
    /// the paths that the answer is for: one, or those of several places that stand together
    pub rules: Vec<String>,
    pub times: u64,
    pub read: bool,
    pub changed: bool,
    pub refused: bool,
    pub paths: Vec<String>,
}

/// One path that an app asked for, however often. A long log has few different ones.
#[derive(Clone, Debug)]
pub struct Once {
    place: Place,
    path: String,
    times: u64,
    read: bool,
    changed: bool,
    refused: bool,
}

/// Every path once, for each app, in the order in which they came.
pub fn once<'a>(lines: impl Iterator<Item = &'a Line>, env: &Env) -> HashMap<u64, Vec<Once>> {
    let mut out: HashMap<u64, Vec<Once>> = HashMap::new();
    let mut at: HashMap<(u64, &str), usize> = HashMap::new();
    for l in lines.filter(|l| !l.net && !l.command && !l.run && !l.fact && !l.target.is_empty()) {
        let list = out.entry(l.app).or_default();
        let i = *at.entry((l.app, &l.target)).or_insert_with(|| {
            list.push(Once { place: env.place(&l.target, &l.name), path: l.target.clone(), times: 0, read: false, changed: false, refused: false });
            list.len() - 1
        });
        let o = &mut list[i];
        let change = l.what == "change" || l.what == "move";
        o.times += l.times;
        (o.changed, o.read, o.refused) = (o.changed | change, o.read | !change, o.refused | l.refused);
    }
    out
}

/// What one app asked for and the rules don't answer yet: by group, then by how often.
pub fn asked<'a>(lines: impl Iterator<Item = &'a Line>, env: &Env, answered: &[String]) -> Vec<Ask> {
    unanswered(&once(lines, env).into_values().flatten().collect::<Vec<_>>(), env, answered)
}

pub fn unanswered(list: &[Once], env: &Env, answered: &[String]) -> Vec<Ask> {
    let answered: Vec<String> = answered.iter().map(|p| env.full(p)).collect();
    let mut out: Vec<Ask> = vec![];
    let mut at: HashMap<String, usize> = HashMap::new();
    for o in list.iter().filter(|o| !answered.iter().any(|p| inside(&o.path, p))) {
        let place = &o.place;
        // places that stand together are found by their name; no path looks like this
        let key = if place.together { format!("\n{}", place.name) } else { place.path.to_lowercase() };
        let i = *at.entry(key).or_insert_with(|| {
            out.push(Ask { place: place.clone(), rules: vec![], times: 0, read: false, changed: false, refused: false, paths: vec![] });
            out.len() - 1
        });
        let a = &mut out[i];
        if !a.rules.iter().any(|p| p.eq_ignore_ascii_case(&place.path)) {
            a.rules.push(place.path.clone());
        }
        a.times += o.times;
        (a.changed, a.read, a.refused) = (a.changed | o.changed, a.read | o.read, a.refused | o.refused);
        a.paths.push(o.path.clone());
    }
    for a in &mut out {
        if a.place.group == 4 {
            let p = env.common(&a.place.path, &a.paths);
            if !env.too_wide(&p) {
                a.place.name = p.rsplit('\\').next().unwrap_or(&p).into();
                a.rules = vec![p.clone()];
                a.place.path = p;
            }
        }
    }
    out.sort_by_key(|a| (a.place.group, std::cmp::Reverse(a.times)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(path: &str) -> (u8, String) {
        let p = Env::demo().place(path, "Claude");
        (p.group, p.path)
    }

    #[test]
    fn groups() {
        let u = "C:\\Users\\sam\\";
        for (path, group, rule) in [
            (".ssh\\id_ed25519", 1, ".ssh"),
            ("AppData\\Local\\Google\\Chrome\\User Data\\Default\\Login Data", 1, "AppData\\Local\\Google\\Chrome\\User Data"),
            ("AppData\\Local\\BraveSoftware\\Brave-Browser\\User Data\\x", 1, "AppData\\Local\\BraveSoftware\\Brave-Browser\\User Data"),
            ("AppData\\Roaming\\Microsoft\\Credentials\\AB", 1, "AppData\\Roaming\\Microsoft\\Credentials"),
            ("Documents\\tax\\2026.pdf", 2, "Documents"),
            ("documents", 2, "Documents"),
            ("Documents\\PowerShell\\profile.ps1", 3, "Documents\\PowerShell"),
            (".bashrc", 3, ".bashrc"),
            (".claude\\settings.json", 3, ".claude"),
            ("AppData\\Roaming\\Slack\\x", 3, "AppData\\Roaming\\Slack"),
            ("AppData\\Roaming\\Claude\\x", 5, "AppData\\Roaming\\Claude"),
            ("AppData\\Local\\Claude-3p", 5, "AppData\\Local\\Claude-3p"),
            ("AppData\\Local\\Temp\\a\\b", 5, "AppData\\Local\\Temp"),
            ("AppData\\Local", 6, "AppData\\Local"),
            ("Claude stuff\\x.txt", 4, "Claude stuff"),
        ] {
            assert_eq!(g(&format!("{u}{path}")), (group, format!("{u}{rule}")), "{path}");
        }
        assert_eq!(g("C:\\"), (6, "C:\\".into()));
        assert_eq!(g("C:\\Users\\sam"), (6, "C:\\Users\\sam".into()));
        assert_eq!(g("C:\\claude.exe").0, 6);
        assert_eq!(g("D:\\Backup\\x"), (2, "D:\\".into()));
        assert_eq!(g("\\\\nas\\photos\\a.jpg"), (2, "\\\\nas\\photos".into()));
        assert_eq!(g("C:\\Users\\kim\\x"), (2, "C:\\Users\\kim".into()));
        assert_eq!(g("C:\\Work\\a\\b.txt"), (4, "C:\\Work".into()));
        assert_eq!(g("C:\\Users\\samuel\\x"), (2, "C:\\Users\\samuel".into()), "not inside C:\\Users\\sam");
    }

    #[test]
    fn nothing_odd_breaks_it() {
        for p in ["", "\\", "\\\\", "C:", "\\Device\\Mup\\x", "é:\\ü", "C:\\Users\\", "C:\\Users\\sam\\", "x", "\\\\?\\", "C:\\Users\\sam\\.", "ẞẞẞẞẞẞẞẞẞẞẞẞ"] {
            let e = Env::demo();
            e.place(p, "Claude");
            e.place(p, "");
            e.too_wide(p);
            e.short(p);
        }
    }

    #[test]
    fn short_and_full() {
        let e = Env::demo();
        for (full, short) in [("C:\\Users\\sam\\AppData\\Roaming\\X", "%APPDATA%\\X"), ("C:\\Users\\sam\\Documents", "%USERPROFILE%\\Documents"), ("D:\\", "D:\\"), ("C:\\Users\\samuel\\x", "C:\\Users\\samuel\\x")] {
            assert_eq!(e.short(full), short);
            assert_eq!(e.full(short), full);
        }
    }

    #[test]
    fn a_new_app_gets_only_its_own_folders() {
        let root = std::env::temp_dir().join(format!("pcbash-own-{}", std::process::id()));
        let user = root.display().to_string();
        for d in ["Roaming\\Example Chat", "Local\\ExampleChat-3p", "Local\\Examples", "Roaming\\Microsoft", "Local\\Google\\Chrome\\User Data", "Roaming\\Bitwarden"] {
            std::fs::create_dir_all(root.join("AppData").join(d)).unwrap();
        }
        let e = Env { temp: format!("{user}\\AppData\\Local\\Temp"), user, personal: vec![] };
        let (own, short, secret) = (e.own_folders("Example Chat", "C:\\x\\a.exe"), e.own_folders("Ex", ""), e.own_folders("Bitwarden", ""));
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(own, ["%APPDATA%\\Example Chat", "%LOCALAPPDATA%\\ExampleChat-3p", "%TEMP%"]);
        assert_eq!(short, ["%TEMP%"], "two letters fit too much");
        assert_eq!(secret, ["%TEMP%"], "never what holds passwords");
    }

    #[test]
    fn a_store_app_gets_the_folders_of_its_package() {
        let of = |p: &str| Env::demo().own_folders("No such app", p);
        let codex = ["%LOCALAPPDATA%\\Packages\\OpenAI.Codex_2p2n", "C:\\ProgramData\\OpenAI\\Codex", "%TEMP%"];
        assert_eq!(of("C:\\Program Files\\WindowsApps\\OpenAI.Codex_26.1_x64__2p2n\\app\\ChatGPT.exe"), codex);
        assert_eq!(of("C:\\Program Files\\WindowsApps\\OpenAI.Codex_26.1_x64__2p2n"), codex);
        assert_eq!(of("C:\\Program Files\\WindowsApps\\Claude_20.1_x64__abc"), ["%LOCALAPPDATA%\\Packages\\Claude_abc", "%TEMP%"]);
        assert_eq!(of("C:\\Program Files\\WindowsApps\\Microsoft.Paint_1_x64__8we"), ["%LOCALAPPDATA%\\Packages\\Microsoft.Paint_8we", "%TEMP%"]);
        for no in ["C:\\Program Files\\WindowsApps", "C:\\Program Files\\WindowsApps\\", "C:\\Program Files\\WindowsApps\\x", "C:\\Program Files\\WindowsApps\\.._1__", "C:\\Apps\\a.exe"] {
            assert_eq!(of(no), ["%TEMP%"], "{no}");
        }
    }

    #[test]
    fn too_wide() {
        let e = Env::demo();
        for p in ["C:\\", "D:\\", "C:\\Users", "C:\\Users\\sam\\", "C:\\Users\\sam\\AppData", "C:\\ProgramData", "\\\\nas\\photos"] {
            assert!(e.too_wide(p), "{p}");
        }
        for p in ["C:\\Work", "C:\\Users\\sam\\Documents", "D:\\x", "\\\\nas\\photos\\2026"] {
            assert!(!e.too_wide(p), "{p}");
        }
    }

    #[test]
    fn unknown_places_get_their_deepest_common_folder() {
        let l = |p: &str| Line { n: 1, app: 1, name: "Claude".into(), what: "read".into(), target: p.into(), times: 1, ..Default::default() };
        let lines = [l("C:\\Work\\site\\a\\1.txt"), l("C:\\Work\\site\\b"), l("C:\\Users\\sam\\Documents\\x.txt"), l("C:\\Users\\sam\\.ssh")];
        let a = asked(lines.iter(), &Env::demo(), &["%USERPROFILE%\\.ssh".into()]);
        assert_eq!(a.iter().map(|x| x.place.path.as_str()).collect::<Vec<_>>(), ["C:\\Users\\sam\\Documents", "C:\\Work\\site"]);
    }

    #[test]
    fn start_files_are_one_row() {
        let d = crate::demo::Demo::default();
        let lines: Vec<Line> = d.lines.iter().filter_map(Line::parse).filter(|l| l.app == 2).collect();
        let a = asked(lines.iter(), &Env::demo(), &[]);
        let start: Vec<&Ask> = a.iter().filter(|x| x.place.name.starts_with("Start files")).collect();
        assert_eq!(start.len(), 1);
        assert_eq!(start[0].rules, ["C:\\Users\\sam\\.bashrc", "C:\\Users\\sam\\.bash_profile"]);
        assert!(a.iter().filter(|x| !x.place.together).all(|x| x.rules == [x.place.path.clone()]));
    }

    #[test]
    fn names_that_lead_elsewhere() {
        let l = |host: &str, end: Option<&str>| Line { n: 1, app: 1, name: "Claude".into(), net: true, what: "connect".into(), target: host.into(), leads_to: end.map(Into::into), times: 1, ..Default::default() };
        let w = |host, end| Worth::of(&l(host, end), &Place::address(host), false, false);
        assert_eq!(w("s-cdn.example.com", Some("b-0.hexagon-cdn.com")), Some(Worth::Tracker));
        assert_eq!(w("a.example.com", Some("edge.other.net")), Some(Worth::Leads));
        assert_eq!(w("a.example.com", Some("b.example.com.")), None);
        assert_eq!(w("a.example.com", None), None);
        assert_eq!(owner("a.b.example.co.uk"), "example.co.uk");
    }
}
