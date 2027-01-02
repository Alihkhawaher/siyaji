//! Draws a page with the made-up data into pixels, without a window or a graphics card: to look at the design quickly.

use super::{App, Start};
use eframe::egui::{self, epaint, Color32, ImageData, Pos2, Rect, Vec2};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// A Windows bitmap. `size` in points, `scale` as Windows' display scaling.
pub fn draw(start: Start, size: [f32; 2], scale: f32) -> Vec<u8> {
    let ctx = egui::Context::default();
    let mut app = App::new(&ctx, Start { demo: true, scale: Some(start.scale.unwrap_or(1.0)), ..start });
    render(&ctx, size, scale, |ui| {
        app.draw(ui);
        !app.still_reading() || app.known.status.as_ref().is_some_and(|s| s.is_err())
    })
}

/// The made-up day, or a long log, saved as a report.
pub fn report(state: &str, short: bool) -> String {
    let ctx = egui::Context::default();
    let mut app = App::new(&ctx, Start { demo: true, page: "timeline".into(), state: state.into(), scale: Some(1.0), ..Default::default() });
    render(&ctx, [1000.0, 860.0], 1.0, |ui| {
        app.draw(ui);
        app.board.as_ref().is_some_and(|b| b.is_there())
    });
    crate::report::make(&app.report_source(2, short, None).expect("the made-up timeline"))
}

/// How long the window needs for each of its pictures, in milliseconds, without the graphics card's part: while the log is read, then on some
/// pages, and on the timeline while the wheel and the mouse are used. `examples/measure.rs` prints it.
pub fn measure(state: &str, size: [f32; 2], mut say: impl FnMut(String, Vec<f32>)) {
    use egui::{Event, Modifiers, MouseWheelUnit, PointerButton, TouchPhase};
    let ctx = egui::Context::default();
    let mut app = App::new(&ctx, Start { demo: true, scale: Some(1.0), state: state.into(), theme: "light".into(), ..Default::default() });
    let began = Instant::now();
    let middle = egui::pos2(size[0] * 0.6, 330.0);
    let one = |app: &mut App, events: Vec<Event>| {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())), time: Some(began.elapsed().as_secs_f64()), events, ..Default::default() };
        let t = Instant::now();
        let o = ctx.run_ui(input, |ui| app.draw(ui));
        let _ = ctx.tessellate(o.shapes, 1.0);
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        std::thread::sleep(Duration::from_millis(8));
        ms
    };

    let mut list = vec![];
    while app.still_reading() && began.elapsed() < Duration::from_secs(120) {
        list.push(one(&mut app, vec![]));
    }
    say(format!("reading {} lines, {:.1} s", app.known.lines.len(), began.elapsed().as_secs_f32()), list);
    for (name, page) in [("apps", super::Page::Apps), ("app", super::Page::App(2)), ("log", super::Page::Log)] {
        app.go(page);
        say(name.into(), (0..40).map(|_| one(&mut app, vec![])).collect());
    }
    app.go(super::Page::Timeline(2));
    let t = Instant::now();
    let mut list = vec![one(&mut app, vec![Event::PointerMoved(middle)])];
    while !app.board.as_ref().unwrap().is_there() && t.elapsed() < Duration::from_secs(60) {
        list.push(one(&mut app, vec![]));
    }
    say(format!("timeline, opening, {:.2} s", t.elapsed().as_secs_f32()), list);
    let wheel = |y: f32| Event::MouseWheel { unit: MouseWheelUnit::Point, delta: Vec2::new(0.0, y), phase: TouchPhase::Move, modifiers: Modifiers::NONE };
    let from = app.board.as_ref().unwrap().seen();
    say("timeline, zooming in".into(), (0..120).map(|_| one(&mut app, vec![wheel(12.0)])).collect());
    let to = app.board.as_ref().unwrap().seen();
    say(format!("  (from {from:.0} s to {to:.0} s in the picture)"), vec![]);
    let press = |pressed| Event::PointerButton { pos: middle, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    one(&mut app, vec![press(true)]);
    say("timeline, dragging".into(), (0..80).map(|i| one(&mut app, vec![Event::PointerMoved(middle + Vec2::new(i as f32 * 3.0, 0.0))])).collect());
    one(&mut app, vec![press(false)]);
    say("timeline, zooming out".into(), (0..120).map(|_| one(&mut app, vec![wheel(-12.0)])).collect());
}

/// The window of "Ask me", with the made-up data.
pub fn question(paths: &[String], theme: &str, scale: f32) -> Vec<u8> {
    let ctx = egui::Context::default();
    crate::theme::set_up(&ctx, theme);
    let mut w = super::question::Window::new(true, 1, paths).expect("the made-up app");
    let size = w.size();
    render(&ctx, [size.x, size.y], scale, |ui| {
        w.draw(ui);
        true
    })
}

/// One text in the program's fonts, to see what the window library makes of another script.
pub fn text(s: &str, size: [f32; 2]) -> Vec<u8> {
    let ctx = egui::Context::default();
    crate::theme::set_up(&ctx, "light");
    render(&ctx, size, 2.0, |ui| {
        egui::Frame::new().fill(Color32::WHITE).inner_margin(16).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.label(s);
        });
        true
    })
}

/// `page` draws and says if it has all it needs.
fn render(ctx: &egui::Context, size: [f32; 2], scale: f32, mut page: impl FnMut(&mut egui::Ui) -> bool) -> Vec<u8> {
    let (mut textures, mut out) = (HashMap::new(), None);
    let (began, mut more) = (Instant::now(), 0);
    // until the made-up service has told everything, and then some pictures for the layout to settle
    while more < 8 && began.elapsed() < Duration::from_secs(20) {
        let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::from(size) / ctx.zoom_factor())), time: Some(began.elapsed().as_secs_f64() + more as f64), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
        let mut ready = false;
        let o = ctx.run_ui(input, |ui| ready = page(ui));
        more += ready as i32;
        for (id, d) in &o.textures_delta.set {
            let ImageData::Color(image) = &d.image;
            match d.pos {
                None => {
                    textures.insert(*id, (**image).clone());
                }
                Some([x, y]) => {
                    let t: &mut egui::ColorImage = textures.get_mut(id).unwrap();
                    for row in 0..image.size[1] {
                        let (to, from) = ((y + row) * t.size[0] + x, row * image.size[0]);
                        t.pixels[to..to + image.size[0]].copy_from_slice(&image.pixels[from..from + image.size[0]]);
                    }
                }
            }
        }
        out = Some((o.shapes, o.pixels_per_point));
        std::thread::sleep(Duration::from_millis(30));
    }
    let (shapes, ppp) = out.unwrap();
    let (w, h) = ((size[0] * scale) as usize, (size[1] * scale) as usize);
    let mut to = egui::ColorImage::filled([w, h], Color32::BLACK);
    for p in ctx.tessellate(shapes, ppp) {
        if let epaint::Primitive::Mesh(m) = &p.primitive {
            mesh(&mut to, m, &textures[&m.texture_id], p.clip_rect, ppp);
        }
    }
    super::bmp(&to)
}

fn mesh(to: &mut egui::ColorImage, m: &epaint::Mesh, t: &egui::ColorImage, clip: Rect, ppp: f32) {
    let [w, h] = to.size;
    let (x0, x1) = ((clip.left() * ppp).round().max(0.0), (clip.right() * ppp).round().min(w as f32));
    let (y0, y1) = ((clip.top() * ppp).round().max(0.0), (clip.bottom() * ppp).round().min(h as f32));
    for tri in m.indices.chunks(3) {
        let [a, b, c] = [0, 1, 2].map(|i| &m.vertices[tri[i] as usize]);
        let [pa, pb, pc] = [a, b, c].map(|v| v.pos.to_vec2() * ppp);
        let area = (pb - pa).x * (pc - pa).y - (pb - pa).y * (pc - pa).x;
        if area.abs() < 1e-6 {
            continue;
        }
        let low = |f: fn(Vec2) -> f32, edge: f32| f(pa).min(f(pb)).min(f(pc)).floor().max(edge) as usize;
        let high = |f: fn(Vec2) -> f32, edge: f32| f(pa).max(f(pb)).max(f(pc)).ceil().min(edge).max(0.0) as usize;
        for y in low(|v| v.y, y0)..high(|v| v.y, y1) {
            for x in low(|v| v.x, x0)..high(|v| v.x, x1) {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let side = |q: Vec2, r: Vec2| ((r - q).x * (p - q).y - (r - q).y * (p - q).x) / area;
                let (ka, kb, kc) = (side(pb, pc), side(pc, pa), side(pa, pb));
                // an edge that two triangles share belongs to one of them
                let inside = |k: f32, q: Vec2, r: Vec2| k > 0.0 || k == 0.0 && { let d = (r - q) * area.signum(); d.y < 0.0 || d.y == 0.0 && d.x > 0.0 };
                if !(inside(ka, pb, pc) && inside(kb, pc, pa) && inside(kc, pa, pb)) {
                    continue;
                }
                let uv = a.uv.to_vec2() * ka + b.uv.to_vec2() * kb + c.uv.to_vec2() * kc;
                let texel = sample(t, uv);
                let under = &mut to.pixels[y * w + x];
                let mut o = [0f32; 4];
                for i in 0..4 {
                    o[i] = texel[i] * (a.color[i] as f32 * ka + b.color[i] as f32 * kb + c.color[i] as f32 * kc);
                }
                let keep = 1.0 - o[3] / 255.0;
                let mix = |i: usize| (o[i] + under[i] as f32 * keep).round().clamp(0.0, 255.0) as u8;
                *under = Color32::from_rgb(mix(0), mix(1), mix(2));
            }
        }
    }
}

/// Smoothed between the four nearest pixels, 0 to 1.
fn sample(t: &egui::ColorImage, uv: Vec2) -> [f32; 4] {
    let [w, h] = t.size;
    let (x, y) = ((uv.x * w as f32 - 0.5).max(0.0), (uv.y * h as f32 - 0.5).max(0.0));
    let (ix, iy, fx, fy) = (x as usize, y as usize, x.fract(), y.fract());
    let at = |dx: usize, dy: usize| t.pixels[(iy + dy).min(h - 1) * w + (ix + dx).min(w - 1)];
    std::array::from_fn(|i| {
        let g = |dx, dy| at(dx, dy)[i] as f32 / 255.0;
        (g(0, 0) * (1.0 - fx) + g(1, 0) * fx) * (1.0 - fy) + (g(0, 1) * (1.0 - fx) + g(1, 1) * fx) * fy
    })
}
