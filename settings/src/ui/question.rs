//! The small window of "Ask me": an app asked for a folder, it was refused, does the user want to open it? A program of its own
//! (`--question APP PATH...`), started by the tray. It never takes the keyboard away, and closing it is a safe answer.

use super::asked::answers;
use super::widgets::*;
use crate::apply::{self, Saved};
use crate::ask;
use crate::demo::Demo;
use crate::link::{Link, PIPE};
use crate::places::{Env, Place};
use crate::rules::{self, Answer, Mode, Rules};
use crate::text::{f, t};
use crate::theme::{self, bold, look, HEADING};
use crate::win;
use eframe::egui::{self, Frame, Margin, RichText, Ui, Vec2};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

enum Phase {
    Asking,
    Saving,
    /// what is open now; the window closes by itself
    Done(String, Instant),
}

pub struct Window {
    link: Link,
    env: Env,
    rules: Rules,
    app: u64,
    name: String,
    places: Vec<(Place, Answer)>,
    less: bool,
    phase: Phase,
    error: String,
    /// closing it now is no missing answer
    answered: bool,
    placed: u8,
    short: bool,
    done: mpsc::Receiver<(Saved, String)>,
    tell: mpsc::Sender<(Saved, String)>,
}

impl Window {
    /// None: the service doesn't answer, or the app isn't there any more.
    pub fn new(demo: bool, app: u64, paths: &[String]) -> Option<Window> {
        let (link, env) = if demo { (Link::Demo(Arc::new(Mutex::new(Demo::default()))), Env::demo()) } else { (Link::Pipe(PIPE.into()), Env::real()) };
        if let (false, Ok(v)) = (demo, link.ask(&serde_json::json!({ "do": "mine" }))) {
            crate::text::set_language(v["mine"]["language"].as_str().unwrap_or(""));
        }
        let rules = Rules(link.ask(&serde_json::json!({ "do": "rules" })).ok()?["rules"].take());
        let name = rules::name(rules.app(app)?).to_string();
        let places: Vec<_> = paths.iter().map(|p| (env.exactly(p, &name), Answer::KeepClosed)).collect();
        let (tell, done) = mpsc::channel();
        (!places.is_empty()).then_some(Window { link, env, rules, app, name, places, less: false, phase: Phase::Asking, error: String::new(), answered: false, placed: 0, short: false, done, tell })
    }

    pub fn size(&self) -> Vec2 {
        if self.short {
            Vec2::new(460.0, 120.0)
        } else if self.places.len() == 1 { Vec2::new(460.0, 300.0) } else { Vec2::new(560.0, (190.0 + 92.0 * self.places.len() as f32).min(620.0)) }
    }

    fn paths(&self, which: impl Fn(Answer) -> bool) -> Vec<String> {
        self.places.iter().filter(|p| which(p.1)).map(|p| p.0.path.clone()).collect()
    }

    /// Takes the answers: the closed ones go into the user's own file, the open ones into the rules.
    fn finish(&mut self, ctx: &egui::Context) {
        let open = self.paths(|a| a != Answer::KeepClosed);
        if open.is_empty() {
            self.keep_closed();
            return self.close(ctx);
        }
        let mut new = self.rules.clone();
        let Some(a) = new.app_mut(self.app) else { return self.close(ctx) };
        for (p, what) in self.places.iter().filter(|p| p.1 != Answer::KeepClosed) {
            rules::answer(a, &self.env.short(&p.path), *what);
        }
        let names: Vec<&str> = self.places.iter().filter(|p| p.1 != Answer::KeepClosed).map(|p| p.0.name.as_str()).collect();
        let text = f(if names.len() == 1 { "now-open-1" } else { "now-open" }, &[("places", &names.join(t("comma"))), ("app", &self.name)]);
        self.save(ctx, new, text);
    }

    fn keep_closed(&mut self) {
        let closed = self.paths(|a| a == Answer::KeepClosed);
        if !closed.is_empty() {
            let _ = self.link.change_mine(|m| ask::keep(m, self.app, &closed));
        }
    }

    fn save(&mut self, ctx: &egui::Context, new: Rules, text: String) {
        (self.phase, self.error) = (Phase::Saving, String::new());
        let (link, was, tell, c) = (self.link.clone(), self.rules.clone(), self.tell.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tell.send((apply::save(&link, &was, &new), text));
            c.request_repaint();
        });
    }

    fn close(&mut self, ctx: &egui::Context) {
        self.answered = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Ok((s, text)) = self.done.try_recv() {
            self.phase = Phase::Asking;
            match s {
                Saved::Yes => {
                    self.keep_closed();
                    self.answered = true;
                    self.phase = Phase::Done(text, Instant::now());
                    // one sentence needs less room
                    (self.short, self.placed) = (true, 0);
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(self.size()));
                }
                Saved::NotAllowed => self.error = t("not-opened").into(),
                Saved::Changed => {
                    // somebody saved other rules meanwhile: the answers go on top of those
                    if let Ok(mut v) = self.link.ask(&serde_json::json!({ "do": "rules" })) {
                        self.rules = Rules(v["rules"].take());
                    }
                    self.error = t("saved-changed-question").into();
                }
                Saved::Error(e) => self.error = f("saved-error", &[("error", &e)]),
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.answered {
            self.answered = true;
            let all = self.paths(|_| true);
            let _ = self.link.change_mine(|m| ask::not_answered(m, self.app, &all));
        }
        let l = look(&ctx);
        Frame::new().fill(l.panel).inner_margin(Margin::same(20)).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            match &self.phase {
                Phase::Done(text, at) => {
                    ui.horizontal_top(|ui| {
                        super::brand_here(ui);
                        ui.vertical(|ui| ui.add(egui::Label::new(bold(text, HEADING)).wrap()));
                    });
                    if at.elapsed() > Duration::from_secs(8) {
                        self.close(&ctx);
                    }
                    ctx.request_repaint_after(Duration::from_secs(1));
                }
                Phase::Saving => {
                    ui.label(t("saving"));
                    ui.spinner();
                }
                Phase::Asking if self.places.len() == 1 => self.one(ui),
                Phase::Asking => self.several(ui),
            }
        });
    }

    fn one(&mut self, ui: &mut Ui) {
        let p = self.places[0].0.clone();
        ui.horizontal_top(|ui| {
            super::brand_here(ui);
            ui.vertical(|ui| {
                ui.add(egui::Label::new(bold(f("question-one", &[("app", &self.name), ("place", &p.name)]), HEADING)).wrap());
                say(ui, t("question-one-text"));
                soft(ui, &p.what);
                path(ui, &p.path);
            });
        });
        self.show_error(ui);
        ui.add_space(8.0);
        let mut answer = None;
        if main_button(ui, t("keep-closed")) {
            answer = Some(Answer::KeepClosed);
        }
        ui.horizontal_wrapped(|ui| {
            if shield_button(ui, t("read-only"), false) {
                answer = Some(Answer::Read);
            }
            if shield_button(ui, t("read-change"), false) {
                answer = Some(Answer::Change);
            }
        });
        ui.add_space(4.0);
        self.ask_less(ui);
        if let Some(a) = answer {
            self.places[0].1 = a;
            self.finish(&ui.ctx().clone());
        }
    }

    fn several(&mut self, ui: &mut Ui) {
        ui.label(bold(f("question-many", &[("app", &self.name), ("n", &self.places.len().to_string())]), HEADING));
        say(ui, f("question-many-text", &[("app", &self.name)]));
        ui.add_space(4.0);
        egui::ScrollArea::vertical().max_height(ui.available_height() - 90.0).show(ui, |ui| {
            panel(ui, |ui| {
                for (i, (p, answer)) in self.places.iter_mut().enumerate() {
                    if i > 0 {
                        line(ui);
                    }
                    row(ui, |ui| {
                        ui.push_id(&p.path, |ui| {
                            if let Some(v) = menu(ui, &answers()[..3], Some(*answer)) {
                                *answer = v;
                            }
                        });
                    }, |ui| {
                        ui.label(bold(&p.name, theme::BODY));
                        soft(ui, &p.what);
                        path(ui, &p.path);
                    });
                }
            });
        });
        self.show_error(ui);
        ui.add_space(8.0);
        let (mut done, mut all) = (false, false);
        let opens = self.places.iter().any(|p| p.1 != Answer::KeepClosed);
        row(ui, |ui| {
            done = if opens { shield_button(ui, t("done"), true) } else { main_button(ui, t("done")) };
            all = button(ui, t("show-all"));
        }, |ui| {
            ui.add_space(6.0);
            self.ask_less(ui);
        });
        if done {
            self.finish(&ui.ctx().clone());
        } else if all {
            win::open_page(self.app);
            self.close(&ui.ctx().clone());
        }
    }

    fn show_error(&self, ui: &mut Ui) {
        if !self.error.is_empty() {
            let c = look(ui.ctx()).state(theme::Sign::NotProtected).0;
            ui.add(egui::Label::new(RichText::new(&self.error).color(c)).wrap());
        }
    }

    fn ask_less(&mut self, ui: &mut Ui) {
        if !self.less {
            self.less = link(ui, t("ask-less"));
            return;
        }
        let (mut today, mut never) = (false, false);
        ui.horizontal_wrapped(|ui| {
            today = button(ui, t("not-today"));
            never = shield_button(ui, &f("never-ask", &[("app", &self.name)]), false);
        });
        if today {
            let _ = self.link.change_mine(|m| ask::quiet(m, self.app, end_of_day()));
            self.close(&ui.ctx().clone());
        } else if never {
            let mut new = self.rules.clone();
            if let Some(a) = new.app_mut(self.app) {
                rules::set_mode(a, Mode::Protect);
            }
            let text = f("never-asked", &[("app", &self.name)]);
            self.save(&ui.ctx().clone(), new, text);
        }
    }

    /// Near the clock, as soon as the size of the screen is known.
    fn place(&mut self, ctx: &egui::Context) {
        let Some(screen) = ctx.input(|i| i.viewport().monitor_size).filter(|m| self.placed < 3 && m.y > 1.0) else { return };
        self.placed += 1;
        let s = self.size();
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(screen.x - s.x - 24.0, screen.y - s.y - 96.0)));
    }
}

fn end_of_day() -> i64 {
    use chrono::{Days, Local, NaiveTime};
    let d = Local::now().date_naive() + Days::new(1);
    d.and_time(NaiveTime::MIN).and_local_timezone(Local).earliest().map_or(super::now() + 86400, |d| d.timestamp())
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.place(&ui.ctx().clone());
        self.draw(ui);
    }
}

pub fn run(demo: bool, app: u64, paths: &[String]) {
    let Some(w) = Window::new(demo, app, paths) else { return };
    win::question_window();
    let size = w.size();
    for renderer in [eframe::Renderer::Glow, eframe::Renderer::Wgpu] {
        let opts = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title(win::QUESTION)
                .with_icon(super::icon())
                .with_inner_size(size)
                .with_resizable(false)
                .with_minimize_button(false)
                .with_maximize_button(false)
                .with_always_on_top()
                // what the user types now goes on to where it went before
                .with_active(false),
            renderer,
            ..Default::default()
        };
        let Some(w) = Window::new(demo, app, paths) else { return };
        let make = move |cc: &eframe::CreationContext| {
            theme::set_up(&cc.egui_ctx, "");
            cc.egui_ctx.set_zoom_factor(win::text_scale());
            Ok(Box::new(w) as Box<dyn eframe::App>)
        };
        if eframe::run_native("pcbash-question", opts, Box::new(make)).is_ok() {
            return;
        }
    }
}
