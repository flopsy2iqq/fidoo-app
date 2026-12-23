//! Movement. All of it is short and eased out, and it starts from where things are at that moment,
//! so a change of mind halfway never makes anything jump.

use eframe::egui::{Context, Id, Pos2, Rect, Ui, Vec2, emath::TSTransform, vec2};
use std::sync::atomic::{AtomicBool, Ordering};

/// The user asked for less movement: everything changes at once.
static CALM: AtomicBool = AtomicBool::new(false);

pub fn set_calm(calm: bool) {
    CALM.store(calm, Ordering::Relaxed);
}

pub fn is_calm() -> bool {
    CALM.load(Ordering::Relaxed)
}

/// Quick at first, soft at the end.
pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// How much of a movement of this length is behind. `None` once it is over.
pub fn progress(ctx: &Context, start: f64, seconds: f32) -> Option<f32> {
    let part = (ctx.input(|i| i.time) - start) as f32 / seconds;
    if is_calm() || part >= 1.0 {
        return None;
    }
    ctx.request_repaint();
    Some(part.max(0.0))
}

#[derive(Clone, Copy)]
struct Glide {
    from: f32,
    to: f32,
    start: f64,
}

/// Eases values towards their targets, each in its own number of seconds.
/// The first call with an id puts them on their targets at once.
pub fn glide<const N: usize>(ctx: &Context, id: Id, targets: [(f32, f32); N]) -> [f32; N] {
    let now = ctx.input(|i| i.time);
    let calm = is_calm();
    let mut moving = false;
    let values = ctx.data_mut(|d| {
        let first = || targets.map(|(to, _)| Glide { from: to, to, start: f64::NEG_INFINITY });
        let state = d.get_temp_mut_or_insert_with(id, first);
        std::array::from_fn(|i| {
            let (g, (to, seconds)) = (&mut state[i], targets[i]);
            let at = |g: &Glide| {
                let part = ((now - g.start) as f32 / seconds).max(0.0);
                if part >= 1.0 { g.to } else { g.from + (g.to - g.from) * ease(part) }
            };
            if g.to != to {
                *g = Glide { from: at(g), to, start: now };
            }
            if calm || seconds <= 0.0 {
                *g = Glide { from: to, to, start: f64::NEG_INFINITY };
            }
            let value = if g.start == f64::NEG_INFINITY { to } else { at(g) };
            moving |= value != to;
            value
        })
    });
    if moving {
        ctx.request_repaint();
    }
    values
}

/// One value on its way to the target.
pub fn follow(ctx: &Context, id: Id, target: f32, seconds: f32) -> f32 {
    glide(ctx, id, [(target, seconds)])[0]
}

/// The same for something that is either on or off.
pub fn switch(ctx: &Context, id: Id, on: bool, seconds: f32) -> f32 {
    follow(ctx, id, on as u8 as f32, seconds)
}

/// Draws the content shifted to a side and see-through. `part` is how much of its entrance is behind.
pub fn enter<R>(ui: &mut Ui, part: f32, from: Vec2, add: impl FnOnce(&mut Ui) -> R) -> R {
    if part >= 1.0 {
        return add(ui);
    }
    let shift = TSTransform::from_translation(from * (1.0 - part));
    ui.with_visual_transform(shift, |ui| {
        ui.multiply_opacity(part);
        add(ui)
    })
    .inner
}

/// A rectangle on its way to another place, kept relative to `origin` so that moving the window
/// content around does not count as movement.
pub fn follow_rect(ctx: &Context, id: Id, target: Rect, origin: Pos2, seconds: f32) -> Rect {
    let t = target.translate(-origin.to_vec2());
    let [l, r, y] = glide(ctx, id, [(t.left(), seconds), (t.right(), seconds), (t.top(), seconds)]);
    Rect::from_min_size(origin + vec2(l, y), vec2(r - l, target.height()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::RawInput;

    fn at(ctx: &Context, time: f64, target: f32) -> f32 {
        let input = RawInput { time: Some(time), ..Default::default() };
        let mut value = 0.0;
        let mut out = ctx.run_ui(input, |ui| value = follow(ui.ctx(), Id::unique("x"), target, 0.2));
        out.textures_delta.clear();
        value
    }

    #[test]
    fn values_ease_to_the_target_and_turn_back_without_a_jump() {
        let ctx = Context::default();
        assert_eq!(at(&ctx, 1.0, 0.0), 0.0, "the first look is already in place");
        assert_eq!(at(&ctx, 2.0, 1.0), 0.0, "it sets off from where it was");
        let half = at(&ctx, 2.1, 1.0);
        assert!(half > 0.5 && half < 1.0, "fast at first: {half}");
        let back = at(&ctx, 2.1, 0.0);
        assert!((back - half).abs() < 1e-4, "turning back starts from the same place");
        assert_eq!(at(&ctx, 2.4, 0.0), 0.0);
    }
}
