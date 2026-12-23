//! Lighting: pick an effect from miniatures, set brightness, speed and colour.

use super::keyboard::{self, Look, Scene};
use super::motion::{ease, progress};
use super::theme::*;
use crate::app::{App, Link, Work};
use crate::board::{Fx, FxGroup, Model};
use crate::draft::Light;
use crate::effects::{self, LampKind};
use crate::i18n::tr;
use crate::via::channel;
use eframe::egui::{
    self, Align, Color32, CursorIcon, Painter, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

#[derive(Default)]
pub struct LightPage {
    group: Option<FxGroup>,
    lamp: bool,
    /// The list has already been scrolled to the current effect.
    found: bool,
    /// The effect on the screen, the one before it and when they changed places.
    shown: Option<(u8, u8, f64)>,
}

const SIDE: f32 = 280.0;
/// A moment at which every effect has something to show. Resting miniatures are frozen here.
const STILL: f32 = 5.3;

/// Ready colours: hue and saturation as the keyboard stores them.
const SWATCHES: [(u8, u8); 10] =
    [(0, 0), (0, 255), (14, 255), (28, 230), (60, 255), (85, 255), (118, 230), (145, 255), (178, 230), (222, 200)];

fn lamp_kind(model: Model, effect: u8) -> LampKind {
    use LampKind::*;
    match (model, effect) {
        (Model::Qk61V1, 1) => Solid,
        (Model::Qk61V1, 2..=5) => Breathe,
        (Model::Qk61V1, 6..=8) => Cycle,
        (Model::Qk61V1, _) => Rainbow,
        (_, 1) => Rainbow,
        (_, 2) => Wave,
        (_, 3) => Cycle,
        (_, 4) => Breathe,
        _ => Solid,
    }
}

/// Screens show dark colours much darker than LEDs do, so the preview is lifted.
fn seen(brightness: u8, max: u8) -> f32 {
    (brightness as f32 / max as f32).clamp(0.0, 1.0).powf(0.5)
}

/// The same colour, calmer: for miniatures that nobody is looking at.
fn resting(c: Color32) -> Color32 {
    let grey = c.r() as f32 * 0.3 + c.g() as f32 * 0.55 + c.b() as f32 * 0.15;
    let mix = |v: u8| ((v as f32 * 0.45 + grey * 0.55) * 0.62) as u8;
    Color32::from_rgb(mix(c.r()), mix(c.g()), mix(c.b()))
}

impl App {
    /// The keyboard as it glows right now.
    pub fn glowing_keyboard(&mut self, ui: &mut Ui, work: &Work, width: f32) {
        let time = ui.input(|i| i.time);
        let seconds = time as f32;
        let light = work.draft.light().unwrap_or_default();
        let fx = work.board.effect(light.effect);
        let value = seen(light.brightness, work.board.max_brightness);
        let mut colours = effects::frame(fx, light, value, &work.spots, seconds);
        // One effect melts into the next.
        let shown = self.light.shown.get_or_insert((light.effect, light.effect, f64::NEG_INFINITY));
        if shown.0 != light.effect {
            *shown = (light.effect, shown.0, time);
        }
        if let Some(part) = progress(ui.ctx(), shown.2, 0.35) {
            let before = effects::frame(work.board.effect(shown.1), light, value, &work.spots, seconds);
            for (c, was) in colours.iter_mut().flatten().zip(before.iter().flatten()) {
                *c = (*was as f32 + (*c as f32 - *was as f32) * ease(part)) as u8;
            }
        }
        let lamp = work.board.lamp.as_ref().zip(work.draft.lamp()).map(|(l, now)| {
            let kind = lamp_kind(work.board.model, now.effect);
            let look = effects::Lamp { kind, speed: now.speed as f32 / l.max_speed as f32 };
            let value = seen(now.brightness, l.max_brightness);
            move |x: f32| rgb(effects::lamp(now.effect as usize, look, now, value, x, seconds))
        });
        let strip = lamp.as_ref().map(|f| f as &dyn Fn(f32) -> Color32);
        let names = work.names();
        let held = self.held(work);
        let scene = Scene { strip, held: &held, wave: self.wave(ui.ctx()), ..Default::default() };
        keyboard::show(ui, &work.board, width, scene, |i| {
            let code = work.draft.base().layers[0][work.board.cell(&work.board.keys[i])];
            let c = rgb(colours[i]);
            let lit = c.r().max(c.g()).max(c.b()) > 12;
            Look { legend: names.legend(code), tone: if lit { Tone::Lit(c) } else { Tone::Dim }, changed: false }
        });
        if fx.is_animated() || work.draft.lamp().is_some_and(|l| l.effect > 0) {
            animate(ui.ctx());
        }
    }

    pub fn light_panel(&mut self, ui: &mut Ui, work: &mut Work) {
        let Some(mut light) = work.draft.light() else {
            title(ui, tr("Подсветка недоступна", "No lighting control"));
            muted(
                ui,
                tr(
                    "Прошивка этой клавиатуры не отдаёт настройки подсветки.",
                    "This firmware does not share its light settings.",
                ),
            );
            return;
        };
        let has_lamp = work.draft.lamp().is_some();
        self.light.lamp &= has_lamp;
        let size = ui.available_size();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let left = size.x - SIDE - 40.0;
            ui.allocate_ui(vec2(left, size.y), |ui| {
                ui.set_width(left);
                ui.vertical(
                    |ui| if self.light.lamp { self.lamp_effects(ui, work) } else { self.effects(ui, work, &mut light) },
                );
            });
            ui.add_space(40.0);
            ui.allocate_ui(vec2(SIDE, size.y), |ui| {
                ui.set_width(SIDE);
                ui.vertical(|ui| self.light_controls(ui, work, &mut light, has_lamp));
            });
        });
        if Some(light) != work.draft.light() {
            work.draft.set_light(light);
            self.send_light(work, channel::BACKLIGHT, light);
        }
    }

    fn effects(&mut self, ui: &mut Ui, work: &Work, light: &mut Light) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            let row = Tabs::new(ui, "effects", 13.5);
            if row.tab(ui, tr("Все", "All"), self.light.group.is_none()).clicked() {
                self.light.group = None;
            }
            for g in FxGroup::ALL {
                if row.tab(ui, g.name(), self.light.group == Some(g)).clicked() {
                    self.light.group = Some(g);
                }
            }
        });
        ui.add_space(6.0);
        let list: Vec<(u8, Fx)> = (0..).zip(work.board.effects.iter().copied()).collect();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let room = ui.available_width() - 14.0;
            let gap = 14.0;
            let columns = ((room + gap) / 160.0).floor().max(1.0);
            let width = ((room - (columns - 1.0) * gap) / columns).floor();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(gap, gap);
                for (n, fx) in list.into_iter().filter(|(_, f)| self.light.group.is_none_or(|g| f.group() == g)) {
                    let on = light.effect == n;
                    let r = miniature(ui, work, fx, *light, on, width);
                    if on && !std::mem::replace(&mut self.light.found, true) {
                        r.scroll_to_me(Some(Align::Center));
                    }
                    if r.clicked() {
                        light.effect = n;
                    }
                }
            });
        });
    }

    fn lamp_effects(&mut self, ui: &mut Ui, work: &mut Work) {
        let (Some(mut now), Some(lamp)) = (work.draft.lamp(), work.board.lamp.as_ref()) else { return };
        let seconds = ui.input(|i| i.time) as f32;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
            for (n, (ru, en)) in (0u8..).zip(lamp.effects) {
                let look = effects::Lamp { kind: lamp_kind(work.board.model, n), speed: 0.4 };
                let r = tile(ui, tr(ru, en), now.effect == n, vec2(150.0, 40.0), |p, area, live| {
                    let bar = Rect::from_center_size(area.center(), vec2(area.width() - 24.0, 8.0));
                    let part = bar.width() / 24.0;
                    for i in 0..24 {
                        let x = (i as f32 + 0.5) / 24.0;
                        let time = if live { seconds } else { STILL };
                        let c = rgb(effects::lamp(n as usize, look, now, 1.0, x, time));
                        let c = match (n, live) {
                            (0, _) => CAP,
                            (_, true) => c,
                            _ => resting(c),
                        };
                        let min = pos2(bar.left() + i as f32 * part, bar.top());
                        p.rect_filled(Rect::from_min_size(min, vec2(part + 0.5, bar.height())), 0, c);
                    }
                });
                if r.clicked() {
                    now.effect = n;
                }
            }
        });
        if Some(now) != work.draft.lamp() {
            work.draft.set_lamp(now);
            self.send_light(work, channel::LAMP, now);
        }
    }

    fn light_controls(&mut self, ui: &mut Ui, work: &mut Work, light: &mut Light, has_lamp: bool) {
        if has_lamp {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 20.0;
                let row = Tabs::new(ui, "lights", 13.5);
                if row.tab(ui, tr("Под клавишами", "Under the keys"), !self.light.lamp).clicked() {
                    self.light.lamp = false;
                }
                let under = work.board.model == Model::Qk61V1;
                let strip = if under { tr("Нижний свет", "Underglow") } else { tr("Индикатор", "Indicator") };
                if row.tab(ui, strip, self.light.lamp).clicked() {
                    self.light.lamp = true;
                }
            });
            ui.add_space(6.0);
        }
        let limits = work.board.lamp.as_ref().map(|l| (l.max_brightness, l.max_speed));
        if let (true, Some(mut lamp), Some((bright, fast))) = (self.light.lamp, work.draft.lamp(), limits) {
            let kind = lamp_kind(work.board.model, lamp.effect);
            let colour = lamp.effect > 0 && !matches!(kind, LampKind::Rainbow | LampKind::Cycle);
            sliders(ui, &mut lamp, bright, fast, colour);
            if Some(lamp) != work.draft.lamp() {
                work.draft.set_lamp(lamp);
                self.send_light(work, channel::LAMP, lamp);
            }
        } else {
            let colour = work.board.effect(light.effect).uses_colour();
            sliders(ui, light, work.board.max_brightness, 255, colour);
        }
        ui.add_space(8.0);
        if self.link != Link::Cable {
            muted(ui, tr(
                "Это предпросмотр. Через донгл клавиатура настройки не принимает: подключите кабель, и их можно будет записать.",
                "This is a preview. The keyboard takes no settings over the dongle: plug in the cable to write them.",
            ));
        } else if work.light_before != (work.draft.light(), work.draft.lamp())
            && link(ui, tr("Вернуть подсветку, какой была", "Put the lighting back as it was")).clicked()
        {
            let (keys, lamp) = work.light_before;
            if let Some(l) = keys {
                *light = l;
            }
            if let Some(l) = lamp {
                work.draft.set_lamp(l);
                self.send_light(work, channel::LAMP, l);
            }
        }
    }
}

fn sliders(ui: &mut Ui, l: &mut Light, max_brightness: u8, max_speed: u8, colour: bool) {
    ui.spacing_mut().item_spacing.y = 4.0;
    slider(ui, tr("Яркость", "Brightness"), &mut l.brightness, max_brightness);
    ui.add_space(8.0);
    slider(ui, tr("Скорость", "Speed"), &mut l.speed, max_speed);
    ui.add_space(8.0);
    ui.label(tr("Цвет", "Colour"));
    if !colour {
        muted(ui, tr("Этот режим сам выбирает цвета.", "This mode picks its own colours."));
        return;
    }
    strip(ui, &mut l.hue, 255, tr("Оттенок", "Hue"), 10.0, |p, r, _| {
        gradient(p, r, |t| effects::hsv(t * 255.0, 255.0, 1.0));
    });
    let hue = l.hue as f32;
    strip(ui, &mut l.sat, 255, tr("Насыщенность", "Saturation"), 10.0, |p, r, _| {
        gradient(p, r, |t| effects::hsv(hue, t * 255.0, 1.0));
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (hue, sat) in SWATCHES {
            let (rect, r) = ui.allocate_exact_size(square(20.0), Sense::click());
            let r = r.on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(rect, 4, rgb(effects::hsv(hue as f32, sat as f32, 1.0)));
            if (l.hue, l.sat) == (hue, sat) || r.hovered() || r.has_focus() {
                ui.painter().rect_stroke(rect.expand(3.0), 6, Stroke::new(1.5, TEXT), StrokeKind::Middle);
            }
            if r.clicked() {
                (l.hue, l.sat) = (hue, sat);
            }
        }
    });
}

fn gradient(p: &Painter, r: Rect, colour: impl Fn(f32) -> [u8; 3]) {
    let mut mesh = egui::Mesh::default();
    for i in 0..=32u32 {
        let t = i as f32 / 32.0;
        let (x, c) = (r.left() + r.width() * t, rgb(colour(t)));
        mesh.colored_vertex(pos2(x, r.top()), c);
        mesh.colored_vertex(pos2(x, r.bottom()), c);
        if i > 0 {
            let n = i * 2;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    p.add(mesh);
}

/// A dark window with a picture and a name under it. The picture moves only when chosen or pointed at.
fn tile(ui: &mut Ui, name: &str, on: bool, window: egui::Vec2, picture: impl Fn(&Painter, Rect, bool)) -> Response {
    let (rect, r) = ui.allocate_exact_size(window + vec2(0.0, 24.0), Sense::click());
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::selected(Role::RadioButton, true, on, name));
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let live = on || r.hovered() || r.has_focus();
    let area = Rect::from_min_size(rect.min, window);
    let p = ui.painter();
    p.rect_filled(area, 6, CASE);
    picture(p, area, live);
    let outline = if on { Stroke::new(1.5, TEXT) } else { Stroke::new(1.0, if live { MUTED } else { LINE }) };
    p.rect_stroke(area, 6, outline, StrokeKind::Inside);
    let (font, ink) = if on { (strong(12.5), TEXT) } else { (normal(12.5), if live { TEXT } else { MUTED }) };
    let g = fitted(p, name, font, ink, window.x);
    p.galley(pos2(rect.left() + 1.0, rect.bottom() - g.size().y), g, ink);
    if live {
        animate(ui.ctx());
    }
    r
}

/// A tiny keyboard that plays the effect with the user's own colour and speed.
fn miniature(ui: &mut Ui, work: &Work, fx: Fx, light: Light, on: bool, width: f32) -> Response {
    let (bw, bh) = work.board.size();
    let unit = (width - 16.0) / bw;
    let seconds = ui.input(|i| i.time) as f32;
    tile(ui, fx.name(), on, vec2(width, unit * bh + 16.0), |p, area, live| {
        let light = Light { speed: light.speed.max(50), ..light };
        let colours = effects::frame(fx, light, 1.0, &work.spots, if live { seconds } else { STILL });
        for (k, c) in work.board.keys.iter().zip(colours) {
            let min = area.min + vec2(8.0 + k.x * unit, 8.0 + k.y * unit);
            let cap = Rect::from_min_size(min, vec2(k.w * unit, unit)).shrink(0.6);
            let lit = c.iter().any(|v| *v > 10);
            let c = match (lit, live) {
                (false, _) => PANEL,
                (true, true) => rgb(c),
                (true, false) => resting(rgb(c)),
            };
            p.rect_filled(cap, 1.0, c);
        }
    })
}
