//! The keyboard's real content and the user's edits, kept strictly apart.
//! Nothing here talks to the keyboard: edits stay in the draft until they are written on purpose.

use crate::board::Board;
use crate::keycodes::{Codec, TRANSPARENT};
use crate::via::Fidoo;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Spot {
    Cell(u16),
    KnobLeft,
    KnobRight,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct Place {
    pub layer: u8,
    pub spot: Spot,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Light {
    pub brightness: u8,
    pub effect: u8,
    pub speed: u8,
    pub hue: u8,
    pub sat: u8,
}

/// Everything read from a keyboard. Also the format of backup files.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    /// `Board::id`
    pub keyboard: String,
    pub protocol: u16,
    /// Local time, "2026-01-31 18:05:09".
    pub date: String,
    pub layers: Vec<Vec<u16>>,
    #[serde(default)]
    pub knobs: Vec<[u16; 2]>,
    #[serde(default)]
    pub light: Option<Light>,
    #[serde(default)]
    pub lamp: Option<Light>,
    #[serde(default)]
    pub macros: Vec<u8>,
    #[serde(default = "usual_macro_count")]
    pub macro_count: u8,
    /// Only with the Fidoo firmware.
    #[serde(default)]
    pub fidoo: Option<Fidoo>,
}

fn usual_macro_count() -> u8 {
    16
}

impl Snapshot {
    pub fn get(&self, p: Place) -> Option<u16> {
        match p.spot {
            Spot::Cell(c) => self.layers.get(p.layer as usize)?.get(c as usize).copied(),
            Spot::KnobLeft => self.knobs.get(p.layer as usize).map(|k| k[0]),
            Spot::KnobRight => self.knobs.get(p.layer as usize).map(|k| k[1]),
        }
    }

    pub fn put(&mut self, p: Place, code: u16) {
        let l = p.layer as usize;
        let slot = match p.spot {
            Spot::Cell(c) => self.layers.get_mut(l).and_then(|x| x.get_mut(c as usize)),
            Spot::KnobLeft => self.knobs.get_mut(l).map(|k| &mut k[0]),
            Spot::KnobRight => self.knobs.get_mut(l).map(|k| &mut k[1]),
        };
        if let Some(slot) = slot {
            *slot = code;
        }
    }

    pub fn places(&self) -> impl Iterator<Item = Place> + '_ {
        let cells = self.layers.iter().enumerate().flat_map(|(l, codes)| {
            (0..codes.len()).map(move |c| Place { layer: l as u8, spot: Spot::Cell(c as u16) })
        });
        let knobs = (0..self.knobs.len())
            .flat_map(|l| [Spot::KnobLeft, Spot::KnobRight].map(|spot| Place { layer: l as u8, spot }));
        cells.chain(knobs)
    }

    /// Checks a file from disk before anything is taken from it.
    pub fn fits(&self, board: &Board) -> bool {
        self.keyboard == board.id
            && !self.layers.is_empty()
            && self.layers.len() <= 32
            && self.layers.iter().all(|l| l.len() == board.cells())
    }
}

/// Unfinished edits as they are kept on disk between runs.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub struct Edits {
    keys: Vec<(Place, u16)>,
    pub macros: Option<Vec<u8>>,
    pub light: Option<Light>,
    pub lamp: Option<Light>,
}

#[derive(Clone, Default)]
struct Pending {
    keys: BTreeMap<Place, u16>,
    macros: Option<Vec<u8>>,
    light: Option<Light>,
    lamp: Option<Light>,
}

pub struct Draft {
    base: Snapshot,
    pending: Pending,
    undo: Vec<Pending>,
}

impl Draft {
    pub fn new(base: Snapshot, edits: Edits) -> Self {
        let keys = edits.keys.into_iter().collect();
        let pending = Pending { keys, macros: edits.macros, light: edits.light, lamp: edits.lamp };
        let mut d = Draft { base, pending, undo: vec![] };
        d.tidy();
        d
    }

    pub fn base(&self) -> &Snapshot {
        &self.base
    }

    /// The keyboard was read again. Edits stay, except those it already has.
    pub fn rebase(&mut self, base: Snapshot) {
        self.base = base;
        self.undo.clear();
        self.tidy();
    }

    fn tidy(&mut self) {
        let base = &self.base;
        self.pending.keys.retain(|p, code| base.get(*p).is_some_and(|b| b != *code));
        let p = &mut self.pending;
        p.macros = p.macros.take().filter(|m| *m != base.macros && m.len() == base.macros.len());
        p.light = p.light.filter(|l| base.light.is_some_and(|b| b != *l));
        p.lamp = p.lamp.filter(|l| base.lamp.is_some_and(|b| b != *l));
    }

    pub fn edits(&self) -> Edits {
        let p = &self.pending;
        Edits { keys: self.key_edits(), macros: p.macros.clone(), light: p.light, lamp: p.lamp }
    }

    pub fn key_edits(&self) -> Vec<(Place, u16)> {
        self.pending.keys.iter().map(|(p, c)| (*p, *c)).collect()
    }

    pub fn code(&self, p: Place) -> u16 {
        self.pending.keys.get(&p).copied().or_else(|| self.base.get(p)).unwrap_or(TRANSPARENT)
    }

    pub fn is_changed(&self, p: Place) -> bool {
        self.pending.keys.contains_key(&p)
    }

    pub fn layer_changes(&self, layer: usize) -> usize {
        self.pending.keys.keys().filter(|p| p.layer as usize == layer).count()
    }

    /// Keys and macros that wait for an explicit write.
    pub fn waiting(&self) -> usize {
        self.pending.keys.len() + self.pending.macros.is_some() as usize
    }

    fn step(&mut self) {
        self.undo.push(self.pending.clone());
    }

    pub fn set(&mut self, places: &[(Place, u16)]) {
        if places.iter().all(|(p, c)| self.code(*p) == *c) {
            return;
        }
        self.step();
        self.pending.keys.extend(places.iter().copied());
        self.tidy();
    }

    pub fn swap(&mut self, a: Place, b: Place) {
        let (ca, cb) = (self.code(a), self.code(b));
        self.set(&[(a, cb), (b, ca)]);
    }

    /// Puts one key back to what the keyboard has.
    pub fn restore(&mut self, p: Place) {
        if let Some(code) = self.base.get(p) {
            self.set(&[(p, code)]);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            let (light, lamp) = (self.pending.light, self.pending.lamp);
            self.pending = Pending { light, lamp, ..previous };
        }
    }

    /// Drops all key and macro edits. Can be undone.
    pub fn discard(&mut self) {
        self.step();
        self.pending.keys.clear();
        self.pending.macros = None;
    }

    pub fn macros(&self) -> &[u8] {
        self.pending.macros.as_deref().unwrap_or(&self.base.macros)
    }

    pub fn macro_edit(&self) -> Option<Vec<u8>> {
        self.pending.macros.clone()
    }

    pub fn set_macros(&mut self, raw: Vec<u8>) {
        self.pending.macros = Some(raw);
        self.tidy();
    }

    pub fn light(&self) -> Option<Light> {
        self.pending.light.or(self.base.light)
    }

    pub fn lamp(&self) -> Option<Light> {
        self.pending.lamp.or(self.base.lamp)
    }

    pub fn set_light(&mut self, light: Light) {
        self.pending.light = Some(light);
        self.tidy();
    }

    pub fn set_lamp(&mut self, lamp: Light) {
        self.pending.lamp = Some(lamp);
        self.tidy();
    }

    /// The keyboard reported its charge and the like anew.
    pub fn refresh(&mut self, fidoo: Fidoo) {
        self.base.fidoo = Some(fidoo);
    }

    /// Light settings the keyboard does not have yet: (backlight, separate strip).
    pub fn light_edits(&self) -> (Option<Light>, Option<Light>) {
        (self.pending.light, self.pending.lamp)
    }

    /// The keyboard has taken the light settings, so they are no longer edits.
    pub fn light_written(&mut self) {
        self.base.light = self.light();
        self.base.lamp = self.lamp();
        self.pending.light = None;
        self.pending.lamp = None;
    }

    /// Brings a saved file into the draft as ordinary edits, one undo step in total.
    pub fn load(&mut self, file: &Snapshot) {
        let (from, to) = (Codec { version: file.protocol }, Codec { version: self.base.protocol });
        self.step();
        for p in file.places().filter(|p| self.base.get(*p).is_some()) {
            if let Some(code) = file.get(p) {
                self.pending.keys.insert(p, to.encode(from.decode(code)));
            }
        }
        if file.macros.len() == self.base.macros.len() {
            self.pending.macros = Some(file.macros.clone());
        }
        self.tidy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Model;

    fn base() -> Snapshot {
        let board = Board::new(Model::Qk75);
        Snapshot {
            keyboard: board.id.into(),
            protocol: 12,
            date: String::new(),
            layers: crate::keycodes::default_layers(&board),
            knobs: vec![[0xAA, 0xA9]; 4],
            light: Some(Light::default()),
            lamp: None,
            macros: vec![0; 64],
            macro_count: 16,
            fidoo: None,
        }
    }

    fn cell(layer: u8, c: u16) -> Place {
        Place { layer, spot: Spot::Cell(c) }
    }

    #[test]
    fn setting_the_original_value_is_not_an_edit() {
        let mut d = Draft::new(base(), Edits::default());
        let p = cell(0, 5);
        let original = d.code(p);
        d.set(&[(p, 0x29)]);
        assert_eq!((d.waiting(), d.is_changed(p)), (1, true));
        d.set(&[(p, original)]);
        assert_eq!(d.waiting(), 0);
        d.undo();
        assert_eq!(d.code(p), 0x29);
        d.undo();
        assert_eq!((d.code(p), d.can_undo()), (original, false));
    }

    #[test]
    fn edits_survive_a_new_read_and_vanish_once_written() {
        let mut d = Draft::new(base(), Edits::default());
        d.set(&[(cell(0, 5), 0x29), (Place { layer: 1, spot: Spot::KnobLeft }, 0x52)]);
        let mut again = Draft::new(base(), d.edits());
        assert_eq!(again.waiting(), 2);
        let mut written = base();
        written.layers[0][5] = 0x29;
        written.knobs[1][0] = 0x52;
        again.rebase(written);
        assert_eq!(again.waiting(), 0);
        assert_eq!(again.code(cell(0, 5)), 0x29);
    }

    #[test]
    fn edits_for_missing_keys_are_dropped() {
        let edits = Edits { keys: vec![(cell(9, 0), 4), (cell(0, 999), 4)], ..Default::default() };
        assert_eq!(Draft::new(base(), edits).waiting(), 0);
    }

    #[test]
    fn swapping_moves_both_keys() {
        let mut d = Draft::new(base(), Edits::default());
        let (a, b) = (cell(0, 33), cell(0, 34));
        let (ca, cb) = (d.code(a), d.code(b));
        d.swap(a, b);
        assert_eq!((d.code(a), d.code(b), d.waiting()), (cb, ca, 2));
        d.undo();
        assert_eq!(d.waiting(), 0);
    }

    #[test]
    fn a_file_from_another_firmware_is_translated_and_undone_in_one_step() {
        let mut d = Draft::new(base(), Edits::default());
        let mut file = base();
        file.protocol = 11;
        file.layers[0][3] = 0x7F02;
        file.macros[0] = b'x';
        d.load(&file);
        assert_eq!(d.code(cell(0, 3)), 0x7E02);
        assert_eq!(d.macros()[0], b'x');
        d.undo();
        assert_eq!(d.waiting(), 0);
    }

    #[test]
    fn files_for_another_keyboard_do_not_fit() {
        assert!(base().fits(&Board::new(Model::Qk75)));
        assert!(!base().fits(&Board::new(Model::Qk61V2)));
        let mut short = base();
        short.layers[0].pop();
        assert!(!short.fits(&Board::new(Model::Qk75)));
    }
}
