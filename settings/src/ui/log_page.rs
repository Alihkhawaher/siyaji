//! The log: newest first, filters, and one line in full.

use super::asked::answers;
use super::*;
use crate::log::{did, export, when};
use crate::places::Worth;
use crate::text::times;

/// Below this width the sentence gets lines of its own.
const NARROW: f32 = 640.0;

impl App {
    pub fn log_page(&mut self, ui: &mut Ui) {
        if let Some(n) = self.line {
            if let Some(r) = self.rows.iter().filter(|r| r.n >= n).min_by_key(|r| r.n).cloned() {
                return self.log_line(ui, &r);
            }
            if self.still_reading() {
                return soft(ui, t("state-asking"));
            }
            self.line = None;
        }
        ui.label(bold(t("log"), BIG));
        say(ui, t("log-text"));
        if self.known.facts().is_some() && matches!(self.filter.tab, Tab::All | Tab::Facts) {
            soft(ui, t("log-facts"));
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            for (tab, word) in [(Tab::All, t("tab-all")), (Tab::Worth, t("tab-worth")), (Tab::Files, t("tab-files")), (Tab::Network, t("network")), (Tab::Facts, t("tab-facts"))] {
                if tab == Tab::Facts && self.known.facts().is_none() {
                    continue;
                }
                let on = self.filter.tab == tab;
                let l = look(ui.ctx());
                let b = egui::Button::selectable(on, if on { bold(word, theme::BODY).color(l.accent) } else { RichText::new(word) }).min_size(Vec2::new(0.0, 36.0));
                if ui.add(b).clicked() {
                    self.filter.tab = tab;
                }
            }
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let names: Vec<(Option<u64>, String)> = std::iter::once((None, t("all-apps").to_string())).chain(self.base.apps().iter().map(|a| (Some(rules::id(a)), rules::name(a).to_string())))
                // one run of "Run in sandbox" is no app of the list
                .chain(self.filter.app.filter(|id| self.base.app(*id).is_none()).and_then(|id| self.rows.iter().find(|r| r.app == id)).map(|r| (Some(r.app), r.name.clone()))).collect();
            let all: Vec<(Option<u64>, &str, &str)> = names.iter().map(|(a, b)| (*a, b.as_str(), "")).collect();
            ui.push_id("app", |ui| {
                if let Some(v) = menu(ui, &all, Some(self.filter.app)) {
                    self.filter.app = v;
                }
            });
            ui.push_id("days", |ui| {
                if let Some(v) = menu(ui, &[(1, t("today"), ""), (7, t("seven-days"), ""), (0, t("all-days"), "")], Some(self.filter.days)) {
                    self.filter.days = v;
                }
            });
            let width = (ui.available_width() - 8.0).clamp(160.0, 300.0);
            field(ui, &mut self.filter.search, t("search-log"), width);
        });
        ui.add_space(8.0);
        if self.filter.tab == Tab::Worth {
            soft(ui, t("worth-text"));
            ui.add_space(4.0);
            let all: Vec<(u64, String)> = self.rows.iter().filter(|r| self.filter.fits(r, now())).map(|r| (r.app, r.place.path.clone())).collect();
            if self.known.mine.is_some() && !all.is_empty() {
                if button(ui, t("mark-all-seen")) {
                    self.mark_seen(ui.ctx(), &all);
                }
                ui.add_space(4.0);
            }
        }
        let time = now();
        let mut list: Vec<&Row> = self.rows.iter().filter(|r| self.filter.fits(r, time)).collect();
        if self.filter.tab == Tab::Worth {
            list.sort_by_key(|r| (std::cmp::Reverse(crate::log::day(r.time)), r.worth, std::cmp::Reverse(r.n)));
        }
        if list.is_empty() {
            let plain = self.filter.app.is_none() && self.filter.search.is_empty() && self.filter.days != 1;
            let (head, text) = if self.still_reading() && self.known.answering() {
                (t("state-asking"), "")
            } else if plain && self.filter.tab == Tab::Worth {
                (t("no-worth"), "")
            } else if plain {
                (t("no-log"), t("no-log-text"))
            } else {
                (t("no-fit"), "")
            };
            ui.add_space(16.0);
            ui.label(bold(head, HEADING));
            if !text.is_empty() {
                say(ui, text);
            }
            if !plain && link(ui, t("clear-filters")) {
                self.filter = Filter { tab: self.filter.tab, app: None, days: 7, search: String::new() };
            }
            return;
        }
        let (mut open, mut run, mut marks) = (None, None, vec![]);
        let l = look(ui.ctx());
        // only the rows that can be seen are drawn: the log can be long
        let width = ui.available_width();
        let narrow = width < NARROW;
        // every row is as high as the longest sentence needs, so that only the visible ones have to be laid out
        let lines = if narrow { (600.0 / (width - 32.0)).ceil().clamp(1.0, 4.0) } else { 0.0 };
        let high = 76.0 + if narrow { lines * 21.0 + 4.0 } else { 0.0 };
        let (all, _) = ui.allocate_exact_size(Vec2::new(width, high * list.len() as f32), egui::Sense::hover());
        ui.painter().rect(all, 8.0, l.panel, Stroke::new(1.0, l.line), egui::StrokeKind::Inside);
        let seen = ui.clip_rect();
        let first = (((seen.top() - all.top()) / high).floor().max(0.0) as usize).min(list.len());
        let last = (((seen.bottom() - all.top()) / high).ceil().max(0.0) as usize).min(list.len());
        for (i, r) in list.iter().enumerate().take(last).skip(first) {
            let rect = egui::Rect::from_min_size(all.min + Vec2::new(0.0, high * i as f32), Vec2::new(width, high));
            let resp = ui.interact(rect, ui.id().with(("row", r.app, &r.place.path, &r.what, r.refused, crate::log::day(r.time))), egui::Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{} {} {}", r.name, did(&r.what), r.place.name)));
            if resp.hovered() {
                ui.painter().rect_filled(rect.shrink(1.0), 7.0, l.raised);
            }
            if resp.has_focus() {
                ui.painter().rect_stroke(rect.shrink(2.0), 7.0, Stroke::new(2.0, l.focus), egui::StrokeKind::Inside);
            }
            if i > 0 {
                ui.painter().hline(rect.x_range().shrink(1.0), rect.top(), Stroke::new(1.0, l.line));
            }
            if resp.clicked() && r.run {
                run = Some(r.app);
            } else if resp.clicked() {
                open = Some(r.n);
            }
            let inner = rect.shrink2(Vec2::new(16.0, 11.0));
            let many = if r.run { String::new() } else { times(r.times) };
            let second = |ui: &mut Ui| {
                ui.horizontal(|ui| {
                    if let Some(w) = r.worth {
                        tag(ui, w.tag());
                    }
                    ui.vertical(|ui| {
                        ui.add_space(3.0);
                        match &r.leads_to {
                            Some(e) => path(ui, &format!("{} → {e}", r.place.path)),
                            None => path(ui, if r.fact || r.paths.len() == 1 { &r.paths[0] } else { &r.place.path }),
                        }
                    });
                });
            };
            let mut mark = |ui: &mut Ui| {
                if self.filter.tab == Tab::Worth && self.known.mine.is_some() && ui.add(egui::Link::new(theme::small(t("mark-seen"), l.accent))).clicked() {
                    marks.push((r.app, r.place.path.clone()));
                }
            };
            if narrow {
                // badge and time, then the sentence and the path in the whole width
                let (top, rest) = (egui::Rect::from_min_size(inner.min, Vec2::new(inner.width(), 24.0)), egui::Rect::from_min_max(inner.min + Vec2::new(0.0, 28.0), inner.max));
                ui.push_id((i, "top"), |ui| row_in(ui, top, |ui| {
                    ui.label(theme::small(format!("{}{}{many}", when(r.time, time), if r.run { "" } else { " · " }), l.text));
                    mark(ui);
                }, |ui| {
                    if !r.run {
                        badge_of(ui, r);
                    }
                }));
                let mut ui = ui.new_child(egui::UiBuilder::new().id_salt((i, "rest")).max_rect(rest).layout(Layout::top_down(Align::LEFT)));
                ui.spacing_mut().interact_size.y = 24.0;
                let mut job = sentence(&ui, r);
                job.wrap = egui::text::TextWrapping { max_width: rest.width(), max_rows: lines as usize, ..Default::default() };
                ui.add(egui::Label::new(job));
                second(&mut ui);
                continue;
            }
            row_in(ui, inner, |ui| {
                ui.allocate_ui_with_layout(Vec2::new(110.0, high - 22.0), Layout::top_down(Align::RIGHT), |ui| {
                    ui.set_width(110.0);
                    ui.set_min_height(high - 22.0);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.spacing_mut().interact_size.y = 18.0;
                    ui.add_space(3.0);
                    ui.label(theme::small(when(r.time, time), l.text));
                    ui.label(theme::small(many, l.soft));
                    mark(ui);
                });
            }, |ui| {
                ui.horizontal(|ui| {
                    if !r.run {
                        badge_of(ui, r);
                    }
                    ui.add(egui::Label::new(sentence(ui, r)).truncate());
                });
                second(ui);
            });
        }
        let text = list.len();
        ui.add_space(12.0);
        let mut save = false;
        ui.horizontal_wrapped(|ui| {
            save = button(ui, t("save-log"));
            soft(ui, format!("{} {}", count("rows", text), t("save-log-text")));
        });
        if save {
            let s = export(&self.rows.iter().filter(|r| self.filter.fits(r, time)).collect::<Vec<_>>());
            self.aside(ui.ctx(), move || {
                let p = win::choose_save(t("save-log"), "siyaji-log.txt")?;
                let _ = std::fs::write(p, s);
                None
            });
        }
        if !marks.is_empty() {
            self.mark_seen(ui.ctx(), &marks);
        }
        if run.is_some() {
            self.filter = Filter { tab: Tab::All, app: run, days: 0, search: String::new() };
        }
        if open.is_some() {
            self.line = open;
        }
    }

    fn log_line(&mut self, ui: &mut Ui, r: &Row) {
        if link(ui, if self.from_timeline.is_some() { t("back-timeline") } else { t("back-log") }) {
            match self.from_timeline {
                Some(app) => self.go(Page::Timeline(app)),
                None => self.line = None,
            }
            return;
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            badge_of(ui, r);
            if let Some(w) = r.worth {
                tag(ui, w.tag());
            }
        });
        ui.add(egui::Label::new(bold(format!("{} {} {}", r.name, did(&r.what), r.place.name), BIG)).wrap());
        say(ui, format!("{}. {}.", capital(&when(r.time, now())), capital(&times(r.times))));
        ui.add_space(4.0);
        for p in r.paths.iter().filter(|p| !p.is_empty()).take(20) {
            path(ui, p);
        }
        if r.paths.len() > 20 {
            soft(ui, f("more-files", &[("n", &(r.paths.len() - 20).to_string())]));
        }
        if link(ui, t("copy")) {
            ui.ctx().copy_text(r.paths.join("\r\n"));
        }
        ui.add_space(12.0);
        let app = [("app", r.name.as_str())];
        let happened = match (r.net, r.refused) {
            _ if r.what == "run" => t("happened-run").into(),
            (_, false) if r.fact => f("happened-fact", &app),
            (false, true) => t("happened-refused").into(),
            (false, false) => f("happened-monitor", &app),
            (true, true) => t("happened-net-refused").into(),
            (true, false) => t("happened-net-open").into(),
        };
        panel(ui, |ui| {
            let mut part = |head: &str, text: &str| {
                ui.label(bold(head, theme::BODY));
                say(ui, text);
                ui.add_space(8.0);
            };
            if !r.place.what.is_empty() {
                part(t("what-is-this"), &r.place.what);
            }
            part(t("what-happened"), &happened);
            if let Some(e) = &r.leads_to {
                let to = [r.place.name.as_str(), e, &r.address].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" → ");
                part(t("where-leads"), &format!("{to}\n{}", if r.worth == Some(Worth::Tracker) { t("why-tracker") } else { t("leads-text") }));
            }
            if let Some(w) = r.worth {
                part(t("why-shown"), w.why());
            }
            if !r.net && r.what != "run" {
                part(t("what-unknown"), r.place.harmless.as_deref().map_or(t("what-unknown-text").to_string(), |h| format!("{} {h}", t("what-unknown-text"))).as_str());
            }
        });
        ui.add_space(12.0);
        let Some(a) = self.draft.app(r.app).cloned() else { return };
        if r.fact {
            if button(ui, &f("open-facts", &app)) {
                self.go(Page::Facts(r.app));
            }
            return;
        }
        if r.net || r.what == "run" || r.place.group == 6 {
            if button(ui, &f("open-app-page", &app)) {
                self.go(Page::App(r.app));
            }
            return;
        }
        if r.worth.is_some() && !r.seen && self.known.mine.is_some() {
            if button(ui, t("mark-seen")) {
                self.mark_seen(ui.ctx(), &[(r.app, r.place.path.clone())]);
            }
            ui.add_space(12.0);
        }
        ui.label(bold(t("your-answer"), HEADING));
        let (path_, full) = (self.env.short(&r.place.path), r.place.path.clone());
        let over = |list: Vec<String>| list.into_iter().find(|p| rules::inside(&full, &self.env.full(p)));
        let (never, open) = (over(rules::never(&a)), rules::folders(&a).into_iter().filter(|x| rules::inside(&full, &self.env.full(&x.0))).max_by_key(|x| x.0.len()));
        let (now_, rule) = match (&never, &open) {
            (Some(p), _) => (Answer::Never, Some(p.clone())),
            (_, Some((p, true))) => (Answer::Change, Some(p.clone())),
            (_, Some((p, _))) => (Answer::Read, Some(p.clone())),
            _ => (Answer::KeepClosed, None),
        };
        let wide = self.env.too_wide(&full);
        let all: Vec<_> = answers().into_iter().filter(|x| !wide || matches!(x.0, Answer::KeepClosed | Answer::Never)).collect();
        // a rule for a folder above this one is changed on the app's page, where its whole reach can be seen
        let above = rule.as_ref().filter(|p| !self.env.full(p).eq_ignore_ascii_case(&full));
        ui.horizontal_wrapped(|ui| {
            if let Some(p) = above {
                let name = self.env.place(&self.env.full(p), &r.name).name;
                let word = all.iter().find(|x| x.0 == now_).map_or("", |x| x.1);
                ui.label(f("answer-above", &[("answer", word), ("place", &name)]));
                if button(ui, &f("open-app-page", &app)) {
                    self.go(Page::App(r.app));
                }
            } else if let Some(v) = menu(ui, &all, Some(now_)) {
                match v {
                    Answer::Read | Answer::Change if r.place.group <= 2 => {
                        let what = if r.place.group == 1 { f("open-keys-text", &[("what", &r.place.what)]) } else { f("open-personal", &[("place", &r.place.name), ("app", &r.name)]) };
                        self.ask(&f("open-ask", &[("place", &r.place.name), ("app", &r.name)]), what, &[(t("keep-closed"), true, None), (t("open-anyway"), false, Some(Act::Answer(r.app, path_.clone(), v)))]);
                    }
                    _ => self.act(&ui.ctx().clone(), Act::Answer(r.app, path_.clone(), v)),
                }
            }
        });
        if above.is_none() {
            soft(ui, all.iter().find(|x| x.0 == now_).map_or("", |x| x.2));
        }
        ui.add_space(8.0);
        if link(ui, &f("show-all-from", &app)) {
            self.line = None;
            self.filter = Filter { tab: Tab::All, app: Some(r.app), days: 0, search: String::new() };
        }
    }
}

fn badge_of(ui: &mut Ui, r: &Row) {
    if r.refused {
        badge(ui, Sign::Refused, t("refused"));
    } else {
        badge(ui, Sign::Allowed, if r.fact { t("written-down") } else { t("not-refused") });
    }
}

/// "**Claude** asked to open **SSH keys**"
fn sentence(ui: &Ui, r: &Row) -> egui::text::LayoutJob {
    let l = look(ui.ctx());
    let mut j = egui::text::LayoutJob::default();
    let font = |strong: bool| egui::TextFormat::simple(egui::FontId::new(theme::BODY, if strong { theme::strong() } else { egui::FontFamily::Proportional }), l.text);
    j.append(&r.name, 0.0, font(true));
    j.append(&format!(" {} ", did(&r.what)), 0.0, font(false));
    j.append(&r.place.name, 0.0, font(true));
    j
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}
