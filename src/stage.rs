//! Plays lights on the screen, whatever they come from.

use crate::app::Work;
use crate::board::{Board, FxGroup};
use crate::draft::Light;
use crate::drawing::SLOTS;
use crate::effects;
use crate::engine::{Facts, LAMP_MODES, LAMPS, LampPlayer, Look, MODES, MOTIONS, NONE, Picture, Player, Rgb};

/// Where a light comes from. In the keyboard all of it is one byte, the number of the effect.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Source {
    /// An effect of the factory firmware.
    Factory(u8),
    /// A mode of the light engine.
    Mode(u8),
    /// A picture painted by the user.
    Drawing(u8),
}

impl Source {
    pub fn of(effect: u8) -> Source {
        match effect {
            0..100 => Source::Factory(effect),
            100..200 => Source::Mode(effect - 100),
            200.. => Source::Drawing(effect - 200),
        }
    }

    pub fn number(self) -> u8 {
        match self {
            Source::Factory(n) => n,
            Source::Mode(n) => 100 + n,
            Source::Drawing(n) => 200 + n,
        }
    }

    pub fn is_factory(self) -> bool {
        matches!(self, Source::Factory(_))
    }

    /// Whether this version of the app knows such a light of the keys, or of the indicator.
    pub fn is_known(self, board: &Board, lamp: bool) -> bool {
        let (n, known) = match self {
            Source::Factory(n) if lamp => (n, board.lamp.as_ref().map_or(0, |l| l.effects.len())),
            Source::Factory(n) => (n, board.effects.len()),
            Source::Mode(n) => (n, if lamp { LAMP_MODES.len() } else { MODES.len() }),
            Source::Drawing(n) => (n, if lamp { 0 } else { SLOTS }),
        };
        (n as usize) < known
    }
}

/// Seconds between two keys of the imaginary typist.
const TYPING: f32 = 0.34;

/// Whole milliseconds of a time step. The rest waits for the next one.
fn whole(spare: &mut f32, passed: f32) -> u16 {
    *spare += passed * 1000.0;
    let ms = spare.min(1000.0) as u16;
    *spare = (*spare - ms as f32).min(1.0);
    ms
}

/// Counts down to the next key of the typist.
fn types(wait: &mut f32, passed: f32) -> bool {
    *wait -= passed;
    let now = *wait <= 0.0;
    if now {
        *wait = TYPING;
    }
    now
}

fn look(light: Light, value: f32) -> Look {
    Look { hue: light.hue, sat: light.sat, val: (value * 255.0) as u8, speed: light.speed }
}

/// A light of the keys that is being played.
pub struct Act {
    pub source: Source,
    pub colours: Vec<Rgb>,
    /// The drawing that is played, if it is not one of those in the keyboard.
    own: Option<Picture>,
    player: Player,
    wait: f32,
    spare: f32,
}

fn picture_of(source: Source, work: &Work) -> Option<&Picture> {
    match source {
        Source::Drawing(n) => work.drawing(n).map(|d| &d.picture),
        _ => None,
    }
}

/// The engine mode that a source runs, if any.
fn mode_of(source: Source, picture: Option<&Picture>) -> u8 {
    match source {
        Source::Mode(n) => n,
        _ => picture.map_or(NONE, |p| p.under),
    }
}

impl Act {
    pub fn new(source: Source, work: &Work) -> Act {
        Act::with(source, work, None)
    }

    /// `own` is a drawing that does not lie in the keyboard.
    pub fn with(source: Source, work: &Work, own: Option<Picture>) -> Act {
        let mode = mode_of(source, own.as_ref().or(picture_of(source, work)));
        let player = Player::new(mode, 7919 * (source.number() as u32 + 1));
        Act { source, colours: vec![], own, player, wait: 0.0, spare: 0.0 }
    }

    fn picture(&self, work: &Work) -> Option<Picture> {
        self.own.or_else(|| picture_of(self.source, work).copied())
    }

    /// Whether this light is about pressed keys and needs somebody to press them.
    fn is_about_typing(&self, picture: Option<&Picture>) -> bool {
        MODES.get(self.player.mode as usize).is_some_and(|m| m.group == FxGroup::Typing)
            || picture.is_some_and(|p| MOTIONS[p.motion as usize % MOTIONS.len()].0 == "press")
    }

    pub fn press(&mut self, work: &Work, key: usize) {
        self.player.press(&work.grid, key as u8);
    }

    /// Goes straight to a moment that shows what the light is like.
    pub fn rehearse(&mut self, work: &Work, facts: &Facts, light: Light) {
        let until = MODES.get(self.player.mode as usize).map_or(5_300, |m| m.telling());
        let typing = self.is_about_typing(self.picture(work).as_ref());
        for _ in 0..until / 40 {
            if typing && types(&mut self.wait, 0.04) {
                self.player.type_something(&work.grid);
            }
            self.player.skip(&work.grid, facts, look(light, 1.0), 40);
        }
        self.play(work, facts, light, 1.0, 0.0, 0.0, false);
    }

    /// Moves on by `passed` seconds and paints all keys. `seconds` is the clock of the factory effects,
    /// which need no memory.
    #[allow(clippy::too_many_arguments)]
    pub fn play(&mut self, work: &Work, facts: &Facts, light: Light, value: f32, seconds: f32, passed: f32, typist: bool) {
        if let Source::Factory(n) = self.source {
            self.colours = effects::frame(work.board.effect(n), light, value, &work.spots, seconds);
            return;
        }
        let picture = self.picture(work);
        let picture = picture.as_ref();
        if self.player.mode != mode_of(self.source, picture) {
            // The user has put another mode under the drawing.
            *self = Act::with(self.source, work, self.own);
        }
        if typist && self.is_about_typing(picture) && types(&mut self.wait, passed) {
            self.player.type_something(&work.grid);
        }
        let ms = whole(&mut self.spare, passed);
        self.colours = self.player.frame(&work.grid, facts, look(light, value), ms, picture);
    }
}

/// The same for the three lights of the indicator.
pub struct LampAct {
    pub mode: u8,
    pub colours: [Rgb; LAMPS],
    player: LampPlayer,
    wait: f32,
    spare: f32,
}

impl LampAct {
    pub fn new(mode: u8) -> LampAct {
        LampAct { mode, colours: [[0; 3]; LAMPS], player: LampPlayer::new(mode, 104_729), wait: 0.0, spare: 0.0 }
    }

    pub fn press(&mut self) {
        self.player.press();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn play(&mut self, facts: &Facts, light: Light, value: f32, passed: f32, typist: bool, near: [Rgb; LAMPS], own: [Rgb; LAMPS]) {
        if typist && types(&mut self.wait, passed) {
            self.player.press();
        }
        let ms = whole(&mut self.spare, passed);
        self.colours = self.player.frame(facts, look(light, value), ms, Some(&near), Some(&own));
    }

    pub fn rehearse(&mut self, facts: &Facts, light: Light, near: [Rgb; LAMPS], own: [Rgb; LAMPS]) {
        // A moment at which every mode has something to show.
        let until = if LAMP_MODES[self.mode as usize].id == "traffic" { 11.0 } else { 3.2 };
        for _ in 0..(until / 0.04) as u32 {
            self.play(facts, light, 1.0, 0.04, true, near, own);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_numbers_and_sources_are_the_same_thing() {
        for n in 0..=255 {
            assert_eq!(Source::of(n).number(), n);
        }
        const { assert!(MODES.len() <= 100 && LAMP_MODES.len() <= 100) };
    }

    #[test]
    fn small_steps_add_up() {
        let (mut spare, mut sum) = (0.0, 0u32);
        for _ in 0..600 {
            sum += whole(&mut spare, 1.0 / 60.0) as u32;
        }
        assert!((9990..=10010).contains(&sum), "{sum}");
        assert_eq!(whole(&mut spare, 3600.0), 1000, "after a long pause it simply goes on");
        assert!(whole(&mut spare, 0.001) <= 2);
    }
}
