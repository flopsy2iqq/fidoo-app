//! The look of the app: a grey keyboard with one white key in it.
//! White marks what is chosen or matters most. The only colours are those of the backlight itself.

use crate::keycodes::Legend;
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Layout,
    Painter, Pos2, Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    epaint::text::VariationCoords, pos2, vec2,
};
use std::sync::Arc;

const fn grey(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const BACK: Color32 = grey(0x17181B);
pub const PANEL: Color32 = grey(0x1F2024);
pub const CASE: Color32 = grey(0x0E0F11);
pub const LINE: Color32 = grey(0x303238);
pub const CAP: Color32 = grey(0x2C2E33);
pub const CAP_HOVER: Color32 = grey(0x3A3C42);
pub const TEXT: Color32 = grey(0xF2F2F3);
pub const MUTED: Color32 = grey(0x92949B);
pub const INK: Color32 = grey(0x17181B);
/// Only for failures.
pub const RED: Color32 = grey(0xE5675B);

const WHITE_EDGE: Color32 = grey(0xA6A8AF);

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}

pub fn normal(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn install(ctx: &egui::Context) {
    let onest = |weight: f32| {
        let tweak = FontTweak { coords: VariationCoords::new([(b"wght", weight)]), ..Default::default() };
        Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/Onest.ttf")).tweak(tweak))
    };
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("onest".into(), onest(420.0));
    fonts.font_data.insert("onest-strong".into(), onest(620.0));
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with = |first: &str| [first.to_owned()].into_iter().chain(fallback.iter().cloned()).collect();
    fonts.families.insert(FontFamily::Proportional, with("onest"));
    fonts.families.insert(FontFamily::Name("strong".into()), with("onest-strong"));
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        use egui::TextStyle::*;
        style.text_styles = [
            (Heading, strong(19.0)),
            (Body, normal(14.0)),
            (Button, normal(14.0)),
            (Small, normal(12.0)),
            (Monospace, FontId::monospace(12.5)),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 30.0;
        style.interaction.selectable_labels = false;
        let v = &mut style.visuals;
        v.panel_fill = BACK;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::same(10);

        v.menu_corner_radius = CornerRadius::same(8);
        v.extreme_bg_color = CASE;
        v.faint_bg_color = PANEL;
        v.override_text_color = Some(TEXT);
        v.weak_text_color = Some(MUTED);
        v.hyperlink_color = TEXT;
        v.selection.bg_fill = LINE;
        v.selection.stroke = Stroke::new(1.0, TEXT);
        for (w, fill) in [
            (&mut v.widgets.noninteractive, PANEL),
            (&mut v.widgets.inactive, CAP),
            (&mut v.widgets.hovered, CAP_HOVER),
            (&mut v.widgets.active, CAP_HOVER),
            (&mut v.widgets.open, CAP_HOVER),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::NONE;
            w.corner_radius = CornerRadius::same(6);
            w.expansion = 0.0;
        }
    });
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(strong(16.0)));
}

pub fn muted(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.label(RichText::new(text).color(MUTED).size(13.0))
}

/// Outline for people who move around with the Tab key.
fn focus_ring(ui: &Ui, r: &Response, rect: Rect, radius: f32) {
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand(3.0), radius + 3.0, Stroke::new(1.5, TEXT), StrokeKind::Middle);
    }
}

/// The body of a key: a flat face over a darker lower edge. Returns the face, which sinks when pressed.
fn body(p: &Painter, rect: Rect, face: Color32, edge: Color32, down: bool) -> Rect {
    let drop = (rect.height() * 0.09).clamp(2.0, 14.0);
    let radius = (rect.height() * 0.15).clamp(4.0, 26.0);
    let sunk = if down { drop * 0.7 } else { 0.0 };
    let top = Rect::from_min_max(pos2(rect.left(), rect.top() + sunk), pos2(rect.right(), rect.bottom() - drop + sunk));
    p.rect_filled(Rect::from_min_max(top.min, rect.max), radius, edge);
    p.rect_filled(top, radius, face);
    top
}

fn pressable(ui: &mut Ui, size: Vec2) -> (Rect, Response) {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    (rect, r.on_hover_cursor(CursorIcon::PointingHand))
}

/// A button shaped like a key with its text in the middle.
fn button(ui: &mut Ui, text: &str, on: bool, height: f32, padding: f32) -> Response {
    let ink = if on { INK } else { TEXT };
    let size = if height < 32.0 { 12.5 } else { 13.5 };
    let g = ui.painter().layout_no_wrap(text.into(), strong(size), ink);
    let (rect, r) = pressable(ui, vec2((g.size().x + 2.0 * padding).max(height), height));
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), text));
    let (face, edge) = match (on, r.hovered()) {
        (true, false) => (TEXT, WHITE_EDGE),
        (true, true) => (Color32::WHITE, WHITE_EDGE),
        (false, false) => (CAP, shade(CAP, 0.62)),
        (false, true) => (CAP_HOVER, shade(CAP_HOVER, 0.62)),
    };
    let top = body(ui.painter(), rect, face, edge, r.is_pointer_button_down_on());
    ui.painter().galley(top.center() - g.size() / 2.0, g, ink);
    focus_ring(ui, &r, rect, 6.0);
    r
}

/// The one button that matters most on the screen.
pub fn primary(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, true, 36.0, 16.0)
}

pub fn quiet(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, false, 36.0, 14.0)
}

/// A small key that is white while its option is on.
pub fn toggle(ui: &mut Ui, text: &str, on: bool) -> Response {
    button(ui, text, on, 30.0, 10.0)
}

/// Text that acts as a button.
pub fn link(ui: &mut Ui, text: &str) -> Response {
    let r = ui.add(egui::Label::new(RichText::new(text).color(MUTED).underline()).sense(Sense::click()));
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// One of several pages or groups. The current one is underlined.
pub fn tab(ui: &mut Ui, text: &str, on: bool, size: f32) -> Response {
    let ink = if on { TEXT } else { MUTED };
    let font = if on { strong(size) } else { normal(size) };
    // Room for the bold text is kept, so the row does not shift when another tab is chosen.
    let width = ui.painter().layout_no_wrap(text.into(), strong(size), ink).size().x;
    let (rect, r) = pressable(ui, vec2(width + 2.0, size * 2.3));
    r.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), on, text));
    let ink = if r.hovered() { TEXT } else { ink };
    let g = ui.painter().layout_no_wrap(text.into(), font, ink);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, ink);
    if on {
        let y = rect.bottom() - 1.0;
        ui.painter().hline(rect.left()..=rect.right(), y, Stroke::new(2.0, TEXT));
    }
    focus_ring(ui, &r, rect, 2.0);
    r
}

/// Asks for the next picture of an animation: smooth in front of the user, slow in the background.
pub fn animate(ctx: &egui::Context) {
    let wait = if ctx.input(|i| i.focused) { 33 } else { 150 };
    ctx.request_repaint_after(std::time::Duration::from_millis(wait));
}

/// A thin line across the whole width.
pub fn rule(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, LINE));
}

/// A labelled slider over a byte range. Returns true while it is being changed.
pub fn slider(ui: &mut Ui, label: &str, value: &mut u8, max: u8) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        let percent = format!("{}%", (*value as u32 * 100 + max as u32 / 2) / max as u32);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| muted(ui, percent));
    });
    strip(ui, value, max, label, 4.0, |p, r, at| {
        p.rect_filled(r, 2, CAP);
        p.rect_filled(Rect::from_min_max(r.min, pos2(at, r.max.y)), 2, MUTED);
    })
}

/// A strip with a handle. `paint` draws the track; it is also given the handle position.
pub fn strip(
    ui: &mut Ui,
    value: &mut u8,
    max: u8,
    name: &str,
    height: f32,
    paint: impl Fn(&Painter, Rect, f32),
) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 6.0, height));
    let before = *value;
    if let Some(p) = r.interact_pointer_pos() {
        let part = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
        *value = (part * max as f32).round() as u8;
    }
    if r.has_focus() {
        let step = (max / 20).max(1);
        ui.input(|i| {
            if i.key_pressed(egui::Key::ArrowRight) {
                *value = value.saturating_add(step).min(max);
            }
            if i.key_pressed(egui::Key::ArrowLeft) {
                *value = value.saturating_sub(step);
            }
        });
    }
    let at = track.left() + track.width() * (*value).min(max) as f32 / max as f32;
    paint(ui.painter(), track, at);
    let handle = Rect::from_center_size(pos2(at, track.center().y), vec2(6.0, 20.0));
    ui.painter().rect_filled(handle.expand(2.0), 4, BACK);
    ui.painter().rect_filled(handle, 2, if r.hovered() || r.dragged() { Color32::WHITE } else { TEXT });
    focus_ring(ui, &r, handle, 2.0);
    r.widget_info(|| WidgetInfo::slider(ui.is_enabled(), *value as f64, name));
    *value != before
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone {
    Grey,
    /// Does nothing of its own here.
    Dim,
    /// Chosen.
    White,
    /// Lit from below by an LED of this colour.
    Lit(Color32),
}

/// A keycap with its legends in the corners, the way they are printed on real keys.
pub struct Cap<'a> {
    pub legend: &'a Legend,
    pub tone: Tone,
    pub hovered: bool,
    pub down: bool,
}

impl Cap<'_> {
    pub fn paint(&self, p: &Painter, rect: Rect) {
        let u = rect.height();
        let (face, edge, ink) = match self.tone {
            Tone::Grey if self.hovered => (CAP_HOVER, shade(CAP_HOVER, 0.62), TEXT),
            Tone::Grey => (CAP, shade(CAP, 0.62), TEXT),
            Tone::Dim if self.hovered => (CAP, shade(CAP, 0.62), MUTED),
            Tone::Dim => (PANEL, shade(PANEL, 0.75), MUTED.gamma_multiply(0.55)),
            Tone::White => (TEXT, WHITE_EDGE, INK),
            Tone::Lit(c) => {
                let radius = CornerRadius::same((u * 0.15) as u8);
                let blur = (u * 0.26) as u8;
                let glow = egui::Shadow { offset: [0, 0], blur, spread: 1, color: c.gamma_multiply(0.6) };
                p.add(glow.as_shape(rect, radius));
                p.rect_filled(rect.expand(1.0), radius, c.gamma_multiply(0.85));
                (PANEL, shade(PANEL, 0.6), c.lerp_to_gamma(Color32::WHITE, 0.3))
            }
        };
        let top = body(p, rect, face, edge, self.down);
        let pad = vec2((u * 0.15).max(5.0), (u * 0.1).max(3.0));
        let inner = top.shrink2(pad);
        let soft = ink.gamma_multiply(0.62);

        let single = self.legend.main.chars().count() == 1;
        let size = if single { (u * 0.29).max(12.5) } else { (u * 0.215).max(10.5) };
        let alone = self.legend.small.is_empty();
        let spare = if self.legend.alt.is_empty() { 0.0 } else { u * 0.24 };
        let main = fitted(p, &self.legend.main, strong(size), ink, inner.width() - spare);
        // On flat keys there is no room for corners, so a lone legend sits in the middle of the height.
        let y = if u < 41.0 && alone { top.center().y - main.size().y / 2.0 } else { inner.top() };
        p.galley(pos2(inner.left(), y), main, ink);
        if !self.legend.alt.is_empty() && u >= 30.0 {
            let alt = p.layout_no_wrap(self.legend.alt.clone(), normal((u * 0.2).max(10.0)), soft);
            p.galley(pos2(inner.right() - alt.size().x, inner.top() + u * 0.02), alt, soft);
        }
        if !alone {
            let small = fitted(p, &self.legend.small, normal((u * 0.17).max(9.0)), soft, inner.width());
            p.galley(pos2(inner.left(), inner.bottom() - small.size().y), small, soft);
        }
    }
}

/// Lays text out, shrinking it until it fits the width.
pub fn fitted(p: &Painter, text: &str, font: FontId, colour: Color32, width: f32) -> Arc<egui::Galley> {
    let g = p.layout_no_wrap(text.into(), font.clone(), colour);
    if g.size().x <= width || width <= 0.0 {
        return g;
    }
    let size = (font.size * width / g.size().x).max(7.0);
    p.layout_no_wrap(text.into(), FontId::new(size, font.family), colour)
}

/// The sign of the app: the white key with an F.
pub fn sign(ui: &mut Ui, side: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(side * 0.92, side), Sense::hover());
    let top = body(ui.painter(), rect, TEXT, WHITE_EDGE, false);
    let k = top.width() / 164.0;
    let at = |x: f32, y: f32| pos2(top.left() + (34.0 + x) * k, top.top() + (34.0 + y) * k);
    for (a, b) in [((0.0, 0.0), (17.0, 76.0)), ((0.0, 0.0), (54.0, 15.0)), ((0.0, 32.0), (49.0, 47.0))] {
        ui.painter().rect_filled(Rect::from_min_max(at(a.0, a.1), at(b.0, b.1)), 0, INK);
    }
}

/// A wide key that leads out of the app: name on top, address below.
pub fn way_out(ui: &mut Ui, name: &str, address: &str, white: bool, width: f32) -> Response {
    let (rect, r) = pressable(ui, vec2(width, 92.0));
    r.widget_info(|| WidgetInfo::labeled(Role::Link, true, name));
    let (face, edge, ink) = match (white, r.hovered()) {
        (true, false) => (TEXT, WHITE_EDGE, INK),
        (true, true) => (Color32::WHITE, WHITE_EDGE, INK),
        (false, false) => (CAP, shade(CAP, 0.62), TEXT),
        (false, true) => (CAP_HOVER, shade(CAP_HOVER, 0.62), TEXT),
    };
    let top = body(ui.painter(), rect, face, edge, r.is_pointer_button_down_on()).shrink2(vec2(18.0, 13.0));
    ui.painter().text(top.left_top(), egui::Align2::LEFT_TOP, name, strong(20.0), ink);
    let soft = ink.gamma_multiply(0.65);
    let g = fitted(ui.painter(), address, normal(13.5), soft, top.width());
    ui.painter().galley(Pos2::new(top.left(), top.bottom() - g.size().y), g, soft);
    focus_ring(ui, &r, rect, 13.0);
    r
}

pub fn shade(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (v as f32 * k) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

pub fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn square(side: f32) -> Vec2 {
    Vec2::splat(side)
}
