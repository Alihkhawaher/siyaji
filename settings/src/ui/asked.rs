//! "What did it ask for?": one row per place, a safe answer chosen for each. Whoever changes nothing gets a safe result.

use super::*;
use crate::text::times;

const RECENT: i64 = 15 * 60;

/// The four answers, each with the line that explains it.
pub fn answers() -> [(Answer, &'static str, &'static str); 4] {
    [(Answer::KeepClosed, t("keep-closed"), t("keep-closed-text")), (Answer::Read, t("read-only"), t("read-only-text")),
        (Answer::Change, t("read-change"), t("read-change-text")), (Answer::Never, t("always-closed"), t("always-closed-text"))]
}

impl App {
    fn collect(&mut self, id: u64, recent: bool) {
        let Some(a) = self.draft.app(id) else { return };
        let since = if recent { now() - RECENT } else { 0 };
        let mut done: Vec<String> = rules::folders(a).into_iter().map(|x| x.0).collect();
        if !recent {
            done.extend(rules::never(a).into_iter().chain(rules::closed(a)));
        }
        let fits = |l: &&crate::log::Line| l.app == id && !l.net && l.time >= since && (!recent || l.refused);
        let mine: Vec<_> = self.known.lines.iter().filter(fits).cloned().collect();
        let list = crate::places::asked(mine.iter(), &self.env, &done);
        // from "Something not working?" the present answer stands first
        let never: Vec<String> = rules::never(a).iter().map(|p| self.env.full(p).to_lowercase()).collect();
        let answer = |x: &Ask| if recent && !never.contains(&x.place.path.to_lowercase()) { Answer::KeepClosed } else { x.place.suggested() };
        let answers = list.iter().filter(|x| x.place.group < 6).map(|x| (x.place.path.clone(), answer(x))).collect();
        let (from, to) = (mine.iter().map(|l| l.time).min().unwrap_or(0), mine.iter().map(|l| l.time).max().unwrap_or(0));
        self.asking = Some(Asking { list, answers, open: None, from, to, way_open: false });
    }

    pub fn asked_page(&mut self, ui: &mut Ui, id: u64, recent: bool) {
        if self.known.rules.is_none() {
            return soft(ui, t("state-asking"));
        }
        let Some(app) = self.draft.app(id).map(|a| rules::name(a).to_string()) else { return self.go(Page::Apps) };
        if !self.known.caught_up {
            return soft(ui, t("state-asking"));
        }
        if self.asking.is_none() {
            self.collect(id, recent);
        }
        let Some(mut a) = self.asking.take() else { return };
        if link(ui, &f("back-app", &[("app", &app)])) {
            return self.go(Page::App(id));
        }
        ui.add_space(4.0);
        let with = [("app", app.as_str())];
        let n = a.answers.len();
        ui.label(bold(if recent { t("recent-title").into() } else { f("asked-title", &with) }, BIG));
        if n == 0 {
            say(ui, if recent { t("recent-empty").into() } else { f("asked-empty", &with) });
        } else {
            if !recent {
                say(ui, f("asked-when", &[("start", &crate::log::when(a.from, now())), ("end", &crate::log::when(a.to, now()))]));
                say(ui, format!("{} {}", count("asked-places", n), t("asked-safe")));
                if a.to - a.from < 120 {
                    soft(ui, f("asked-short", &with));
                }
            }
            soft(ui, t("asked-not-read"));
        }
        ui.add_space(12.0);
        for group in 1..=5u8 {
            let rows: Vec<Ask> = a.list.iter().filter(|x| x.place.group == group).cloned().collect();
            if rows.is_empty() {
                continue;
            }
            let (head, text) = match group {
                1 => (t("group-keys").to_string(), t("group-keys-text").to_string()),
                2 => (t("group-personal").into(), f("group-personal-text", &with)),
                3 => (t("group-others").into(), t("group-others-text").into()),
                4 => (t("group-unknown").into(), t("group-unknown-text").into()),
                _ => (f("group-own", &with), t("group-own-text").into()),
            };
            ui.label(bold(head, HEADING));
            say(ui, text);
            ui.add_space(4.0);
            panel(ui, |ui| {
                for (i, x) in rows.iter().enumerate() {
                    if i > 0 {
                        line(ui);
                    }
                    self.asked_row(ui, x, &mut a, &app);
                }
            });
            ui.add_space(16.0);
        }
        let way: Vec<&Ask> = a.list.iter().filter(|x| x.place.group == 6).collect();
        if !way.is_empty() {
            if link(ui, &format!("{} ({})", t("group-way"), way.len())) {
                a.way_open = !a.way_open;
            }
            if a.way_open {
                say(ui, t("group-way-text"));
                for x in way {
                    ui.add_space(4.0);
                    ui.label(format!("{}: {}", x.place.name, times(x.times)));
                    path(ui, &x.place.path);
                }
            }
        }
        // a question that was just answered may have changed the list
        if self.asking.is_none() {
            self.asking = Some(a);
        }
    }

    fn asked_row(&mut self, ui: &mut Ui, x: &Ask, a: &mut Asking, app: &str) {
        let p = &x.place;
        let now = a.answers.get(&p.path).copied();
        let best = p.suggested();
        let wide = self.env.too_wide(&p.path);
        row(ui, |ui| {
            if wide {
                ui.label(RichText::new(t("stays-closed")).color(look(ui.ctx()).soft));
                return;
            }
            let words = answers();
            let texts: Vec<String> = words.iter().map(|w| if w.0 == best { format!("{} {}", t("suggested"), w.2) } else { w.2.into() }).collect();
            let all: Vec<(Answer, &str, &str)> = words.iter().zip(&texts).map(|(w, s)| (w.0, w.1, s.as_str())).collect();
            ui.push_id(&p.path, |ui| {
                if let Some(v) = menu(ui, &all, now) {
                    if p.group == 1 && matches!(v, Answer::Read | Answer::Change) {
                        let text = f("open-keys-text", &[("what", &p.what)]);
                        self.ask(&f("open-ask", &[("place", &p.name), ("app", app)]), text, &[(t("keep-closed"), true, None), (t("open-anyway"), false, Some(Act::Choose(p.path.clone(), v)))]);
                    } else {
                        a.answers.insert(p.path.clone(), v);
                    }
                }
            });
        }, |ui| {
            ui.scope(|ui| {
                ui.spacing_mut().interact_size.y = 24.0;
                ui.horizontal_wrapped(|ui| {
                    ui.label(bold(&p.name, theme::BODY));
                    if x.refused {
                        badge(ui, Sign::Refused, t("refused"));
                    }
                });
            });
            let did = match (x.read, x.changed) {
                (true, true) => "asked-both",
                (false, true) => "asked-change",
                _ => "asked-read",
            };
            let asked = if x.rules.len() > 1 { f("asked-files", &[("n", &x.rules.len().to_string())]) } else { f(did, &[("times", &times(x.times))]) };
            say(ui, format!("{} {asked}", p.what));
            if let Some(h) = &p.harmless {
                soft(ui, h);
            }
            for q in &x.rules {
                path(ui, q);
            }
            let others: Vec<&String> = x.paths.iter().filter(|q| !x.rules.iter().any(|r| q.eq_ignore_ascii_case(r))).collect();
            if !others.is_empty() {
                let open = a.open.as_deref() == Some(&p.path);
                if link(ui, if open { t("hide-files") } else { t("show-files") }) {
                    a.open = (!open).then(|| p.path.clone());
                }
                if open {
                    for q in others.iter().take(50) {
                        path(ui, q);
                    }
                    if others.len() > 50 {
                        soft(ui, f("more-files", &[("n", &(others.len() - 50).to_string())]));
                    }
                }
            }
            if wide {
                soft(ui, t("too-wide-row"));
            }
        });
    }

    pub fn asked_bar(&mut self, ui: &mut Ui) {
        let Page::Asked(id, recent) = self.page else { return };
        let Some(a) = &self.asking else { return };
        if a.answers.is_empty() {
            return;
        }
        let open = a.answers.values().filter(|v| matches!(v, Answer::Read | Answer::Change)).count();
        let text = f("asked-sum", &[("open", &open.to_string()), ("closed", &(a.answers.len() - open).to_string())]);
        let (mut save, mut later) = (false, false);
        let saving = self.saving;
        let monitors = !recent && self.draft.app(id).is_some_and(|a| rules::mode(a) == Mode::Monitor);
        row(ui, |ui| {
            if saving {
                ui.label(t("saving"));
            } else {
                save = shield_button(ui, if recent { t("save") } else { t("save-protect") }, true);
                later = button(ui, if monitors { t("monitor-longer") } else { t("cancel") });
            }
        }, |ui| {
            ui.add_space(6.0);
            ui.label(text);
        });
        if save {
            self.take_answers(id, recent);
            self.save(&ui.ctx().clone());
        } else if later {
            self.go(Page::App(id));
        }
    }

    /// Puts the answers into the rules. Not saved yet.
    fn take_answers(&mut self, id: u64, recent: bool) {
        let (Some(asking), Some(app)) = (&self.asking, self.draft.app_mut(id)) else { return };
        for (row, what) in &asking.answers {
            // places that stand together in one row have a rule each
            let paths = asking.list.iter().find(|x| x.place.path == *row).map_or(vec![row.clone()], |x| x.rules.clone());
            for p in &paths {
                rules::answer(app, &self.env.short(p), *what);
            }
        }
        if !recent {
            // back to what it was before it monitored
            let mode = if app["ask"] == true { Mode::Ask } else { Mode::Protect };
            rules::set_mode(app, mode);
        }
        self.after_save = Some(f("now-protected", &[("app", rules::name(app))]));
    }
}
