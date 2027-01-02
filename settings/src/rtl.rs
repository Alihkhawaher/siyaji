//! Arabic: the window is drawn from left to right as always, and this turns the finished picture around, just before it is shown, and
//! the mouse just before it is read. So the pages know nothing about it.
//!
//! Lines that mix Arabic with names and paths are laid out again here. The window library joins the letters, but it takes a whole piece
//! of text for one direction: so a line is cut into runs of one direction (Unicode's rules), which are put in the order the eye needs.
//! Text fields are only moved, not turned around: the library's caret stands right only that way. So is a picture with a time axis, which runs
//! from left to right in Arabic too.

use crate::text;
use eframe::egui::{self, epaint, text::LayoutJob, text::LayoutSection, text::TextFormat, Context, Event, FullOutput, Galley, Pos2, RawInput, Rect, Shape};
use epaint::{ClippedShape, TextShape};
use std::collections::HashMap;
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::ops::Range;
use std::sync::Arc;
use unicode_bidi::{BidiInfo, Level};

/// Moved, not turned around.
#[derive(Clone, Copy, Debug)]
struct Island {
    rect: Rect,
    /// not a text field: its texts can be put in the order the eye needs
    picture: bool,
    /// the mouse holds it, and is its own also outside
    held: bool,
}

/// A text field with something in it: moved, not turned around.
pub fn island(ctx: &Context, rect: Rect) {
    add(ctx, Island { rect, picture: false, held: false });
}

/// A picture whose left and right mean something. `held`: it is being dragged.
pub fn picture(ctx: &Context, rect: Rect, held: bool) {
    add(ctx, Island { rect, picture: true, held });
}

fn add(ctx: &Context, i: Island) {
    if text::rtl() {
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<Island>>(key()).push(i));
    }
}

/// A part of a picture, as the rest of the page has to see it: what is drawn there by others, like a note at the mouse, will be turned around.
pub fn beside(r: Rect, picture: Rect) -> Rect {
    if !text::rtl() {
        return r;
    }
    let both = picture.left() + picture.right();
    Rect::from_min_max(egui::pos2(both - r.right(), r.top()), egui::pos2(both - r.left(), r.bottom()))
}

fn key() -> egui::Id {
    egui::Id::new("rtl-islands")
}

pub fn is_rtl(c: char) -> bool {
    matches!(c as u32, 0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

#[derive(Default)]
pub struct Turn {
    /// of the last picture: what the user sees while the next input comes
    islands: Vec<Island>,
    /// lines laid out before, by a number made from the text and its format
    done: HashMap<u64, LayoutJob>,
}

/// Where a point goes, both ways.
fn turn_x(x: f32, wide: f32, island: Option<&Rect>) -> f32 {
    match island {
        Some(r) => x + wide - r.right() - r.left(),
        None => wide - x,
    }
}

impl egui::Plugin for Turn {
    fn debug_name(&self) -> &'static str {
        "right to left"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        if !text::rtl() {
            return;
        }
        let wide = input.screen_rect.map_or_else(|| ctx.content_rect().width(), |r| r.width());
        let turn = |p: &mut Pos2| {
            let x = wide - p.x;
            let held = self.islands.iter().find(|i| i.held);
            p.x = match held.or_else(|| self.islands.iter().find(|i| i.rect.contains(egui::pos2(x, p.y)))) {
                // back from where the field was moved to
                Some(Island { rect: r, .. }) => p.x - (wide - r.right() - r.left()),
                None => x,
            };
        };
        for e in &mut input.events {
            match e {
                Event::PointerMoved(p) | Event::PointerButton { pos: p, .. } | Event::Touch { pos: p, .. } => turn(p),
                _ => {}
            }
        }
    }

    fn output_hook(&mut self, ctx: &Context, output: &mut FullOutput) {
        self.islands = ctx.data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<Vec<Island>>(key())));
        if !text::rtl() {
            return;
        }
        let wide = ctx.content_rect().width();
        let mut new = false;
        for ClippedShape { clip_rect, shape } in &mut output.shapes {
            let island = self.islands.iter().find(|i| i.rect.expand(1.0).contains_rect(*clip_rect)).copied();
            turn_rect(clip_rect, wide, island.as_ref().map(|i| &i.rect));
            self.turn_shape(ctx, shape, wide, island.as_ref(), &mut new);
        }
        if new {
            // letters that were needed for the first time come with the next picture
            ctx.request_repaint();
        }
        if self.done.len() > 3000 {
            self.done.clear();
        }
        if let Some(ime) = &mut output.platform_output.ime {
            let island = self.islands.iter().find(|i| i.rect.expand(1.0).contains_rect(ime.rect)).map(|i| i.rect);
            turn_rect(&mut ime.rect, wide, island.as_ref());
            turn_rect(&mut ime.cursor_rect, wide, island.as_ref());
        }
        if let Some(u) = &mut output.platform_output.accesskit_update {
            for (_, n) in &mut u.nodes {
                if let Some(b) = n.bounds() {
                    // the root's size is the window's, in the same unit as everything in it
                    let w = wide as f64;
                    n.set_bounds(egui::accesskit::Rect { x0: w - b.x1, x1: w - b.x0, ..b });
                }
            }
        }
    }
}

fn turn_rect(r: &mut Rect, wide: f32, island: Option<&Rect>) {
    let (a, b) = (turn_x(r.left(), wide, island), turn_x(r.right(), wide, island));
    (r.min.x, r.max.x) = (a.min(b), a.max(b));
}

impl Turn {
    fn turn_shape(&mut self, ctx: &Context, s: &mut Shape, wide: f32, on: Option<&Island>, new: &mut bool) {
        let island = on.map(|i| &i.rect);
        let x = |p: &mut Pos2| p.x = turn_x(p.x, wide, island);
        match s {
            Shape::Noop | Shape::Callback(_) => {}
            Shape::Vec(v) => v.iter_mut().for_each(|s| self.turn_shape(ctx, s, wide, on, new)),
            Shape::Circle(c) => x(&mut c.center),
            Shape::Ellipse(c) => x(&mut c.center),
            Shape::LineSegment { points, .. } => points.iter_mut().for_each(x),
            Shape::Path(p) => p.points.iter_mut().for_each(x),
            Shape::Rect(r) => {
                turn_rect(&mut r.rect, wide, island);
                if island.is_none() {
                    let c = &mut r.corner_radius;
                    (c.nw, c.ne, c.sw, c.se) = (c.ne, c.nw, c.se, c.sw);
                }
            }
            Shape::Mesh(m) => Arc::make_mut(m).vertices.iter_mut().for_each(|v| x(&mut v.pos)),
            Shape::QuadraticBezier(b) => b.points.iter_mut().for_each(x),
            Shape::CubicBezier(b) => b.points.iter_mut().for_each(x),
            Shape::Text(t) if island.is_some() => {
                t.pos.x = turn_x(t.pos.x, wide, island);
                if on.is_some_and(|i| i.picture) {
                    self.order(ctx, t, new);
                }
            }
            Shape::Text(t) => self.turn_text(ctx, t, wide, new),
        }
    }

    /// Arabic with names in it, in the order the eye needs.
    fn order(&mut self, ctx: &Context, t: &mut TextShape, new: &mut bool) {
        if t.galley.job.text.chars().any(is_rtl) {
            let key = BuildHasherDefault::<DefaultHasher>::default().hash_one((&*t.galley.job, t.galley.elided));
            let job = self.done.entry(key).or_insert_with(|| {
                *new = true;
                arrange(ctx, &t.galley.job, t.galley.elided)
            });
            t.galley = ctx.fonts_mut(|f| f.layout_job(job.clone()));
        }
    }

    /// The block goes to the other side, and each line of it starts at the right.
    fn turn_text(&mut self, ctx: &Context, t: &mut TextShape, wide: f32, new: &mut bool) {
        let right = wide - (t.pos.x + t.galley.rect.left());
        let lead = t.galley.job.sections.first().map_or(0.0, |s| s.leading_space);
        self.order(ctx, t, new);
        let g: &mut Galley = Arc::make_mut(&mut t.galley);
        let widest = g.rows.iter().map(|r| r.row.size.x).fold(0.0, f32::max);
        t.pos.x = right - lead - widest;
        let pixel = g.pixels_per_point;
        for r in &mut g.rows {
            r.pos.x = ((widest - r.row.size.x) * pixel).round() / pixel;
        }
        (g.rect.min.x, g.rect.max.x) = (0.0, widest);
        // only used to leave out what can't be seen
        g.mesh_bounds = g.rect.expand(8.0);
    }
}

fn wide(ctx: &Context, s: &str, f: &TextFormat) -> f32 {
    ctx.fonts_mut(|x| x.layout_no_wrap(s.into(), f.font_id.clone(), egui::Color32::BLACK).size().x)
}

/// The parts of this range, each with its own format.
fn parts(job: &LayoutJob, r: &Range<usize>) -> Vec<(Range<usize>, TextFormat)> {
    job.sections.iter().filter_map(|s| {
        // the library counts in a type of its own
        let (a, b) = (usize::from(s.byte_range.start).max(r.start), usize::from(s.byte_range.end).min(r.end));
        (a < b).then(|| (a..b, s.format.clone()))
    }).collect()
}

/// The same text in lines that fit, each in the order in which it is seen from the left.
fn arrange(ctx: &Context, job: &LayoutJob, elided: bool) -> LayoutJob {
    let mut lines: Vec<(usize, Range<usize>)> = vec![];
    let lead = job.sections.first().map_or(0.0, |s| s.leading_space);
    let max = job.wrap.max_width - lead + 0.5;
    let measure = |r: Range<usize>| parts(job, &r).iter().map(|(r, f)| wide(ctx, &job.text[r.clone()], f)).sum::<f32>();
    let mut start = 0;
    let paragraphs: Vec<Range<usize>> = job.text.split('\n').map(|p| {
        let r = start..start + p.len();
        start = r.end + 1;
        r
    }).collect();
    for (i, p) in paragraphs.iter().enumerate() {
        let (mut from, mut at, mut x) = (p.start, p.start, 0.0);
        for word in job.text[p.clone()].split_inclusive(' ') {
            let end = at + word.len();
            let bare = at..at + word.trim_end().len();
            if at > from && x + measure(bare) > max {
                lines.push((i, from..at));
                (from, x) = (at, 0.0);
            }
            x += measure(at..end);
            at = end;
        }
        lines.push((i, from..p.end));
    }
    let mut dots = None;
    if elided {
        let rows = job.wrap.max_rows.max(1).min(lines.len());
        let more = lines.len() > rows;
        lines.truncate(rows);
        if let Some((p, r)) = lines.last_mut().filter(|_| more || max < f32::INFINITY) {
            r.end = if more { r.end } else { paragraphs[*p].end };
            let format = parts(job, r).last().map(|x| x.1.clone()).unwrap_or_default();
            let room = max - wide(ctx, "…", &format);
            while r.start < r.end && measure(r.clone()) > room {
                r.end -= job.text[r.clone()].chars().next_back().map_or(1, char::len_utf8);
            }
            dots = Some(format);
        }
    }
    let mut out = LayoutJob { first_row_min_height: job.first_row_min_height, ..Default::default() };
    for (n, (p, r)) in lines.iter().enumerate() {
        if n > 0 {
            let format = out.sections.last().map(|s| s.format.clone()).unwrap_or_default();
            push(&mut out, "\n", format);
        }
        if let Some(f) = dots.as_ref().filter(|_| n + 1 == lines.len()) {
            push(&mut out, "…", f.clone());
        }
        let para = &paragraphs[*p];
        let text = &job.text[para.clone()];
        // a line of only names stays as it is; anything with Arabic in it is an Arabic line
        let info = BidiInfo::new(text, Some(if job.text.chars().any(is_rtl) { Level::rtl() } else { Level::ltr() }));
        let end = r.start + job.text[r.clone()].trim_end_matches(' ').len();
        if end == r.start {
            push(&mut out, "", job.sections.first().map(|s| s.format.clone()).unwrap_or_default());
            continue;
        }
        for info_p in info.paragraphs.iter().take(1) {
            let (levels, runs) = info.visual_runs(info_p, r.start - para.start..end - para.start);
            for run in runs {
                let rtl = levels[run.start].is_rtl();
                let mut list = parts(job, &(run.start + para.start..run.end + para.start));
                if rtl {
                    list.reverse();
                }
                for (r, f) in list {
                    let s = &job.text[r];
                    if rtl && !s.chars().any(is_rtl) {
                        // signs only: the library would draw them from the left
                        push(&mut out, &s.chars().rev().map(mirrored).collect::<String>(), f);
                    } else {
                        push(&mut out, s, f);
                    }
                }
            }
        }
    }
    out.wrap.max_width = f32::INFINITY;
    out
}

/// Not `append`: that joins pieces of the same format, and then the library takes them for one direction again.
fn push(job: &mut LayoutJob, s: &str, format: TextFormat) {
    let start = job.text.len();
    // the marks have done their work, and not every font has a picture for them
    job.text.extend(s.chars().filter(|c| !matches!(c, '\u{200E}' | '\u{200F}')));
    job.sections.push(LayoutSection { leading_space: 0.0, byte_range: start.into()..job.text.len().into(), format });
}

fn mirrored(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '«' => '»',
        '»' => '«',
        c => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::FontId;

    fn seen(s: &str, max: f32) -> Vec<String> {
        let ctx = Context::default();
        let mut out = String::new();
        let _ = ctx.run_ui(Default::default(), |ui| {
            let mut job = LayoutJob::simple(s.into(), FontId::proportional(14.0), egui::Color32::BLACK, max);
            job.wrap.max_width = max;
            out = arrange(ui.ctx(), &job, false).text;
        });
        out.lines().map(String::from).collect()
    }

    /// The runs stand in the order of the eye; the letters inside an Arabic run stay as written, the library turns those.
    #[test]
    fn names_in_an_arabic_line() {
        assert_eq!(seen("طلب Claude فتح", f32::INFINITY), [" فتحClaudeطلب "]);
        assert_eq!(seen("آخر 15 دقيقة", f32::INFINITY), [" دقيقة15آخر "]);
        assert_eq!(seen("المسار C:\\Users\\sam", f32::INFINITY), ["C:\\Users\\samالمسار "]);
        assert_eq!(seen("Claude", f32::INFINITY), ["Claude"]);
        assert_eq!(seen("القرص D:\u{200E}", f32::INFINITY), ["D:القرص "]);
        assert_eq!(seen("مجلدات Claude\u{200F}: 3", f32::INFINITY), ["3 :Claudeمجلدات "]);
    }

    #[test]
    fn long_text_breaks_from_the_first_word() {
        let l = seen("واحد اثنان ثلاثة أربعة خمسة ستة سبعة", 80.0);
        assert!(l.len() > 1 && l[0].starts_with("واحد") && l.last().unwrap().ends_with("سبعة"), "{l:?}");
    }

    /// The whole Arabic step, for a page full of text, after the first picture.
    #[test]
    fn it_is_quick() {
        crate::text::set_language_here("ar");
        let ctx = Context::default();
        ctx.add_plugin(Turn::default());
        let page = |ui: &mut egui::Ui| (0..200).for_each(|i| drop(ui.label(format!("طلب Claude فتح المستندات {i} مرات"))));
        for _ in 0..3 {
            let _ = ctx.run_ui(Default::default(), page);
        }
        let t = std::time::Instant::now();
        (0..20).for_each(|_| drop(ctx.run_ui(Default::default(), page)));
        let one = t.elapsed().as_secs_f32() * 1000.0 / 20.0;
        println!("{one} ms for a picture");
        assert!(one < 30.0, "{one} ms, and this is the slow test build");
    }

    #[test]
    fn the_mouse_finds_what_the_eye_sees() {
        for island in [None, Some(Rect::from_min_max(egui::pos2(100.0, 0.0), egui::pos2(300.0, 40.0)))] {
            let seen = turn_x(120.0, 1000.0, island.as_ref());
            let back = match island {
                Some(r) => seen - (1000.0 - r.right() - r.left()),
                None => 1000.0 - seen,
            };
            assert_eq!(back, 120.0);
        }
    }

    /// In a picture, right stays right; held by the mouse it stays so outside too, and a note beside it stands where the eye sees the place.
    #[test]
    fn a_picture_keeps_its_direction() {
        crate::text::set_language_here("ar");
        let ctx = Context::default();
        ctx.add_plugin(Turn::default());
        let r = Rect::from_min_max(egui::pos2(300.0, 0.0), egui::pos2(900.0, 100.0));
        let at = |x: f32, held: bool| {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 500.0))), events: vec![Event::PointerMoved(egui::pos2(x, 50.0))], ..Default::default() };
            let mut p = 0.0;
            let _ = ctx.run_ui(input, |ui| {
                picture(ui.ctx(), r, held);
                p = ui.input(|i| i.pointer.latest_pos()).unwrap().x;
            });
            p
        };
        at(0.0, false);
        // seen from 100 to 700
        assert_eq!((at(100.0, false), at(700.0, false)), (300.0, 900.0));
        assert_eq!(at(800.0, true), 200.0, "outside: turned around like everything else");
        assert_eq!(at(800.0, false), 1000.0, "but not while it is held");
        assert_eq!(beside(Rect::from_min_max(egui::pos2(300.0, 1.0), egui::pos2(310.0, 2.0)), r).x_range(), egui::Rangef::new(890.0, 900.0));
    }
}
