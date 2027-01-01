//! What an app may know about this PC: the region's rules, what it asked for, and the user's consent, off until it is switched on.

use super::*;
use crate::facts::{is_marked, mark, Fact, Facts, Group, Level, Rating, Refusable, Verdict};
use crate::log::when;
use crate::text::{place, times};
use serde_json::Value;

fn level_badge(ui: &mut Ui, level: Level) {
    let (s, word) = match level {
        Level::Ordinary => (Sign::Allowed, t("level-ordinary")),
        Level::Noticeable => (Sign::Worth, t("level-noticeable")),
        Level::DeviceCheck => (Sign::Worth, t("level-check")),
    };
    badge(ui, s, word);
}

fn counted(n: u64) -> String {
    if n == 0 { t("facts-none").into() } else { count("facts-count", n as usize) }
}

fn word(v: Verdict) -> &'static str {
    match v {
        Verdict::Allowed => t("fact-allowed"),
        Verdict::Told => t("fact-told"),
        Verdict::NoConsent => t("fact-no-consent"),
        Verdict::NotAcceptable => t("fact-not-acceptable"),
        Verdict::SaidNo => t("fact-said-no"),
    }
}

/// What is true now. A refusal that can't happen is never shown as one.
fn fact_badge(ui: &mut Ui, f: &Fact, v: Verdict, in_force: bool) {
    if !v.refused() {
        badge(ui, Sign::Allowed, word(v));
    } else if f.refusable == Refusable::No {
        badge_as(ui, Sign::NotProtected, Sign::Refused, t("fact-cant"));
    } else if !in_force {
        badge(ui, Sign::Allowed, t("fact-not-now"));
    } else {
        badge(ui, Sign::Refused, word(v));
    }
}

/// Why nothing is refused now, if that is so.
fn why_not(facts: &Facts, app: &Value) -> Option<String> {
    let with = [("app", rules::name(app))];
    match rules::mode(app) {
        Mode::Off => Some(f("facts-off", &with)),
        Mode::Monitor => Some(f("facts-monitor", &with)),
        _ if facts.state != "loaded" => Some(f("facts-not-loaded", &[("reason", &facts.state)])),
        _ => None,
    }
}

impl App {
    /// The facts, or a line that says why there are none.
    fn facts_or_why(&self, ui: &mut Ui) -> Option<Facts> {
        match &self.known.facts {
            Some(Ok(f)) => return Some(f.clone()),
            Some(Err(NoFacts::Old)) => soft(ui, t("facts-old")),
            Some(Err(NoFacts::Error(e))) => soft(ui, f("facts-error", &[("error", e)])),
            None => soft(ui, t("state-asking")),
        }
        None
    }

    /// A change that was taken back is no change.
    fn no_empty_change(&mut self) {
        if self.draft.changes(&self.base) == 0 {
            self.draft = self.base.clone();
        }
    }

    pub fn set_consent(&mut self, id: u64, key: &str, word: Option<bool>) {
        if let Some(a) = self.draft.app_mut(id) {
            rules::set_consent(a, key, word);
        }
        self.no_empty_change();
    }

    /// The user's yes; for what is personal or hard to justify, a question first.
    pub fn allow(&mut self, facts: &Facts, id: u64, app: &str, key: &str) {
        if !facts.delicate(key) {
            return self.set_consent(id, key, Some(true));
        }
        let what = facts.fact(key).map(|x| x.name()).or(facts.groups.iter().find(|g| g.id == key).map(|g| g.name())).unwrap_or(key);
        self.ask(&f("consent-ask", &[("app", app)]), f("consent-ask-text", &[("what", what), ("app", app)]), &[(t("keep-refused"), true, None), (t("allow-anyway"), false, Some(Act::Consent(id, key.into())))]);
    }

    /// On the page of the settings: whose rules count, for all apps.
    pub fn region_panel(&mut self, ui: &mut Ui) {
        // nothing to say while the service doesn't answer: that stands at the top of the page
        if self.known.facts.is_none() {
            return;
        }
        panel(ui, |ui| {
            let Some(facts) = self.facts_or_why(ui) else { return };
            let windows = if facts.suggested.is_empty() { t("same-as-windows").to_string() } else { f("region-windows", &[("region", place(&facts.suggested))]) };
            let all: Vec<(&str, &str, &str)> = std::iter::once(("", windows.as_str(), "")).chain(facts.regions.iter().map(|r| (r.as_str(), place(r), ""))).collect();
            let now = self.draft.region().to_string();
            let mut chosen = None;
            row(ui, |ui| chosen = ui.push_id("region", |ui| menu(ui, &all, Some(now.as_str()))).inner, |ui| {
                ui.add_space(4.0);
                ui.label(bold(t("region"), HEADING));
                say(ui, t("region-text"));
                // about what is chosen in this window, saved or not
                let known = if now.is_empty() { !facts.suggested.is_empty() } else { facts.regions.iter().any(|r| r.eq_ignore_ascii_case(&now)) };
                if now.is_empty() {
                    say(ui, t("region-from-windows"));
                }
                if !known {
                    say(ui, t("region-strict"));
                }
                soft(ui, t("region-law"));
            });
            if let Some(r) = chosen {
                self.draft.set_region(r);
                self.no_empty_change();
            }
        });
        ui.add_space(16.0);
    }

    /// On the app's page: how much it asked for, and the way to the rest.
    pub fn facts_panel(&mut self, ui: &mut Ui, id: u64, a: &Value) {
        ui.label(bold(t("facts-title"), HEADING));
        ui.add_space(4.0);
        let mut go = false;
        panel(ui, |ui| {
            let Some(facts) = self.facts_or_why(ui) else { return };
            let of = facts.app(id);
            let new = self.known.mine.as_ref().map_or(0, |m| facts.unanswered(a, m).len());
            row(ui, |ui| go = button(ui, t("show")), |ui| {
                say(ui, t("facts-short"));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().interact_size.y = 24.0;
                    level_badge(ui, of.map_or(Level::Ordinary, |x| x.level));
                    ui.label(counted(of.map_or(0, |x| x.count)));
                });
                if new > 0 {
                    ui.label(bold(format!("{}. {}", count("new-refused", new), t("new-refused-short")), theme::BODY));
                }
            });
        });
        ui.add_space(16.0);
        if go {
            self.go(Page::Facts(id));
        }
    }

    pub fn facts_page(&mut self, ui: &mut Ui, id: u64) {
        if self.known.rules.is_none() || self.known.facts.is_none() {
            return soft(ui, t("state-asking"));
        }
        let Some(a) = self.draft.app(id).cloned() else { return self.go(Page::Apps) };
        let name = rules::name(&a).to_string();
        let with = [("app", name.as_str())];
        if link(ui, &f("back-app", &with)) {
            return self.go(Page::App(id));
        }
        ui.add_space(4.0);
        ui.add(egui::Label::new(bold(f("facts-page", &with), BIG)).wrap());
        let Some(facts) = self.facts_or_why(ui) else { return };
        let of = facts.app(id);
        let (low, high) = (facts.levels.0.to_string(), facts.levels.1.to_string());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 24.0;
            level_badge(ui, of.map_or(Level::Ordinary, |x| x.level));
            ui.label(counted(of.map_or(0, |x| x.count)));
        });
        soft(ui, f("level-text", &[("low", &low), ("high", &high)]));
        ui.add_space(4.0);
        say(ui, t("facts-not-sent"));
        soft(ui, t("facts-not-all"));
        ui.add_space(4.0);
        say(ui, if facts.region_known() { f("facts-region", &[("region", place(&facts.region))]) } else { t("facts-region-strict").into() });
        if self.draft.region() != self.base.region() {
            soft(ui, t("facts-region-changed"));
        }
        if link(ui, t("change-region")) {
            return self.go(Page::Settings);
        }
        ui.add_space(12.0);
        // what is in force are the saved rules, not what was changed here
        let saved = self.base.app(id).cloned();
        let idle = why_not(&facts, saved.as_ref().unwrap_or(&a));
        if let Some(why) = &idle {
            notice(ui, Sign::Monitoring, t("facts-not-now"), why, |_| {});
        } else {
            self.new_facts(ui, &facts, &a, id);
        }
        for g in &facts.groups {
            panel(ui, |ui| self.facts_group(ui, &facts, g, &a, saved.as_ref(), idle.is_none()));
            ui.add_space(12.0);
        }
    }

    /// Refused for the first time and not answered yet.
    fn new_facts(&mut self, ui: &mut Ui, facts: &Facts, a: &Value, id: u64) {
        let Some(mine) = self.known.mine.clone() else { return };
        let new = facts.unanswered(a, &mine);
        if new.is_empty() {
            return;
        }
        let ctx = ui.ctx().clone();
        let ids: Vec<String> = new.iter().map(|x| x.id.clone()).collect();
        // whoever sees them here needs no notification any more
        if ids.iter().any(|x| !is_marked(&mine, id, x)) {
            let seen = ids.clone();
            self.change_mine(&ctx, move |m| mark(m, id, &seen, "told"));
        }
        let name = rules::name(a).to_string();
        let (mut allow, mut keep) = (None, vec![]);
        panel(ui, |ui| {
            ui.label(bold(count("new-refused", new.len()), HEADING));
            say(ui, f("new-refused-text", &[("app", &name)]));
            for x in &new {
                line(ui);
                ui.push_id(&x.id, |ui| row(ui, |ui| {
                    if button(ui, t("keep-refused")) {
                        keep = vec![x.id.clone()];
                    }
                    if button(ui, t("allow")) {
                        allow = Some(x.id.clone());
                    }
                }, |ui| {
                    ui.add(egui::Label::new(bold(x.name(), theme::BODY)).wrap());
                    asked_line(ui, facts, x, id);
                }));
            }
            if new.len() > 1 {
                line(ui);
                if main_button(ui, t("keep-all-refused")) {
                    keep = ids.clone();
                }
            }
        });
        ui.add_space(16.0);
        if let Some(x) = allow {
            self.allow(facts, id, &name, &x);
        } else if !keep.is_empty() {
            self.change_mine(&ctx, move |m| mark(m, id, &keep, "kept"));
        }
    }

    fn facts_group(&mut self, ui: &mut Ui, facts: &Facts, g: &Group, a: &Value, saved: Option<&Value>, in_force: bool) {
        let id = rules::id(a);
        let name = rules::name(a).to_string();
        let of = facts.app(id);
        let asked = |x: &Fact| of.is_some_and(|o| o.asked(&x.id).is_some());
        // what it asked for stands first
        let mut list: Vec<&Fact> = facts.facts.iter().filter(|x| x.group == g.id).collect();
        list.sort_by_key(|x| !asked(x));
        let open = self.groups.contains(&g.id);
        let own = rules::consent(a, &g.id);
        let (mut word_, mut flip, mut turn) = (None, false, false);
        ui.push_id(&g.id, |ui| row(ui, |ui| {
            flip = switch_for(ui, own == Some(true), t("consent"), &format!("{}: {}", t("consent"), g.name()));
        }, |ui| {
            ui.add(egui::Label::new(bold(g.name(), HEADING)).wrap());
            let n = list.iter().filter(|x| asked(x)).count();
            let refused = list.iter().filter(|x| asked(x) && in_force && x.refusable != Refusable::No && facts.verdict(x, saved.unwrap_or(a), saved).refused()).count();
            let sum = if n == 0 { t("facts-nothing-asked").to_string() } else { f("facts-asked-of", &[("n", &n.to_string()), ("all", &list.len().to_string())]) };
            say(ui, if refused > 0 { format!("{sum} {}", f("facts-refused", &[("n", &refused.to_string())])) } else { sum });
            soft(ui, match (own, g.rating) {
                (Some(true), _) => t("group-yes"),
                (Some(false), _) => t("group-no"),
                (_, Rating::Ok) => t("rule-ok"),
                (_, Rating::Tell) => t("rule-tell"),
                (_, Rating::Ask) => t("rule-ask"),
                (_, Rating::No) => t("rule-no"),
            });
            let single = list.iter().filter(|x| rules::consent(a, &x.id).is_some()).count();
            if single > 0 {
                soft(ui, count("group-single", single));
            }
            ui.horizontal_wrapped(|ui| {
                turn = link(ui, if open { t("hide-facts") } else { t("show-facts") });
                ui.add_space(12.0);
                if own.is_some() {
                    if link(ui, t("as-rules")) {
                        word_ = Some(None);
                    }
                } else if matches!(g.rating, Rating::Ok | Rating::Tell) && link(ui, t("refuse-all")) {
                    word_ = Some(Some(false));
                }
            });
        }));
        if turn {
            if open {
                self.groups.retain(|x| *x != g.id);
            } else {
                self.groups.push(g.id.clone());
            }
        }
        if flip {
            word_ = Some(Some(own != Some(true)));
        }
        match word_ {
            Some(Some(true)) => self.allow(facts, id, &name, &g.id),
            Some(w) => self.set_consent(id, &g.id, w),
            None => {}
        }
        if open {
            for x in list {
                line(ui);
                ui.push_id(&x.id, |ui| self.fact_row(ui, facts, x, a, saved, in_force));
            }
        }
    }

    fn fact_row(&mut self, ui: &mut Ui, facts: &Facts, x: &Fact, a: &Value, saved: Option<&Value>, in_force: bool) {
        let id = rules::id(a);
        let (own, group) = (rules::consent(a, &x.id), rules::consent(a, &x.group));
        let on = own.or(group) == Some(true);
        let (now, then) = (facts.verdict(x, saved.unwrap_or(a), saved), facts.verdict(x, a, saved));
        let (mut word_, mut flip) = (None, false);
        row(ui, |ui| {
            flip = switch_for(ui, on, t("consent"), &format!("{}: {}", t("consent"), x.name()));
        }, |ui| {
            ui.scope(|ui| {
                ui.spacing_mut().interact_size.y = 24.0;
                ui.horizontal_wrapped(|ui| {
                    ui.label(bold(x.name(), theme::BODY));
                    fact_badge(ui, x, now, in_force);
                });
            });
            if then != now && x.refusable != Refusable::No {
                say(ui, f("after-saving", &[("answer", word(then))]));
            }
            asked_line(ui, facts, x, id);
            match x.refusable {
                Refusable::Yes => {}
                Refusable::Partly => soft(ui, t("fact-partly")),
                Refusable::No => soft(ui, t("fact-never")),
            }
            if own.is_some() {
                if link(ui, if group.is_some() { t("as-group") } else { t("as-rules") }) {
                    word_ = Some(None);
                }
            } else if group.is_none() && !then.refused() && link(ui, t("refuse-it")) {
                word_ = Some(Some(false));
            }
        });
        if flip {
            word_ = Some(Some(!on));
        }
        match word_ {
            Some(Some(true)) => self.allow(facts, id, rules::name(a), &x.id),
            Some(w) => self.set_consent(id, &x.id, w),
            None => {}
        }
    }
}

/// Whether the app asked for it, how often, and when first.
fn asked_line(ui: &mut Ui, facts: &Facts, x: &Fact, app: u64) {
    let Some(a) = facts.app(app).and_then(|o| o.asked(&x.id)) else { return soft(ui, t("fact-not-asked")) };
    say(ui, match a.first {
        Some(first) => f("fact-asked", &[("times", &times(a.times)), ("when", &when(first, now()))]),
        None => f("fact-asked-times", &[("times", &times(a.times))]),
    });
    if !x.counts {
        soft(ui, t("fact-not-counted"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A window without a window, with the made-up service.
    fn window(state: &str) -> (egui::Context, App) {
        let ctx = egui::Context::default();
        let a = App::new(&ctx, Start { demo: true, state: state.into(), page: "facts".into(), ..Default::default() });
        (ctx, a)
    }

    fn draw(ctx: &egui::Context, a: &mut App) {
        let end = Instant::now() + Duration::from_secs(20);
        while !a.known.caught_up && Instant::now() < end {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 4000.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| a.draw(ui));
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(a.known.caught_up);
    }

    #[test]
    fn a_yes_for_personal_things_is_asked_about_once_more() {
        let (ctx, mut a) = window("");
        draw(&ctx, &mut a);
        let facts = a.known.facts().unwrap().clone();
        a.allow(&facts, 1, "Claude", "hosts-file");
        assert!(a.question.is_none() && rules::consent(a.draft.app(1).unwrap(), "hosts-file") == Some(true));
        for key in ["personal", "keys"] {
            a.allow(&facts, 1, "Claude", key);
            assert_eq!(rules::consent(a.draft.app(1).unwrap(), key), None, "not yet");
            let q = a.question.take().expect("a question");
            assert!(q.buttons[0].1 && q.buttons[0].2.is_none(), "the main button keeps it refused");
            a.act(&ctx, q.buttons[1].2.clone().unwrap());
            assert_eq!(rules::consent(a.draft.app(1).unwrap(), key), Some(true));
        }
        for key in ["personal", "keys", "hosts-file"] {
            a.set_consent(1, key, None);
        }
        assert!(a.draft == a.base, "all taken back: nothing to save");
    }

    #[test]
    fn consent_doesnt_make_a_running_app_look_unprotected() {
        let (ctx, mut a) = window("");
        draw(&ctx, &mut a);
        for (folders, restart) in [(false, vec![]), (true, vec![1])] {
            a.set_consent(1, "network", Some(true));
            if folders {
                rules::answer(a.draft.app_mut(1).unwrap(), "C:\\Work\\new", Answer::Read);
            }
            let sent = a.draft.clone();
            a.saved(&ctx, Saved::Yes, &sent);
            assert_eq!(a.restart, restart);
        }
    }

    #[test]
    fn what_was_seen_in_the_window_is_remembered() {
        let (ctx, mut a) = window("");
        draw(&ctx, &mut a);
        let all: Vec<String> = a.known.facts().unwrap().unanswered(a.base.app(1).unwrap(), &json!({})).iter().map(|f| f.id.clone()).collect();
        assert_eq!(all, ["network-cards", "installed-programs", "system-report"]);
        let mine = a.known.mine.clone().unwrap();
        assert!(all.iter().all(|f| is_marked(&mine, 1, f)), "{mine}");
    }

    #[test]
    fn an_older_service_breaks_nothing() {
        for page in [Page::Facts(1), Page::App(1), Page::Settings, Page::Log] {
            let (ctx, mut a) = window("old");
            a.page = page.clone();
            draw(&ctx, &mut a);
            assert_eq!(a.known.facts, Some(Err(NoFacts::Old)));
            assert!(a.page == page && a.known.answering() && a.rows.len() > 10);
        }
    }
}
