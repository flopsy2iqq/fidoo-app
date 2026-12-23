//! The window has no system frame. The top bar moves it, its edges resize it,
//! and three buttons at the end of the bar do the rest.

use super::motion::switch;
use super::theme::*;
use crate::i18n::tr;
use eframe::egui::{
    self, Context, CursorIcon, Id, PointerButton, Rect, Role, Sense, Stroke, StrokeKind, Ui, ViewportCommand, WidgetInfo,
    pos2, vec2, viewport::ResizeDirection,
};

/// Width of the strip along the border that resizes the window.
const EDGE: f32 = 6.0;
const CORNER: f32 = 16.0;

/// True when the window has no border to grab.
fn fills_screen(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().maximized == Some(true) || i.viewport().fullscreen == Some(true))
}

/// Makes the area a handle for the whole window. Comes before everything that lies on it.
pub fn handle(ui: &Ui, area: Rect) {
    let r = ui.interact(area, Id::unique("window-bar"), Sense::CLICK | Sense::DRAG);
    if r.double_clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!fills_screen(ui.ctx())));
    } else if r.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Do {
    Close,
    Resize,
    Hide,
}

/// Close, maximize and minimize, for a row that is laid out from right to left.
pub fn buttons(ui: &mut Ui) {
    let full = fills_screen(ui.ctx());
    for what in [Do::Close, Do::Resize, Do::Hide] {
        let (rect, r) = ui.allocate_exact_size(vec2(46.0, ui.available_height()), Sense::CLICK);
        let (name, command) = match what {
            Do::Close => (tr("Закрыть", "Close"), ViewportCommand::Close),
            Do::Resize if full => (tr("Вернуть размер", "Restore"), ViewportCommand::Maximized(false)),
            Do::Resize => (tr("Развернуть", "Maximize"), ViewportCommand::Maximized(true)),
            Do::Hide => (tr("Свернуть", "Minimize"), ViewportCommand::Minimized(true)),
        };
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        let hot = switch(ui.ctx(), Id::unique(("window", what as u8)), r.hovered(), 0.12);
        // Closing is the one that cannot be taken back, so it lights up white.
        let (face, ink) = if what == Do::Close { (TEXT, INK) } else { (CAP, TEXT) };
        ui.painter().rect_filled(rect, 0, face.gamma_multiply(hot));
        let line = Stroke::new(1.2, MUTED.lerp_to_gamma(ink, hot));
        let c = rect.center();
        let p = ui.painter();
        match what {
            Do::Close => {
                p.line_segment([c - vec2(5.0, 5.0), c + vec2(5.0, 5.0)], line);
                p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], line);
            }
            Do::Resize if full => {
                p.rect_stroke(Rect::from_center_size(c + vec2(-1.5, 1.5), square(8.0)), 1, line, StrokeKind::Middle);
                p.line_segment([c + vec2(-2.5, -5.5), c + vec2(5.5, -5.5)], line);
                p.line_segment([c + vec2(5.5, -5.5), c + vec2(5.5, 2.5)], line);
            }
            Do::Resize => {
                p.rect_stroke(Rect::from_center_size(c, square(10.0)), 1, line, StrokeKind::Middle);
            }
            Do::Hide => {
                p.line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], line);
            }
        }
        if r.clicked() {
            ui.ctx().send_viewport_cmd(command);
        }
    }
}

/// The border and the strips that resize the window. Comes last, above everything else.
pub fn edges(ui: &Ui) {
    use CursorIcon::*;
    use ResizeDirection::*;
    if fills_screen(ui.ctx()) {
        return;
    }
    let w = ui.ctx().viewport_rect();
    ui.painter().rect_stroke(w, 0, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let along_x = |y: f32| Rect::from_min_max(pos2(w.left(), y), pos2(w.right(), y + EDGE));
    let along_y = |x: f32| Rect::from_min_max(pos2(x, w.top()), pos2(x + EDGE, w.bottom()));
    let corner = |at: egui::Pos2| Rect::from_center_size(at, square(CORNER));
    // Corners come after the sides and win over them.
    for (n, (rect, way, cursor)) in [
        (along_x(w.top()), North, ResizeVertical),
        (along_x(w.bottom() - EDGE), South, ResizeVertical),
        (along_y(w.left()), West, ResizeHorizontal),
        (along_y(w.right() - EDGE), East, ResizeHorizontal),
        (corner(w.left_top()), NorthWest, ResizeNwSe),
        (corner(w.right_top()), NorthEast, ResizeNeSw),
        (corner(w.left_bottom()), SouthWest, ResizeNeSw),
        (corner(w.right_bottom()), SouthEast, ResizeNwSe),
    ]
    .into_iter()
    .enumerate()
    {
        let r = ui.interact(rect, Id::unique(("window-edge", n)), Sense::DRAG).on_hover_cursor(cursor);
        if r.drag_started_by(PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(way));
        }
    }
}
