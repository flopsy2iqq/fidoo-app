//! The big keyboard in the middle of the window.

use super::theme::{CASE, Cap, INK, LINE, TEXT, Tone, fitted, shade, strong};
use crate::board::Board;
use crate::keycodes::Legend;
use eframe::egui::{self, Color32, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

pub struct Look {
    pub legend: Legend,
    pub tone: Tone,
    /// This key has an edit that is not in the keyboard yet.
    pub changed: bool,
}

#[derive(Default)]
pub struct Touched {
    pub clicked: Option<usize>,
    pub hovered: Option<usize>,
    /// One key was dragged onto another: (from, to), as indexes into `Board::keys`.
    pub dropped: Option<(usize, usize)>,
}

const PAD: f32 = 12.0;

fn height(board: &Board, width: f32) -> f32 {
    let (w, h) = board.size();
    (width - 2.0 * PAD) / w * h + 2.0 * PAD
}

pub fn width_for_height(board: &Board, height: f32) -> f32 {
    let (w, h) = board.size();
    (height - 2.0 * PAD) / h * w + 2.0 * PAD
}

pub fn show(
    ui: &mut Ui,
    board: &Board,
    width: f32,
    draggable: bool,
    strip: Option<&dyn Fn(f32) -> Color32>,
    look: impl Fn(usize) -> Look,
) -> Touched {
    let (area, _) = ui.allocate_exact_size(vec2(width, height(board, width)), Sense::hover());
    let unit = (width - 2.0 * PAD) / board.size().0;
    let p = ui.painter().clone();
    if let Some(colour) = strip {
        under_light(&p, area, colour);
    }
    p.rect(area, 12, CASE, Stroke::new(1.0, LINE), StrokeKind::Inside);

    let place = |i: usize| {
        let k = &board.keys[i];
        let min = area.min + vec2(PAD + k.x * unit, PAD + k.y * unit);
        Rect::from_min_size(min, vec2(k.w * unit, unit)).shrink(unit * 0.04)
    };
    let mut touched = Touched::default();
    let mut dragged = None;
    let is_knob = |i: usize| board.knob == Some((board.keys[i].row, board.keys[i].col));
    for i in 0..board.keys.len() {
        let rect = place(i);
        let sense = if draggable { Sense::click_and_drag() } else { Sense::hover() };
        let r = ui.interact(rect, ui.scope_id().with(("key", i)), sense);
        let l = look(i);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &l.legend.main));
        if r.clicked() || r.drag_started() {
            touched.clicked = Some(i);
        }
        if r.hovered() {
            touched.hovered = Some(i);
        }
        if r.dragged() || r.drag_stopped() {
            let over = r.interact_pointer_pos().and_then(|at| (0..board.keys.len()).find(|j| place(*j).contains(at)));
            if r.drag_stopped() {
                touched.dropped = over.filter(|j| *j != i).map(|j| (i, j));
            } else {
                dragged = Some((i, over));
            }
        }
        let hot = draggable && r.hovered();
        paint(&p, rect, &l, is_knob(i), hot, draggable && r.is_pointer_button_down_on());
        if r.has_focus() {
            p.rect_stroke(rect.expand(2.0), unit * 0.17, Stroke::new(1.5, TEXT), StrokeKind::Outside);
        }
    }
    if let Some((from, over)) = dragged {
        if let Some(to) = over.filter(|to| *to != from) {
            p.rect_stroke(place(to).expand(1.0), unit * 0.17, Stroke::new(2.0, TEXT), StrokeKind::Outside);
        }
        if let Some(at) = ui.ctx().pointer_interact_pos() {
            let layer = egui::LayerId::new(egui::Order::Tooltip, ui.scope_id().with("drag"));
            let float = ui.ctx().layer_painter(layer);
            let rect = Rect::from_center_size(at, place(from).size());
            paint(&float, rect, &Look { tone: Tone::White, ..look(from) }, is_knob(from), false, false);
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    touched
}

fn paint(p: &egui::Painter, rect: Rect, l: &Look, knob: bool, hovered: bool, down: bool) {
    if knob {
        paint_knob(p, rect, l, hovered);
    } else {
        Cap { legend: &l.legend, tone: l.tone, hovered, down }.paint(p, rect);
    }
    if l.changed {
        let side = (rect.height() * 0.1).max(5.0);
        let corner = rect.right_bottom() - vec2(rect.height() * 0.17, rect.height() * 0.24);
        let mark = Rect::from_center_size(corner, vec2(side, side));
        p.rect_filled(mark, 1, if l.tone == Tone::White { INK } else { TEXT });
    }
}

fn paint_knob(p: &egui::Painter, rect: Rect, l: &Look, hovered: bool) {
    let r = rect.width() / 2.0;
    let (face, ink) = match l.tone {
        Tone::White => (TEXT, INK),
        Tone::Lit(_) | Tone::Dim => (super::theme::PANEL, super::theme::MUTED),
        Tone::Grey => (if hovered { super::theme::CAP_HOVER } else { super::theme::CAP }, TEXT),
    };
    p.circle_filled(rect.center(), r, shade(face, 0.62));
    p.circle_filled(rect.center(), r * 0.84, face);
    let mark = [rect.center() - vec2(0.0, r * 0.76), rect.center() - vec2(0.0, r * 0.52)];
    p.line_segment(mark, Stroke::new(2.0, ink));
    let g = fitted(p, &l.legend.main, strong(11.0), ink, r * 1.4);
    p.galley(rect.center() - g.size() / 2.0 + vec2(0.0, 2.0), g, ink);
}

/// The light strip shines out from below the case and fades towards the desk.
fn under_light(p: &egui::Painter, area: Rect, colour: &dyn Fn(f32) -> Color32) {
    const PARTS: u32 = 32;
    const REACH: f32 = 30.0;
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
        mesh.colored_vertex(pos2(x, top + 10.0 + REACH), Color32::TRANSPARENT);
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
