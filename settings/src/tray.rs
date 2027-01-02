//! The icon next to the clock and the notifications: a small program of its own (`--tray`), so they stay when the window is closed.
//! It can't switch the protection off. That is the service's.

use crate::ask::Asker;
use crate::facts::{self, Facts};
use crate::link::{Known, Link, Watch, PIPE};
use crate::log::{rows, Row};
use crate::places::{Env, Worth};
use crate::raster::{icon, State};
use crate::rules::{self, Mode};
use crate::text::{count, f, t, times};
use crate::win;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// To the window's ear: show this log line, or what this app asked for.
pub const SHOW_LINE: u32 = WM_APP + 1;
/// To the window's ear: show what this app may know about the PC.
pub const SHOW_FACTS: u32 = WM_APP + 4;
const ICON: u32 = WM_APP + 2;
const CHANGED: u32 = WM_APP + 3;
const ASK_TIMER: usize = 2;
const AN_HOUR: Duration = Duration::from_secs(3600);

/// The whole state: the worst one wins; an app that is switched off doesn't count.
pub fn state(k: &Known) -> State {
    let apps = k.rules.as_ref().map_or(&[][..], |r| r.apps());
    if !k.filter_loaded() || k.rules_error.is_some() {
        State::NotProtected
    } else if apps.iter().any(|a| rules::mode(a) == Mode::Monitor) {
        State::Monitoring
    } else {
        State::Protecting
    }
}

/// One line of words for the state.
pub fn state_line(k: &Known) -> String {
    let names = |m: Mode| k.rules.iter().flat_map(|r| r.apps()).filter(|a| rules::mode(a) == m).map(|a| rules::name(a).to_string()).collect::<Vec<_>>();
    match state(k) {
        State::NotProtected => t("state-not-protected").into(),
        State::Monitoring => f("state-monitoring", &[("apps", &names(Mode::Monitor).join(t("comma")))]),
        State::Protecting => count("state-protecting", names(Mode::Protect).len() + names(Mode::Ask).len()),
    }
}

/// What the window opens on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Show {
    /// a line of the log; 0: only the window
    Line(u64),
    /// what this app asked for
    Asked(u64),
    /// what this app may know about the PC
    Facts(u64),
}

/// A notification: title, text, what a click on it opens.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub title: String,
    pub text: String,
    pub show: Show,
}

/// Decides what to tell: only "worth a look", only for apps that want it, the first at once, then one an hour with everything since.
#[derive(Default)]
pub struct Notes {
    /// lines up to this one are old
    seen: Option<u64>,
    last: HashMap<u64, Instant>,
    waiting: HashMap<u64, Vec<Row>>,
}

impl Notes {
    /// `rows` are newest first.
    pub fn look(&mut self, rows: &[Row], wants: &dyn Fn(u64) -> bool, now: Instant) -> Vec<Note> {
        let top = rows.iter().map(|r| r.n).max().unwrap_or(0);
        let Some(seen) = self.seen.replace(top) else { return vec![] };
        for r in rows.iter().filter(|r| r.n > seen && r.worth.is_some() && !r.seen && wants(r.app)) {
            let w = self.waiting.entry(r.app).or_default();
            w.retain(|x| x.place.path != r.place.path || x.refused != r.refused);
            w.push(r.clone());
        }
        let mut out = vec![];
        for (app, list) in &mut self.waiting {
            if list.is_empty() || self.last.get(app).is_some_and(|t| now.duration_since(*t) < AN_HOUR) {
                continue;
            }
            self.last.insert(*app, now);
            out.push(note(list));
            list.clear();
        }
        out
    }
}

fn note(list: &mut [Row]) -> Note {
    list.sort_by_key(|r| (r.worth, std::cmp::Reverse(r.n)));
    let r = &list[0];
    if list.len() > 1 {
        let names: Vec<&str> = list.iter().take(2).map(|r| r.place.name.as_str()).collect();
        let more = if list.len() > 2 { f("note-more", &[("n", &(list.len() - 2).to_string())]) } else { String::new() };
        let all = if list.iter().all(|r| r.refused) { t("note-all-refused") } else { t("note-not-all-refused") };
        return Note { title: f("note-many", &[("app", &r.name), ("n", &list.len().to_string())]), text: format!("{}{more}. {all}", names.join(t("comma"))), show: Show::Line(r.n) };
    }
    let did = if r.refused { f("note-refused", &[("times", &times(r.times))]) } else { f("note-monitored", &[("app", &r.name)]) };
    if r.worth == Some(Worth::Leads) || r.worth == Some(Worth::Tracker) {
        let to = f("note-leads", &[("name", &r.place.name), ("end", r.leads_to.as_deref().unwrap_or(&r.place.name))]);
        return Note { title: f("note-other-company", &[("app", &r.name)]), text: format!("{to} {did}"), show: Show::Line(r.n) };
    }
    Note { title: f("note-one", &[("app", &r.name), ("place", &r.place.name)]), text: did, show: Show::Line(r.n) }
}

/// Facts about this PC that this app was refused for the first time.
fn facts_note(facts: &Facts, app: u64, name: &str, new: &[String]) -> Note {
    let names: Vec<&str> = new.iter().filter_map(|f| facts.fact(f)).map(|f| f.name()).collect();
    let more = if names.len() > 3 { f("note-more", &[("n", &(names.len() - 3).to_string())]) } else { String::new() };
    let list = names[..names.len().min(3)].join(t("comma")) + &more;
    Note { title: f("note-facts", &[("app", name)]), text: f("note-facts-text", &[("facts", &list)]), show: Show::Facts(app) }
}

struct Tray {
    window: HWND,
    watch: Arc<Watch>,
    env: Env,
    demo: bool,
    notes: Notes,
    turn: u64,
    was_loaded: Option<bool>,
    quiet_until: Option<Instant>,
    /// what a click on the last notification opens
    click: Show,
    icons: HashMap<u8, HICON>,
    updated: HashMap<u64, i64>,
    looked: Option<Instant>,
    asker: Asker,
    facts: facts::News,
    /// the open window of "Ask me"
    question: Option<std::process::Child>,
}

thread_local!(static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) });

fn hicon(s: State) -> HICON {
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON).max(16) as usize;
        let mut p = icon(s, size);
        p.chunks_mut(4).for_each(|c| c.swap(0, 2));
        let mask = vec![0u8; size.div_ceil(16) * 2 * size];
        CreateIcon(None, size as i32, size as i32, 1, 32, mask.as_ptr(), p.as_ptr()).unwrap_or_default()
    }
}

fn put(to: &mut [u16], s: &str) {
    let mut v: Vec<u16> = s.encode_utf16().take(to.len() - 1).collect();
    // not half of a character at the end
    if v.last().is_some_and(|x| (0xD800..0xDC00).contains(x)) {
        v.pop();
    }
    v.push(0);
    to[..v.len()].copy_from_slice(&v);
}

impl Tray {
    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.window, uID: 1, ..Default::default() }
    }

    fn show(&mut self, how: NOTIFY_ICON_MESSAGE) {
        let (s, line) = {
            let k = self.watch.known();
            if k.status.is_none() { (State::NotProtected, t("state-asking").to_string()) } else { (state(&k), state_line(&k)) }
        };
        let mut d = self.data();
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        d.uCallbackMessage = ICON;
        d.hIcon = *self.icons.entry(s as u8).or_insert_with(|| hicon(s));
        put(&mut d.szTip, &format!("Siyaji: {line}"));
        unsafe {
            let _ = Shell_NotifyIconW(how, &d);
        }
    }

    fn tell(&mut self, n: &Note) {
        let mut d = self.data();
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME | NIIF_NONE;
        put(&mut d.szInfoTitle, &n.title);
        put(&mut d.szInfo, &n.text);
        self.click = n.show;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    /// "Ask me": looks every two seconds whether there is something to ask.
    fn ask(&mut self) {
        let k = self.watch.known();
        let Some(r) = k.rules.as_ref().filter(|r| k.caught_up && k.filter_loaded() && r.apps().iter().any(|a| rules::mode(a) == Mode::Ask)) else { return };
        let input = if self.demo { None } else { win::in_front() }.and_then(|(exe, t)| {
            let a = r.apps().iter().find(|a| rules::inside(&exe, &self.env.full(rules::program(a))))?;
            Some((rules::id(a), t))
        });
        let open = self.question.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)));
        let none = serde_json::json!({});
        let q = self.asker.look(k.lines.iter(), &self.env, r, k.mine.as_ref().unwrap_or(&none), input, crate::ui::now(), !open && !win::quiet());
        drop(k);
        if let (Some(q), Ok(exe)) = (q, std::env::current_exe()) {
            let mut c = std::process::Command::new(exe);
            if self.demo {
                c.arg("--demo");
            }
            self.question = c.arg("--question").arg(q.app.to_string()).args(&q.places).spawn().ok();
        }
    }

    /// Tells when an app was refused a fact for the first time. Always, as the filter's end: it isn't an unusual request, it is Siyaji's own doing.
    fn tell_facts(&mut self) {
        if self.quiet_until.is_some_and(|t| t > Instant::now()) || !self.demo && win::quiet() {
            return;
        }
        let k = self.watch.known();
        // without the user's file nobody knows what was told before
        let (Some(facts), Some(r), Some(mine)) = (k.facts(), &k.rules, &k.mine) else { return };
        let new = self.facts.look(facts, r, mine, crate::ui::now());
        let notes: Vec<Note> = new.iter().map(|(app, new)| facts_note(facts, *app, r.app(*app).map_or("?", rules::name), new)).collect();
        drop(k);
        notes.iter().for_each(|n| self.tell(n));
        if !new.is_empty() {
            let w = self.watch.clone();
            std::thread::spawn(move || {
                let _ = w.link.change_mine(|m| new.iter().fold(m.clone(), |m, (app, facts)| facts::mark(&m, *app, facts, "told")));
            });
        }
    }

    fn changed(&mut self) {
        if let Some(m) = &self.watch.known().mine {
            crate::text::set_language(m["language"].as_str().unwrap_or(""));
        }
        self.show(NIM_MODIFY);
        let k = self.watch.known().clone();
        if k.status.is_none() {
            return;
        }
        let loaded = k.filter_loaded();
        if self.was_loaded.replace(loaded) == Some(true) && !loaded {
            self.tell(&Note { title: t("note-stopped").into(), text: t("note-stopped-text").into(), show: Show::Line(0) });
        }
        // the first look at the whole log is not news
        if !k.caught_up || (k.turn == self.turn && self.notes.waiting.values().all(Vec::is_empty)) {
            return;
        }
        self.turn = k.turn;
        let Some(r) = &k.rules else { return };
        if !r.apps().iter().any(rules::notify) {
            self.notes.seen = k.lines.iter().next_back().map(|l| l.n).or(Some(0));
            return;
        }
        if !self.demo && self.looked.is_none_or(|t| t.elapsed() > Duration::from_secs(600)) {
            self.looked = Some(Instant::now());
            // the service can look into folders that a user can't
            self.updated = r.apps().iter().filter_map(|a| Some((rules::id(a), k.updated(rules::id(a)).or_else(|| win::updated(&self.env.full(rules::program(a))))?))).collect();
        }
        let mut list = rows(&k.lines, &self.env, &self.updated);
        if let Some(m) = &k.mine {
            crate::log::apply_seen(&mut list, m, &self.updated);
        }
        let notes = self.notes.look(&list, &|id| r.app(id).is_some_and(rules::notify), Instant::now());
        if self.quiet_until.is_none_or(|t| t < Instant::now()) {
            notes.iter().for_each(|n| self.tell(n));
        }
    }
}

/// Opens the window, or brings the open one to the front.
fn open_window(demo: bool, show: Show) {
    if win::tell_window(show) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let mut c = std::process::Command::new(exe);
    let (name, n) = match show {
        Show::Line(n) => ("--line", n),
        Show::Asked(n) => ("--asked", n),
        Show::Facts(n) => ("--facts", n),
    };
    c.args([name, &n.to_string()]);
    if demo {
        c.arg("--demo");
    }
    let _ = c.spawn();
}

unsafe extern "system" fn tray_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let with = |go: &mut dyn FnMut(&mut Tray)| TRAY.with(|t| {
        // a menu runs messages of its own while the tray is in use: those wait for the next change
        if let Ok(mut t) = t.try_borrow_mut() {
            if let Some(t) = t.as_mut() {
                go(t);
            }
        }
    });
    match m {
        CHANGED => with(&mut |t| t.changed()),
        WM_TIMER if wp.0 == ASK_TIMER => with(&mut |t| {
            t.ask();
            t.tell_facts();
        }),
        WM_TIMER => with(&mut |t| t.changed()),
        ICON => {
            let (mut demo, mut click) = (false, Show::Line(0));
            with(&mut |t| (demo, click) = (t.demo, t.click));
            match lp.0 as u32 {
                WM_LBUTTONUP => open_window(demo, Show::Line(0)),
                NIN_BALLOONUSERCLICK => open_window(demo, click),
                WM_RBUTTONUP | WM_CONTEXTMENU => menu(h, demo),
                _ => {}
            }
        }
        WM_DESTROY => {
            with(&mut |t| unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &t.data());
            });
            PostQuitMessage(0);
        }
        // Explorer started again: the icon must be put back
        _ if m == RegisterWindowMessageW(w!("TaskbarCreated")) => with(&mut |t| t.show(NIM_ADD)),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

fn menu(h: HWND, demo: bool) {
    let (mut line, mut quiet) = (String::new(), false);
    TRAY.with(|t| {
        if let Some(t) = t.borrow().as_ref() {
            line = state_line(&t.watch.known());
            quiet = t.quiet_until.is_some_and(|q| q > Instant::now());
        }
    });
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let add = |id: usize, flags: MENU_ITEM_FLAGS, s: &str| {
            let _ = AppendMenuW(m, flags, id, &HSTRING::from(s));
        };
        add(0, MF_STRING | MF_DISABLED, &line);
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        add(1, MF_STRING, t("open-pcbash"));
        add(2, MF_STRING | if quiet { MF_CHECKED } else { MF_UNCHECKED }, t("pause-notifications"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        add(3, MF_STRING, t("hide-icon"));
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // without this the menu stays open when the user clicks elsewhere
        let _ = SetForegroundWindow(h);
        let chosen = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | if crate::text::rtl() { TPM_LAYOUTRTL } else { TRACK_POPUP_MENU_FLAGS(0) }, p.x, p.y, None, h, None).0;
        let _ = DestroyMenu(m);
        match chosen {
            1 => open_window(demo, Show::Line(0)),
            2 => TRAY.with(|t| {
                if let Some(t) = t.borrow_mut().as_mut() {
                    t.quiet_until = (!quiet).then(|| Instant::now() + AN_HOUR);
                }
            }),
            3 => {
                let _ = DestroyWindow(h);
            }
            _ => {}
        }
    }
}

/// A window that is never shown, only to hear messages.
fn hidden_window(class: PCWSTR, run: WNDPROC) -> Option<HWND> {
    unsafe {
        let me = GetModuleHandleW(None).ok()?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: run, hInstance: me.into(), lpszClassName: class, ..Default::default() });
        CreateWindowExW(WINDOW_EX_STYLE(0), class, PCWSTR::null(), WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(me.into()), None).ok()
    }
}

fn messages() {
    unsafe {
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

pub fn running() -> bool {
    unsafe { FindWindowW(w!("pcbash-tray"), PCWSTR::null()).is_ok() }
}

/// `--tray`. Ends when the user hides the icon.
pub fn run(demo: bool) {
    if running() {
        return;
    }
    let Some(window) = hidden_window(w!("pcbash-tray"), Some(tray_proc)) else { return };
    let to = window.0 as isize;
    let link = if demo { Link::Demo(Arc::new(Mutex::new(Default::default()))) } else { Link::Pipe(PIPE.into()) };
    let watch = Watch::start(link.clone(), crate::link::KEEP, move || unsafe {
        let _ = PostMessageW(Some(HWND(to as _)), CHANGED, WPARAM(0), LPARAM(0));
    });
    if let Link::Demo(d) = link {
        // something to tell after a few seconds
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(6));
            let now = chrono::Utc::now().timestamp();
            d.lock().unwrap().file(now, 1, "read", &format!("{}\\.ssh", crate::demo::U), true, 3);
        });
    }
    TRAY.with(|t| {
        let env = if demo { Env::demo() } else { Env::real() };
        let mut tray = Tray { window, watch, env, demo, notes: Notes::default(), turn: 0, was_loaded: None, quiet_until: None, click: Show::Line(0), icons: HashMap::new(), updated: HashMap::new(), looked: None, asker: Asker::default(), facts: Default::default(), question: None };
        tray.show(NIM_ADD);
        *t.borrow_mut() = Some(tray);
    });
    unsafe {
        // for what waits until the hour is over
        SetTimer(Some(window), 1, 60_000, None);
        SetTimer(Some(window), ASK_TIMER, 2_000, None);
    }
    messages();
}

type Heard = Box<dyn Fn(Show) + Send>;
static EAR: Mutex<Option<Heard>> = Mutex::new(None);

unsafe extern "system" fn ear_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == SHOW_LINE || m == SHOW_FACTS {
        if let Some(f) = EAR.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            f(if m == SHOW_FACTS { Show::Facts(lp.0 as u64) } else if lp.0 > 0 { Show::Asked(lp.0 as u64) } else { Show::Line(wp.0 as u64) });
        }
        return LRESULT(0);
    }
    DefWindowProcW(h, m, wp, lp)
}

/// The open window hears here what to show.
pub fn listen(heard: impl Fn(Show) + Send + 'static) {
    *EAR.lock().unwrap() = Some(Box::new(heard));
    std::thread::spawn(|| {
        if hidden_window(w!("pcbash-settings-ear"), Some(ear_proc)).is_some() {
            messages();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::Demo;
    use crate::log::Line;

    fn of(d: &Demo) -> Vec<Row> {
        rows(&d.lines.iter().filter_map(Line::parse).collect::<Vec<_>>(), &Env::demo(), &HashMap::new())
    }

    #[test]
    fn notifications_are_few() {
        let now = 1_800_000_000;
        let (mut d, mut n, t0) = (Demo::new(now), Notes::default(), Instant::now());
        let only_claude = |id| id == 1;
        assert!(n.look(&of(&d), &only_claude, t0).is_empty(), "the old log is not news");
        d.file(now + 1, 1, "read", "C:\\Users\\sam\\.ssh", true, 3);
        d.file(now + 1, 2, "read", "C:\\Users\\sam\\.ssh", true, 3);
        let first = n.look(&of(&d), &only_claude, t0);
        assert_eq!(first.len(), 1, "{first:?}");
        assert_eq!(first[0].title, "Claude asked for your SSH keys");
        for (i, p) in ["Documents\\a", "Documents\\b", "Desktop", ".gnupg", ".gitconfig"].iter().enumerate() {
            d.file(now + 9 + i as i64, 1, "read", &format!("C:\\Users\\sam\\{p}"), true, 1);
            assert!(n.look(&of(&d), &only_claude, t0 + Duration::from_secs(60)).is_empty(), "once an hour");
        }
        let later = n.look(&of(&d), &only_claude, t0 + Duration::from_secs(3601));
        assert_eq!(later.len(), 1);
        assert!(later[0].title.contains('3') && later[0].text.contains("GPG"), "{later:?}");
        assert!(n.look(&of(&d), &only_claude, t0 + Duration::from_secs(9000)).is_empty());
    }

    #[test]
    fn refused_facts_are_one_note() {
        let d = Facts::parse(&Demo::new(1_800_000_000).answer(&serde_json::json!({ "do": "facts" }))).unwrap();
        let ids = ["hosts-file", "connections", "printers", "sound", "usb"].map(String::from);
        let one = facts_note(&d, 1, "Claude", &ids[..1]);
        assert_eq!((one.title.as_str(), one.show), ("Claude asked about this PC", Show::Facts(1)));
        assert!(one.text.starts_with("Refused: The hosts file"), "{}", one.text);
        let many = facts_note(&d, 1, "Claude", &ids).text;
        assert!(many.contains("Open connections, Printers and 2 more"), "{many}");
        crate::text::set_language_here("ar");
        assert!(facts_note(&d, 1, "Claude", &ids).text.contains("الطابعات"));
    }

    #[test]
    fn the_worst_state_wins() {
        let d = Demo::new(1_800_000_000);
        let mut k = Known { status: Some(Ok(serde_json::json!({ "filter": "loaded" }))), rules: Some(crate::rules::Rules(d.rules)), ..Default::default() };
        assert_eq!(state(&k), State::Monitoring);
        k.status = Some(Ok(serde_json::json!({ "filter": "not signed" })));
        assert_eq!(state(&k), State::NotProtected);
        k.status = Some(Err("gone".into()));
        assert_eq!(state(&k), State::NotProtected);
    }
}
