//! Which running programs belong to an app: its own, and everything those started.

use super::App;
use crate::filter::wide;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::GetLongPathNameW;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};

/// One line of Windows' process list.
#[derive(Clone, Debug)]
pub struct Entry {
    pub pid: u32,
    pub parent: u32,
    /// Only the file's name, in small letters.
    pub file: String,
}

pub fn running() -> Vec<Entry> {
    let mut all = vec![];
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return all;
        }
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(h, &mut e);
        while more != 0 {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(260);
            all.push(Entry { pid: e.th32ProcessID, parent: e.th32ParentProcessID, file: String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase() });
            more = Process32NextW(h, &mut e);
        }
        CloseHandle(h);
    }
    all
}

/// When it started, and its file.
pub fn about(pid: u32) -> Option<(u64, String)> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let (mut t, mut x) = (FILETIME::default(), [FILETIME::default(); 3]);
        let [a, b, c] = &mut x;
        let mut p = vec![0u16; 32768];
        let mut n = p.len() as u32;
        let ok = GetProcessTimes(h, &mut t, a, b, c) != 0 && QueryFullProcessImageNameW(h, 0, p.as_mut_ptr(), &mut n) != 0;
        CloseHandle(h);
        ok.then(|| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64, plain(&String::from_utf16_lossy(&p[..n as usize]))))
    }
}

/// One spelling per file: small letters, long names. Links are not followed: an app that is listed through a link is found by `real`.
fn plain(path: &str) -> String {
    let mut b = vec![0u16; 32768];
    let n = unsafe { GetLongPathNameW(wide(path).as_ptr(), b.as_mut_ptr(), b.len() as u32) } as usize;
    let long = if n == 0 || n >= b.len() { path.to_string() } else { String::from_utf16_lossy(&b[..n]) };
    long.to_lowercase()
}

/// Where a file or folder really is, in the same spelling.
pub fn real(path: &str) -> String {
    match std::fs::canonicalize(path) {
        Ok(p) => p.to_string_lossy().trim_start_matches(r"\\?\").trim_end_matches('\\').to_lowercase(),
        Err(_) => plain(path.trim_end_matches('\\')),
    }
}

/// The programs in an app's folder (or the one file), as far as they exist.
pub fn files(program: &str) -> Vec<String> {
    let (mut out, mut todo) = (vec![], vec![std::path::PathBuf::from(program)]);
    if program.ends_with(".exe") {
        return if std::path::Path::new(program).exists() { vec![program.to_string()] } else { vec![] };
    }
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => todo.push(e.path()),
                Ok(_) if e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) => out.push(e.path().to_string_lossy().to_lowercase()),
                _ => {}
            }
        }
    }
    out
}

/// Now, in 100 ns since 1601.
pub fn now_filetime() -> u64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    t.as_nanos() as u64 / 100 + 116_444_736_000_000_000
}

struct Known {
    parent: u32,
    born: u64,
    file: String,
    /// Empty: it could not be read.
    path: String,
    seen: Instant,
    /// The app it was given to by `tell`.
    told: Option<u32>,
    /// The driver holds it, and judges its connections by itself.
    held: bool,
    app: Option<u32>,
    /// When it was first missing: for us, and as Windows' time.
    gone: Option<(Instant, u64)>,
}

#[derive(Default)]
pub struct Family(HashMap<u32, Known>);

/// An ended program is remembered this long, so its children and its refused connections can still be told.
const REMEMBER: Duration = Duration::from_secs(10);

impl Family {
    /// True if something changed.
    pub fn update(&mut self, now: &[Entry], apps: &[App], about: impl Fn(u32) -> Option<(u64, String)>) -> bool {
        let mut changed = false;
        for e in now {
            // the same number with the same parent and file: the same program. Windows doesn't give a number out again within moments
            if let Some(k) = self.0.get_mut(&e.pid).filter(|k| k.gone.is_none() && k.parent == e.parent && k.file == e.file) {
                // in its first moment a program's file can't be read yet; some never let it be read
                if k.path.is_empty() && k.seen.elapsed() < REMEMBER {
                    if let Some((born, path)) = about(e.pid) {
                        (k.born, k.path, changed) = (born, path, true);
                    }
                }
                continue;
            }
            let (born, path) = about(e.pid).unwrap_or_default();
            let told = self.0.get(&e.pid).filter(|k| k.born == born && k.gone.is_none()).and_then(|k| k.told);
            self.0.insert(e.pid, Known { parent: e.parent, born, file: e.file.clone(), path, seen: Instant::now(), told, held: false, app: None, gone: None });
            changed = true;
        }
        let alive: HashSet<u32> = now.iter().map(|e| e.pid).collect();
        for (pid, k) in &mut self.0 {
            if k.gone.is_none() && !alive.contains(pid) {
                k.gone = Some((Instant::now(), now_filetime()));
                changed = true;
            }
        }
        let parents: HashSet<u32> = self.0.values().filter(|k| k.gone.is_none()).map(|k| k.parent).collect();
        self.0.retain(|pid, k| k.gone.is_none_or(|t| t.0.elapsed() < REMEMBER || parents.contains(pid)));
        if changed {
            self.sort(apps);
        }
        changed
    }

    /// Gives every program its app, parents first.
    pub fn sort(&mut self, apps: &[App]) {
        let mut order: Vec<(u64, u32)> = self.0.iter().map(|(p, k)| (k.born, *p)).collect();
        order.sort();
        for (born, pid) in order {
            let k = &self.0[&pid];
            // a parent that is younger than its child is another program with the same number
            let parent = self.0.get(&k.parent).filter(|p| born != 0 && k.parent != pid && p.born <= born).and_then(|p| p.app);
            let app = k.told.or_else(|| apps.iter().find(|a| a.owns(&k.path)).map(|a| a.id)).or(parent);
            self.0.get_mut(&pid).unwrap().app = app;
        }
    }

    /// Somebody knows better (the service started it, or the driver said so).
    pub fn tell(&mut self, pid: u32, app: u32, born: u64, path: String) {
        let file = path.rsplit('\\').next().unwrap_or("").to_string();
        self.0.insert(pid, Known { parent: 0, born, file, path, seen: Instant::now(), told: Some(app), held: false, app: Some(app), gone: None });
    }

    /// Asks the driver which of the apps' programs it holds. It lacks those that ran before their app was added, and what those start.
    /// With None there is no driver.
    pub fn held(&mut self, ask: Option<impl Fn(u32) -> bool>) {
        for (pid, k) in self.0.iter_mut().filter(|(_, k)| k.app.is_some() && k.gone.is_none()) {
            k.held = ask.as_ref().is_some_and(|a| k.held || a(*pid));
        }
    }

    /// Does a program with this file run for an app, or did it a moment ago, that the driver doesn't hold?
    pub fn loose(&self, path: &str) -> bool {
        self.0.values().any(|k| k.app.is_some() && !k.held && k.path == path)
    }

    pub fn any_loose(&self) -> bool {
        self.0.values().any(|k| k.app.is_some() && !k.held && k.gone.is_none())
    }

    pub fn file(&self, pid: u32) -> Option<&str> {
        self.0.get(&pid).map(|k| k.path.as_str()).filter(|p| !p.is_empty())
    }

    /// Every program file that runs for an app and that the driver doesn't hold, with the apps it runs for; and those that also run for nobody, for the user himself.
    pub fn paths(&self) -> (BTreeMap<String, BTreeSet<u32>>, BTreeSet<String>) {
        let mut all: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
        let alive = || self.0.values().filter(|k| k.gone.is_none());
        for k in alive().filter(|k| !k.path.is_empty() && !k.held) {
            if let Some(a) = k.app {
                all.entry(k.path.clone()).or_default().insert(a);
            }
        }
        let free: Vec<&Known> = alive().filter(|k| k.app.is_none()).collect();
        let shared = all.keys().filter(|p| free.iter().any(|k| k.path == **p || k.path.is_empty() && p.ends_with(&format!("\\{}", k.file)))).cloned().collect();
        (all, shared)
    }

    /// The one program of an app with this file that ran at this time; None if there were several, because Windows' log doesn't say which.
    pub fn pid(&self, path: &str, time: u64) -> Option<u32> {
        let ran = |k: &Known| k.born <= time && k.gone.is_none_or(|t| t.1 >= time);
        let mut with = self.0.iter().filter(|(_, k)| k.app.is_some() && k.path == path && ran(k)).map(|(p, _)| *p);
        with.next().filter(|_| with.next().is_none())
    }

    pub fn count(&self, apps: &HashSet<u32>) -> usize {
        self.0.values().filter(|k| k.gone.is_none() && k.app.is_some_and(|a| apps.contains(&a))).count()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{App, Mode};
    use super::*;

    fn apps() -> Vec<App> {
        vec![App { id: 7, name: "A".into(), program: r"c:\app".into(), mode: Mode::AllowList, allow: vec![] }]
    }

    fn family(list: &[(u32, u32, u64, &str)]) -> Family {
        let mut f = Family::default();
        step(&mut f, list);
        f
    }

    fn step(f: &mut Family, list: &[(u32, u32, u64, &str)]) {
        let now: Vec<Entry> = list.iter().map(|x| Entry { pid: x.0, parent: x.1, file: x.3.rsplit('\\').next().unwrap().into() }).collect();
        f.update(&now, &apps(), |p| list.iter().find(|x| x.0 == p).map(|x| (x.2, x.3.to_string())));
    }

    const APP: (u32, u32, u64, &str) = (10, 1, 100, r"c:\app\a.exe");

    #[test]
    fn children_and_their_children_belong_to_the_app() {
        let (all, shared) = family(&[(30, 20, 120, r"c:\git\git.exe"), (20, 10, 110, r"c:\win\cmd.exe"), APP, (40, 1, 90, r"c:\win\note.exe")]).paths();
        assert_eq!(all.keys().collect::<Vec<_>>(), [r"c:\app\a.exe", r"c:\git\git.exe", r"c:\win\cmd.exe"]);
        assert!(shared.is_empty());
    }

    #[test]
    fn a_child_stays_when_its_parent_has_ended() {
        let mut f = family(&[APP, (20, 10, 110, r"c:\win\cmd.exe")]);
        step(&mut f, &[APP, (30, 20, 120, r"c:\git\git.exe")]);
        assert!(f.paths().0.contains_key(r"c:\git\git.exe"));
        step(&mut f, &[(30, 20, 120, r"c:\git\git.exe")]);
        assert_eq!(f.paths().0.len(), 1);
    }

    #[test]
    fn a_used_again_number_is_not_a_parent() {
        assert_eq!(family(&[APP, (20, 10, 50, r"c:\win\note.exe")]).paths().0.len(), 1);
    }

    #[test]
    fn the_users_own_copy_is_seen() {
        let f = family(&[APP, (20, 10, 110, r"c:\git\git.exe"), (50, 1, 60, r"c:\git\git.exe")]);
        assert!(f.paths().1.contains(r"c:\git\git.exe"));
        let mut hidden = Family::default();
        let now = [(10, 1, "a.exe"), (20, 10, "git.exe"), (50, 1, "git.exe")].map(|x| Entry { pid: x.0, parent: x.1, file: x.2.into() });
        hidden.update(&now, &apps(), |p| [(10, (100, r"c:\app\a.exe".into())), (20, (110, r"c:\git\git.exe".into()))].into_iter().find(|x| x.0 == p).map(|x| x.1));
        assert!(hidden.paths().1.contains(r"c:\git\git.exe"), "one whose file can't be read counts by its name");
    }

    #[test]
    fn a_file_that_could_not_be_read_is_asked_for_again() {
        let mut f = Family::default();
        let now = [(10, 1, "a.exe"), (20, 10, "git.exe")].map(|x| Entry { pid: x.0, parent: x.1, file: x.2.into() });
        f.update(&now, &apps(), |p| (p == 10).then(|| (100, r"c:\app\a.exe".into())));
        assert!(!f.paths().0.contains_key(r"c:\git\git.exe"));
        f.update(&now, &apps(), |p| (p == 20).then(|| (110, r"c:\git\git.exe".into())));
        assert!(f.paths().0.contains_key(r"c:\git\git.exe") && f.paths().1.is_empty());
    }

    #[test]
    fn a_told_program_and_its_children_belong_to_the_app() {
        let mut f = Family::default();
        f.tell(20, 7, 110, r"c:\x\run.exe".into());
        let now = [(20, 1, 110, r"c:\x\run.exe"), (30, 20, 120, r"c:\x\b.exe")];
        step(&mut f, &now);
        assert_eq!(f.paths().0.len(), 2);
        assert_eq!((f.pid(r"c:\x\b.exe", 120), f.pid(r"c:\x\b.exe", 119)), (Some(30), None));
    }

    #[test]
    fn what_the_driver_holds_needs_no_filter_of_its_file() {
        let git = r"c:\git\git.exe";
        let list = [APP, (20, 10, 110, git), (50, 1, 60, git)];
        let mut f = family(&list);
        f.held(Some(|p| p == 10 || p == 20));
        assert!(f.paths().0.is_empty() && f.paths().1.is_empty(), "the user's own git is not touched, and the app's is not left open");
        assert!(!f.loose(git) && !f.any_loose());
        assert_eq!(f.count(&HashSet::from([7])), 2);
        // a child of one that ran before its app was added
        step(&mut f, &[APP, (20, 10, 110, git), (50, 1, 60, git), (60, 20, 130, r"c:\win\cmd.exe")]);
        f.held(Some(|p| p == 10));
        assert!(f.loose(r"c:\win\cmd.exe") && f.any_loose() && f.paths().0.len() == 1);
        // the driver has gone
        f.held(None::<fn(u32) -> bool>);
        assert_eq!(f.paths().0.len(), 3);
    }

    #[test]
    fn this_test_is_in_the_real_list() {
        let t = Instant::now();
        let all: Vec<_> = (0..20).map(|_| running()).collect();
        println!("one look at the process list: {:?}, {} programs", t.elapsed() / 20, all[0].len());
        let me = running().into_iter().find(|e| e.pid == std::process::id()).unwrap();
        let (born, path) = about(me.pid).unwrap();
        assert!(born > 0 && path.ends_with(&format!("\\{}", me.file)));
        assert_eq!(real(&path), path);
    }
}
