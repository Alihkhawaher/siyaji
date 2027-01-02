//! The timeline: one app's requests by Siyaji's three filters, with zoom, and the user's notes. The time runs from left to right in Arabic too.

use super::*;
use crate::log::row_of;
use crate::text::times;
use crate::timeline::{self as tl, gather, joined, Event, Kind, Mark, Note, Set, Span, Timeline, View};
use chrono::{Datelike, Local, TimeZone};
use egui::{Color32, EventFilter, FontId, Galley, Key, Pos2, Rect, Response, Sense};

/// Below this width the names of the rows stand above them.
const NARROW: f32 = 560.0;
const SIDE: f32 = 176.0;
const ROW: f32 = 30.0;
/// The stretches of Siyaji's rules, the notes, the times; then the rows.
const BAND: f32 = 24.0;
const NOTES: f32 = 46.0;
const TIMES: f32 = 74.0;
const TOP: f32 = 88.0;

const GROUPS: [(&str, &[Kind]); 3] = [("timeline-files", &Kind::FILES), ("timeline-net", &[Kind::Net]), ("timeline-facts", &[Kind::Fact])];

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Opened => t("row-opened"),
        Kind::Others => t("row-others"),
        Kind::Programs => t("row-programs"),
        Kind::Own => t("row-own"),
        Kind::Browser => t("row-browser"),
        Kind::Keys => t("row-keys"),
        Kind::Personal => t("row-personal"),
        Kind::Net => t("row-net"),
        Kind::Fact => t("row-fact"),
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Chosen {
    Mark(Kind, i64, i64),
    Note(Note),
}

/// What goes into a report: only what is in the picture, and short names.
#[derive(Clone, Copy)]
struct Want {
    part: bool,
    short: bool,
}

/// What the page remembers.
pub struct Board {
    app: u64,
    data: Option<Arc<Timeline>>,
    /// `Work::made` of the rows it was made with
    made: Option<u64>,
    busy: bool,
    view: View,
    marks: Vec<Mark>,
    /// for which scale they were made
    per: f64,
    chosen: Option<Chosen>,
    /// what stands in the bar about the chosen mark: event, how often, its last end
    found: Vec<(Event, u64, i64)>,
    note: String,
    time: String,
    pub error: Option<String>,
    report: Option<Result<PathBuf, String>>,
    saving: bool,
    /// the question before saving is open, with these answers
    want: Option<Want>,
    /// the keyboard goes to the picture once
    fresh: bool,
    /// pictures in which the page still moves, so that the bar below doesn't cover the chosen mark
    reveal: u8,
    /// the height of that bar in the last picture
    bar: f32,
}

impl Board {
    fn new(app: u64) -> Board {
        Board { app, data: None, made: None, busy: false, view: View::whole(0, 0), marks: vec![], per: 0.0, chosen: None, found: vec![], note: String::new(), time: String::new(), error: None, report: None, saving: false, want: None, fresh: true, reveal: 0, bar: 0.0 }
    }

    pub fn is_there(&self) -> bool {
        self.data.is_some()
    }

    /// Seconds in the picture.
    pub fn seen(&self) -> f64 {
        self.view.span()
    }

    fn choose(&mut self, c: Option<Chosen>) {
        self.found.clear();
        if let (Some(Chosen::Mark(kind, a, last)), Some(d)) = (&c, &self.data) {
            let list = d.events.iter().enumerate().filter(|(_, e)| e.kind == *kind && e.a >= *a && e.a <= *last).map(|x| x.0 as u32).collect();
            let m = Mark { a: *a, last: *last, end: *last, kind: *kind, list, refused: 0 };
            self.found = joined(&d.events, &m).into_iter().map(|(e, n, b)| (e.clone(), n, b)).collect();
        }
        self.reveal = if c.is_some() { 3 } else { 0 };
        self.chosen = c;
    }
}

fn month(t: i64) -> String {
    let Some(d) = Local.timestamp_opt(t, 0).single() else { return String::new() };
    format!("{} {}", d.day(), t_months().nth(d.month0() as usize).unwrap_or(""))
}

fn t_months() -> impl Iterator<Item = &'static str> {
    t("months").split(' ')
}

fn clock(t: i64, seconds: bool) -> String {
    Local.timestamp_opt(t, 0).single().map_or(String::new(), |d| d.format(if seconds { "%H:%M:%S" } else { "%H:%M" }).to_string())
}

/// With the day, unless it is today.
fn moment(t: i64) -> String {
    if crate::log::day(t) == crate::log::day(now()) { clock(t, true) } else { format!("{} {}", month(t), clock(t, true)) }
}

pub fn stretch(a: i64, b: i64) -> String {
    match (a == b, crate::log::day(a) == crate::log::day(b)) {
        (true, _) => moment(a),
        (_, true) => format!("{} – {}", moment(a), clock(b, true)),
        // the day with both, also when one of them is today
        _ => format!("{} {} – {} {}", month(a), clock(a, true), month(b), clock(b, true)),
    }
}

fn few(n: usize) -> String {
    match n {
        0..1000 => n.to_string(),
        1000..10_000 => format!("{:.1}k", n as f32 / 1000.0).replace(".0", ""),
        _ => format!("{}k", n / 1000),
    }
}

/// One line that ends with "…" where there is no room for it.
fn one_line(ui: &Ui, s: &str, size: f32, strong: bool, c: Color32, room: f32) -> Arc<Galley> {
    let mut j = egui::text::LayoutJob::simple_singleline(s.into(), FontId::new(size, if strong { theme::strong() } else { egui::FontFamily::Proportional }), c);
    j.wrap = egui::text::TextWrapping::truncate_at_width(room.max(0.0));
    ui.painter().layout_job(j)
}

enum Hit {
    Mark(Kind, i64, i64),
    Note(Note),
    /// several notes: the stretch they are in
    Many(i64, i64),
}

impl App {
    /// The app's name, as the rules or the log have it.
    fn name_of(&self, id: u64) -> String {
        self.base.app(id).map(|a| rules::name(a).to_string()).or_else(|| self.others.iter().find(|o| o.0 == id).map(|o| o.1.clone())).unwrap_or("?".into())
    }

    /// The app's numbers: the one it has, and those it had before.
    fn numbers(&self, id: u64) -> Vec<u64> {
        std::iter::once(id).chain(self.before.get(&id).into_iter().flatten().copied()).collect()
    }

    fn notes_of(&self, id: u64) -> Vec<Note> {
        let mut all: Vec<Note> = self.known.mine.as_ref().map(|m| self.numbers(id).into_iter().flat_map(|n| tl::notes(m, n)).collect()).unwrap_or_default();
        all.sort();
        all
    }

    fn remove_note(&mut self, ctx: &egui::Context, id: u64, n: Note) {
        let numbers = self.numbers(id);
        self.change_mine(ctx, move |m| numbers.iter().fold(m.clone(), |m, x| tl::remove_note(&m, *x, &n)));
    }

    fn event_name(&self, e: &Event) -> String {
        if e.kind == Kind::Fact {
            return self.known.facts().and_then(|f| f.fact(&e.name)).map_or(e.name.clone(), |f| f.name().into());
        }
        if e.name.is_empty() { t("no-name").into() } else { e.name.clone() }
    }

    /// Works the timeline out again when the rows of the log are new.
    fn prepare(&mut self, ctx: &egui::Context, id: u64) {
        if self.board.as_ref().is_none_or(|b| b.app != id) {
            self.board = Some(Board::new(id));
        }
        let b = self.board.as_mut().unwrap();
        if b.busy || b.made == Some(self.work.made) || self.work.made == 0 {
            return;
        }
        let made = self.work.made;
        b.busy = true;
        let (lines, env, rule) = (self.known.lines.clone(), self.env.clone(), self.base.app(id).cloned());
        let before = self.before.get(&id).cloned().unwrap_or_default();
        let go = move || tl::build(&lines, id, &before, &env, rule.as_ref(), now());
        if self.known.lines.len() <= MANY {
            self.take_timeline(made, go());
        } else {
            self.aside(ctx, move || Some(News::Timeline(made, Box::new(go()))));
        }
    }

    pub fn take_timeline(&mut self, made: u64, d: Timeline) {
        let notes = self.notes_of(d.app);
        let Some(b) = self.board.as_mut().filter(|b| b.app == d.app) else { return };
        let end = d.last.max(now());
        
        let first = notes.first().map_or(i64::MAX, |n| n.0).min(if d.first > 0 { d.first } else { end - 3600 });
        if b.data.is_none() {
            b.view = View::whole(first, end);
        } else {
            b.view.grow(first, end);
        }
        (b.busy, b.made, b.per, b.data) = (false, Some(made), 0.0, Some(Arc::new(d)));
        if let Some(Chosen::Mark(..)) = &b.chosen {
            let c = b.chosen.take();
            b.choose(c);
        }
        match self.start.page.as_str() {
            "timeline-save" if b.view.is_whole() => b.view.zoom(4.0, 0.9),
            "timeline-mark" if b.chosen.is_none() && !b.busy => {
                b.view.zoom(5.0, 0.77);
                let per = 620.0 / b.view.span();
                let marks = gather(&b.data.as_ref().unwrap().events, per);
                let v = b.view;
                if let Some(m) = marks.iter().filter(|m| m.kind == Kind::Others && m.a as f64 > v.from).max_by_key(|m| m.list.len()) {
                    let c = Chosen::Mark(m.kind, m.a, m.last);
                    b.choose(Some(c));
                }
            }
            "timeline-hour" if b.view.is_whole() => b.view.set(now() as f64 - 3600.0, now() as f64),
            _ => {}
        }
    }

    pub fn timeline_page(&mut self, ui: &mut Ui, id: u64) {
        let ctx = ui.ctx().clone();
        if self.known.rules.is_none() {
            return soft(ui, t("state-asking"));
        }
        let mut all: Vec<(u64, String)> = self.base.apps().iter().map(|a| (rules::id(a), rules::name(a).to_string())).collect();
        all.extend(self.others.iter().cloned());
        // from the log: a number that the app had before
        if let Some(now) = self.before.iter().find(|b| b.1.contains(&id)).map(|b| *b.0) {
            self.page = Page::Timeline(now);
            return ctx.request_repaint();
        }
        if !all.iter().any(|a| a.0 == id) {
            ui.label(bold(t("timeline"), BIG));
            if all.is_empty() {
                return say(ui, if self.still_reading() { t("state-asking") } else { t("timeline-no-app") });
            }
            // the one that was looked at last, else the one that asked last
            let last = self.board.as_ref().map(|b| b.app).or(self.rows.first().map(|r| r.app)).filter(|x| all.iter().any(|a| a.0 == *x));
            self.page = Page::Timeline(last.unwrap_or(all[0].0));
            ctx.request_repaint();
            return;
        }
        self.prepare(&ctx, id);
        let (mut other, mut save) = (None, false);
        let can = self.board.as_ref().is_some_and(|b| b.data.is_some() && !b.saving);
        row(ui, |ui| {
            save = ui.add_enabled_ui(can, |ui| main_button(ui, t("report-save"))).inner;
            let list: Vec<(u64, &str, &str)> = all.iter().map(|(a, n)| (*a, n.as_str(), "")).collect();
            other = menu(ui, &list, Some(id));
        }, |ui| {
            ui.label(bold(t("timeline"), BIG));
        });
        if let Some(x) = other {
            return self.go(Page::Timeline(x));
        }
        if save || self.start.page == "timeline-save" && self.board.as_ref().is_some_and(|b| b.fresh) {
            let b = self.board.as_mut().unwrap();
            b.want = Some(Want { part: !b.view.is_whole(), short: true });
        }
        say(ui, t("timeline-text"));
        ui.add_space(12.0);
        self.report_line(ui);
        self.save_dialog(&ctx, id);
        let Some(b) = self.board.as_ref() else { return };
        let Some(data) = b.data.clone() else { return soft(ui, t("state-asking")) };
        self.tools(ui);
        ui.add_space(8.0);
        let notes = self.notes_of(id);
        self.picture(ui, &data, &notes);
        ui.add_space(6.0);
        soft(ui, t("timeline-hint"));
        ui.add_space(4.0);
        legend(ui);
        if data.events.is_empty() {
            ui.add_space(8.0);
            say(ui, if self.still_reading() { t("state-asking") } else { t("timeline-nothing") });
        }
        ui.add_space(16.0);
        self.notes_panel(ui, id, &notes);
        self.cannot_panel(ui, &data);
    }

    fn tools(&mut self, ui: &mut Ui) {
        let Some(b) = self.board.as_mut() else { return };
        let end = b.view.full.1;
        ui.horizontal_wrapped(|ui| {
            if named(ui, "−", t("zoom-out")) {
                b.view.zoom(0.5, 0.5);
            }
            if named(ui, "+", t("zoom-in")) {
                b.view.zoom(2.0, 0.5);
            }
            if button(ui, t("whole-time")) {
                b.view.set(b.view.full.0, end);
            }
            let n = now();
            if button(ui, t("today")) {
                b.view.set(tl::midnight(n) as f64, n as f64 + 1.0);
            }
            if button(ui, t("last-hour")) {
                b.view.set(n as f64 - 3600.0, n as f64 + 1.0);
            }
            ui.add_space(8.0);
            ui.label(theme::small(stretch(b.view.from.ceil() as i64, b.view.to.floor() as i64), look(ui.ctx()).soft));
        });
    }

    fn picture(&mut self, ui: &mut Ui, data: &Arc<Timeline>, notes: &[Note]) {
        let l = look(ui.ctx());
        let wide = ui.available_width() >= NARROW;
        let (high, above) = if wide { (ROW, 0.0) } else { (ROW + 20.0, 20.0) };
        let size = TOP + GROUPS.iter().map(|g| 30.0 + g.1.len() as f32 * high + 6.0).sum::<f32>() + 14.0;
        let (all, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size + 24.0), Sense::hover());
        ui.painter().rect(all, 8.0, l.panel, Stroke::new(1.0, l.line), egui::StrokeKind::Inside);
        let inner = all.shrink(12.0);
        let plot = Rect::from_min_max(inner.min + Vec2::new(if wide { SIDE } else { 0.0 }, 0.0), inner.max);
        // only what can be seen of it can be clicked
        let seen = plot.intersect(ui.clip_rect());
        let resp = ui.interact(seen, ui.id().with("timeline"), Sense::click_and_drag());
        crate::rtl::picture(ui.ctx(), Rect::from_x_y_ranges(plot.x_range(), seen.y_range()), resp.dragged());

        let b = self.board.as_mut().unwrap();
        if std::mem::take(&mut b.fresh) {
            resp.request_focus();
        }
        b.hands(ui, &resp, plot);
        let (from, span) = (b.view.from, b.view.span());
        let per = plot.width() as f64 / span;
        if (per - b.per).abs() > per * 1e-6 {
            (b.per, b.marks) = (per, gather(&data.events, per));
        }
        let x = |t: f64| plot.left() + ((t - from) * per).clamp(-9e3, 9e3) as f32;
        let p = ui.painter_at(seen.expand2(Vec2::new(0.0, 0.0)));
        let y = |v: f32| inner.top() + v;
        let bottom = inner.bottom() - 12.0;

        // the times
        let (every, ticks) = tl::ticks(&b.view, 74.0 / per);
        for (time, day) in ticks {
            let cx = x(time as f64);
            p.vline(cx, y(TIMES + 9.0)..=bottom, Stroke::new(1.0, l.line));
            let text = if day { month(time) } else { clock(time, every < 60) };
            let g = one_line(ui, &text, theme::SMALL, day, if day { l.text } else { l.soft }, f32::INFINITY);
            p.galley(egui::pos2((cx - g.size().x / 2.0).clamp(plot.left(), plot.right() - g.size().x), y(TIMES) - g.size().y / 2.0), g, l.text);
        }

        // the rows, with their names at the side
        let mut rows: Vec<(Kind, f32)> = vec![];
        let mut at = TOP;
        for (name, kinds) in GROUPS {
            let head = Rect::from_min_size(egui::pos2(inner.left(), y(at)), Vec2::new(inner.width(), 24.0));
            ui.painter().rect_filled(head, 4.0, l.raised);
            let g = one_line(ui, t(name), theme::SMALL, true, l.text, inner.width() - 16.0);
            ui.painter().galley(egui::pos2(head.left() + 8.0, head.center().y - g.size().y / 2.0), g, l.text);
            at += 30.0;
            for k in kinds {
                let g = one_line(ui, kind_name(*k), theme::SMALL, false, if wide { l.text } else { l.soft }, if wide { SIDE - 16.0 } else { inner.width() });
                let cy = if wide { y(at) + ROW / 2.0 } else { y(at) + 11.0 };
                ui.painter().galley(egui::pos2(inner.left() + if wide { 8.0 } else { 0.0 }, cy - g.size().y / 2.0), g, l.text);
                rows.push((*k, y(at) + above + ROW / 2.0));
                at += high;
                ui.painter().hline(inner.x_range(), y(at) - 0.5, Stroke::new(1.0, l.line));
            }
            at += 6.0;
        }
        if wide {
            for (v, text) in [(0.0, t("timeline-rules")), (30.0, t("notes"))] {
                let g = one_line(ui, text, theme::SMALL, true, l.text, SIDE - 16.0);
                ui.painter().galley(egui::pos2(inner.left() + 8.0, y(v) + BAND / 2.0 - g.size().y / 2.0), g, l.text);
            }
        }

        // how Siyaji was set, as far as the entries show it, and the stretches where the log has only what was refused
        let edges = |s: &Span| (x(s.a as f64).max(plot.left()), x(s.b as f64).max(x(s.a as f64) + 3.0).min(plot.right()));
        for s in &data.files {
            let (a, e) = edges(s);
            if e <= a {
                continue;
            }
            let (sign_, word) = if s.set == Set::Monitor { (Sign::Monitoring, t("timeline-monitor")) } else { (Sign::Protecting, t("timeline-closed")) };
            let (ink, fill) = l.state(sign_);
            let r = Rect::from_x_y_ranges(a..=e, y(0.0)..=y(BAND));
            p.rect_filled(r, 3.0, fill);
            if e - a > 60.0 {
                p.extend(theme::sign_shapes(sign_, egui::pos2(a + 6.0, r.center().y - 7.0), 14.0, ink));
                let g = one_line(ui, word, theme::SMALL, true, ink, e - a - 34.0);
                p.galley(egui::pos2(a + 26.0, r.center().y - g.size().y / 2.0), g, ink);
            }
        }
        for (k, cy) in &rows {
            let list = if Kind::FILES.contains(k) { &data.files } else if *k == Kind::Net { &data.net } else { continue };
            for s in list.iter().filter(|s| s.set == Set::Closed) {
                let (a, e) = edges(s);
                if e - a > 1.0 {
                    hatch(&p, Rect::from_x_y_ranges(a..=e, cy - ROW / 2.0 + 2.0..=cy + ROW / 2.0 - 2.0), l.line);
                }
            }
        }

        for t in notes.iter().map(|n| n.0).chain(data.runs.iter().map(|r| r.0)) {
            p.vline(x(t as f64), y(NOTES + 8.0)..=bottom, Stroke::new(1.0, l.control_line.gamma_multiply(0.6)));
        }

        // the entries
        let mut hits: Vec<(Rect, Hit)> = vec![];
        for m in &b.marks {
            let cx = x(m.a as f64);
            let end = x(m.end as f64);
            if cx > plot.right() + 8.0 || end.max(cx + 60.0) < plot.left() {
                continue;
            }
            let Some(cy) = rows.iter().find(|r| r.0 == m.kind).map(|r| r.1) else { continue };
            if end - cx > 8.0 {
                p.rect_filled(Rect::from_x_y_ranges(cx..=end, cy + 9.5..=cy + 11.5), 0.0, l.accent.gamma_multiply(0.45));
            }
            let r = draw_mark(ui, &p, m, egui::pos2(cx, cy), plot.right());
            if b.chosen == Some(Chosen::Mark(m.kind, m.a, m.last)) {
                p.rect_stroke(r.expand(3.0), 7.0, Stroke::new(2.0, l.text), egui::StrokeKind::Middle);
                if b.reveal > 0 {
                    b.reveal -= 1;
                    ui.scroll_to_rect(r.expand2(Vec2::new(0.0, 24.0)), None);
                    ui.ctx().request_repaint();
                }
            }
            hits.push((r.expand2(Vec2::new(5.0, 7.0)), Hit::Mark(m.kind, m.a, m.last)));
        }

        // the notes, and runs in the sandbox
        let mut flags: Vec<(i64, i64, String, usize, Option<Note>)> = vec![];
        let mut on_top: Vec<(i64, String, Option<Note>)> = notes.iter().map(|n| (n.0, n.1.clone(), Some(n.clone()))).chain(data.runs.iter().map(|r| (r.0, if r.1 { t("run-started") } else { t("run-ended") }.to_string(), None))).collect();
        on_top.sort_by_key(|n| n.0);
        for (time, text, note) in on_top {
            match flags.last_mut().filter(|f| x(time as f64) - x(f.0 as f64) < 30.0) {
                Some(f) => (f.1, f.3) = (time, f.3 + 1),
                None => flags.push((time, time, text, 1, note)),
            }
        }
        for (i, (a, last, text, n, note)) in flags.iter().enumerate() {
            let cx = x(*a as f64);
            let next = flags.get(i + 1).map_or(plot.right(), |f| x(f.0 as f64) - 6.0).min(plot.right());
            if cx > plot.right() || next < plot.left() {
                continue;
            }
            let word = if *n > 1 { few(*n) } else { String::new() };
            let g = one_line(ui, &word, theme::SMALL, true, l.text, 60.0);
            let r = Rect::from_min_size(egui::pos2(cx - 1.0, y(NOTES) - 10.0), Vec2::new(if *n > 1 { g.size().x + 12.0 } else { 14.0 }, 20.0));
            if *n > 1 {
                p.rect(r, 3.0, l.panel, Stroke::new(1.5, l.text), egui::StrokeKind::Inside);
                p.galley(r.center() - g.size() / 2.0, g, l.text);
            } else {
                // a flag on its pole
                p.vline(cx, r.top()..=y(NOTES + 8.0), Stroke::new(1.5, l.text));
                p.add(egui::Shape::convex_polygon(vec![egui::pos2(cx, r.top() + 1.0), egui::pos2(cx + 11.0, r.top() + 6.0), egui::pos2(cx, r.top() + 11.0)], l.text, Stroke::NONE));
                let g = one_line(ui, text, theme::SMALL, false, l.text, next - r.right() - 4.0);
                let room = next - r.right() > 40.0;
                if room {
                    p.galley(egui::pos2(r.right() + 2.0, y(NOTES) - g.size().y / 2.0), g, l.text);
                }
            }
            if note.is_some() && b.chosen == note.clone().map(Chosen::Note) {
                p.rect_stroke(r.expand(3.0), 4.0, Stroke::new(2.0, l.text), egui::StrokeKind::Middle);
            }
            if *n > 1 {
                hits.push((r.expand(5.0), Hit::Many(*a, *last)));
            } else if let Some(n) = note {
                hits.push((Rect::from_min_max(r.min - Vec2::splat(4.0), egui::pos2(next.max(r.right()), r.bottom() + 4.0)), Hit::Note(n.clone())));
            }
        }

        // where this is in the whole time
        let (full, track) = (b.view.full, Rect::from_x_y_ranges(plot.x_range(), inner.bottom() - 6.0..=inner.bottom()));
        let part = |t: f64| track.left() + ((t - full.0) / (full.1 - full.0)) as f32 * track.width();
        p.rect_filled(track, 3.0, l.line);
        let (a, e) = (part(b.view.from), part(b.view.to));
        p.rect_filled(Rect::from_x_y_ranges(a..=e.max(a + 8.0), track.y_range()), 3.0, l.control_line);
        if resp.has_focus() {
            ui.painter().rect_stroke(all, 8.0, Stroke::new(2.0, l.focus), egui::StrokeKind::Inside);
        }

        // mouse and keys
        let under = resp.hover_pos().or(resp.interact_pointer_pos()).and_then(|m| {
            hits.iter().filter(|h| h.0.contains(m)).min_by(|a, b| (a.0.center().x - m.x).abs().total_cmp(&(b.0.center().x - m.x).abs()))
        });
        if let Some((r, h)) = under.filter(|_| !resp.dragged()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            let (title, when, more) = match h {
                Hit::Mark(k, a, last) => {
                    let m = b.marks.iter().find(|m| (m.kind, m.a) == (*k, *a)).unwrap();
                    let title = if m.list.len() == 1 { None } else { Some(count("entries", m.list.len())) };
                    (title.unwrap_or_else(|| data.events[m.list[0] as usize].name.clone()), stretch(*a, m.end.max(*last)), if m.refused == 0 { kind_name(*k).to_string() } else if m.list.len() == 1 { format!("{}{}{}", kind_name(*k), t("comma"), t("refused")) } else { format!("{}{}{}", kind_name(*k), t("comma"), f("refused-n", &[("n", &m.refused.to_string())])) })
                }
                Hit::Note(n) => (n.1.clone(), moment(n.0), String::new()),
                Hit::Many(a, last) => (t("notes").into(), stretch(*a, *last), String::new()),
            };
            let title = match h {
                Hit::Mark(Kind::Fact, ..) => self.known.facts().and_then(|f| f.fact(&title)).map_or(title.clone(), |f| f.name().into()),
                _ if title.is_empty() => t("no-name").into(),
                _ => title,
            };
            let anchor = crate::rtl::beside(*r, plot);
            egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), resp.id.with("tip"), anchor).show(|ui| {
                ui.set_max_width(320.0);
                ui.label(bold(title, theme::BODY));
                ui.label(theme::small(when, l.soft));
                if !more.is_empty() {
                    ui.label(theme::small(more, l.soft));
                }
            });
        }
        let mut choose = None;
        if resp.clicked() && !resp.double_clicked() {
            match under.map(|u| &u.1) {
                Some(Hit::Mark(k, a, last)) => choose = Some(Some(Chosen::Mark(*k, *a, *last))),
                Some(Hit::Note(n)) => choose = Some(Some(Chosen::Note(n.clone()))),
                Some(Hit::Many(a, last)) => {
                    let s = (last - a) as f64 * 1.3;
                    b.view.set(*a as f64 - s * 0.1, *a as f64 + s);
                }
                None => {
                    choose = Some(None);
                    // an empty place is where the next note goes
                    if let Some(m) = resp.interact_pointer_pos() {
                        b.time = tl::write_time((from + (m.x - plot.left()) as f64 / per) as i64);
                    }
                }
            }
        }
        if resp.has_focus() {
            let order = |h: &(Rect, Hit)| (h.0.center().y as i64, h.0.left() as i64);
            let mut list: Vec<&(Rect, Hit)> = hits.iter().filter(|h| !matches!(h.1, Hit::Many(..)) && h.0.center().x >= plot.left() && h.0.left() <= plot.right()).collect();
            list.sort_by_key(|h| order(h));
            let step = ui.input(|i| if i.modifiers.command { 0 } else { i.key_pressed(Key::N) as i32 - i.key_pressed(Key::P) as i32 });
            if step != 0 && !list.is_empty() {
                let of = |h: &Hit| match h {
                    Hit::Mark(k, a, last) => Chosen::Mark(*k, *a, *last),
                    Hit::Note(n) => Chosen::Note(n.clone()),
                    Hit::Many(..) => unreachable!(),
                };
                let at = list.iter().position(|h| b.chosen == Some(of(&h.1)));
                let i = at.map_or(if step > 0 { 0 } else { list.len() - 1 }, |i| (i as i32 + step).rem_euclid(list.len() as i32) as usize);
                choose = Some(Some(of(&list[i].1)));
            }
        }
        if let Some(c) = choose {
            b.choose(c);
            ui.ctx().request_repaint();
        }
        let words = self.chosen_words();
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, format!("{}. {words} {}", t("timeline"), t("timeline-hint"))));
    }

    /// The chosen mark in words, for a screen reader.
    fn chosen_words(&self) -> String {
        let Some(b) = &self.board else { return String::new() };
        match &b.chosen {
            Some(Chosen::Mark(k, a, last)) => {
                let list: Vec<String> = b.found.iter().take(5).map(|(e, n, _)| format!("{}{}{}", self.event_name(e), t("comma"), times(*n)) + &if e.refused { format!("{}{}", t("comma"), t("refused")) } else { String::new() }).collect();
                format!("{}. {}. {}.", kind_name(*k), stretch(*a, *last), list.join(". "))
            }
            Some(Chosen::Note(n)) => format!("{}. {}.", moment(n.0), n.1),
            None => String::new(),
        }
    }

    /// Below the page: what the chosen mark holds.
    pub fn timeline_bar(&mut self, ui: &mut Ui) {
        let Some(b) = self.board.as_ref() else { return };
        let (Some(chosen), Some(data)) = (b.chosen.clone(), b.data.clone()) else { return };
        let (app, found, closest) = (b.app, b.found.clone(), b.view.is_closest());
        let l = look(ui.ctx());
        let (mut close, mut closer, mut open, mut remove) = (ui.input(|i| i.key_pressed(Key::Escape)), false, None, None);
        let bar = Panel::bottom("chosen").frame(Frame::new().fill(l.panel).inner_margin(Margin::symmetric(24, 12))).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(860.0));
            match &chosen {
                Chosen::Note(n) => row(ui, |ui| {
                    close |= button(ui, t("close"));
                    if button(ui, t("remove")) {
                        remove = Some(n.clone());
                    }
                }, |ui| {
                    ui.label(bold(&n.1, theme::BODY));
                    soft(ui, moment(n.0));
                }),
                Chosen::Mark(k, a, last) => {
                    let all: u64 = found.iter().map(|x| x.1).sum();
                    let refused = found.iter().filter(|x| x.0.refused).map(|x| x.1).sum::<u64>();
                    let end = found.iter().map(|x| x.2).max().unwrap_or(*last);
                    row(ui, |ui| {
                        close |= button(ui, t("close"));
                        if last > a && !closest {
                            closer = button(ui, t("zoom-here"));
                        }
                    }, |ui| {
                        ui.label(bold(kind_name(*k), theme::BODY));
                        let mut s = format!("{}. {}.", stretch(*a, end), f("requests", &[("n", &all.to_string())]));
                        if refused > 0 {
                            s += &format!(" {}.", f("refused-n", &[("n", &refused.to_string())]));
                        }
                        soft(ui, s);
                    });
                    line(ui);
                    let high = (found.len() as f32 * 48.0).min((ui.ctx().content_rect().height() * 0.24).clamp(96.0, 192.0));
                    egui::ScrollArea::vertical().id_salt(("found", *k as u8, *a)).max_height(high).min_scrolled_height(high).auto_shrink([false, true]).show_rows(ui, 44.0, found.len(), |ui, rows| {
                        for i in rows {
                            let (e, n, _) = &found[i];
                            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
                            ui.push_id(i, |ui| row_in(ui, r, |ui| {
                                if link(ui, t("show-in-log")) {
                                    open = Some(e.n);
                                }
                            }, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if e.refused {
                                        sign(ui, Sign::Refused, 14.0, l.state(Sign::Refused).0);
                                    }
                                    let did = match e.did {
                                        "change" => Some(t("wanted-change")),
                                        "move" => Some(t("wanted-move")),
                                        _ => None,
                                    };
                                    let mut more = format!("{}{}{}", moment(e.a), t("comma"), times(*n));
                                    for w in did.into_iter().chain(e.refused.then(|| t("refused"))) {
                                        more += &format!("{}{w}", t("comma"));
                                    }
                                    ui.label(theme::small(more, l.soft));
                                });
                                ui.horizontal(|ui| {
                                    ui.add(egui::Label::new(self.event_name(e)).truncate());
                                    if !e.path.is_empty() && ui.available_width() > 80.0 {
                                        path(ui, &e.path);
                                    }
                                });
                            }));
                        }
                    });
                }
            }
        });
        let _ = data;
        let b = self.board.as_mut().unwrap();
        // the window library draws a bar as high as the last one was: after a change the same picture is made again at once
        let high = bar.response.rect.height();
        if (high - b.bar).abs() > 0.5 {
            b.bar = high;
            ui.ctx().request_discard("the bar has another height");
            ui.ctx().request_repaint();
        }
        if let (true, Chosen::Mark(_, a, last)) = (closer, &chosen) {
            let s = ((last - a) as f64 * 1.25).max(tl::CLOSEST);
            let mid = (a + last) as f64 / 2.0;
            b.view.set(mid - s / 2.0, mid + s / 2.0);
            close = true;
        }
        if close || remove.is_some() {
            b.choose(None);
        }
        if let Some(n) = remove {
            self.remove_note(&ui.ctx().clone(), app, n);
        }
        if let Some(n) = open {
            if let Some(r) = self.known.lines.get(n).and_then(|l| row_of(&self.rows, l, &self.env)).map(|r| r.n) {
                self.show_line(r);
                self.from_timeline = Some(app);
            }
        }
    }

    fn notes_panel(&mut self, ui: &mut Ui, id: u64, notes: &[Note]) {
        let Some(mine) = self.known.mine.clone() else { return };
        let b = self.board.as_mut().unwrap();
        let room = tl::has_room(&mine);
        let (mut add, mut remove) = (None, None);
        panel(ui, |ui| {
            ui.label(bold(t("notes"), HEADING));
            say(ui, t("notes-text"));
            ui.add_space(4.0);
            if room {
                let mut enter = false;
                ui.horizontal_wrapped(|ui| {
                    let width = (ui.available_width() - 330.0).clamp(220.0, 480.0);
                    let r = field(ui, &mut b.note, t("note-hint"), width);
                    enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    field(ui, &mut b.time, t("note-time"), 180.0);
                    enter |= button(ui, t("note-add"));
                });
                if enter && !b.note.trim().is_empty() {
                    let n = now();
                    match if b.time.trim().is_empty() { Some(n) } else { tl::read_time(&b.time, n) } {
                        Some(time) => add = Some((time, std::mem::take(&mut b.note))),
                        None => b.error = Some(t("note-bad-time").into()),
                    }
                }
            } else {
                soft(ui, t("note-no-room"));
            }
            if let Some(e) = &b.error {
                ui.horizontal(|ui| {
                    sign(ui, Sign::NotProtected, 16.0, look(ui.ctx()).state(Sign::NotProtected).0);
                    say(ui, e.as_str());
                });
            }
            for n in notes.iter().rev() {
                line(ui);
                ui.push_id(n, |ui| row(ui, |ui| {
                    if button(ui, t("remove")) {
                        remove = Some(n.clone());
                    }
                }, |ui| {
                    ui.label(&n.1);
                    soft(ui, moment(n.0));
                }));
            }
        });
        ui.add_space(16.0);
        if let Some((time, text)) = add {
            (b.error, b.time) = (None, String::new());
            // a note from before the first entry, or a little ahead of the clock
            if (time as f64) < b.view.full.0 || time as f64 > b.view.full.1 {
                b.made = None;
            }
            self.change_mine(&ui.ctx().clone(), move |m| tl::add_note(m, id, time, &text));
        }
        if let Some(n) = remove {
            self.remove_note(&ui.ctx().clone(), id, n);
        }
    }

    /// Where the report is, or why there is none.
    fn report_line(&mut self, ui: &mut Ui) {
        let Some(b) = self.board.as_ref() else { return };
        let (mut open, mut folder) = (None, None);
        match &b.report {
            _ if b.saving => drop(ui.horizontal(|ui| {
                ui.spinner();
                soft(ui, t("report-making"));
            })),
            Some(Ok(p)) => drop(ui.horizontal_wrapped(|ui| {
                sign(ui, Sign::Allowed, 16.0, look(ui.ctx()).state(Sign::Allowed).0);
                ui.label(t("report-saved"));
                if link(ui, t("report-open")) {
                    open = Some(p.display().to_string());
                }
                ui.add_space(8.0);
                if link(ui, t("show-in-folder")) {
                    folder = Some(p.clone());
                }
                ui.end_row();
                path(ui, &p.display().to_string());
            })),
            Some(Err(e)) => drop(ui.horizontal_wrapped(|ui| {
                sign(ui, Sign::NotProtected, 16.0, look(ui.ctx()).state(Sign::NotProtected).0);
                ui.label(f("saved-error", &[("error", e)]));
            })),
            None => return,
        }
        ui.add_space(8.0);
        if let Some(p) = open {
            win::open(&p);
        }
        if let Some(p) = folder {
            win::show_in_folder(&p);
        }
    }

    /// The one question before a report is saved: which time, and which names.
    fn save_dialog(&mut self, ctx: &egui::Context, id: u64) {
        let Some(b) = self.board.as_mut() else { return };
        let Some(mut want) = b.want.take() else { return };
        let (view, whole) = ((b.view.from.ceil() as i64, b.view.to.floor() as i64), b.view.is_whole());
        let all = (b.view.full.0.ceil() as i64, b.view.full.1.floor() as i64);
        let (mut keep, mut go) = (true, None);
        let m = egui::Modal::new("report".into()).frame(sheet(ctx)).show(ctx, |ui| {
            let size = ctx.content_rect().size();
            ui.set_width(660.0_f32.min(size.x - 80.0));
            egui::ScrollArea::vertical().max_height(size.y - 120.0).min_scrolled_height(size.y - 120.0).show(ui, |ui| {
                ui.label(bold(t("report-save"), BIG));
                say(ui, t("report-text"));
                ui.add_space(12.0);
                if !whole {
                    ui.label(bold(t("report-time"), HEADING));
                    ui.add_space(4.0);
                    if let Some(x) = choices(ui, &[(false, t("whole-time"), stretch(all.0, all.1)), (true, t("report-part"), stretch(view.0, view.1))], want.part) {
                        want.part = x;
                    }
                    ui.add_space(12.0);
                }
                ui.label(bold(t("report-question"), HEADING));
                say(ui, t("report-question-text"));
                ui.add_space(4.0);
                if let Some(x) = choices(ui, &[(true, t("report-short"), t("report-short-text").into()), (false, t("report-full"), t("report-full-text").into())], want.short) {
                    want.short = x;
                }
                ui.add_space(12.0);
                soft(ui, t("report-where"));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if main_button(ui, t("report-go")) {
                        go = Some(false);
                    }
                    if button(ui, t("report-place")) {
                        go = Some(true);
                    }
                    keep = !button(ui, t("cancel"));
                });
            });
        });
        if let Some(choose) = go {
            let part = (want.part && !whole).then_some(view);
            return self.save_report(ctx, id, want.short, part, choose);
        }
        if keep && !m.should_close() {
            self.board.as_mut().unwrap().want = Some(want);
        }
    }

    /// `part`: only between these times.
    pub fn report_source(&self, id: u64, short: bool, part: Option<(i64, i64)>) -> Option<crate::report::Source> {
        let mut data = self.board.as_ref()?.data.clone()?;
        let mut notes = self.notes_of(id);
        if let Some((from, to)) = part {
            data = Arc::new(data.part(from, to));
            notes.retain(|n| (from..=to).contains(&n.0));
        }
        Some(crate::report::Source {
            notes,
            facts: self.known.facts().map(|f| data.events.iter().filter(|e| e.kind == Kind::Fact).filter_map(|e| Some((e.name.clone(), f.fact(&e.name)?.name().to_string()))).collect()).unwrap_or_default(),
            cut: self.known.cut.then_some(self.known.lines.len()),
            data, name: self.name_of(id), env: self.env.clone(), short, part: part.is_some(), now: now(),
        })
    }

    /// Into the user's Downloads, or where they `choose`; then it opens in the browser.
    fn save_report(&mut self, ctx: &egui::Context, id: u64, short: bool, part: Option<(i64, i64)>, choose: bool) {
        let Some(source) = self.report_source(id, short, part) else { return };
        if let Some(b) = self.board.as_mut() {
            (b.saving, b.report) = (true, None);
        }
        let rtl = crate::text::rtl();
        let (tell, c) = (self.tell.clone(), ctx.clone());
        std::thread::spawn(move || {
            // the texts of this thread, also where the language was chosen only for a picture
            crate::text::set_language_here(if rtl { "ar" } else { "en" });
            let name = format!("siyaji-{}-{}", crate::report::file_name(&source.name), Local::now().format("%Y-%m-%d"));
            let write = || -> Result<PathBuf, String> {
                // an empty reason: the user closed the file dialog
                let chosen = if choose { Some(win::choose_save(t("report-save"), &format!("{name}.html")).ok_or(String::new())?) } else { None };
                let page = crate::report::make(&source);
                match chosen {
                    Some(p) => std::fs::write(&p, page).map(|_| p).map_err(|e| e.to_string()),
                    None => {
                        let folder = win::personal_folders().into_iter().find(|f| f.0 == "downloads").ok_or("Windows doesn't say where Downloads is")?.1;
                        crate::report::write_new(std::path::Path::new(&folder), &name, &page)
                    }
                }
            };
            let r = write();
            if let Ok(p) = &r {
                win::open(&p.display().to_string());
            }
            let _ = tell.send(News::Report(r));
            c.request_repaint();
        });
    }

    pub fn report_saved(&mut self, r: Result<PathBuf, String>) {
        if let Some(b) = &mut self.board {
            b.saving = false;
            // an empty reason: the user closed the file dialog
            b.report = Some(r).filter(|r| !matches!(r, Err(e) if e.is_empty()));
        }
    }

    fn cannot_panel(&mut self, ui: &mut Ui, d: &Timeline) {
        panel(ui, |ui| {
            ui.label(bold(t("cannot"), HEADING));
            for s in cannot(d, self.known.cut.then_some(self.known.lines.len())) {
                ui.add_space(4.0);
                say(ui, s);
            }
        });
    }
}

/// What the picture can't show. The report says the same.
pub fn cannot(d: &Timeline, cut: Option<usize>) -> Vec<String> {
    let mut out: Vec<String> = ["cannot-sent", "cannot-read", "cannot-allowed", "cannot-net", "cannot-facts", "cannot-rules"].map(|x| t(x).to_string()).into();
    if d.again {
        out.push(t("cannot-again").into());
    }
    if d.rest > 0 {
        out.push(f("cannot-rest", &[("n", &d.rest.to_string()), ("all", &d.asked.to_string())]));
    }
    if d.pieces > 0 {
        out.push(f("cannot-pieces", &[("n", &d.pieces.to_string())]));
    }
    if let Some(n) = cut {
        out.push(f("cannot-cut", &[("n", &n.to_string())]));
    }
    out
}

impl Board {
    /// Wheel, pinch, drag and keys.
    fn hands(&mut self, ui: &Ui, resp: &Response, plot: Rect) {
        let at = |p: Pos2| (((p.x - plot.left()) / plot.width()) as f64).clamp(0.0, 1.0);
        let touch = ui.input(|i| i.multi_touch()).filter(|t| plot.contains(t.center_pos));
        if let Some(t) = touch {
            self.view.zoom(t.zoom_delta as f64, at(t.center_pos));
            self.view.shift(-(t.translation_delta.x / plot.width()) as f64);
        } else if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            self.view.shift(-(resp.drag_delta().x / plot.width()) as f64);
        } else if resp.hovered() {
            let (wheel, pinch, shift) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta(), i.modifiers.shift));
            let here = resp.hover_pos().map_or(0.5, at);
            let side = if wheel.x.abs() > wheel.y.abs() { wheel.x } else if shift { wheel.y } else { 0.0 };
            let mut used = true;
            if pinch != 1.0 {
                self.view.zoom(pinch as f64, here);
            } else if side != 0.0 {
                self.view.shift(-(side / plot.width()) as f64);
            } else if wheel.y != 0.0 && resp.has_focus() && !(wheel.y < 0.0 && self.view.is_whole()) {
                // without the keyboard on it, and where there is nothing more to zoom out, the wheel moves the page
                self.view.zoom((wheel.y as f64 * 0.006).exp(), here);
            } else {
                used = false;
            }
            if used {
                ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
            }
        }
        if resp.clicked() || resp.drag_started() {
            resp.request_focus();
        }
        if resp.double_clicked() {
            self.view.zoom(2.5, resp.interact_pointer_pos().map_or(0.5, at));
        }
        if !resp.has_focus() {
            return;
        }
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, EventFilter { horizontal_arrows: true, escape: self.chosen.is_some(), ..Default::default() }));
        ui.input(|i| {
            if i.modifiers.command || i.modifiers.alt {
                return;
            }
            let down = |k: &[Key]| k.iter().any(|k| i.key_pressed(*k));
            if down(&[Key::ArrowLeft]) {
                self.view.shift(-0.2);
            }
            if down(&[Key::ArrowRight]) {
                self.view.shift(0.2);
            }
            if down(&[Key::Plus, Key::Equals]) {
                self.view.zoom(2.0, 0.5);
            }
            if down(&[Key::Minus]) {
                self.view.zoom(0.5, 0.5);
            }
            if down(&[Key::Num0, Key::Home]) {
                self.view.set(self.view.full.0, self.view.full.1);
            }
        });
    }
}

/// A button with a sign for a word.
fn named(ui: &mut Ui, sign: &str, name: &str) -> bool {
    let r = ui.add(egui::Button::new(bold(sign, HEADING)).min_size(Vec2::splat(36.0)));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect.expand(3.0), 6.0, Stroke::new(2.0, look(ui.ctx()).focus), egui::StrokeKind::Middle);
    }
    r.on_hover_text(name).clicked()
}

fn hatch(p: &egui::Painter, r: Rect, c: Color32) {
    let seen = r.intersect(p.clip_rect());
    if !seen.is_positive() {
        return;
    }
    let p = p.with_clip_rect(seen);
    let mut x = ((seen.left() - r.height()) / 7.0).floor() * 7.0;
    while x < seen.right() {
        p.line_segment([egui::pos2(x, r.bottom()), egui::pos2(x + r.height(), r.top())], Stroke::new(1.0, c));
        x += 7.0;
    }
}

/// Refused: an empty ring with a bar, as the sign everywhere, so that it differs without its colour too.
fn refused(p: &egui::Painter, c: Pos2, r: f32, ink: Color32, fill: Color32) {
    p.circle(c, r, fill, Stroke::new(2.0, ink));
    p.line_segment([c - Vec2::new(r * 0.55, 0.0), c + Vec2::new(r * 0.55, 0.0)], Stroke::new(2.0, ink));
}

/// Where the mark is.
fn draw_mark(ui: &Ui, p: &egui::Painter, m: &Mark, c: Pos2, right: f32) -> Rect {
    let l = look(ui.ctx());
    let ink = l.state(Sign::Refused).0;
    let n = m.list.len();
    if n == 1 {
        if m.refused > 0 {
            refused(p, c, 6.5, ink, l.panel);
        } else {
            p.circle(c, 6.5, l.accent, Stroke::new(1.5, l.panel));
        }
        return Rect::from_center_size(c, Vec2::splat(15.0));
    }
    let none = m.refused == n;
    let g = one_line(ui, &few(n), theme::SMALL, true, if none { ink } else { l.on_accent }, 90.0);
    let before = if none { 14.0 } else { 0.0 };
    let size = Vec2::new((g.size().x + 12.0).max(22.0) + before, 20.0);
    // the last ones stay whole
    let left = (c.x - 7.0).min((right - size.x - 7.0).max(c.x - size.x));
    let r = Rect::from_min_size(egui::pos2(left, c.y - 10.0), size);
    p.rect(r, 10.0, if none { l.panel } else { l.accent }, Stroke::new(if none { 2.0 } else { 1.5 }, if none { ink } else { l.panel }), egui::StrokeKind::Inside);
    p.galley(egui::pos2(r.left() + before + (size.x - before - g.size().x) / 2.0, c.y - g.size().y / 2.0), g, l.on_accent);
    if none {
        refused(p, egui::pos2(r.left() + 10.0, c.y), 4.5, ink, l.panel);
    } else if m.refused > 0 {
        refused(p, egui::pos2(r.right(), r.top() + 3.0), 4.5, ink, l.panel);
        return Rect::from_min_max(r.min, r.max + Vec2::new(5.0, 0.0));
    }
    r
}

/// What the signs of the picture mean.
fn legend(ui: &mut Ui) {
    let l = look(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        for (i, word) in ["legend-asked", "legend-refused", "legend-many", "legend-part"].into_iter().enumerate() {
            let wide = if i < 2 { 18.0 } else { 30.0 };
            let text = one_line(ui, t(word), theme::SMALL, false, l.text, ui.max_rect().width() - wide - 8.0);
            // sign and words stay together
            let (all, resp) = ui.allocate_exact_size(Vec2::new(wide + 8.0 + text.size().x, 24.0), Sense::hover());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, t(word)));
            let r = Rect::from_min_size(all.min, Vec2::new(wide, 24.0));
            let p = ui.painter();
            p.galley(egui::pos2(r.right() + 8.0, r.center().y - text.size().y / 2.0), text, l.text);
            match i {
                0 => drop(p.circle_filled(r.center(), 6.5, l.accent)),
                1 => refused(p, r.center(), 6.5, l.state(Sign::Refused).0, l.panel),
                2 => {
                    p.rect_filled(Rect::from_center_size(r.center(), Vec2::new(28.0, 20.0)), 10.0, l.accent);
                    let g = one_line(ui, "12", theme::SMALL, true, l.on_accent, 40.0);
                    p.galley(r.center() - g.size() / 2.0, g, l.on_accent);
                }
                _ => {
                    let r = Rect::from_center_size(r.center(), Vec2::new(28.0, 18.0));
                    p.rect_filled(r, 3.0, l.panel);
                    hatch(p, r, l.control_line);
                }
            }
            ui.add_space(10.0);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event as E, Modifiers, MouseWheelUnit, PointerButton, RawInput, TouchPhase};

    /// The window on the made-up day, without a screen.
    struct Try {
        ctx: egui::Context,
        app: App,
        time: f64,
    }

    impl Try {
        fn new(language: &str) -> Try {
            crate::text::set_language_here(language);
            let ctx = egui::Context::default();
            let app = App::new(&ctx, Start { demo: true, page: "timeline".into(), state: "day".into(), scale: Some(1.0), ..Default::default() });
            let mut t = Try { ctx, app, time: 0.0 };
            let end = Instant::now() + Duration::from_secs(20);
            while !(t.app.known.caught_up && t.app.board.as_ref().is_some_and(|b| b.data.is_some())) && Instant::now() < end {
                t.frame(vec![]);
                std::thread::sleep(Duration::from_millis(10));
            }
            (0..3).for_each(|_| t.frame(vec![]));
            t
        }
        fn frame(&mut self, events: Vec<E>) {
            self.time += 0.1;
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 860.0))), time: Some(self.time), events, ..Default::default() };
            let _ = self.ctx.run_ui(input, |ui| self.app.draw(ui));
        }
        fn board(&self) -> &Board {
            self.app.board.as_ref().unwrap()
        }
        fn view(&self) -> (f64, f64) {
            (self.board().view.from, self.board().view.to)
        }
        fn click(&mut self, x: f32, y: f32) {
            let pos = egui::pos2(x, y);
            self.frame(vec![E::PointerMoved(pos)]);
            for pressed in [true, false] {
                self.frame(vec![E::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
            }
            self.time += 1.0;
            self.frame(vec![]);
        }
        fn key(&mut self, key: Key) {
            for pressed in [true, false] {
                self.frame(vec![E::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }]);
            }
        }
    }

    #[test]
    fn an_app_that_was_added_again_is_one_app() {
        let mut t = Try::new("en");
        let (name, before) = (t.app.name_of(2), t.app.rows.len());
        for r in t.app.rows.iter_mut().filter(|r| r.app == 2).take(1) {
            r.app = 77;
        }
        // a line of no app, and one that has lost its name
        let mut odd = vec![t.app.rows[0].clone(), t.app.rows[0].clone()];
        (odd[0].app, odd[1].app, odd[1].name) = (0, 78, String::new());
        t.app.rows.splice(0..0, odd);
        t.app.sort_apps();
        assert!(!t.app.others.iter().any(|o| o.0 == 0 || o.0 == 78));
        t.app.rows.drain(..2);
        assert_eq!((t.app.numbers(2), t.app.others.iter().any(|o| o.1 == name), t.app.rows.len()), (vec![2, 77], false, before));
        // its old notes are there, and can be removed
        t.app.change_mine(&t.ctx.clone(), |m| tl::add_note(m, 77, 5, "old"));
        t.frame(vec![]);
        assert!(t.app.notes_of(2).contains(&(5, "old".into())));
        t.app.remove_note(&t.ctx.clone(), 2, (5, "old".into()));
        t.frame(vec![]);
        assert!(!t.app.notes_of(2).contains(&(5, "old".into())));
        // the way from an old line of the log
        t.app.go(Page::Timeline(77));
        t.frame(vec![]);
        assert!(t.app.page == Page::Timeline(2));
    }

    #[test]
    fn wheel_drag_and_keys() {
        // in Arabic the picture stands on the left of the window, and its time runs the same way
        for (language, left, right) in [("en", 412.0, 950.0), ("ar", 50.0, 588.0)] {
            let mut t = Try::new(language);
            let whole = t.view();
            let (at, y) = (left + (right - left) * 0.75, 400.0);
            let under = |v: (f64, f64)| v.0 + (v.1 - v.0) * 0.75;
            t.frame(vec![E::PointerMoved(egui::pos2(at, y))]);
            for _ in 0..8 {
                t.frame(vec![E::MouseWheel { unit: MouseWheelUnit::Point, delta: Vec2::new(0.0, 60.0), phase: TouchPhase::Move, modifiers: Modifiers::NONE }]);
            }
            let near = t.view();
            assert!(near.1 - near.0 < (whole.1 - whole.0) * 0.5, "{language}: the wheel zooms");
            assert!((under(near) - under(whole)).abs() < (near.1 - near.0) * 0.02, "{language}: around the mouse");
            t.frame(vec![E::PointerButton { pos: egui::pos2(at, y), button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
            // far out of the picture too
            for i in 1..=6 {
                t.frame(vec![E::PointerMoved(egui::pos2(at - i as f32 * 20.0, y))]);
            }
            t.frame(vec![E::PointerButton { pos: egui::pos2(at - 120.0, y), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
            let moved = t.view();
            let want = (near.1 - near.0) * 120.0 / (right - left) as f64;
            assert!((moved.0 - near.0 - want).abs() < want * 0.1, "{language}: dragged to the left, later times come: {} instead of {want}", moved.0 - near.0);
            t.key(Key::Num0);
            assert!((t.view().1 - t.view().0) > (whole.1 - whole.0) * 0.99, "{language}: 0 is the whole time");
            t.key(Key::Plus);
            let a = t.view();
            t.key(Key::ArrowLeft);
            assert!(t.view().0 < a.0, "{language}: to earlier times");
        }
    }

    #[test]
    fn a_mark_leads_to_its_line_in_the_log() {
        let mut t = Try::new("en");
        for _ in 0..400 {
            t.key(Key::N);
            // the page shows through nowhere: the bar is as high now as its place
            let (bar, place) = (t.board().bar, t.ctx.content_rect().height());
            assert!(bar > 50.0 && bar < place * 0.5, "{bar} of {place}");
            let b = t.board();
            assert!(b.chosen.is_some());
            if matches!(b.chosen, Some(Chosen::Mark(Kind::Keys, ..))) {
                break;
            }
        }
        let (e, n) = t.board().found.first().map(|f| (f.0.clone(), f.1)).unwrap();
        assert!(e.refused && n > 0 && e.name.contains("SSH"), "{e:?}");
        let words = t.app.chosen_words();
        assert!(words.contains("SSH") && words.contains("Refused"), "{words}");
        let r = row_of(&t.app.rows, t.app.known.lines.get(e.n).unwrap(), &t.app.env).unwrap();
        assert!(r.refused && r.place.path.ends_with(".ssh"));
        // and back to the same stretch of time
        let n = r.n;
        t.app.show_line(n);
        t.app.from_timeline = Some(2);
        t.frame(vec![]);
        assert!(t.app.page == Page::Log && t.app.line == Some(n));
        let view = t.view();
        t.app.go(Page::Timeline(2));
        t.frame(vec![]);
        assert_eq!(t.view().0, view.0);
    }

    #[test]
    fn an_empty_place_gives_the_time_for_a_note() {
        let mut t = Try::new("en");
        t.app.board.as_mut().unwrap().view.set(0.0, 1.0);
        t.frame(vec![]);
        let v = t.view();
        t.click(700.0, 320.0);
        let time = tl::read_time(&t.board().time, now()).unwrap() as f64;
        assert!(time > v.0 && time < v.1, "{}", t.board().time);
        t.app.change_mine(&t.ctx.clone(), |m| tl::add_note(m, 2, now() - 90_000, "before all"));
        t.frame(vec![]);
        assert!(tl::notes(t.app.known.mine.as_ref().unwrap(), 2).iter().any(|n| n.1 == "before all"));
        assert_eq!(tl::notes(t.app.known.mine.as_ref().unwrap(), 1).len(), 0, "another app has its own");
    }
}
