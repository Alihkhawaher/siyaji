//! The list of apps, one app's page, and adding one.

use super::*;
use crate::log::day;
use serde_json::{json, Value};

/// On the "always closed" list of every new app.
const KEYS: [&str; 7] = ["%USERPROFILE%\\.ssh", "%USERPROFILE%\\.gnupg", "%LOCALAPPDATA%\\Google\\Chrome\\User Data", "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data",
    "%APPDATA%\\Mozilla\\Firefox", "%APPDATA%\\Microsoft\\Credentials", "%LOCALAPPDATA%\\Microsoft\\Credentials"];

impl Adding {
    pub fn new(demo: bool) -> Adding {
        let running = if demo {
            [("Codex", "C:\\Program Files\\Codex\\Codex.exe"), ("Example Chat", "C:\\Users\\sam\\AppData\\Local\\ExampleChat\\app-2.1.0\\ExampleChat.exe"), ("Photo Viewer", "C:\\Program Files\\Photo Viewer\\viewer.exe")]
                .map(|(a, b)| (a.to_string(), b.to_string())).into()
        } else {
            win::running_apps()
        };
        Adding { name: String::new(), program: String::new(), page: 1, own: vec![], own_for: Default::default(), ask: false, running, search: String::new() }
    }
}

/// Stands for the app's picture: its first letter.
fn picture(ui: &Ui, at: egui::Pos2, name: &str) {
    let l = look(ui.ctx());
    let r = egui::Rect::from_min_size(at, Vec2::splat(36.0));
    ui.painter().rect_filled(r, 6.0, l.raised);
    let first = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, first, egui::FontId::new(theme::BODY, theme::strong()), l.soft);
}

fn app_badge(ui: &mut Ui, a: &Value, s: Sign, word: &str) {
    badge_as(ui, s, if rules::mode(a) == Mode::Off { Sign::Refused } else { s }, word);
}

/// The folder to cover for a program file: its own, or the one above if that only holds versions ("app-1.2.3").
pub fn program_folder(exe: &str) -> String {
    let mut dir = exe.rsplit_once('\\').map_or(exe, |x| x.0);
    if let Some((up, last)) = dir.rsplit_once('\\') {
        let l = last.to_lowercase();
        let version = l.trim_start_matches("app-").trim_start_matches('v');
        if version.contains('.') && version.chars().all(|c| c.is_ascii_digit() || c == '.') {
            dir = up;
        }
    }
    // a store app: the whole package
    if let Some(i) = dir.to_lowercase().find("\\windowsapps\\") {
        let start = i + "\\windowsapps\\".len();
        dir = &dir[..dir[start..].find('\\').map_or(dir.len(), |e| start + e)];
    }
    dir.into()
}

impl App {
    /// Sign, word, and a second line.
    fn app_state(&self, a: &Value) -> (Sign, &'static str, String) {
        let id = rules::id(a);
        if rules::mode(a) == Mode::Off {
            return (Sign::NotProtected, t("not-protected"), t("app-off").into());
        }
        if self.base.app(id).is_none() {
            return (Sign::NotProtected, t("not-protected"), t("app-not-saved").into());
        }
        if !self.known.filter_loaded() {
            return (Sign::NotProtected, t("not-protected"), t("app-no-filter").into());
        }
        if self.gone.contains(&id) {
            return (Sign::NotProtected, t("not-protected"), t("app-gone").into());
        }
        if self.restart.contains(&id) {
            return (Sign::NotProtected, t("not-protected"), t("app-restart").into());
        }
        if rules::mode(a) == Mode::Monitor {
            let n = self.open_questions(a).len();
            return (Sign::Monitoring, t("monitoring"), if n == 0 { t("asked-nothing-yet").into() } else { count("asked-places", n) });
        }
        let today = day(now());
        let mine: Vec<_> = self.rows.iter().filter(|r| r.app == id && day(r.time) == today && r.refused).collect();
        let n: u64 = mine.iter().map(|r| r.times).sum();
        let worth = mine.iter().filter(|r| r.worth.is_some() && !r.seen).count();
        let text = match (n, worth) {
            (0, _) => t("refused-none").into(),
            (_, 0) => count("refused-today", n as usize),
            _ => format!("{} {}", count("refused-today", n as usize), count("worth-among", worth)),
        };
        (Sign::Protecting, t("protecting"), text)
    }

    /// Places that the app asked for and that have no answer yet, without those on the way to others.
    pub fn open_questions(&self, a: &Value) -> Arc<Vec<Ask>> {
        let id = rules::id(a);
        let done: Vec<String> = rules::folders(a).into_iter().map(|x| x.0).chain(rules::never(a)).chain(rules::closed(a)).collect();
        // asked for with every picture of the window, but worked out only when the log or an answer is new
        let key = (self.work.made, done);
        if let Some((_, list)) = self.questions.borrow().get(&id).filter(|q| q.0 == key) {
            return list.clone();
        }
        let mut list = self.asked_once.get(&id).map_or(vec![], |o| crate::places::unanswered(o, &self.env, &key.1));
        list.retain(|x| x.place.group < 6);
        let list = Arc::new(list);
        self.questions.borrow_mut().insert(id, (key, list.clone()));
        list
    }

    pub fn apps_page(&mut self, ui: &mut Ui) {
        let (mut add, mut go) = (false, None);
        let none = self.draft.apps().is_empty();
        row(ui, |ui| add = !none && main_button(ui, t("add-app")), |ui| {
            ui.label(bold(if none && self.known.rules.is_some() { t("first-title") } else { t("apps") }, BIG));
        });
        ui.add_space(12.0);
        if none {
            if self.known.rules.is_none() {
                return;
            }
            say(ui, t("first-text"));
            ui.add_space(12.0);
            panel(ui, |ui| {
                for (a, b) in [("first-1", "first-1-text"), ("first-2", "first-2-text"), ("first-3", "first-3-text")] {
                    ui.label(bold(t(a), theme::BODY));
                    say(ui, t(b));
                    ui.add_space(8.0);
                }
            });
            ui.add_space(16.0);
            ui.label(bold(t("first-cant"), HEADING));
            say(ui, t("first-cant-text"));
            if link(ui, t("read-limits")) {
                win::open(LIMITS);
            }
            ui.add_space(16.0);
            add = main_button(ui, t("first-add"));
        }
        let l = look(ui.ctx());
        let n = self.draft.apps().len();
        let size = Vec2::new(ui.available_width(), 72.0);
        if n > 0 {
            let all = egui::Rect::from_min_size(ui.cursor().min, Vec2::new(size.x, size.y * n as f32));
            ui.painter().rect(all, 8.0, l.panel, Stroke::new(1.0, l.line), egui::StrokeKind::Inside);
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, a) in self.draft.apps().iter().enumerate() {
            let (s, word, text) = self.app_state(a);
            let id = rules::id(a);
            let (r, resp) = ui.allocate_exact_size(size, egui::Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{}. {word}. {text}", rules::name(a))));
            if resp.hovered() {
                ui.painter().rect_filled(r.shrink(1.0), 7.0, l.raised);
            }
            if resp.has_focus() {
                ui.painter().rect_stroke(r.shrink(2.0), 7.0, Stroke::new(2.0, l.focus), egui::StrokeKind::Inside);
            }
            if i > 0 {
                ui.painter().hline(r.x_range().shrink(1.0), r.top(), Stroke::new(1.0, l.line));
            }
            if resp.clicked() {
                go = Some(Page::App(id));
            }
            picture(ui, egui::pos2(r.left() + 16.0, r.center().y - 18.0), rules::name(a));
            let inner = egui::Rect::from_min_max(r.min + Vec2::new(68.0, 12.0), r.max - Vec2::new(16.0, 8.0));
            row_in(ui, inner, |ui| {
                app_badge(ui, a, s, word);
            }, |ui| {
                ui.add(egui::Label::new(bold(rules::name(a), theme::BODY)).truncate());
                ui.horizontal(|ui| {
                    let choose = rules::mode(a) == Mode::Monitor && !self.open_questions(a).is_empty();
                    // the text gives way, not the link: a long one pushed it under the sign
                    let link_room = if choose { egui::WidgetText::from(t("choose-allow")).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x + 16.0 } else { 0.0 };
                    ui.scope(|ui| {
                        ui.set_max_width((ui.available_width() - link_room).max(40.0));
                        ui.add(egui::Label::new(RichText::new(&text).color(l.soft)).truncate()).on_hover_text(&text);
                    });
                    if choose && link(ui, t("choose-allow")) {
                        go = Some(Page::Asked(id, false));
                    }
                });
            });
        }
        if n > 0 {
            ui.add_space(16.0);
            soft(ui, t("others-open"));
        }
        if add {
            self.adding = Some(Adding::new(self.start.demo));
        } else if let Some(p) = go {
            self.go(p);
        }
    }

    pub fn app_page(&mut self, ui: &mut Ui, id: u64) {
        if self.known.rules.is_none() {
            return soft(ui, t("state-asking"));
        }
        let ctx = ui.ctx().clone();
        let Some(a) = self.draft.app(id).cloned() else {
            return self.go(Page::Apps);
        };
        let name = rules::name(&a).to_string();
        let with = [("app", name.as_str())];
        if link(ui, t("back-apps")) {
            return self.go(Page::Apps);
        }
        ui.add_space(4.0);
        let (s, word, text) = self.app_state(&a);
        row(ui, |ui| app_badge(ui, &a, s, word), |ui| {
            let at = ui.cursor().min;
            picture(ui, at + Vec2::new(0.0, 4.0), &name);
            ui.horizontal(|ui| {
                ui.add_space(44.0);
                ui.vertical(|ui| {
                    ui.label(bold(&name, BIG));
                    path(ui, rules::program(&a));
                });
            });
        });
        ui.add_space(8.0);
        let mode = rules::mode(&a);
        let asks = self.open_questions(&a).len();
        if mode == Mode::Monitor && asks > 0 {
            let mut go = false;
            notice(ui, Sign::Monitoring, &count("asked-places", asks), &f("monitor-open", &with), |ui| go = main_button(ui, t("choose-allow")));
            if go {
                return self.go(Page::Asked(id, false));
            }
        } else {
            say(ui, text);
            ui.add_space(8.0);
        }
        if button(ui, t("open-timeline")) {
            return self.go(Page::Timeline(id));
        }
        ui.add_space(16.0);

        ui.label(bold(t("what-it-does"), HEADING));
        ui.add_space(4.0);
        ui.scope(|ui| {
            let all = [(Mode::Protect, t("protect"), t("protect-text").to_string()), (Mode::Ask, t("ask"), t("ask-text").into()), (Mode::Monitor, t("monitor"), t("monitor-text").into()), (Mode::Off, t("off"), t("off-text").into())];
            if let Some(m) = choices(ui, &all, mode) {
                rules::set_mode(self.draft.app_mut(id).unwrap(), m);
            }
        });
        ui.add_space(16.0);

        ui.label(bold(t("open-folders"), HEADING));
        ui.add_space(4.0);
        panel(ui, |ui| {
            say(ui, t("own-folder"));
            soft(ui, t("own-folder-text"));
            line(ui);
            let list = rules::folders(&a);
            if list.is_empty() {
                soft(ui, t("no-folders"));
            }
            for (p, write) in list {
                let place = self.env.place(&self.env.full(&p), &name);
                let title = self.title(&place, &p);
                row(ui, |ui| {
                    if button(ui, t("remove")) {
                        rules::forget(self.draft.app_mut(id).unwrap(), &p);
                    }
                    let all = [(Answer::Read, t("read-only"), t("read-only-text")), (Answer::Change, t("read-change"), t("read-change-text"))];
                    ui.push_id(&p, |ui| {
                        if let Some(x) = menu(ui, &all, Some(if write { Answer::Change } else { Answer::Read })) {
                            rules::answer(self.draft.app_mut(id).unwrap(), &p, x);
                        }
                    });
                }, |ui| {
                    ui.label(bold(title, theme::BODY));
                    path(ui, &p);
                });
                line(ui);
            }
            if button(ui, t("add-folder")) {
                self.pick_folder(&ctx, id, false);
            }
        });
        ui.add_space(16.0);

        ui.label(bold(t("always-closed"), HEADING));
        say(ui, t("always-closed-text"));
        ui.add_space(4.0);
        panel(ui, |ui| {
            for p in rules::never(&a) {
                let place = self.env.place(&self.env.full(&p), &name);
                let title = self.title(&place, &p);
                row(ui, |ui| {
                    if button(ui, t("remove")) {
                        if place.group == 1 {
                            self.ask(&f("remove-keys", &[("place", &place.name)]), f("remove-keys-text", &with), &[(t("remove"), false, Some(Act::Forget(id, p.clone()))), (t("cancel"), true, None)]);
                        } else {
                            rules::forget(self.draft.app_mut(id).unwrap(), &p);
                        }
                    }
                }, |ui| {
                    ui.horizontal(|ui| {
                        ui.set_height(20.0);
                        sign(ui, Sign::Never, 16.0, look(ui.ctx()).text);
                        ui.label(bold(title, theme::BODY));
                    });
                    path(ui, &p);
                });
                line(ui);
            }
            if button(ui, t("add-folder")) {
                self.pick_folder(&ctx, id, true);
            }
        });
        ui.add_space(16.0);
        self.network(ui, id, &a);
        self.facts_panel(ui, id, &a);

        ui.label(bold(t("notifications"), HEADING));
        ui.scope(|ui| {
            if switch(ui, rules::notify(&a), &f("notify-switch", &with)) {
                self.draft.app_mut(id).unwrap()["notify"] = json!(!rules::notify(&a));
            }
            soft(ui, t("notify-text"));
            if self.known.facts().is_some() {
                soft(ui, f("notify-facts", &with));
            }
        });
        ui.add_space(16.0);
        panel(ui, |ui| {
            let mut go = false;
            row(ui, |ui| go = button(ui, t("show")), |ui| {
                ui.label(bold(t("not-working"), HEADING));
                say(ui, t("not-working-text"));
            });
            if go {
                self.go(Page::Asked(id, true));
            }
            if mode == Mode::Protect || mode == Mode::Ask {
                line(ui);
                let mut monitor = false;
                row(ui, |ui| monitor = shield_button(ui, t("monitor-it"), false), |ui| {
                    ui.add_space(6.0);
                    say(ui, f("not-starting", &with));
                });
                if monitor {
                    rules::set_mode(self.draft.app_mut(id).unwrap(), Mode::Monitor);
                    self.after_save = Some(f("now-monitored", &with));
                    self.save(&ctx);
                }
            }
        });
        ui.add_space(16.0);
        if button(ui, &f("remove-app", &with)) {
            self.ask(&f("remove-app-ask", &with), f("remove-app-text", &with), &[(t("remove"), false, Some(Act::Remove(id))), (t("cancel"), true, None)]);
        }
    }

    /// A known place has a name; a folder inside it keeps its own.
    fn title(&self, place: &crate::places::Place, p: &str) -> String {
        let full = self.env.full(p);
        if place.path.trim_end_matches('\\').eq_ignore_ascii_case(full.trim_end_matches('\\')) { place.name.clone() } else { full.trim_end_matches('\\').rsplit('\\').next().unwrap_or(p).into() }
    }

    fn network(&mut self, ui: &mut Ui, id: u64, a: &Value) {
        let with = [("app", rules::name(a))];
        ui.label(bold(t("network"), HEADING));
        ui.scope(|ui| {
            if !self.known.network_loaded() {
                soft(ui, t("network-none"));
                if rules::net_mode(a) == "open" {
                    return;
                }
            }
            ui.add_space(4.0);
            let all = [("open", t("net-open"), f("net-open-text", &with)), ("monitor", t("net-monitor"), f("net-monitor-text", &with)), ("allow-list", t("net-list"), t("net-list-text").into())];
            if let Some(m) = choices(ui, &all, rules::net_mode(a)) {
                rules::set_net_mode(self.draft.app_mut(id).unwrap(), m);
            }
            if rules::net_mode(a) != "allow-list" {
                return;
            }
            ui.add_space(8.0);
            let mut list = rules::addresses(a);
            let old = list.clone();
            panel(ui, |ui| {
                for x in &old {
                    row(ui, |ui| {
                        ui.push_id(x, |ui| {
                            if button(ui, t("remove")) {
                                list.retain(|y| y != x);
                            }
                        });
                    }, |ui| {
                        ui.add_space(6.0);
                        ui.label(RichText::new(x).monospace());
                        if let Some(end) = x.strip_prefix("*.") {
                            soft(ui, f("star-address", &[("name", end)]));
                        }
                    });
                    line(ui);
                }
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 90.0).min(420.0);
                    let r = field(ui, &mut self.address, t("add-address"), width);
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if button(ui, t("add")) || enter {
                        let x = self.address.trim().trim_end_matches('.').to_lowercase();
                        self.address_error = !rules::good_address(&x);
                        if !self.address_error {
                            if !list.contains(&x) {
                                list.push(x);
                            }
                            self.address.clear();
                        }
                    }
                });
                if self.address_error {
                    let c = look(ui.ctx()).state(Sign::NotProtected).0;
                    ui.label(RichText::new(t("bad-address")).color(c));
                }
            });
            soft(ui, t("net-limit"));
            if list != old {
                rules::set_addresses(self.draft.app_mut(id).unwrap(), &list);
            }
        });
        ui.add_space(16.0);
    }

    pub fn folder_chosen(&mut self, id: u64, never: bool, p: &str) {
        let Some(a) = self.draft.app(id).cloned() else { return };
        let place = self.env.place(p, rules::name(&a));
        let (name, short) = (self.title(&place, p), self.env.short(p));
        if never {
            return self.act_answer(id, &short, Answer::Never);
        }
        if self.env.too_wide(p) {
            return self.ask(t("too-wide"), t("too-wide-text").into(), &[(t("choose-other"), true, Some(Act::PickFolder(id, false))), (t("cancel"), false, None)]);
        }
        if let Some(n) = rules::never(&a).into_iter().find(|n| rules::inside(p, &self.env.full(n))) {
            let other = self.env.place(&self.env.full(&n), "").name;
            return self.ask("", f("inside-closed", &[("place", &name), ("other", &other)]), &[(t("ok"), true, None)]);
        }
        if place.group <= 2 {
            let ask = f("open-ask", &[("place", &name), ("app", rules::name(&a))]);
            return self.ask(&ask, f("open-personal", &[("place", &name), ("app", rules::name(&a))]), &[(&f("open-place", &[("place", &name)]), false, Some(Act::Answer(id, short, Answer::Read))), (t("cancel"), true, None)]);
        }
        self.act_answer(id, &short, Answer::Read);
    }

    fn act_answer(&mut self, id: u64, p: &str, what: Answer) {
        if let Some(a) = self.draft.app_mut(id) {
            rules::answer(a, p, what);
        }
    }

    pub fn program_chosen(&mut self, p: &str) {
        if let Some(a) = &mut self.adding {
            let exe = p.to_lowercase().ends_with(".exe");
            a.name = if exe { win::program_name(p) } else { p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(p).into() };
            a.program = if exe { program_folder(p) } else { p.trim_end_matches('\\').into() };
            // its folder holds other things too: then only the file
            if exe && self.env.too_wide_for_a_program(&a.program) {
                a.program = p.into();
            }
            a.page = 2;
        }
    }

    pub fn add_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut a) = self.adding.take() else { return };
        let (mut keep, mut done, mut chosen) = (true, false, None);
        let taken: Vec<String> = self.draft.apps().iter().map(|x| self.env.full(rules::program(x))).collect();
        let m = egui::Modal::new("add".into()).frame(sheet(ctx)).show(ctx, |ui| {
            let size = ctx.content_rect().size();
            ui.set_width(560.0_f32.min(size.x - 80.0));
            egui::ScrollArea::vertical().max_height(size.y - 120.0).min_scrolled_height(size.y - 120.0).show(ui, |ui| match a.page {
                1 => {
                    ui.label(bold(t("which-app"), BIG));
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if button(ui, t("choose-program")) {
                            self.aside(ctx, || win::choose(false, t("choose-program-title")).map(News::Program));
                        }
                        if button(ui, t("choose-program-folder")) {
                            self.aside(ctx, || win::choose(true, t("choose-program-folder-title")).map(News::Program));
                        }
                    });
                    ui.add_space(12.0);
                    ui.label(bold(t("open-now"), HEADING));
                    soft(ui, t("open-now-text"));
                    ui.add_space(4.0);
                    let width = ui.available_width();
                    field(ui, &mut a.search, t("search"), width);
                    ui.add_space(4.0);
                    let s = a.search.to_lowercase();
                    let list: Vec<_> = a.running.iter().filter(|x| x.0.to_lowercase().contains(&s)).collect();
                    if list.is_empty() {
                        say(ui, t("no-such-app"));
                    }
                    for (name, exe) in list {
                        let have = taken.iter().any(|p| rules::inside(exe, p));
                        let text = if have { t("already-there").to_string() } else { middle(exe, 76) };
                        let size = Vec2::new(ui.available_width(), 0.0);
                        if ui.add_enabled_ui(!have, |ui| choice(ui, name, &text, false, size)).inner && !have {
                            chosen = Some(exe.clone());
                        }
                    }
                    ui.add_space(12.0);
                    keep = !button(ui, t("cancel"));
                }
                _ => {
                    ui.label(bold(t("is-right"), BIG));
                    ui.add_space(8.0);
                    ui.label(t("name"));
                    let width = ui.available_width();
                    field(ui, &mut a.name, t("name"), width);
                    ui.add_space(12.0);
                    let file = a.program.to_lowercase().ends_with(".exe");
                    ui.label(if file { t("program-file") } else { t("program-folder-label") });
                    path(ui, &a.program);
                    let windows = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
                    let (part, wide) = (rules::inside(&a.program, &windows), !file && self.env.too_wide_for_a_program(&a.program));
                    let have = taken.iter().any(|p| p.eq_ignore_ascii_case(&a.program));
                    ui.add_space(8.0);
                    if part || wide || have {
                        let text = if part { t("part-of-windows") } else if wide { t("folder-too-wide") } else { t("already-there") };
                        notice(ui, Sign::NotProtected, t("cant-add"), text, |_| {});
                    } else {
                        say(ui, if file { t("covers-file") } else { t("covers-folder") });
                        if a.program.to_lowercase().contains("\\windowsapps\\") {
                            soft(ui, t("store-app"));
                        }
                    }
                    let good = !part && !wide && !have;
                    if good {
                        let now = (a.name.trim().to_string(), a.program.clone());
                        if a.own_for != now {
                            a.own_for = now;
                            a.own = if self.start.demo { ["%APPDATA%\\ExampleChat", "%LOCALAPPDATA%\\ExampleChat", "%TEMP%"].map(String::from).into() } else { self.env.own_folders(&a.own_for.0, &a.program) };
                        }
                        ui.add_space(12.0);
                        ui.label(bold(f("from-start", &[("app", a.name.trim())]), theme::BODY));
                        ui.label(t("own-folder"));
                        soft(ui, t("own-folder-text"));
                        let mut drop = None;
                        for p in &a.own {
                            line(ui);
                            row(ui, |ui| {
                                ui.push_id(p, |ui| {
                                    if button(ui, t("remove")) {
                                        drop = Some(p.clone());
                                    }
                                });
                            }, |ui| {
                                ui.label(format!("{}: {}", self.env.place(&self.env.full(p), a.name.trim()).name, t("read-change")));
                                path(ui, p);
                            });
                        }
                        a.own.retain(|p| Some(p) != drop.as_ref());
                        if !a.own.iter().any(|p| p != "%TEMP%") {
                            soft(ui, t("no-own-folders"));
                        }
                        ui.add_space(4.0);
                        say(ui, t("else-closed"));
                        if switch(ui, a.ask, t("ask-switch")) {
                            a.ask = !a.ask;
                        }
                    }
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if good && !a.name.trim().is_empty() {
                            done = shield_button(ui, &f("add-this", &[("app", a.name.trim())]), true);
                        }
                        if button(ui, t("back")) {
                            a.page = 1;
                        }
                        keep = !button(ui, t("cancel"));
                    });
                }
            });
        });
        if m.should_close() {
            keep = false;
        }
        if done {
            let used = self.known.lines.iter().map(|l| l.app).filter(|n| *n < 60000).max().unwrap_or(0);
            let id = self.draft.add(a.name.trim(), &a.program, &a.own, &KEYS.map(String::from), used);
            if let Some(x) = self.draft.app_mut(id).filter(|_| a.ask) {
                rules::set_mode(x, Mode::Ask);
            }
            self.page = Page::App(id);
            self.after_save = Some(f("added", &[("app", a.name.trim())]));
            self.save(ctx);
        } else if keep {
            self.adding = Some(a);
            if let Some(exe) = chosen {
                self.program_chosen(&exe);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_not_the_programs_folder() {
        for (exe, dir) in [
            ("C:\\Users\\sam\\AppData\\Local\\AnthropicClaude\\app-1.2.3\\claude.exe", "C:\\Users\\sam\\AppData\\Local\\AnthropicClaude"),
            ("C:\\Program Files\\X\\x.exe", "C:\\Program Files\\X"),
            ("C:\\Program Files\\WindowsApps\\Claude_20.1.0.0_x64__abc\\app\\Claude.exe", "C:\\Program Files\\WindowsApps\\Claude_20.1.0.0_x64__abc"),
            ("C:\\X\\notes\\n.exe", "C:\\X\\notes"),
        ] {
            assert_eq!(program_folder(exe), dir);
        }
    }
}
