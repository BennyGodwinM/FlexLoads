//! Look and feel: colour palettes, fonts, icon glyphs and the small custom widgets
//! (ribbon buttons, section headers) shared by every panel.

use eframe::egui::{self, Align2, Color32, FontFamily, FontId, Rect, Response, Rounding, Sense, Stroke, Ui, Vec2};
use flexloads_core::envelope::Severity;

/// Icon glyphs from "Segoe MDL2 Assets", the icon font that ships with Windows 10 and 11.
pub mod icon {
    pub const NEW: &str = "\u{E7C3}";
    pub const OPEN: &str = "\u{E8E5}";
    pub const SAVE: &str = "\u{E74E}";
    pub const SAVE_AS: &str = "\u{E792}";
    pub const PLAY: &str = "\u{E768}";
    pub const STOP: &str = "\u{E71A}";
    pub const REPORT: &str = "\u{E9F9}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const HELP: &str = "\u{E897}";
    pub const INFO: &str = "\u{E946}";
    pub const WARNING: &str = "\u{E7BA}";
    pub const ERROR: &str = "\u{EA39}";
    pub const OK: &str = "\u{E930}";
    pub const AIRPLANE: &str = "\u{E709}";
    pub const WING: &str = "\u{E81E}";
    pub const STRUCTURE: &str = "\u{E950}";
    pub const FUEL: &str = "\u{EB42}";
    pub const MASS: &str = "\u{E7B8}";
    pub const AILERON: &str = "\u{E8AB}";
    pub const TAIL: &str = "\u{E7C1}";
    pub const CRITERIA: &str = "\u{E9D5}";
    pub const MISSION: &str = "\u{E707}";
    pub const CHART: &str = "\u{E9D2}";
    pub const DIAGNOSTIC: &str = "\u{E9D9}";
    pub const TABLE: &str = "\u{E8FD}";
    pub const VIEW3D: &str = "\u{F158}";
    pub const ENVELOPE: &str = "\u{E9E9}";
    pub const FLUTTER: &str = "\u{E945}";
    pub const MARGIN: &str = "\u{E8EF}";
    pub const EXPORT: &str = "\u{EDE1}";
    pub const IMPORT: &str = "\u{E8B5}";
    pub const CONNECT: &str = "\u{E71B}";
    pub const CODE: &str = "\u{E943}";
    pub const LEARN: &str = "\u{E7BE}";
    pub const BOOK: &str = "\u{E82D}";
    pub const CHECKLIST: &str = "\u{E9D5}";
    pub const THEME: &str = "\u{E793}";
    pub const FIT: &str = "\u{E9A6}";
    pub const ROTATE: &str = "\u{E7AD}";
    pub const NEXT: &str = "\u{E72A}";
    pub const PREV: &str = "\u{E72B}";
    pub const ADD: &str = "\u{E710}";
    pub const DELETE: &str = "\u{E74D}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const SEARCH: &str = "\u{E721}";
    pub const LAYERS: &str = "\u{E81E}";
    pub const TARGET: &str = "\u{E7B7}";
    pub const VALIDATE: &str = "\u{E73E}";
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub window: Color32,
    pub panel: Color32,
    pub panel_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub title_bar: Color32,
    pub title_text: Color32,
    pub hover: Color32,
    pub view_top: Color32,
    pub view_bottom: Color32,
    #[allow(dead_code)]
    pub grid: Color32,
    pub ok: Color32,
    pub info: Color32,
    pub warn: Color32,
    pub error: Color32,
}

impl Theme {
    pub fn new(dark: bool) -> Theme {
        if dark {
            // OLED palette: the large surfaces are true black (those pixels are off on an OLED
            // panel). Surfaces are told apart by thin borders, and only controls get a lifted fill.
            Theme {
                dark,
                window: Color32::from_rgb(0x00, 0x00, 0x00),
                panel: Color32::from_rgb(0x00, 0x00, 0x00),
                panel_alt: Color32::from_rgb(0x0c, 0x0e, 0x12),
                border: Color32::from_rgb(0x26, 0x2c, 0x36),
                text: Color32::from_rgb(0xe8, 0xec, 0xf2),
                muted: Color32::from_rgb(0x8d, 0x98, 0xa8),
                accent: Color32::from_rgb(0x4c, 0x9a, 0xff),
                accent_soft: Color32::from_rgb(0x0e, 0x2a, 0x54),
                title_bar: Color32::from_rgb(0x00, 0x00, 0x00),
                title_text: Color32::from_rgb(0xe8, 0xec, 0xf2),
                hover: Color32::from_rgb(0x16, 0x1c, 0x26),
                view_top: Color32::from_rgb(0x08, 0x0c, 0x12),
                view_bottom: Color32::from_rgb(0x00, 0x00, 0x00),
                grid: Color32::from_rgb(0x1c, 0x22, 0x2c),
                ok: Color32::from_rgb(0x3d, 0xd6, 0x8c),
                info: Color32::from_rgb(0x6a, 0xb0, 0xff),
                warn: Color32::from_rgb(0xff, 0xb2, 0x3d),
                error: Color32::from_rgb(0xff, 0x6b, 0x5e),
            }
        } else {
            Theme {
                dark,
                window: Color32::from_rgb(0xee, 0xf1, 0xf5),
                panel: Color32::from_rgb(0xff, 0xff, 0xff),
                panel_alt: Color32::from_rgb(0xf5, 0xf7, 0xfa),
                border: Color32::from_rgb(0xd0, 0xd7, 0xe0),
                text: Color32::from_rgb(0x1f, 0x29, 0x33),
                muted: Color32::from_rgb(0x66, 0x73, 0x82),
                accent: Color32::from_rgb(0x1f, 0x5f, 0xb4),
                accent_soft: Color32::from_rgb(0xdc, 0xe9, 0xfa),
                title_bar: Color32::from_rgb(0x1c, 0x34, 0x57),
                title_text: Color32::from_rgb(0xf4, 0xf7, 0xfb),
                hover: Color32::from_rgb(0xe6, 0xee, 0xf8),
                view_top: Color32::from_rgb(0xc9, 0xd8, 0xea),
                view_bottom: Color32::from_rgb(0xf6, 0xf8, 0xfb),
                grid: Color32::from_rgb(0xd0, 0xd7, 0xe0),
                ok: Color32::from_rgb(0x18, 0x79, 0x4e),
                info: Color32::from_rgb(0x1f, 0x5f, 0xb4),
                warn: Color32::from_rgb(0xb5, 0x5d, 0x08),
                error: Color32::from_rgb(0xb4, 0x23, 0x18),
            }
        }
    }

    pub fn severity(&self, s: Severity) -> (Color32, &'static str) {
        match s {
            Severity::Ok => (self.ok, icon::OK),
            Severity::Info => (self.info, icon::INFO),
            Severity::Warning => (self.warn, icon::WARNING),
            Severity::Error => (self.error, icon::ERROR),
        }
    }

    /// Applies the palette to egui's built-in widgets.
    pub fn apply(&self, ctx: &egui::Context) {
        let mut v = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = self.panel;
        v.window_fill = if self.dark { Color32::from_rgb(0x07, 0x09, 0x0c) } else { self.panel };
        v.extreme_bg_color = if self.dark { Color32::BLACK } else { Color32::WHITE };
        v.faint_bg_color = self.panel_alt;
        v.override_text_color = Some(self.text);
        v.selection.bg_fill = self.accent_soft;
        v.selection.stroke = Stroke::new(1.0_f32, self.accent);
        v.hyperlink_color = self.accent;
        v.window_stroke = Stroke::new(1.0_f32, self.border);
        v.window_rounding = Rounding::same(6.0);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text);
        v.widgets.inactive.bg_fill = self.panel_alt;
        v.widgets.inactive.weak_bg_fill = self.panel_alt;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.border);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text);
        v.widgets.hovered.bg_fill = self.hover;
        v.widgets.hovered.weak_bg_fill = self.hover;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.accent);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text);
        v.widgets.active.bg_fill = self.accent_soft;
        v.widgets.active.weak_bg_fill = self.accent_soft;
        v.widgets.active.fg_stroke = Stroke::new(1.0_f32, self.text);
        v.widgets.open.bg_fill = self.panel_alt;
        v.widgets.open.weak_bg_fill = self.panel_alt;
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.rounding = Rounding::same(3.0);
        }
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.spacing.item_spacing = egui::vec2(6.0, 5.0);
            s.spacing.button_padding = egui::vec2(8.0, 3.0);
            s.spacing.interact_size.y = 22.0;
            s.spacing.scroll = egui::style::ScrollStyle::solid();
            s.spacing.scroll.bar_width = 10.0;
            s.interaction.tooltip_delay = 0.35;
        });
    }
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

/// Installs Segoe UI (text) and Segoe MDL2 Assets (icons) from the Windows font folder.
/// Returns false when the icon font is missing; icons then fall back to text labels.
pub fn install_fonts(ctx: &egui::Context) -> bool {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::env::var("WINDIR").map(|w| format!("{}\\Fonts", w)).unwrap_or_else(|_| "C:\\Windows\\Fonts".into());
    let mut load = |file: &str, name: &str| -> bool {
        match std::fs::read(format!("{}\\{}", dir, file)) {
            Ok(bytes) => {
                fonts.font_data.insert(name.to_owned(), egui::FontData::from_owned(bytes));
                true
            }
            Err(_) => false,
        }
    };
    let has_text = load("segoeui.ttf", "segoe");
    let has_bold = load("seguisb.ttf", "segoe_semibold");
    let has_mono = load("consola.ttf", "consolas");
    let has_icons = load("segmdl2.ttf", "icons");
    if has_text {
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "segoe".to_owned());
    }
    if has_mono {
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "consolas".to_owned());
    }
    let fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut bold = fallback.clone();
    if has_bold {
        bold.insert(0, "segoe_semibold".to_owned());
    }
    fonts.families.insert(FontFamily::Name("bold".into()), bold);
    let mut icons = fallback;
    if has_icons {
        icons.insert(0, "icons".to_owned());
    }
    fonts.families.insert(FontFamily::Name("icons".into()), icons);
    // Icon glyphs also resolve inside ordinary text (button captions), as a last fallback.
    if has_icons {
        for family in [FontFamily::Proportional, FontFamily::Name("bold".into())] {
            if let Some(list) = fonts.families.get_mut(&family) {
                list.push("icons".to_owned());
            }
        }
    }
    ctx.set_fonts(fonts);
    ctx.style_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles.insert(Body, FontId::new(13.5, FontFamily::Proportional));
        s.text_styles.insert(Button, FontId::new(13.5, FontFamily::Proportional));
        s.text_styles.insert(Small, FontId::new(11.5, FontFamily::Proportional));
        s.text_styles.insert(Heading, FontId::new(18.0, FontFamily::Name("bold".into())));
        s.text_styles.insert(Monospace, FontId::new(12.5, FontFamily::Monospace));
    });
    has_icons
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Large ribbon button: icon on top, caption below.
pub fn ribbon_button(ui: &mut Ui, th: &Theme, glyph: &str, label: &str, tip: &str, enabled: bool, primary: bool) -> bool {
    let galley = ui.painter().layout(label.to_owned(), FontId::proportional(12.0), th.text, 86.0);
    let width = (galley.size().x + 14.0).max(58.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 66.0), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    if enabled && resp.hovered() {
        p.rect(rect, Rounding::same(4.0), if resp.is_pointer_button_down_on() { th.accent_soft } else { th.hover }, Stroke::new(1.0_f32, th.border));
    }
    let (ic, tc) = if !enabled {
        (th.muted.gamma_multiply(0.55), th.muted.gamma_multiply(0.7))
    } else if primary {
        (th.ok, th.text)
    } else {
        (th.accent, th.text)
    };
    p.text(rect.center_top() + Vec2::new(0.0, 19.0), Align2::CENTER_CENTER, glyph, icon_font(24.0), ic);
    let lines = label.split('\n').count();
    let y0 = if lines > 1 { 43.0 } else { 49.0 };
    for (i, line) in label.split('\n').enumerate() {
        p.text(rect.center_top() + Vec2::new(0.0, y0 + 13.0 * i as f32), Align2::CENTER_CENTER, line, FontId::proportional(12.0), tc);
    }
    let resp = if tip.is_empty() { resp } else { resp.on_hover_text(tip) };
    enabled && resp.clicked()
}

/// Small icon-only tool button (viewport toolbar, list editors).
pub fn tool_button(ui: &mut Ui, th: &Theme, glyph: &str, tip: &str, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    let p = ui.painter();
    if active || resp.hovered() {
        p.rect(rect, Rounding::same(4.0), if active { th.accent_soft } else { th.hover }, Stroke::new(1.0_f32, if active { th.accent } else { th.border }));
    }
    p.text(rect.center(), Align2::CENTER_CENTER, glyph, icon_font(15.0), if active { th.accent } else { th.text });
    resp.on_hover_text(tip)
}

/// Caption under a ribbon group plus the separator to its right.
pub fn ribbon_group(ui: &mut Ui, th: &Theme, caption: &str, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            add(ui);
        });
        let w = ui.min_rect().width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 15.0), Sense::hover());
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, caption, FontId::proportional(11.0), th.muted);
    });
    let (rect, _) = ui.allocate_exact_size(Vec2::new(9.0, 80.0), Sense::hover());
    ui.painter().line_segment([rect.center_top() + Vec2::new(0.0, 4.0), rect.center_bottom() - Vec2::new(0.0, 4.0)], Stroke::new(1.0_f32, th.border));
}

/// Flat panel title bar ("Model", "Properties", ...).
pub fn panel_title(ui: &mut Ui, th: &Theme, glyph: &str, title: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect.expand2(Vec2::new(8.0, 0.0)), Rounding::ZERO, th.panel_alt);
    p.line_segment([rect.left_bottom() - Vec2::new(8.0, 0.0), rect.right_bottom() + Vec2::new(8.0, 0.0)], Stroke::new(1.0_f32, th.border));
    p.text(rect.left_center() + Vec2::new(2.0, 0.0), Align2::LEFT_CENTER, glyph, icon_font(14.0), th.accent);
    p.text(rect.left_center() + Vec2::new(24.0, 0.0), Align2::LEFT_CENTER, title, bold(13.0), th.text);
}

pub fn section(ui: &mut Ui, th: &Theme, title: &str) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
    ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, title, bold(12.5), th.accent);
    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0_f32, th.border));
    ui.add_space(2.0);
}

/// Classic CAE rainbow: blue (0) - cyan - green - yellow - red (1).
pub fn rainbow(t: f32) -> Color32 {
    let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
    let (r, g, b) = if t < 0.25 {
        (0.0, 4.0 * t, 1.0)
    } else if t < 0.5 {
        (0.0, 1.0, 1.0 - 4.0 * (t - 0.25))
    } else if t < 0.75 {
        (4.0 * (t - 0.5), 1.0, 0.0)
    } else {
        (1.0, 1.0 - 4.0 * (t - 0.75), 0.0)
    };
    Color32::from_rgb((r * 235.0 + 10.0) as u8, (g * 225.0 + 10.0) as u8, (b * 235.0 + 10.0) as u8)
}

pub fn shade(c: Color32, f: f32) -> Color32 {
    let f = f.clamp(0.0, 1.3);
    Color32::from_rgb((c.r() as f32 * f).min(255.0) as u8, (c.g() as f32 * f).min(255.0) as u8, (c.b() as f32 * f).min(255.0) as u8)
}

pub fn gradient_rect(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Engineering number formatting for tables and legends.
pub fn eng(v: f64) -> String {
    if v.is_nan() {
        return "-".into();
    }
    let a = v.abs();
    if a == 0.0 {
        "0".into()
    } else if a >= 1.0e6 {
        format!("{:.3}e6", v / 1.0e6)
    } else if a >= 1000.0 {
        format!("{:.0}", v)
    } else if a >= 10.0 {
        format!("{:.1}", v)
    } else if a >= 0.1 {
        format!("{:.2}", v)
    } else {
        format!("{:.3e}", v)
    }
}
