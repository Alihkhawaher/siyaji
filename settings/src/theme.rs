//! Colours, sizes and signs from the design's `theme.json`, and egui set up with them. It follows Windows: light or dark, text size.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Pos2, RichText, Shape, Stroke, Vec2};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sign {
    Protecting,
    Monitoring,
    NotProtected,
    Worth,
    Refused,
    Allowed,
    Never,
    Apps,
    Log,
    Timeline,
    Settings,
}

impl Sign {
    fn key(self) -> &'static str {
        match self {
            Sign::Protecting => "protecting",
            Sign::Monitoring => "monitoring",
            Sign::NotProtected => "notProtected",
            Sign::Worth => "worthALook",
            Sign::Refused => "refused",
            Sign::Allowed => "allowed",
            Sign::Never => "never",
            Sign::Apps => "apps",
            Sign::Log => "log",
            Sign::Timeline => "timeline",
            Sign::Settings => "settings",
        }
    }
}

pub struct Look {
    pub background: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub control_line: Color32,
    pub text: Color32,
    pub soft: Color32,
    pub off: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub selected: Color32,
    pub focus: Color32,
    state: HashMap<&'static str, (Color32, Color32)>,
}

fn theme() -> &'static Value {
    static V: OnceLock<Value> = OnceLock::new();
    V.get_or_init(|| serde_json::from_str(include_str!("theme.json")).expect("theme.json"))
}

fn colour(v: &Value) -> Color32 {
    Color32::from_hex(v.as_str().expect("a colour")).expect("a colour")
}

impl Look {
    fn read(name: &str) -> Look {
        let v = &theme()[name];
        let c = |k: &str| colour(&v[k]);
        let state = [Sign::Protecting, Sign::Monitoring, Sign::NotProtected, Sign::Worth, Sign::Refused, Sign::Allowed]
            .map(|s| (s.key(), (colour(&v["state"][s.key()]["ink"]), colour(&v["state"][s.key()]["fill"]))));
        Look { background: c("background"), panel: c("panel"), raised: c("raised"), line: c("line"), control_line: c("controlLine"), text: c("text"), soft: c("textSoft"),
            off: c("textOff"), accent: c("accent"), accent_hover: c("accentHover"), on_accent: c("onAccent"), selected: c("selected"), focus: c("focus"), state: state.into() }
    }

    /// (ink, fill)
    pub fn state(&self, s: Sign) -> (Color32, Color32) {
        self.state.get(s.key()).copied().unwrap_or((self.text, self.raised))
    }
}

pub fn look(ctx: &egui::Context) -> &'static Look {
    static L: OnceLock<[Look; 2]> = OnceLock::new();
    &L.get_or_init(|| [Look::read("light"), Look::read("dark")])[(ctx.theme() == egui::Theme::Dark) as usize]
}

pub fn strong() -> FontFamily {
    FontFamily::Name("strong".into())
}

pub const TITLE: f32 = 24.0;
pub const HEADING: f32 = 18.0;
pub const BODY: f32 = 15.0;
pub const SMALL: f32 = 13.0;

pub fn bold(s: impl Into<String>, size: f32) -> RichText {
    RichText::new(s).font(FontId::new(size, strong()))
}

pub fn small(s: impl Into<String>, c: Color32) -> RichText {
    RichText::new(s).size(SMALL).color(c)
}

/// Draws a sign into this square.
pub fn sign_shapes(s: Sign, at: Pos2, size: f32, colour: Color32) -> Vec<Shape> {
    let k = size / 16.0;
    let stroke = Stroke::new(1.5 * k, colour);
    let n = |v: &Value, i: usize| v[i].as_f64().unwrap_or(0.0) as f32;
    // signs are not turned around: this undoes it beforehand
    let point = |v: &Value| at + Vec2::new(if crate::text::rtl() { 16.0 - n(v, 0) } else { n(v, 0) }, n(v, 1)) * k;
    let mut out = vec![];
    for part in theme()["sign"][s.key()].as_array().into_iter().flatten() {
        if let Some(l) = part["line"].as_array() {
            let points: Vec<Pos2> = l.iter().map(point).collect();
            out.push(if part["closed"] == true { Shape::closed_line(points, stroke) } else { Shape::line(points, stroke) });
        } else if part["dot"].is_array() {
            out.push(Shape::circle_filled(point(&part["dot"]), n(&part["dot"], 2) * k, colour));
        } else {
            out.push(Shape::circle_stroke(point(&part["ring"]), n(&part["ring"], 2) * k, stroke));
        }
    }
    out
}

pub fn set_up(ctx: &egui::Context, theme_name: &str) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()) + "\\Fonts\\";
    let files = &theme()["font"]["files"];
    let mut base = fonts.families[&FontFamily::Proportional].clone();
    for (name, family) in [("regular", FontFamily::Proportional), ("semibold", strong()), ("mono", FontFamily::Monospace)] {
        let mut list = if family == FontFamily::Monospace { fonts.families[&FontFamily::Monospace].clone() } else { base.clone() };
        if let Ok(raw) = std::fs::read(dir.clone() + files[name].as_str().unwrap_or("")) {
            fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(raw)));
            list.insert(0, name.into());
            if name == "regular" {
                base = list.clone();
            }
        }
        fonts.families.insert(family, list);
    }
    // a folder's name can be Arabic, and the font for paths has no such letters
    if fonts.font_data.contains_key("regular") {
        fonts.families.get_mut(&FontFamily::Monospace).unwrap().push("regular".into());
    }
    ctx.set_fonts(fonts);
    ctx.add_plugin(crate::rtl::Turn::default());
    ctx.set_theme(match theme_name {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    });
    for (t, l) in [(egui::Theme::Light, Look::read("light")), (egui::Theme::Dark, Look::read("dark"))] {
        ctx.style_mut_of(t, |s| {
            let v = &mut s.visuals;
            (v.panel_fill, v.window_fill, v.extreme_bg_color, v.faint_bg_color) = (l.background, l.panel, l.panel, l.raised);
            (v.window_stroke, v.override_text_color) = (Stroke::new(1.0, l.line), None);
            (v.hyperlink_color, v.weak_text_color) = (l.accent, Some(l.soft));
            v.selection.bg_fill = l.selected;
            v.selection.stroke = Stroke::new(1.0, l.accent);
            v.window_corner_radius = CornerRadius::same(8);
            v.menu_corner_radius = CornerRadius::same(8);
            let w = &mut v.widgets;
            for (x, fill, line) in [(&mut w.noninteractive, l.panel, l.line), (&mut w.inactive, l.panel, l.control_line), (&mut w.hovered, l.raised, l.control_line),
                (&mut w.active, l.selected, l.accent), (&mut w.open, l.raised, l.accent)] {
                (x.bg_fill, x.weak_bg_fill, x.bg_stroke, x.fg_stroke) = (fill, fill, Stroke::new(1.0, line), Stroke::new(1.0, l.text));
                (x.corner_radius, x.expansion) = (CornerRadius::same(4), 0.0);
            }
            s.spacing.item_spacing = Vec2::new(8.0, 4.0);
            s.spacing.button_padding = Vec2::new(14.0, 6.0);
            s.spacing.interact_size.y = 36.0;
            s.spacing.scroll = egui::style::ScrollStyle::solid();
            s.spacing.scroll.bar_width = 10.0;
            s.interaction.selectable_labels = false;
            for (style, size, family) in [(egui::TextStyle::Body, BODY, FontFamily::Proportional), (egui::TextStyle::Button, BODY, FontFamily::Proportional),
                (egui::TextStyle::Small, SMALL, FontFamily::Proportional), (egui::TextStyle::Monospace, SMALL, FontFamily::Monospace), (egui::TextStyle::Heading, HEADING, strong())] {
                s.text_styles.insert(style, FontId::new(size, family));
            }
        });
    }
}
