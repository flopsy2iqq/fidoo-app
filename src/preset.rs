//! Presets: all that a keyboard does and shows, kept under a name to be put on again in one go.

use crate::board::Board;
use crate::draft::Snapshot;
use crate::drawing::Drawing;
use crate::engine::Rgb;
use crate::stage::Source;
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    /// Keys, macros, lights and times of sleep in the form of a copy, only without the drawings.
    pub all: Snapshot,
    /// `Settings::new_firmware` at that time, because the keys themselves do not always tell it.
    #[serde(default)]
    pub new_firmware: bool,
    /// The drawing on the keys. The light itself knows only its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawing: Option<Drawing>,
    /// The text, if the keys or the indicator show it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The three colours of the indicator, if it shows them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<[Rgb; 3]>,
}

pub const LONGEST_NAME: usize = 32;

impl Preset {
    /// Goes through what comes from a file. A keymap of another keyboard is refused, and lights that this version of
    /// the app does not know are left out.
    pub fn checked(mut self, board: &Board) -> Option<Preset> {
        if !self.all.fits(board) {
            return None;
        }
        self.name = self.name.chars().take(LONGEST_NAME).collect();
        self.drawing = self.drawing.filter(|d| d.keys == board.keys.len());
        let known = |source: Source| match source {
            Source::Drawing(_) => self.drawing.is_some(),
            _ => source.is_known(board, false),
        };
        self.all.light = self.all.light.filter(|l| known(Source::of(l.effect)));
        self.all.lamp = self.all.lamp.filter(|l| Source::of(l.effect).is_known(board, true));
        Some(self)
    }
}

/// One of the presets of a keyboard.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Which {
    Mine(usize),
    /// What the keyboard was like before a preset came.
    Before,
}

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Presets {
    pub list: Vec<Preset>,
    /// The one that was put on or saved last. The keyboard may have been changed since.
    pub last: Option<usize>,
    /// What the keyboard was like before the last preset was put on, unless a preset has it.
    pub before: Option<Preset>,
}

impl Presets {
    pub fn checked(self, board: &Board) -> Presets {
        let whole = self.list.len();
        let list: Vec<Preset> = self.list.into_iter().filter_map(|p| p.checked(board)).collect();
        // After a gap the numbers no longer fit.
        let last = self.last.filter(|n| *n < list.len() && list.len() == whole);
        Presets { last, before: self.before.and_then(|p| p.checked(board)), list }
    }

    pub fn get(&self, which: Which) -> Option<&Preset> {
        match which {
            Which::Mine(n) => self.list.get(n),
            Which::Before => self.before.as_ref(),
        }
    }

    pub fn remove(&mut self, n: usize) {
        self.list.remove(n);
        self.last = self.last.filter(|l| *l != n).map(|l| if l > n { l - 1 } else { l });
    }

    /// The first name of this kind that is still free: "Preset 1", "Preset 2" and so on.
    pub fn free_name(&self, word: &str) -> String {
        let taken = |name: &String| self.list.iter().any(|p| p.name == *name);
        (1..).map(|n| format!("{word} {n}")).find(|name| !taken(name)).unwrap_or_default()
    }

    /// Whether one of the user's presets keeps this drawing.
    pub fn keeps(&self, d: &Drawing) -> bool {
        self.list.iter().any(|p| p.drawing.as_ref().is_some_and(|x| x.picture == d.picture))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Model;
    use crate::draft::Light;
    use crate::drawing::Start;

    fn preset(board: &Board, name: &str) -> Preset {
        let layers = crate::keycodes::default_layers(board);
        let all = Snapshot {
            keyboard: board.id.into(),
            protocol: 12,
            version: None,
            date: String::new(),
            layers,
            knobs: vec![],
            light: Some(Light { effect: 1, ..Default::default() }),
            lamp: None,
            macros: vec![],
            macro_count: 16,
            fidoo: None,
            pictures: vec![],
        };
        Preset { name: name.into(), all, new_firmware: false, drawing: None, text: None, own: None }
    }

    #[test]
    fn files_are_checked_before_anything_is_taken_from_them() {
        let (board, other) = (Board::new(Model::Qk61V2), Board::new(Model::Qk75));
        let p = preset(&board, "one");
        assert_eq!(p.clone().checked(&board), Some(p.clone()));
        assert_eq!(p.clone().checked(&other), None);
        let light = |p: &Preset, effect| {
            let mut p = p.clone();
            p.all.light = Some(Light { effect, ..Default::default() });
            p.checked(&board).unwrap().all.light
        };
        assert_eq!(light(&p, 199), None, "a mode from a later version");
        assert_eq!(light(&p, 203), None, "a drawing that is not there");
        let picture = Start::Sunset.picture(&board);
        let drawing = Some(Drawing { name: "x".into(), picture, keys: board.keys.len() });
        assert!(light(&Preset { drawing, ..p.clone() }, 203).is_some());
        let long = Preset { name: "ж".repeat(500), ..p };
        assert_eq!(long.checked(&board).unwrap().name.chars().count(), LONGEST_NAME);
    }

    #[test]
    fn the_last_one_stays_the_last_when_others_go() {
        let (board, other) = (Board::new(Model::Qk61V2), Board::new(Model::Qk75));
        let list = ["a", "b", "c"].map(|n| preset(&board, n)).to_vec();
        let all = Presets { list, last: Some(1), before: None };
        let without = |n| {
            let mut all = all.clone();
            all.remove(n);
            all.last.map(|l| all.list[l].name.clone())
        };
        assert_eq!([without(0), without(1), without(2)], [Some("b".into()), None, Some("b".into())]);
        assert_eq!(all.clone().checked(&board), all);
        let mut mixed = all.clone();
        mixed.list[0] = preset(&other, "x");
        let mixed = mixed.checked(&board);
        assert_eq!((mixed.list.len(), mixed.last), (2, None));
    }

    #[test]
    fn new_names_do_not_repeat() {
        let board = Board::new(Model::Qk61V1);
        let list = ["Preset 1", "Preset 3"].map(|n| preset(&board, n)).to_vec();
        assert_eq!(Presets { list, ..Default::default() }.free_name("Preset"), "Preset 2");
    }
}
