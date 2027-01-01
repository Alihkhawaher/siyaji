//! The parts every page is made of, as the design's STYLE.md describes them.

use crate::text::t;
use crate::theme::{bold, look, sign_shapes, small, strong, Sign, BODY, SMALL};
use eframe::egui::{self, text::LayoutJob, Align, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, Rect, Response, RichText, Sense, Stroke, TextFormat, Ui, Vec2, WidgetInfo, WidgetType};

/// A ring around what the keyboard is on.
fn ring(ui: &Ui, r: &Response) {
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect.expand(3.0), CornerRadius::same(6), Stroke::new(2.0, look(ui.ctx()).focus), egui::StrokeKind::Middle);
    }
}

pub fn button(ui: &mut Ui, text: &str) -> bool {
    let r = ui.add(egui::Button::new(text).min_size(Vec2::new(0.0, 36.0)));
    ring(ui, &r);
    r.clicked()
}

fn main_colours(ui: &mut Ui) {
    let l = look(ui.ctx());
    let w = &mut ui.visuals_mut().widgets;
    (w.inactive.weak_bg_fill, w.hovered.weak_bg_fill, w.active.weak_bg_fill) = (l.accent, l.accent_hover, l.accent_hover);
}

pub fn main_button(ui: &mut Ui, text: &str) -> bool {
    let l = look(ui.ctx());
    let r = ui.scope(|ui| {
        main_colours(ui);
        ui.add(egui::Button::new(bold(text, BODY).color(l.on_accent)).stroke(Stroke::NONE).min_size(Vec2::new(0.0, 36.0)))
    }).inner;
    ring(ui, &r);
    r.clicked()
}

/// A button that Windows will ask for permission for. In layouts from the right, too.
pub fn shield_button(ui: &mut Ui, text: &str, main: bool) -> bool {
    let l = look(ui.ctx());
    let r = ui.scope(|ui| {
        let ink = if main { l.on_accent } else { l.text };
        if main {
            main_colours(ui);
        }
        let mut job = LayoutJob::default();
        job.append(text, 24.0, TextFormat::simple(FontId::new(BODY, if main { strong() } else { FontFamily::Proportional }), ink));
        let b = egui::Button::new(job).min_size(Vec2::new(0.0, 36.0));
        let r = ui.add(if main { b.stroke(Stroke::NONE) } else { b });
        shield(ui, Rect::from_center_size(egui::pos2(r.rect.left() + 22.0, r.rect.center().y), Vec2::splat(16.0)));
        r
    }).inner;
    ring(ui, &r);
    r.clicked()
}

/// The blue and yellow shield that Windows uses for "needs an administrator".
fn shield(ui: &Ui, r: Rect) {
    let (blue, yellow) = (Color32::from_rgb(0x2B, 0x7C, 0xD3), Color32::from_rgb(0xFF, 0xC8, 0x3D));
    let p = |x: f32, y: f32| r.min + Vec2::new(if crate::text::rtl() { 16.0 - x } else { x }, y) * r.width() / 16.0;
    let left = vec![p(2.0, 2.5), p(8.0, 1.0), p(8.0, 15.0), p(4.2, 12.2), p(2.2, 8.5)];
    let right = vec![p(8.0, 1.0), p(14.0, 2.5), p(13.8, 8.5), p(11.8, 12.2), p(8.0, 15.0)];
    for (points, c) in [(left, blue), (right, yellow)] {
        ui.painter().add(egui::Shape::convex_polygon(points, c, Stroke::NONE));
    }
    ui.painter().rect_filled(Rect::from_min_max(p(3.4, 7.3), p(12.8, 8.1)), 0.0, Color32::WHITE);
}

pub fn link(ui: &mut Ui, text: &str) -> bool {
    let r = ui.add(egui::Link::new(RichText::new(text).color(look(ui.ctx()).accent)));
    ring(ui, &r);
    r.clicked()
}

pub fn sign(ui: &mut Ui, s: Sign, size: f32, c: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().extend(sign_shapes(s, r.min, size, c));
}

/// Sign and word of a state.
pub fn badge(ui: &mut Ui, s: Sign, word: &str) -> Response {
    badge_as(ui, s, s, word)
}

/// A badge in the colours of another state: an app that the user switched off is not protected, but that is no alarm.
pub fn badge_as(ui: &mut Ui, s: Sign, colours: Sign, word: &str) -> Response {
    let (ink, fill) = look(ui.ctx()).state(colours);
    let text = ui.painter().layout_no_wrap(word.into(), FontId::new(SMALL, strong()), ink);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(text.size().x + 38.0, 24.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(4), fill);
    ui.painter().extend(sign_shapes(s, egui::pos2(r.left() + 8.0, r.center().y - 7.0), 14.0, ink));
    ui.painter().galley(egui::pos2(r.left() + 30.0, r.center().y - text.size().y / 2.0), text, ink);
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, word));
    resp
}

/// A small word with a frame: why a line is worth a look.
pub fn tag(ui: &mut Ui, word: &str) {
    badge(ui, Sign::Worth, word);
}

pub fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let l = look(ui.ctx());
    Frame::new().fill(l.panel).stroke(Stroke::new(1.0, l.line)).corner_radius(8).inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    }).inner
}

/// Texts at the start side, controls at the end side.
pub fn row(ui: &mut Ui, end: impl FnOnce(&mut Ui), start: impl FnOnce(&mut Ui)) {
    if ui.available_width() < 480.0 {
        // no room beside each other: the texts, and the controls below them
        ui.vertical(start);
        ui.horizontal_wrapped(end);
        return;
    }
    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
        end(ui);
        ui.add_space(8.0);
        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
            ui.set_width(ui.available_width());
            start(ui);
        });
    });
}

/// The same in a place of fixed size: first the end side, then the texts in what is left.
pub fn row_in(ui: &mut Ui, r: Rect, end: impl FnOnce(&mut Ui), start: impl FnOnce(&mut Ui)) {
    let mut e = ui.new_child(egui::UiBuilder::new().id_salt("end").max_rect(r).layout(Layout::right_to_left(Align::Center)));
    end(&mut e);
    let left = Rect::from_min_max(r.min, egui::pos2((e.min_rect().left() - 12.0).max(r.left()), r.bottom()));
    let mut s = ui.new_child(egui::UiBuilder::new().id_salt("start").max_rect(left).layout(Layout::top_down(Align::LEFT)));
    s.spacing_mut().interact_size.y = 24.0;
    s.spacing_mut().item_spacing.y = 4.0;
    start(&mut s);
}

pub fn line(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 17.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, look(ui.ctx()).line));
}

/// Body text that is never wider than is good to read.
pub fn say(ui: &mut Ui, s: impl Into<String>) {
    say_in(ui, RichText::new(s).color(look(ui.ctx()).text));
}

pub fn soft(ui: &mut Ui, s: impl Into<String>) {
    let c = look(ui.ctx()).soft;
    say_in(ui, small(s, c));
}

fn say_in(ui: &mut Ui, s: RichText) {
    ui.scope(|ui| {
        ui.set_max_width(ui.available_width().min(640.0));
        ui.add(egui::Label::new(s).wrap());
    });
}

/// A path on one line, shortened in the middle; whole on hover.
pub fn path(ui: &mut Ui, p: &str) {
    let font = FontId::new(SMALL, FontFamily::Monospace);
    let one = ui.painter().layout_no_wrap("0000000000".into(), font.clone(), Color32::BLACK).size().x / 10.0;
    let s = middle(p, (ui.available_width() / one) as usize);
    let r = ui.add(egui::Label::new(RichText::new(&s).font(font).color(look(ui.ctx()).soft)).truncate());
    if s != p {
        r.on_hover_text(p);
    }
}

pub fn middle(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max || max < 5 {
        return s.into();
    }
    let (a, b) = ((max - 1) / 2, (max - 1) - (max - 1) / 2);
    s.chars().take(a).chain(['…']).chain(s.chars().skip(n - b)).collect()
}

fn two_lines(ui: &Ui, title: &str, text: &str, width: f32) -> LayoutJob {
    let l = look(ui.ctx());
    let mut j = LayoutJob::default();
    j.append(title, 0.0, TextFormat::simple(FontId::new(BODY, strong()), l.text));
    j.append("\n", 0.0, TextFormat::default());
    j.append(text, 0.0, TextFormat::simple(FontId::new(SMALL, FontFamily::Proportional), l.soft));
    j.wrap.max_width = width;
    j
}

/// A choice with its explanation. True when it was clicked.
pub fn choice(ui: &mut Ui, title: &str, text: &str, chosen: bool, size: Vec2) -> bool {
    let l = look(ui.ctx());
    let job = two_lines(ui, title, text, size.x - 32.0);
    let galley = ui.painter().layout_job(job);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(size.x, size.y.max(galley.size().y + 24.0)), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, chosen, format!("{title}. {text}")));
    let (fill, stroke) = match (chosen, resp.hovered()) {
        (true, _) => (l.selected, Stroke::new(1.0, l.accent)),
        (_, true) => (l.raised, Stroke::new(1.0, l.control_line)),
        _ => (l.panel, Stroke::new(1.0, l.control_line)),
    };
    ui.painter().rect(r, CornerRadius::same(4), fill, stroke, egui::StrokeKind::Inside);
    if chosen {
        ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(3.0, r.height())), 0.0, l.accent);
    }
    ui.painter().galley(r.min + Vec2::new(16.0, 12.0), galley, l.text);
    ring(ui, &resp);
    resp.clicked()
}

/// Choices side by side, or below each other where it is narrow.
pub fn choices<T: PartialEq + Copy>(ui: &mut Ui, all: &[(T, &str, String)], now: T) -> Option<T> {
    let mut out = None;
    let wide = ui.available_width();
    if wide < 600.0 {
        for (v, title, text) in all {
            if choice(ui, title, text, *v == now, Vec2::new(wide, 0.0)) {
                out = Some(*v);
            }
            ui.add_space(4.0);
        }
        return out;
    }
    let in_row = if all.len() == 4 { 2 } else { all.len() };
    let each = ((wide - 8.0 * (in_row - 1) as f32) / in_row as f32).floor();
    let high = all.iter().map(|(_, a, b)| ui.painter().layout_job(two_lines(ui, a, b, each - 32.0)).size().y + 24.0).fold(0.0, f32::max);
    for part in all.chunks(in_row) {
        ui.horizontal(|ui| {
            for (v, title, text) in part {
                if choice(ui, title, text, *v == now, Vec2::new(each, high)) {
                    out = Some(*v);
                }
            }
        });
        ui.add_space(4.0);
    }
    out
}

/// A button with the chosen word; each choice has one line that explains it.
pub fn menu<T: PartialEq + Copy>(ui: &mut Ui, all: &[(T, &str, &str)], now: Option<T>) -> Option<T> {
    let word = all.iter().find(|a| Some(a.0) == now).map_or(t("choose"), |a| a.1);
    // as wide as its longest word, so menus below each other have one edge
    let font = FontId::new(BODY, FontFamily::Proportional);
    let widest = all.iter().map(|a| ui.painter().layout_no_wrap(a.1.into(), font.clone(), Color32::BLACK).size().x).fold(0.0, f32::max);
    let size = Vec2::new(widest + 56.0, 36.0);
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let r = ui.scope_builder(egui::UiBuilder::new().max_rect(r).layout(Layout::left_to_right(Align::Center)), |ui| {
        ui.add(egui::Button::new((word, egui::Atom::grow())).min_size(size))
    }).inner;
    let c = egui::pos2(r.rect.right() - 16.0, r.rect.center().y);
    ui.painter().add(egui::Shape::line(vec![c + Vec2::new(-4.0, -2.0), c + Vec2::new(0.0, 2.0), c + Vec2::new(4.0, -2.0)], Stroke::new(1.5, look(ui.ctx()).text)));
    ring(ui, &r);
    let mut out = None;
    egui::Popup::menu(&r).width(340.0).show(|ui| {
        for (v, title, text) in all {
            let chosen = Some(*v) == now;
            if text.is_empty() {
                let b = ui.add_sized([ui.available_width(), 36.0], egui::Button::selectable(chosen, *title));
                ring(ui, &b);
                out = if b.clicked() { Some(*v) } else { out };
            } else if choice(ui, title, text, chosen, Vec2::new(340.0, 0.0)) {
                out = Some(*v);
            }
        }
        if out.is_some() {
            ui.close();
        }
    });
    out
}

pub fn switch(ui: &mut Ui, on: bool, text: &str) -> bool {
    switch_for(ui, on, text, text)
}

/// The same where many switches have one word: `about` tells a screen reader which one this is.
pub fn switch_for(ui: &mut Ui, on: bool, text: &str, about: &str) -> bool {
    let l = look(ui.ctx());
    let galley = ui.painter().layout(text.into(), FontId::new(BODY, FontFamily::Proportional), l.text, ui.available_width() - 56.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + 56.0, galley.size().y.max(36.0)), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, about));
    let s = Rect::from_center_size(egui::pos2(r.left() + 20.0, r.center().y), Vec2::new(40.0, 20.0));
    let (fill, line, dot) = if on { (l.accent, l.accent, l.on_accent) } else { (l.panel, l.control_line, l.control_line) };
    ui.painter().rect(s, CornerRadius::same(10), fill, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    ui.painter().circle_filled(egui::pos2(if on { s.right() - 10.0 } else { s.left() + 10.0 }, s.center().y), 6.0, dot);
    ui.painter().galley(egui::pos2(r.left() + 52.0, r.center().y - galley.size().y / 2.0), galley, l.text);
    ring(ui, &resp);
    resp.clicked()
}

/// A text field with a hint.
pub fn field(ui: &mut Ui, s: &mut String, hint: &str, width: f32) -> Response {
    let r = ui.add_sized([width, 36.0], egui::TextEdit::singleline(s).hint_text(RichText::new(hint).color(look(ui.ctx()).off)).vertical_align(Align::Center).margin(Margin::symmetric(10, 4)));
    if !s.is_empty() {
        crate::rtl::island(ui.ctx(), r.rect);
    }
    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, hint));
    r
}

/// A panel in the colours of a state: what is true, then what to do.
pub fn notice(ui: &mut Ui, s: Sign, title: &str, text: &str, buttons: impl FnOnce(&mut Ui)) {
    let (ink, fill) = look(ui.ctx()).state(s);
    Frame::new().fill(fill).stroke(Stroke::new(1.0, ink)).corner_radius(8).inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            sign(ui, s, 24.0, ink);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.label(bold(title, crate::theme::HEADING).color(ink));
                say(ui, text);
                ui.add_space(4.0);
                ui.horizontal_wrapped(buttons);
            });
        });
    });
    ui.add_space(16.0);
}
