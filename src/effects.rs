//! On-screen version of the keyboard's light effects. The formulas follow QMK's RGB matrix code,
//! so the preview moves the same way as the real keys.

use crate::board::{Board, Fx, Key};
use crate::draft::Light;
use std::f32::consts::TAU;

/// Position of a key's centre in QMK's coordinates: 224 wide, 64 high.
#[derive(Clone, Copy)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub index: usize,
    pub letter: bool,
}

const CENTRE: (f32, f32) = (112.0, 32.0);

pub fn spots(board: &Board) -> Vec<Spot> {
    let (w, h) = board.size();
    let place = |(index, k): (usize, &Key)| Spot {
        x: (k.x + k.w / 2.0) / w * 224.0,
        y: (k.y + 0.5) / h * 64.0,
        index,
        letter: k.w == 1.0,
    };
    board.keys.iter().enumerate().map(place).collect()
}

/// A repeatable pseudo-random byte.
fn noise(a: u64, b: u64) -> u8 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    (x >> 40) as u8
}

/// 0..1..0 triangle-like pulse of a wrapping byte, as QMK's `abs8(sin8(t) - 128) * 2`.
fn pulse(t: f32) -> f32 {
    (t / 256.0 * TAU).sin().abs()
}

/// Seconds between two keys of the imaginary typist that shows off the reactive effects.
const TYPING: f32 = 0.34;

struct Hit {
    x: f32,
    y: f32,
    age: f32,
}

fn hits(spots: &[Spot], seconds: f32) -> impl Iterator<Item = Hit> + '_ {
    let latest = (seconds / TYPING) as u64;
    (latest.saturating_sub(7)..=latest).map(move |n| {
        let s = spots[(noise(n, 7) as usize * 256 + noise(n, 11) as usize) % spots.len()];
        Hit { x: s.x, y: s.y, age: seconds - n as f32 * TYPING }
    })
}

/// Colour of every key at the given moment.
pub fn frame(fx: Fx, light: Light, value: f32, spots: &[Spot], seconds: f32) -> Vec<[u8; 3]> {
    let hits: Vec<Hit> =
        if fx.group() == crate::board::FxGroup::Typing { hits(spots, seconds).collect() } else { vec![] };
    spots.iter().map(|s| one(fx, light, value, *s, seconds, &hits)).collect()
}

fn one(fx: Fx, light: Light, value: f32, at: Spot, seconds: f32, hits: &[Hit]) -> [u8; 3] {
    let (h, s, v) = (light.hue as f32, light.sat as f32, value);
    let (x, y, i) = (at.x, at.y, at.index as u64);
    let speed = light.speed as f32;
    let ms = seconds * 1000.0;
    let time = ms * (speed / 4.0) / 256.0;
    let slow = ms * (speed / 8.0) / 256.0;
    let (dx, dy) = (x - CENTRE.0, y - CENTRE.1);
    let dist = dx.hypot(dy);
    let angle = dy.atan2(dx) / TAU * 256.0;
    let (sin, cos) = (time / 256.0 * TAU).sin_cos();
    let wrap = |a: f32| a.rem_euclid(256.0);
    let band = |a: f32, top: f32| (top - (a.abs() * 8.0)).clamp(0.0, top);
    let rainbow = |hue: f32| hsv(hue, s, v);
    let step = |every: f32| ((ms / every) as u64, (ms / every).fract());
    match fx {
        Fx::Off => [0; 3],
        Fx::Solid => hsv(h, s, v),
        Fx::AlphasMods => hsv(if at.letter { h } else { h + speed }, s, v),
        Fx::GradientUpDown => hsv(h + speed / 4.0 * (y / 16.0), s, v),
        Fx::GradientLeftRight => hsv(h + speed / 4.0 * (x / 32.0), s, v),
        Fx::Breathing => hsv(h, s, v * pulse(slow)),
        Fx::BandSat => hsv(h, band(x * 0.89 + 28.0 - wrap(time), s), v),
        Fx::BandVal => hsv(h, s, v * band(x * 0.89 + 28.0 - wrap(time), 255.0) / 255.0),
        Fx::PinwheelSat => hsv(h, s * wrap(-time - angle * 3.0) / 256.0, v),
        Fx::PinwheelVal => hsv(h, s, v * wrap(-time - angle * 3.0) / 256.0),
        Fx::SpiralSat => hsv(h, s * wrap(dist - time - angle) / 256.0, v),
        Fx::SpiralVal => hsv(h, s, v * wrap(dist - time - angle) / 256.0),
        Fx::CycleAll => rainbow(time),
        Fx::CycleLeftRight => rainbow(x - time),
        Fx::CycleUpDown => rainbow(y - time),
        Fx::CycleOutIn => rainbow(1.5 * dist + time),
        Fx::CycleOutInDual => rainbow(3.0 * (56.0 - dx.abs()).hypot(dy) + time),
        Fx::Chevron => rainbow(h + dy.abs() + x - time),
        Fx::CyclePinwheel => rainbow(angle + time),
        Fx::CycleSpiral => rainbow(dist - time - angle),
        Fx::DualBeacon => hsv(h + dy * cos + dx * sin, s, v),
        Fx::RainbowBeacon => rainbow(h + 2.0 * (dy * cos + dx * sin)),
        Fx::RainbowPinwheels => rainbow(h + 3.0 * (dy * cos + (56.0 - dx.abs()) * sin)),
        Fx::Flower => rainbow(if dy > 0.0 { 3.0 * (x - y) + time } else { 3.0 * (x - y) - time }),
        Fx::Raindrops => {
            let (n, _) = step(900.0);
            hsv(h + noise(i, n + (noise(i, 1) as u64 & 1)) as f32 / 4.0, s, v)
        }
        Fx::Jellybean => {
            let n = ((ms + noise(i, 3) as f32 * 9.0) / 1500.0) as u64;
            hsv(noise(i, n) as f32, 128.0 + noise(n, i) as f32 / 2.0, v)
        }
        Fx::HueBreathing => hsv(h + 12.0 * pulse(slow), s, v),
        Fx::HuePendulum => hsv(h + 12.0 * pulse(slow + x), s, v),
        Fx::HueWave => hsv(h + 24.0 * (x - wrap(time)).abs() / 256.0, s, v),
        Fx::PixelFlow => {
            let n = (ms * speed.max(1.0) / 256.0 / 60.0) as u64 + 200 - (x / 16.0 + y as u32 as f32 / 13.0 * 14.0) as u64 % 200;
            let on = noise(n, 5) & 2 == 0;
            hsv(noise(n, 9) as f32, 128.0 + noise(n, 2) as f32 / 2.0, if on { v } else { 0.0 })
        }
        Fx::DigitalRain => {
            let column = (x / 14.0) as u64;
            let fall = seconds * (0.4 + speed / 255.0) * 40.0 + noise(column, 4) as f32;
            let behind = (fall - y).rem_euclid(110.0 + noise(column, 8) as f32 / 4.0);
            let glow = (1.0 - behind / 45.0).max(0.0);
            hsv(85.0, if behind < 9.0 { 90.0 } else { 255.0 }, v * glow)
        }
        Fx::Starlight | Fx::StarlightDualHue | Fx::StarlightDualSat => {
            let (n, part) = step(1400.0);
            let phase = (part + noise(i, 6) as f32 / 256.0).fract();
            let round = n + (part + noise(i, 6) as f32 / 256.0) as u64;
            let lit = noise(i, round) < 90;
            let odd = noise(round, i) & 1 == 0;
            let hue = if fx == Fx::StarlightDualHue && odd { h + 40.0 } else { h };
            let sat = if fx == Fx::StarlightDualSat && odd { s * 0.35 } else { s };
            hsv(hue, sat, if lit { v * (phase * TAU / 2.0).sin() } else { 0.0 })
        }
        Fx::Riverflow => hsv(h, s, v * pulse(slow + i as f32 * 10.0)),
        Fx::Heatmap => {
            let heat: f32 = hits.iter().map(|k| heat(k, x, y)).sum();
            let heat = heat.min(1.0);
            hsv(170.0 * (1.0 - heat), s, v * (heat * 3.0).min(1.0))
        }
        _ => reactive(fx, (h, s, v), (x, y), speed, hits),
    }
}

fn heat(k: &Hit, x: f32, y: f32) -> f32 {
    let near = (1.0 - (x - k.x).hypot(y - k.y) / 34.0).max(0.0);
    near * (1.0 - k.age / 2.6).max(0.0)
}

fn reactive(fx: Fx, (h, s, v): (f32, f32, f32), (x, y): (f32, f32), speed: f32, hits: &[Hit]) -> [u8; 3] {
    use Fx::*;
    let many = !matches!(fx, ReactiveWide | ReactiveCross | ReactiveNexus | Splash | SolidSplash);
    let shown = if many { hits } else { &hits[hits.len().saturating_sub(1)..] };
    let (mut hue, mut glow) = (h, 0.0f32);
    for k in shown {
        let tick = k.age * 1000.0 * speed / 256.0;
        let (dx, dy) = (x - k.x, y - k.y);
        let dist = dx.hypot(dy);
        let fade = match fx {
            ReactiveSimple | Reactive => {
                if dist > 1.0 {
                    continue;
                }
                hue = if fx == Reactive { h + (255.0 - tick).max(0.0) / 4.0 } else { h };
                tick
            }
            ReactiveWide | ReactiveMultiWide => tick + dist * 5.0,
            ReactiveCross | ReactiveMultiCross => {
                tick + dist + (dx.abs() * 16.0).min(255.0).min((dy.abs() * 16.0).min(255.0))
            }
            ReactiveNexus | ReactiveMultiNexus => {
                let off_axis = dx.abs() > 8.0 && dy.abs() > 8.0;
                if off_axis || dist > 72.0 || tick < dist {
                    continue;
                }
                hue = h + dy / 4.0;
                tick - dist
            }
            _ => {
                if tick < dist {
                    continue;
                }
                if matches!(fx, Splash | MultiSplash) {
                    hue += tick - dist;
                }
                tick - dist
            }
        };
        glow += (1.0 - fade / 255.0).max(0.0);
    }
    hsv(hue, s, v * glow.min(1.0))
}

/// Colour of the separate strip as one value for the whole strip at position `x` (0..1).
pub fn lamp(effect: usize, animated: Lamp, light: Light, value: f32, x: f32, seconds: f32) -> [u8; 3] {
    let (h, s) = (light.hue as f32, light.sat as f32);
    let t = seconds * (0.25 + animated.speed) * 90.0;
    match (effect, animated.kind) {
        (0, _) => [0; 3],
        (_, LampKind::Rainbow) => hsv(x * 256.0 - t, 255.0, value),
        (_, LampKind::Wave) => hsv(h, s, value * pulse(x * 128.0 - t)),
        (_, LampKind::Cycle) => hsv(t, 255.0, value),
        (_, LampKind::Breathe) => hsv(h, s, value * pulse(t)),
        (_, LampKind::Solid) => hsv(h, s, value),
    }
}

#[derive(Clone, Copy)]
pub enum LampKind {
    Rainbow,
    Wave,
    Cycle,
    Breathe,
    Solid,
}

#[derive(Clone, Copy)]
pub struct Lamp {
    pub kind: LampKind,
    /// 0..1
    pub speed: f32,
}

/// Hue and saturation are QMK bytes, value is 0..1.
pub fn hsv(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(256.0) / 256.0 * 6.0;
    let s = (s / 255.0).clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let channel = |shift: f32| {
        let k = (h + shift).rem_euclid(6.0);
        let c = v * (1.0 - s * (k.min(4.0 - k)).clamp(0.0, 1.0));
        (c * 255.0).round() as u8
    };
    [channel(5.0), channel(3.0), channel(1.0)]
}

/// Hue, saturation and value of a colour, all as bytes.
pub fn to_hsv(c: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = c.map(f32::from);
    let (top, low) = (r.max(g).max(b), r.min(g).min(b));
    let span = top - low;
    if span == 0.0 {
        return [0, 0, top as u8];
    }
    let part = match top {
        t if t == r => ((g - b) / span).rem_euclid(6.0),
        t if t == g => (b - r) / span + 2.0,
        _ => (r - g) / span + 4.0,
    };
    [(part / 6.0 * 256.0).round() as u32 as u8, (span / top * 255.0).round() as u8, top as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_comes_back_from_its_parts() {
        for r in (0..=255).step_by(51) {
            for g in (0..=255).step_by(51) {
                for b in (0..=255).step_by(51) {
                    let [h, s, v] = to_hsv([r, g, b]);
                    let back = hsv(h as f32, s as f32, v as f32 / 255.0);
                    let far = back.iter().zip([r, g, b]).map(|(a, b)| a.abs_diff(b)).max().unwrap();
                    assert!(far <= 4, "{:?} became {back:?}", [r, g, b]);
                }
            }
        }
    }

    #[test]
    fn main_colours_are_right() {
        assert_eq!(hsv(0.0, 255.0, 1.0), [255, 0, 0]);
        assert_eq!(hsv(256.0 / 3.0, 255.0, 1.0), [0, 255, 0]);
        assert_eq!(hsv(512.0 / 3.0, 255.0, 1.0), [0, 0, 255]);
        assert_eq!(hsv(99.0, 0.0, 1.0), [255; 3]);
    }

    #[test]
    fn every_effect_draws_every_key_and_lights_up_at_some_point() {
        let light = Light { brightness: 100, effect: 0, speed: 120, hue: 20, sat: 255 };
        for model in Board::all() {
            let board = Board::new(model);
            let spots = spots(&board);
            for fx in board.effects.iter().copied() {
                let lit = (0..40).any(|n| {
                    let f = frame(fx, light, 1.0, &spots, n as f32 * 0.21);
                    assert_eq!(f.len(), board.keys.len());
                    f.iter().any(|c| c.iter().any(|v| *v > 40))
                });
                assert_eq!(lit, fx != Fx::Off, "{fx:?} on {}", board.name);
            }
        }
    }
}
