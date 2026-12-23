//! The big keyboard in the middle of the window.

use super::motion::{ease, progress};
use super::theme::{CAP, CASE, Cap, INK, LINE, Mood, TEXT, Tone, fitted, strong};
use crate::board::{Board, Model};
use crate::keycodes::Legend;
use eframe::egui::{self, Color32, CursorIcon, Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

pub struct Look {
    pub legend: Legend,
    pub tone: Tone,
    /// This key has an edit that is not in the keyboard yet.
    pub changed: bool,
}

/// What the mouse does to the keys.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Hand {
    #[default]
    Nothing,
    /// Picks keys and drags them onto each other.
    Moves,
    /// Paints every key it is dragged over.
    Paints,
}

/// What goes on with the keyboard as a whole.
#[derive(Default)]
pub struct Scene<'a> {
    pub hand: Hand,
    /// Colour of the light strip under the case by position from 0 to 1.
    pub strip: Option<&'a dyn Fn(f32) -> Color32>,
    /// The three lights of the indicator, from top to bottom.
    pub lights: Option<[Color32; 3]>,
    /// Keys that are down on the real keyboard.
    pub held: &'a [usize],
    /// How far a wave of light has run over the keys, from 0 to 1.
    pub wave: Option<f32>,
}

#[derive(Default)]
pub struct Touched {
    /// The mouse is over the keyboard, on a key or between keys.
    pub over: bool,
    pub clicked: Option<usize>,
    pub hovered: Option<usize>,
    /// One key was dragged onto another: (from, to), as indexes into `Board::keys`.
    pub dropped: Option<(usize, usize)>,
    /// Keys the brush went over since the last frame.
    pub painted: Vec<usize>,
    /// The key whose colour was asked for with the right button.
    pub sampled: Option<usize>,
}

/// A key on its way to its place after a swap.
#[derive(Clone, Copy)]
struct Flight {
    key: usize,
    from: Vec2,
    start: f64,
}

const PAD: f32 = 12.0;

/// The indicator of the second QK61 needs some room at the right.
fn has_lights(board: &Board) -> bool {
    board.model == Model::Qk61V2
}

/// All of the case that is not keys, across its width.
fn sides(board: &Board) -> f32 {
    2.0 * PAD + if has_lights(board) { 14.0 } else { 0.0 }
}

fn height(board: &Board, width: f32) -> f32 {
    let (w, h) = board.size();
    (width - sides(board)) / w * h + 2.0 * PAD
}

pub fn width_for_height(board: &Board, height: f32) -> f32 {
    let (w, h) = board.size();
    (height - 2.0 * PAD) / h * w + sides(board)
}

/// Brightness of the wave at a key, and whether the wave has already passed its middle.
fn wave_at(board: &Board, i: usize, part: f32) -> (f32, bool) {
    const HALF: f32 = 2.4;
    let k = &board.keys[i];
    // The front leans a little, like light falling from the side.
    let lean = 0.4 * board.size().1;
    let front = part * (board.size().0 + lean + 2.0 * HALF) - HALF;
    let ahead = k.x + k.w / 2.0 + 0.4 * k.y - front;
    ((1.0 - ahead.abs() / HALF).max(0.0), ahead < 0.0)
}

pub fn show(ui: &mut Ui, board: &Board, width: f32, scene: Scene, look: impl Fn(usize) -> Look) -> Touched {
    let (area, whole) = ui.allocate_exact_size(vec2(width, height(board, width)), Sense::hover());
    let unit = (width - sides(board)) / board.size().0;
    let p = ui.painter().clone();
    let ctx = ui.ctx().clone();
    let root = Id::unique("keyboard");
    if let Some(colour) = scene.strip {
        under_light(&p, area, colour, 30.0);
    }
    p.rect(area, 12, CASE, Stroke::new(1.0, LINE), StrokeKind::Inside);
    if has_lights(board) {
        indicator(&p, area, scene.lights.unwrap_or([CAP; 3]), 1.0);
    }

    let place = |i: usize| {
        let k = &board.keys[i];
        let min = area.min + vec2(PAD + k.x * unit, PAD + k.y * unit);
        Rect::from_min_size(min, vec2(k.w * unit, unit)).shrink(unit * 0.04)
    };
    let all = 0..board.keys.len();
    let key_at = |at: Pos2| all.clone().find(|j| place(*j).expand(unit * 0.05).contains(at));
    let is_knob = |i: usize| board.knob == Some((board.keys[i].row, board.keys[i].col));

    let sense = if scene.hand == Hand::Nothing { Sense::hover() } else { Sense::click_and_drag() };
    let responses: Vec<Response> = all.clone().map(|i| ui.interact(place(i), root.with(i), sense)).collect();
    let hovered = responses.iter().position(|r| r.hovered());
    let mut touched = Touched { over: whole.contains_pointer(), hovered, ..Default::default() };
    let active = responses.iter().position(|r| r.dragged() || r.drag_stopped() || r.is_pointer_button_down_on());
    let mut dragged = None;
    match scene.hand {
        Hand::Nothing => {}
        Hand::Moves => {
            touched.clicked = responses.iter().position(|r| r.clicked() || r.drag_started());
            if let Some((i, r)) = active.map(|i| (i, &responses[i])) {
                let over = r.interact_pointer_pos().and_then(key_at);
                if r.drag_stopped() {
                    touched.dropped = over.filter(|j| *j != i).map(|j| (i, j));
                } else if r.dragged() {
                    dragged = Some((i, over.filter(|j| *j != i)));
                }
            }
        }
        Hand::Paints => {
            let (now, step, first) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.delta(), i.pointer.primary_down()));
            if let (Some(at), Some(_), true) = (now, active, first) {
                // A quick hand skips keys between two frames, so the whole way is checked.
                let parts = (step.length() / (unit * 0.3)).ceil().clamp(1.0, 60.0);
                let way = (0..=parts as usize).filter_map(|n| key_at(at - step * (n as f32 / parts)));
                touched.painted.extend(way);
                touched.painted.dedup();
            }
            touched.clicked = responses.iter().position(|r| r.clicked());
            touched.painted.extend(touched.clicked);
            touched.sampled = responses.iter().position(|r| r.secondary_clicked());
            if touched.hovered.is_some() {
                ctx.set_cursor_icon(CursorIcon::Crosshair);
            }
        }
    }
    if let (Some((from, to)), Some(at)) = (touched.dropped, ctx.pointer_interact_pos()) {
        let start = ui.input(|i| i.time);
        let flights = [
            Flight { key: to, from: at - place(to).center(), start },
            Flight { key: from, from: place(to).center() - place(from).center(), start },
        ];
        ctx.data_mut(|d| d.insert_temp(root, flights));
    }
    let flights: Option<[Flight; 2]> = ctx.data(|d| d.get_temp(root));

    let mut late = vec![];
    for (i, r) in responses.iter().enumerate() {
        let rect = place(i);
        let mut l = look(i);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &l.legend.main));
        if is_knob(i) && matches!(l.tone, Tone::Lit(_)) {
            l.tone = Tone::Dim;
        }
        let wave = scene.wave.map(|part| wave_at(board, i, part));
        // The light comes on behind the wave. A key that is being carried leaves an empty place.
        if wave.is_some_and(|w| !w.1) && matches!(l.tone, Tone::Lit(_)) || dragged.is_some_and(|d| d.0 == i) {
            l.tone = Tone::Dim;
        }
        let held = scene.held.contains(&i);
        let hot = scene.hand != Hand::Nothing && r.hovered();
        let pressed = scene.hand == Hand::Moves && r.is_pointer_button_down_on() || scene.hand == Hand::Paints && hot && active.is_some();
        let mut mood = Mood::follow(&ctx, r.id, l.tone, hot || held, pressed || held);
        mood.white = mood.white.max(wave.map_or(0.0, |w| w.0 * 0.9));
        let flight = flights.iter().flatten().find(|f| f.key == i);
        let away = flight.and_then(|f| Some(f.from * (1.0 - ease(progress(&ctx, f.start, 0.24)?))));
        match away {
            Some(shift) => late.push((rect.translate(shift), l, mood, i)),
            None => paint(&p, rect, &l, mood, is_knob(i)),
        }
        if r.has_focus() {
            p.rect_stroke(rect.expand(2.0), unit * 0.17, Stroke::new(1.5, TEXT), StrokeKind::Outside);
        }
    }
    // Flying keys pass above the others, the one that was let go above all.
    late.sort_by_key(|(.., i)| flights.is_some_and(|f| f[0].key == *i));
    for (rect, l, mood, i) in late {
        paint(&p, rect, &l, mood, is_knob(i));
    }
    if let Some((from, over)) = dragged {
        if let Some(to) = over {
            p.rect_stroke(place(to).expand(1.0), unit * 0.17, Stroke::new(2.0, TEXT), StrokeKind::Outside);
        }
        if let Some(at) = ctx.pointer_interact_pos() {
            let float = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, root.with("drag")));
            let rect = Rect::from_center_size(at, place(from).size() * 1.05);
            let l = Look { tone: Tone::White, ..look(from) };
            paint(&float, rect, &l, Mood::of(Tone::White), is_knob(from));
        }
        ctx.set_cursor_icon(CursorIcon::Grabbing);
    }
    touched
}

fn paint(p: &egui::Painter, rect: Rect, l: &Look, mood: Mood, knob: bool) {
    if knob {
        paint_knob(p, rect, l, mood);
    } else {
        Cap { legend: &l.legend, mood }.paint(p, rect);
    }
    if l.changed {
        let side = (rect.height() * 0.1).max(5.0);
        let corner = rect.right_bottom() - vec2(rect.height() * 0.17, rect.height() * 0.24);
        let mark = Rect::from_center_size(corner, vec2(side, side));
        p.rect_filled(mark, 1, TEXT.lerp_to_gamma(INK, mood.white));
    }
}

fn paint_knob(p: &egui::Painter, rect: Rect, l: &Look, mood: Mood) {
    let r = rect.width() / 2.0;
    let (face, edge, ink) = mood.colours();
    p.circle_filled(rect.center(), r, edge);
    p.circle_filled(rect.center(), r * 0.84, face);
    let mark = [rect.center() - vec2(0.0, r * 0.76), rect.center() - vec2(0.0, r * 0.52)];
    p.line_segment(mark, Stroke::new(2.0, ink));
    let g = fitted(p, &l.legend.main, strong(11.0), ink, r * 1.4);
    p.galley(rect.center() - g.size() / 2.0 + vec2(0.0, 2.0), g, ink);
}

/// The keyboard as a small picture without letters. `colour` paints the keys, `lights` and `strip` are as in `Scene`.
pub fn sketch(
    p: &egui::Painter,
    area: Rect,
    board: &Board,
    colour: impl Fn(usize) -> Color32,
    lights: [Color32; 3],
    strip: Option<&dyn Fn(f32) -> Color32>,
) {
    if let Some(strip) = strip {
        under_light(p, area, strip, 12.0);
    }
    p.rect_filled(area, 8, CASE);
    if has_lights(board) {
        indicator(p, area, lights, 0.6);
    }
    let unit = (area.width() - sides(board)) / board.size().0;
    for (i, k) in board.keys.iter().enumerate() {
        let key = Rect::from_min_size(area.min + vec2(PAD + k.x * unit, PAD + k.y * unit), vec2(k.w * unit, unit));
        let key = key.shrink(unit * 0.06);
        if board.knob == Some((k.row, k.col)) {
            p.circle_filled(key.center(), key.width() / 2.0, CAP);
        } else {
            p.rect_filled(key, unit * 0.12, colour(i));
        }
    }
}

pub fn sketch_height(board: &Board, width: f32) -> f32 {
    height(board, width)
}

/// Three small lights one above the other at the right edge.
fn indicator(p: &egui::Painter, area: Rect, lights: [Color32; 3], scale: f32) {
    let size = vec2(5.0, 24.0) * scale;
    let step = size.y + 7.0 * scale;
    for (n, c) in lights.into_iter().enumerate() {
        let centre = pos2(area.right() - 13.0, area.center().y + (n as f32 - 1.0) * step);
        let light = Rect::from_center_size(centre, size);
        let strength = c.r().max(c.g()).max(c.b()) as f32 / 255.0;
        if c != CAP {
            let blur = (12.0 * scale) as u8;
            let glow = egui::Shadow { offset: [0, 0], blur, spread: 2, color: c.gamma_multiply(0.55 * strength) };
            p.add(glow.as_shape(light, 3));
        }
        p.rect_filled(light, 2.5, CAP.lerp_to_gamma(c, (strength * 1.6).min(1.0)));
    }
}

/// The light strip shines out from below the case and fades towards the desk, `reach` away from the case.
fn under_light(p: &egui::Painter, area: Rect, colour: &dyn Fn(f32) -> Color32, reach: f32) {
    const PARTS: u32 = 32;
    let (left, width) = (area.left() + 14.0, area.width() - 28.0);
    let top = area.bottom() - 10.0;
    let mut mesh = egui::Mesh::default();
    for i in 0..=PARTS {
        let t = i as f32 / PARTS as f32;
        // Dimmer towards both ends, so the light has no hard edges.
        let ends = (t.min(1.0 - t) * 8.0).min(1.0);
        let c = colour(t);
        let strength = c.r().max(c.g()).max(c.b()) as f32 / 255.0 * ends;
        let c = c.gamma_multiply(0.5 * strength);
        let x = left + width * t;
        mesh.colored_vertex(pos2(x, top), c);
        mesh.colored_vertex(pos2(x, top + 13.0), c);
        mesh.colored_vertex(pos2(x, top + 10.0 + reach), Color32::TRANSPARENT);
        if i > 0 {
            let n = i * 3;
            for k in [0, 1] {
                mesh.add_triangle(n + k - 3, n + k - 2, n + k);
                mesh.add_triangle(n + k - 2, n + k, n + k + 1);
            }
        }
    }
    p.add(mesh);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wave_starts_before_the_first_key_and_ends_after_the_last() {
        for model in Board::all() {
            let board = Board::new(model);
            for i in 0..board.keys.len() {
                assert!(!wave_at(&board, i, 0.0).1, "nothing is lit at the start");
                assert_eq!(wave_at(&board, i, 1.0), (0.0, true), "everything is lit at the end: {i}");
            }
        }
    }
}
