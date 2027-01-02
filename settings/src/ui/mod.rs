//! The window: its frame, what it remembers, saving, and the questions it asks.

mod apps;
mod asked;
mod facts;
mod log_page;
pub mod picture;
pub mod question;
pub mod timeline;
mod widgets;

use crate::apply::{self, Saved};
use crate::demo::Demo;
use crate::link::{Known, Link, NoFacts, Watch, PIPE};
use crate::log::{rows, Filter, Row, Tab};
use crate::places::{Ask, Env};
use crate::raster::State;
use crate::rules::{self, Answer, Mode, Rules};
use crate::text::{count, f, t};
use crate::tray::Show;
use crate::theme::{self, bold, look, Sign, HEADING, TITLE as BIG};
use crate::{tray, win};
use eframe::egui::{self, Align, CentralPanel, Frame, Layout, Margin, Panel, RichText, Stroke, Ui, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use widgets::*;

pub const TITLE: &str = "Siyaji";
const LIMITS: &str = "https://github.com/Alihkhawaher/siyaji#limits";

#[derive(Clone)]
pub struct Start {
    pub demo: bool,
    pub show: Show,
    pub state: String,
    pub page: String,
    pub theme: String,
    pub scale: Option<f32>,
    pub shot: Option<String>,
    pub size: Option<[f32; 2]>,
}

impl Default for Start {
    fn default() -> Start {
        Start { demo: false, show: Show::Line(0), state: String::new(), page: String::new(), theme: String::new(), scale: None, shot: None, size: None }
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Page {
    Apps,
    App(u64),
    /// what the app asked for; true: only what was refused in the last 15 minutes
    Asked(u64, bool),
    /// what the app may know about this PC
    Facts(u64),
    Log,
    /// one app's requests along the time; 0: the page chooses the app
    Timeline(u64),
    Settings,
}

/// What a button of a question does.
#[derive(Clone)]
enum Act {
    Remove(u64),
    /// app, path as in the file, answer
    Answer(u64, String, Answer),
    Forget(u64, String),
    /// the same on the page "What did it ask for?", where it isn't a rule yet
    Choose(String, Answer),
    /// a yes for this fact or group of facts
    Consent(u64, String),
    PickFolder(u64, bool),
    Close,
    SaveAndClose,
}

struct Question {
    title: String,
    text: String,
    /// word, main button, what it does
    buttons: Vec<(String, bool, Option<Act>)>,
}

enum News {
    Folder(u64, bool, PathBuf),
    Program(PathBuf),
    /// how it went, and what was sent
    Saved(Saved, Box<Rules>),
    Show(Show),
    /// worked out in the background, and how long that took
    Rows(Vec<Row>, Asked, Duration),
    Timeline(u64, Box<crate::timeline::Timeline>),
    /// where the report is, or why there is none
    Report(Result<PathBuf, String>),
    /// the service didn't keep the user's own file
    NotKept(String),
}

/// The page "What did it ask for?": its list stays as it was when it was opened.
struct Asking {
    list: Vec<Ask>,
    answers: HashMap<String, Answer>,
    open: Option<String>,
    from: i64,
    to: i64,
    way_open: bool,
}

/// Every path that was asked for, for each app.
type Asked = HashMap<u64, Vec<crate::places::Once>>;
/// The places without an answer, and what they were worked out from: the rows' number and the answers.
type Questions = HashMap<u64, ((u64, Vec<String>), Arc<Vec<Ask>>)>;

/// More lines than this are worked out in the background, so that the window stays fluid.
const MANY: usize = 5_000;

/// The rows of the log are worked out after every change.
struct Work {
    wanted: bool,
    busy: bool,
    /// counts up each time the rows are new
    made: u64,
    took: Duration,
    done: Instant,
}

struct Adding {
    name: String,
    program: String,
    page: u8,
    /// what it can open from the start, and for which name it was looked up
    own: Vec<String>,
    own_for: (String, String),
    ask: bool,
    running: Vec<(String, String)>,
    search: String,
}

pub struct App {
    watch: Arc<Watch>,
    env: Env,
    start: Start,
    page: Page,
    known: Known,
    /// the rules that `draft` started from
    base: Rules,
    draft: Rules,
    rows: Vec<Row>,
    asked_once: Asked,
    questions: std::cell::RefCell<Questions>,
    work: Work,
    /// other apps that the log knows: removed ones and runs in the sandbox, the newest first
    others: Vec<(u64, String)>,
    /// for an app: the numbers it had before it was removed and added again, as after an update of a Store app. Known by its name
    before: HashMap<u64, Vec<u64>>,
    board: Option<timeline::Board>,
    /// the line of the log was opened from this app's timeline
    from_timeline: Option<u64>,
    rows_turn: u64,
    updated: HashMap<u64, i64>,
    gone: Vec<u64>,
    /// apps that ran when their rules were saved, until none of their programs runs any more
    restart: Vec<u64>,
    looked: Option<Instant>,
    filter: Filter,
    line: Option<u64>,
    asking: Option<Asking>,
    /// the groups of facts that are open on the page
    groups: Vec<String>,
    adding: Option<Adding>,
    question: Option<Question>,
    details: bool,
    address: String,
    address_error: bool,
    saving: bool,
    saved: Option<(Saved, Instant)>,
    close_after: bool,
    may_close: bool,
    after_save: Option<String>,
    began: Instant,
    fitted: bool,
    shot_at: Option<Instant>,
    news: mpsc::Receiver<News>,
    tell: mpsc::Sender<News>,
}

pub fn run(start: Start) {
    if !start.demo && win::tell_window(start.show) {
        return;
    }
    if !start.demo && !tray::running() {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--tray").spawn();
        }
    }
    let mut why = String::new();
    // OpenGL first; a virtual or remote PC may have none, and there Direct3D draws, also without a graphics card
    for renderer in [eframe::Renderer::Glow, eframe::Renderer::Wgpu] {
        let [w, h] = start.size.unwrap_or([1000.0, 720.0]);
        let opts = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title(TITLE)
                .with_icon(icon())
                .with_inner_size([w, h])
                .with_min_inner_size([360.0, 320.0]),
            centered: true,
            renderer,
            ..Default::default()
        };
        let s = start.clone();
        let make = move |cc: &eframe::CreationContext| {
            let a = App::new(&cc.egui_ctx, s);
            let (say, c) = (a.tell.clone(), cc.egui_ctx.clone());
            tray::listen(move |show| {
                let _ = say.send(News::Show(show));
                c.request_repaint();
            });
            Ok(Box::new(a) as Box<dyn eframe::App>)
        };
        match eframe::run_native("pcbash", opts, Box::new(make)) {
            Ok(()) => return,
            Err(e) => why = e.to_string(),
        }
    }
    win::message(TITLE, &f("no-window", &[("error", &why)]));
}

impl App {
    fn new(ctx: &egui::Context, start: Start) -> App {
        theme::set_up(ctx, &start.theme);
        ctx.set_zoom_factor(start.scale.unwrap_or_else(win::text_scale));
        let link = if start.demo {
            let mut d = match start.state.as_str() {
                "empty" => Demo::empty(),
                _ => Demo::default(),
            };
            match start.state.as_str() {
                "stopped" => d.filter = "The file filter is not running: Windows did not accept its signature (577).".into(),
                "dead" => d.dead = true,
                "old" => d.old = true,
                "answered" => d.rules["apps"][0]["consent"] = serde_json::json!({ "print": true, "sound": false, "antivirus": false }),
                "elsewhere" => d.suggested = String::new(),
                "day" => d = Demo::day(now()),
                "busy" => d = Demo::busy(now(), 100_000),
                _ => {}
            }
            Link::Demo(Arc::new(Mutex::new(d)))
        } else {
            Link::Pipe(PIPE.into())
        };
        let c = ctx.clone();
        let watch = Watch::start(link, crate::link::KEEP_WINDOW, move || c.request_repaint());
        let (tell, news) = mpsc::channel();
        let page = match start.page.as_str() {
            "log" | "worth" | "line" | "line-fact" => Page::Log,
            "app" => Page::App(1),
            "asked" => Page::Asked(2, false),
            "facts" | "facts-open" | "facts-changed" | "facts-ask" => Page::Facts(1),
            "facts-monitor" => Page::Facts(2),
            "settings" => Page::Settings,
            "timeline" | "timeline-save" | "timeline-mark" | "timeline-hour" => Page::Timeline(2),
            "timeline-closed" => Page::Timeline(1),
            _ => Page::Apps,
        };
        let mut a = App {
            watch, page, known: Known::default(), base: Rules::default(), draft: Rules::default(), rows: vec![], asked_once: HashMap::new(), before: HashMap::new(), questions: Default::default(), work: Work { wanted: false, busy: false, made: 0, took: Duration::ZERO, done: Instant::now() }, others: vec![], board: None, from_timeline: None, rows_turn: u64::MAX, updated: HashMap::new(), gone: vec![], restart: vec![], looked: None,
            env: if start.demo { Env::demo() } else { Env::real() },
            filter: Filter { tab: if start.page == "worth" { Tab::Worth } else { Tab::All }, app: None, days: 7, search: String::new() },
            line: None, asking: None, groups: vec![], adding: None, question: None, details: false, address: String::new(), address_error: false, saving: false, saved: None, close_after: false,
            may_close: false, after_save: None, began: Instant::now(), fitted: false, shot_at: None, news, tell, start,
        };
        match a.start.page.as_str() {
            "add" => a.adding = Some(Adding::new(a.start.demo)),
            "add2" => a.adding = Some(Adding { name: "Example Chat".into(), program: "C:\\Program Files\\Example Chat".into(), page: 2, ..Adding::new(true) }),
            _ => {}
        }
        if a.start.page == "facts-open" {
            a.groups = ["id", "network", "personal"].map(String::from).into();
        }
        if a.start.show != Show::Line(0) {
            a.show(a.start.show);
        }
        a
    }

    fn show(&mut self, what: Show) {
        match what {
            Show::Line(n) => self.show_line(n),
            Show::Asked(app) => self.go(Page::Asked(app, false)),
            Show::Facts(app) => self.go(Page::Facts(app)),
        }
    }

    fn show_line(&mut self, n: u64) {
        if n > 0 {
            self.page = Page::Log;
            self.filter = Filter { tab: Tab::All, app: None, days: 0, search: String::new() };
            self.line = Some(n);
        }
    }

    /// Takes over what the service said since the last picture.
    fn hear(&mut self, ctx: &egui::Context) {
        while let Ok(n) = self.news.try_recv() {
            match n {
                News::Folder(app, never, p) => self.folder_chosen(app, never, &p.display().to_string()),
                News::Program(p) => self.program_chosen(&p.display().to_string()),
                News::Show(what) => {
                    self.show(what);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                News::Saved(s, sent) => self.saved(ctx, s, &sent),
                News::Rows(rows, asked, took) => {
                    (self.work.busy, self.work.took, self.work.done) = (false, took, Instant::now());
                    self.take_rows(rows, asked);
                }
                News::Timeline(made, t) => self.take_timeline(made, *t),
                News::Report(r) => self.report_saved(r),
                News::NotKept(e) => {
                    if let Some(b) = &mut self.board {
                        b.error = Some(f("note-not-kept", &[("error", &e)]));
                    }
                }
            }
        }
        self.work_out(ctx);
        let turn = self.watch.known().turn;
        if turn == self.rows_turn {
            return;
        }
        self.rows_turn = turn;
        self.known = self.watch.known().clone();
        if let Some(m) = self.known.mine.as_ref().filter(|_| !self.start.demo) {
            crate::text::set_language(m["language"].as_str().unwrap_or(""));
        }
        if let Some(r) = &self.known.rules {
            if self.draft == self.base {
                self.draft = r.clone();
                self.base = r.clone();
                self.sort_apps();
            }
            if self.start.page == "facts-changed" && self.groups.is_empty() {
                self.groups = ["print", "programs"].map(String::from).into();
                self.set_consent(1, "programs", Some(true));
                self.set_consent(1, "installed-programs", Some(false));
                self.set_consent(1, "print", None);
            }
        }
        if !self.start.demo && self.looked.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
            self.looked = Some(Instant::now());
            (self.updated, self.gone) = (HashMap::new(), vec![]);
            for a in self.base.apps() {
                let p = self.env.full(rules::program(a));
                match win::updated(&p) {
                    Some(t) => {
                        self.updated.insert(rules::id(a), t);
                    }
                    None if win::is_gone(&p) => self.gone.push(rules::id(a)),
                    None => {}
                }
            }
        }
        let k = &self.known;
        self.restart.retain(|id| k.running(*id) != Some(0) && k.rules.as_ref().is_none_or(|r| r.app(*id).is_some()));
        self.updated.extend(self.base.apps().iter().filter_map(|a| Some((rules::id(a), k.updated(rules::id(a))?))));
        self.work.wanted = true;
        self.work_out(ctx);
    }

    /// The rows from the lines: a short log at once, a long one in the background and not without a pause.
    fn work_out(&mut self, ctx: &egui::Context) {
        if !self.work.wanted || self.work.busy {
            return;
        }
        let (lines, env, updated) = (self.known.lines.clone(), self.env.clone(), self.updated.clone());
        if lines.len() <= MANY {
            self.work.wanted = false;
            return self.take_rows(rows(&lines, &env, &updated), crate::places::once(lines.iter(), &env));
        }
        let pause = (self.work.took * 10).saturating_sub(self.work.done.elapsed());
        if !pause.is_zero() {
            return ctx.request_repaint_after(pause);
        }
        (self.work.wanted, self.work.busy) = (false, true);
        self.aside(ctx, move || {
            let began = Instant::now();
            let r = rows(&lines, &env, &updated);
            let asked = crate::places::once(lines.iter(), &env);
            Some(News::Rows(r, asked, began.elapsed()))
        });
    }

    /// The log is not read or not worked out yet, so what isn't there may still come.
    fn still_reading(&self) -> bool {
        !self.known.caught_up || self.work.busy || self.work.wanted
    }

    /// The apps of the log that are not in the rules any more: each with the app of the same name, or by itself.
    fn sort_apps(&mut self) {
        self.others.clear();
        self.before.clear();
        for r in &self.rows {
            // a line without a number or a name belongs to no app; the menu's "0" is the app that was looked at last
            if r.app == 0 || r.name.is_empty() || self.base.app(r.app).is_some() || self.others.iter().any(|o| o.0 == r.app) || self.before.values().flatten().any(|x| *x == r.app) {
                continue;
            }
            let same = |n: &str| n.to_lowercase() == r.name.to_lowercase();
            let now = self.base.apps().iter().find(|a| same(rules::name(a))).map(rules::id).or_else(|| self.others.iter().find(|o| same(&o.1)).map(|o| o.0));
            if let Some(a) = now {
                self.before.entry(a).or_default().push(r.app);
            } else if self.others.len() < 12 {
                self.others.push((r.app, r.name.clone()));
            }
        }
    }

    fn take_rows(&mut self, rows: Vec<Row>, asked: Asked) {
        (self.rows, self.asked_once) = (rows, asked);
        self.work.made += 1;
        self.sort_apps();
        if let Some(m) = &self.known.mine {
            crate::log::apply_seen(&mut self.rows, m, &self.updated);
        }
        if let Some(f) = self.known.facts() {
            f.name_rows(&mut self.rows);
        }
        if self.start.page == "facts-ask" && self.question.is_none() {
            if let Some(f) = self.known.facts().cloned() {
                self.allow(&f, 1, "Claude", "keys");
            }
        }
        if self.start.page == "line-fact" && self.line.is_none() {
            self.line = self.rows.iter().find(|r| r.fact && !r.refused).map(|r| r.n);
        }
        if self.start.page == "line" && self.line.is_none() {
            self.line = self.rows.iter().find(|r| r.place.path.ends_with(".ssh")).map(|r| r.n);
        }
    }

    fn saved(&mut self, ctx: &egui::Context, s: Saved, sent: &Rules) {
        self.saving = false;
        if s == Saved::Yes {
            for a in sent.apps() {
                let (id, old) = (rules::id(a), self.base.app(rules::id(a)));
                // consent alone takes no protection away from an app that is fenced in already
                let files = |a: &serde_json::Value| {
                    let mut a = a.clone();
                    a["consent"] = serde_json::Value::Null;
                    a
                };
                if old.map(files) != Some(files(a)) && rules::mode(a) != Mode::Off && self.known.running(id) > Some(0) && !self.restart.contains(&id) {
                    self.restart.push(id);
                }
            }
            // as the service wrote them; what the user changed while it was saving stays a change
            self.base = self.watch.known().rules.clone().unwrap_or_else(|| sent.clone());
            self.sort_apps();
            if self.draft == *sent {
                self.draft = self.base.clone();
            } else if !self.base.0["revision"].is_null() {
                self.draft.0["revision"] = self.base.0["revision"].clone();
            }
            self.rows_turn = u64::MAX;
            if let Page::Asked(id, _) = self.page {
                if self.asking.is_some() && self.after_save.is_some() {
                    self.page = Page::App(id);
                    self.asking = None;
                }
            }
            if self.close_after {
                self.may_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        } else {
            self.after_save = None;
        }
        self.close_after = false;
        self.saved = Some((s, Instant::now()));
    }

    fn save(&mut self, ctx: &egui::Context) {
        if self.saving {
            return;
        }
        (self.saving, self.saved) = (true, None);
        let (link, was, new, tell, c) = (self.watch.link.clone(), self.base.clone(), self.draft.clone(), self.tell.clone(), ctx.clone());
        let w = self.watch.clone();
        std::thread::spawn(move || {
            let s = apply::save(&link, &was, &new);
            if w.look() {
                w.known().turn += 1;
            }
            let _ = tell.send(News::Saved(s, Box::new(new)));
            c.request_repaint();
        });
    }

    fn set_language(&mut self, ctx: &egui::Context, name: &'static str) {
        crate::text::set_language(name);
        for m in [&mut self.known.mine, &mut self.watch.known().mine].into_iter().flatten() {
            m["language"] = name.into();
        }
        // the names of the places are in the rows
        self.rows_turn = u64::MAX;
        let (w, c) = (self.watch.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = w.link.change_mine(|m| {
                let mut m = if m.is_object() { m.clone() } else { serde_json::json!({}) };
                m["language"] = name.into();
                m
            });
            c.request_repaint();
        });
    }

    /// Keeps it at the service, in the user's own file: no administrator needed.
    fn mark_seen(&mut self, ctx: &egui::Context, places: &[(u64, String)]) {
        let places = places.to_vec();
        self.change_mine(ctx, move |m| crate::log::mark_seen(m, &places, now()));
        if let Some(m) = &self.known.mine {
            crate::log::apply_seen(&mut self.rows, m, &self.updated);
        }
    }

    fn change_mine(&mut self, ctx: &egui::Context, change: impl Fn(&serde_json::Value) -> serde_json::Value + Send + 'static) {
        let Some(old) = &self.known.mine else { return };
        let new = change(old);
        self.known.mine = Some(new.clone());
        // the thread that asks the service must not bring the old marks back
        self.watch.known().mine = Some(new);
        let (w, c) = (self.watch.clone(), ctx.clone());
        let tell = self.tell.clone();
        std::thread::spawn(move || {
            if let Err(e) = w.link.change_mine(change) {
                let _ = tell.send(News::NotKept(e));
            }
            if w.look() {
                w.known().turn += 1;
            }
            c.request_repaint();
        });
    }

    /// Does something that blocks, like a file dialog, and brings back what came out.
    fn aside(&self, ctx: &egui::Context, go: impl FnOnce() -> Option<News> + Send + 'static) {
        let (tell, c) = (self.tell.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Some(n) = go() {
                let _ = tell.send(n);
                c.request_repaint();
            }
        });
    }

    fn ask(&mut self, title: &str, text: String, buttons: &[(&str, bool, Option<Act>)]) {
        self.question = Some(Question { title: title.into(), text, buttons: buttons.iter().map(|b| (b.0.into(), b.1, b.2.clone())).collect() });
    }

    fn act(&mut self, ctx: &egui::Context, a: Act) {
        match a {
            Act::Remove(id) => {
                self.draft.remove(id);
                self.page = Page::Apps;
            }
            Act::Answer(id, path, what) => {
                if let Some(a) = self.draft.app_mut(id) {
                    rules::answer(a, &path, what);
                }
            }
            Act::Forget(id, path) => {
                if let Some(a) = self.draft.app_mut(id) {
                    rules::forget(a, &path);
                }
            }
            Act::Choose(path, what) => {
                if let Some(a) = &mut self.asking {
                    a.answers.insert(path, what);
                }
            }
            Act::Consent(id, key) => self.set_consent(id, &key, Some(true)),
            Act::PickFolder(id, never) => self.pick_folder(ctx, id, never),
            Act::SaveAndClose => {
                self.close_after = true;
                self.save(ctx);
            }
            Act::Close => {
                self.may_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn pick_folder(&self, ctx: &egui::Context, id: u64, never: bool) {
        self.aside(ctx, move || win::choose(true, t("choose-folder")).map(|p| News::Folder(id, never, p)));
    }

    fn show_question(&mut self, ctx: &egui::Context) {
        let Some(q) = &self.question else { return };
        let mut out = None;
        let m = egui::Modal::new("question".into()).frame(sheet(ctx)).show(ctx, |ui| {
            ui.set_width(460.0_f32.min(ctx.content_rect().width() - 80.0));
            if !q.title.is_empty() {
                ui.label(bold(&q.title, HEADING));
                ui.add_space(4.0);
            }
            say(ui, &q.text);
            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                for (word, main, act) in &q.buttons {
                    if if *main { main_button(ui, word) } else { button(ui, word) } {
                        out = Some(act.clone());
                    }
                }
            });
        });
        if m.should_close() && out.is_none() {
            out = Some(None);
        }
        if let Some(act) = out {
            self.question = None;
            if let Some(a) = act {
                self.act(ctx, a);
            }
        }
    }

    fn side(&mut self, ui: &mut Ui) {
        let l = look(ui.ctx());
        let wide = ui.available_width() > 100.0;
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(28.0, 40.0), egui::Sense::hover());
            brand(ui, egui::Rect::from_center_size(r.center(), Vec2::splat(24.0)));
            if wide {
                ui.label(bold(TITLE, theme::BODY));
            }
        });
        ui.add_space(4.0);
        // the same days as the list behind it shows
        let today = crate::log::day(now());
        let worth = self.rows.iter().filter(|r| r.worth.is_some() && !r.seen && today - crate::log::day(r.time) < 7).count();
        for (page, sign, word) in [(Page::Apps, Sign::Apps, t("apps")), (Page::Log, Sign::Log, t("log")), (Page::Timeline(0), Sign::Timeline, t("timeline")), (Page::Settings, Sign::Settings, t("settings"))] {
            let chosen = page == self.page || page == Page::Apps && matches!(self.page, Page::App(_) | Page::Asked(..) | Page::Facts(_)) || page == Page::Timeline(0) && matches!(self.page, Page::Timeline(_));
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), egui::Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, chosen, word));
            if chosen || resp.hovered() {
                ui.painter().rect_filled(r, 4.0, if chosen { l.selected } else { l.raised });
            }
            if chosen {
                ui.painter().rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(3.0, r.height())), 0.0, l.accent);
            }
            if resp.has_focus() {
                ui.painter().rect_stroke(r, 4.0, Stroke::new(2.0, l.focus), egui::StrokeKind::Inside);
            }
            let ink = if chosen { l.accent } else { l.text };
            ui.painter().extend(theme::sign_shapes(sign, egui::pos2(r.left() + 14.0, r.center().y - 8.0), 16.0, ink));
            if wide {
                let font = if chosen { egui::FontId::new(theme::BODY, theme::strong()) } else { egui::FontId::proportional(theme::BODY) };
                ui.painter().text(egui::pos2(r.left() + 42.0, r.center().y), egui::Align2::LEFT_CENTER, word, font, l.text);
                if page == Page::Log && worth > 0 {
                    let (ink, fill) = l.state(Sign::Worth);
                    let g = ui.painter().layout_no_wrap(worth.to_string(), egui::FontId::new(theme::SMALL, theme::strong()), ink);
                    let b = egui::Rect::from_min_size(egui::pos2(r.right() - g.size().x - 24.0, r.center().y - 11.0), Vec2::new(g.size().x + 16.0, 22.0));
                    ui.painter().rect_filled(b, 4.0, fill);
                    ui.painter().galley(b.min + Vec2::new(8.0, (22.0 - g.size().y) / 2.0), g, ink);
                }
            }
            let resp = if page == Page::Log && worth > 0 { resp.on_hover_text(count("worth-week", worth)) } else if wide { resp } else { resp.on_hover_text(word) };
            if resp.clicked() {
                self.go(page);
            }
        }
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            if self.known.status.is_none() {
                soft(ui, t("state-asking"));
                return;
            }
            let (s, word) = match tray::state(&self.known) {
                State::Protecting => (Sign::Protecting, t("protecting")),
                State::Monitoring => (Sign::Monitoring, t("monitoring")),
                State::NotProtected => (Sign::NotProtected, t("not-protected")),
            };
            if s == Sign::Protecting && self.base.apps().is_empty() {
                return;
            }
            if wide {
                badge(ui, s, word).on_hover_text(tray::state_line(&self.known));
            } else {
                sign(ui, s, 24.0, l.state(s).0);
            }
        });
    }

    fn go(&mut self, page: Page) {
        self.asking = None;
        self.line = None;
        (self.address, self.address_error) = (String::new(), false);
        (self.after_save, self.from_timeline) = (None, None);
        self.groups.clear();
        self.page = page;
    }

    /// At the top of every page: what is wrong, if something is. Only one at a time.
    fn problems(&mut self, ui: &mut Ui) {
        let k = &self.known;
        let uses_net = self.base.apps().iter().any(|a| rules::net_mode(a) != "open" && rules::mode(a) != Mode::Off);
        let mut fix = false;
        let (title, text, again, details) = if k.status.is_none() {
            if self.began.elapsed() > Duration::from_secs(1) {
                soft(ui, t("state-asking"));
            }
            return;
        } else if !k.answering() {
            (t("no-answer"), t("no-answer-text"), t("start-again"), k.details())
        } else if let Some(e) = &k.rules_error {
            (t("bad-rules"), t("bad-rules-text"), "", e.clone())
        } else if !k.filter_loaded() {
            // what Windows doesn't accept doesn't get better by trying again
            let (text, again) = match k.filter_code() {
                "not-installed" => (t("filter-not-installed-text"), ""),
                "not-signed" => (t("filter-not-signed-text"), ""),
                _ => (t("filter-stopped-text"), t("try-again")),
            };
            fix = again.is_empty();
            (t("not-protected"), text, again, k.details())
        } else if uses_net && !k.network_loaded() {
            (t("network-stopped"), t("network-stopped-text"), t("try-again"), k.status.as_ref().and_then(|s| s.as_ref().ok()).map_or(String::new(), |s| s["network"].as_str().unwrap_or("").into()))
        } else {
            let list: Vec<&str> = k.status.iter().flatten().flat_map(|s| s["problems"].as_array().into_iter().flatten()).filter_map(|p| p.as_str()).collect();
            if !list.is_empty() {
                notice(ui, Sign::NotProtected, t("rules-problem"), &list.join("\n"), |_| {});
            }
            return;
        };
        let (mut go, mut show) = (false, self.details);
        notice(ui, Sign::NotProtected, title, text, |ui| {
            if !again.is_empty() {
                go = shield_button(ui, again, false);
            }
            if fix && button(ui, t("how-to-fix")) {
                win::open("https://github.com/Alihkhawaher/siyaji#for-beta-testers");
            }
            if button(ui, t("details")) {
                show = !show;
            }
            if show {
                ui.end_row();
                ui.label(RichText::new(&details).monospace());
                if link(ui, t("copy")) {
                    ui.ctx().copy_text(details.clone());
                }
            }
        });
        self.details = show;
        if go && !self.start.demo {
            self.aside(ui.ctx(), || {
                let _ = win::start_service();
                None
            });
        }
    }

    /// Only with unsaved changes, and after saving.
    fn bottom(&mut self, ui: &mut Ui) {
        let n = self.draft.changes(&self.base);
        if let Some((s, at)) = self.saved.clone() {
            let text = match &s {
                Saved::Yes => self.after_save.clone().unwrap_or(t("saved").into()),
                Saved::NotAllowed => t("saved-not-allowed").into(),
                Saved::Changed => t("saved-changed").into(),
                Saved::Error(e) if e == "needs-admin" => t("saved-no-admin").into(),
                Saved::Error(e) => f("saved-error", &[("error", e)]),
            };
            let sign_ = if s == Saved::Yes { Sign::Allowed } else { Sign::NotProtected };
            let mut show_new = false;
            ui.horizontal_wrapped(|ui| {
                sign(ui, sign_, 16.0, look(ui.ctx()).state(sign_).0);
                ui.label(text);
                if s == Saved::Changed {
                    show_new = link(ui, t("show-new-rules"));
                }
            });
            if show_new {
                if let Some(r) = self.known.rules.clone() {
                    (self.draft, self.base, self.saved) = (r.clone(), r, None);
                }
            }
            let long = if self.after_save.is_some() { 20 } else { 5 };
            if s == Saved::Yes {
                if at.elapsed() > Duration::from_secs(long) {
                    (self.saved, self.after_save) = (None, None);
                }
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
        }
        if n == 0 {
            return;
        }
        let (mut save, mut undo) = (false, false);
        row(ui, |ui| {
            if self.saving {
                ui.label(t("saving"));
                ui.spinner();
            } else {
                save = shield_button(ui, t("save"), true);
                undo = button(ui, t("undo"));
            }
        }, |ui| {
            ui.label(bold(count("changes", n), theme::BODY));
            soft(ui, t("why-permission"));
        });
        if save {
            self.save(&ui.ctx().clone());
        }
        if undo {
            (self.draft, self.saved) = (self.base.clone(), None);
            if let Page::App(id) = self.page {
                if self.draft.app(id).is_none() {
                    self.page = Page::Apps;
                }
            }
        }
    }

    fn settings_page(&mut self, ui: &mut Ui) {
        ui.label(bold(t("settings"), BIG));
        ui.add_space(12.0);
        if let Some(m) = self.known.mine.clone() {
            let now = match m["language"].as_str() {
                Some("en") => "en",
                Some("ar") => "ar",
                _ => "",
            };
            let mut chosen = None;
            panel(ui, |ui| {
                row(ui, |ui| chosen = menu(ui, &[("", t("same-as-windows"), ""), ("en", "English", ""), ("ar", "العربية", "")], Some(now)), |ui| {
                    ui.add_space(4.0);
                    ui.label(bold(t("language"), HEADING));
                });
            });
            ui.add_space(16.0);
            if let Some(l) = chosen {
                self.set_language(ui.ctx(), l);
            }
        }
        self.region_panel(ui);
        panel(ui, |ui| {
            ui.label(bold(t("log"), HEADING));
            say(ui, t("log-stays"));
            ui.add_space(4.0);
            if button(ui, t("open-log-folder")) && !self.start.demo {
                win::open("C:\\ProgramData\\pcbash\\log");
            }
        });
        ui.add_space(16.0);
        panel(ui, |ui| {
            ui.label(bold(t("limits"), HEADING));
            for x in ["limits-1", "limits-2", "limits-3", "limits-4"] {
                say(ui, t(x));
            }
            ui.add_space(4.0);
            if link(ui, t("read-limits")) {
                win::open(LIMITS);
            }
        });
        ui.add_space(16.0);
        panel(ui, |ui| {
            ui.label(bold(t("about"), HEADING));
            say(ui, f("about-text", &[("version", env!("CARGO_PKG_VERSION"))]));
            soft(ui, t("about-sends"));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if link(ui, t("source-code")) {
                    win::open("https://github.com/Alihkhawaher/siyaji");
                }
                ui.add_space(12.0);
                if link(ui, t("uninstall")) {
                    win::open("ms-settings:appsfeatures");
                }
            });
        });
    }

    /// For the pictures: saves what the window shows, then closes it.
    fn shot(&mut self, ctx: &egui::Context) {
        let Some(file) = self.start.shot.clone() else { return };
        for e in ctx.input(|i| i.events.clone()) {
            if let egui::Event::Screenshot { image, .. } = e {
                let _ = std::fs::write(&file, bmp(&image));
                self.may_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if self.shot_at.is_none() && self.began.elapsed() > Duration::from_secs(3) {
            self.shot_at = Some(Instant::now());
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

fn icon() -> egui::IconData {
    egui::IconData { rgba: crate::raster::icon(State::Protecting, 64), width: 64, height: 64 }
}

fn brand_here(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
    brand(ui, r);
    ui.add_space(4.0);
}

/// The program's sign, as in the icon.
fn brand(ui: &Ui, r: egui::Rect) {
    let k = r.width() / 16.0;
    let p = |x: f32, y: f32| r.min + Vec2::new(x, y) * k;
    ui.painter().rect_filled(r, 3.0 * k, egui::Color32::from_rgb(0x0F, 0x7F, 0x88));
    let wall = [p(6.0, 12.0), p(4.0, 12.0), p(4.0, 4.0), p(12.0, 4.0), p(12.0, 12.0), p(10.0, 12.0)];
    ui.painter().add(egui::Shape::line(wall.into(), Stroke::new(2.0 * k, egui::Color32::WHITE)));
    ui.painter().rect_filled(egui::Rect::from_min_max(p(7.0, 7.0), p(9.0, 9.0)), 0.0, egui::Color32::WHITE);
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn sheet(ctx: &egui::Context) -> Frame {
    let l = look(ctx);
    Frame::new().fill(l.panel).stroke(Stroke::new(1.0, l.line)).corner_radius(8).inner_margin(Margin::same(24))
}

fn bmp(img: &egui::ColorImage) -> Vec<u8> {
    let [w, h] = img.size;
    let mut v = b"BM".to_vec();
    for x in [(54 + w * h * 4) as u32, 0, 54, 40, w as u32, (-(h as i32)) as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        v.extend(x.to_le_bytes());
    }
    img.pixels.iter().for_each(|p| v.extend([p.b(), p.g(), p.r(), 255]));
    v
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl App {
    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.hear(&ctx);
        self.shot(&ctx);
        if let Some(screen) = ctx.input(|i| i.viewport().monitor_size).filter(|m| !self.fitted && m.y > 1.0) {
            self.fitted = true;
            // room for the title bar and the taskbar on a small screen
            let [w, h] = self.start.size.unwrap_or([1000.0, 720.0]);
            let size = egui::vec2(w.min(screen.x - 20.0), h.min(screen.y - 90.0));
            if size != egui::vec2(w, h) {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2((screen.x - size.x) / 2.0, 4.0)));
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.may_close && self.draft != self.base {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.ask(t("save-question"), String::new(), &[(t("save"), true, Some(Act::SaveAndClose)), (t("dont-save"), false, Some(Act::Close)), (t("cancel"), false, None)]);
        }
        let l = look(&ctx);
        let nav = if ctx.content_rect().width() < 720.0 { 60.0 } else { 200.0 };
        Panel::left("side").exact_size(nav).resizable(false).frame(Frame::new().fill(l.panel).inner_margin(Margin::same(8))).show(ui, |ui| self.side(ui));
        if self.draft != self.base || self.saved.is_some() {
            Panel::bottom("bottom").frame(Frame::new().fill(l.panel).inner_margin(Margin::symmetric(24, 12))).show(ui, |ui| self.bottom(ui));
        }
        if matches!(self.page, Page::Asked(..)) {
            Panel::bottom("asked").frame(Frame::new().fill(l.panel).inner_margin(Margin::symmetric(24, 12))).show(ui, |ui| self.asked_bar(ui));
        }
        if matches!(self.page, Page::Timeline(_)) {
            self.timeline_bar(ui);
        }
        CentralPanel::default().frame(Frame::new().fill(l.background)).show(ui, |ui| {
            let page = self.page.clone();
            egui::ScrollArea::vertical().id_salt(format!("{page:?}")).auto_shrink(false).show(ui, |ui| {
                Frame::new().inner_margin(Margin::same(24)).show(ui, |ui| {
                    ui.set_width(ui.available_width().min(860.0));
                    self.problems(ui);
                    match page {
                        Page::Apps => self.apps_page(ui),
                        Page::App(id) => self.app_page(ui, id),
                        Page::Asked(id, recent) => self.asked_page(ui, id, recent),
                        Page::Facts(id) => self.facts_page(ui, id),
                        Page::Log => self.log_page(ui),
                        Page::Timeline(id) => self.timeline_page(ui, id),
                        Page::Settings => self.settings_page(ui),
                    }
                });
            });
        });
        self.add_dialog(&ctx);
        self.show_question(&ctx);
    }
}
