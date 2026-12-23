//! The keyboard's real content and the user's edits, kept strictly apart.
//! Nothing here talks to the keyboard: edits stay in the draft until they are written on purpose.

use crate::board::{Board, Model, Vendor};
use crate::keycodes::{Action, Codec, TRANSPARENT};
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
    /// The version of the firmware as the USB descriptor has it. Behind the dongle nobody tells it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u16>,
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
    /// The drawings byte for byte as the keyboard has them, no bytes for an empty place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<Vec<u8>>,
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

    /// Two generations of the factory's firmware for the QK61 V2 number some of their keys differently, this is true
    /// for the newer. 0.0.2 is known to be of the older one and 0.0.6 of the newer. For other versions those keys
    /// tell it that are still where the factory has put them, and without such keys there is nothing to go by.
    pub fn is_newest(&self, board: &Board) -> Option<bool> {
        const FN: [usize; 2] = [2, 3];
        const SIGNS: [(usize, Vendor); 3] =
            [(5 * 16 + 5, Vendor::LightToggle), (4 * 16 + 2, Vendor::LampNext), (4 * 16 + 3, Vendor::LampHueUp)];
        let ([old, new], Model::Qk61V2) = (board.vendor_keys, board.model) else { return None };
        match self.version {
            Some(..=2) => return Some(false),
            Some(6..) => return Some(true),
            _ => {}
        }
        let codec = Codec { version: self.protocol };
        let vote = |(layer, (cell, key)): (usize, (usize, Vendor))| {
            let code = self.layers.get(layer).and_then(|l| l.get(cell)).copied().unwrap_or(0);
            let Action::Vendor(n) = codec.decode(code) else { return 0 };
            let is = |list: &[Vendor]| (list.get(n as usize) == Some(&key)) as i32;
            is(new) - is(old)
        };
        let votes: i32 = FN.into_iter().flat_map(|l| SIGNS.map(|s| (l, s))).map(vote).sum();
        (votes != 0).then_some(votes > 0)
    }

    pub fn picture(&self, slot: usize) -> &[u8] {
        self.pictures.get(slot).map_or(&[], Vec::as_slice)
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

    /// The keyboard has got another drawing, or none.
    pub fn picture_written(&mut self, slot: usize, bytes: Vec<u8>) {
        let list = &mut self.base.pictures;
        list.resize(list.len().max(slot + 1), vec![]);
        list[slot] = bytes;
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

    /// The content as the screen shows it, with all edits in it.
    pub fn whole(&self) -> Snapshot {
        let mut all = self.base.clone();
        self.pending.keys.iter().for_each(|(p, code)| all.put(*p, *code));
        Snapshot { light: self.light(), lamp: self.lamp(), macros: self.macros().to_vec(), ..all }
    }

    /// Keys and macros of a file in the terms of this keyboard. No macros if they do not fit into it.
    /// `keys` are the vendor keys as the firmware of the file numbers them, and as this one does.
    fn translated(&self, file: &Snapshot, keys: [&[Vendor]; 2]) -> (Vec<(Place, u16)>, Option<Vec<u8>>) {
        let (from, to) = (Codec { version: file.protocol }, Codec { version: self.base.protocol });
        let action = |code| match from.decode(code) {
            Action::Vendor(n) => match keys[0].get(n as usize) {
                // A key that this firmware does not have does nothing.
                Some(v) => keys[1].iter().position(|k| k == v).map_or(Action::Nothing, |n| Action::Vendor(n as u8)),
                // Not all of them are known, above all those of the first QK61. In the same firmware they stay as they
                // are, but in another one the number may stand for anything, even for clearing the memory.
                None if keys[0] == keys[1] => Action::Vendor(n),
                None => Action::Nothing,
            },
            action => action,
        };
        let places = file.places().filter(|p| self.base.get(*p).is_some());
        let codes = places.filter_map(|p| Some((p, to.encode(action(file.get(p)?))))).collect();
        // The memory for macros may have another size. What matters is that nothing gets cut off.
        let (used, room) = (file.macros.iter().rposition(|b| *b != 0).map_or(0, |n| n + 2), self.base.macros.len());
        let macros = (used <= room).then(|| {
            let mut macros = file.macros.clone();
            macros.resize(room, 0);
            macros
        });
        (codes, macros)
    }

    /// Whether the screen shows the same keys and macros as the file. `keys` as for `load`.
    pub fn has(&self, file: &Snapshot, keys: [&[Vendor]; 2]) -> bool {
        let (codes, macros) = self.translated(file, keys);
        codes.iter().all(|(p, code)| self.code(*p) == *code) && macros.is_none_or(|m| m == self.macros())
    }

    /// Brings a saved file into the draft as ordinary edits, one undo step in total.
    /// `keys` are the vendor keys as the firmware of the file numbers them, and as this one does.
    pub fn load(&mut self, file: &Snapshot, keys: [&[Vendor]; 2]) {
        let (codes, macros) = self.translated(file, keys);
        self.step();
        self.pending.keys.extend(codes);
        self.pending.macros = macros.or(self.pending.macros.take());
        self.tidy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Snapshot {
        let board = Board::new(Model::Qk75);
        Snapshot {
            keyboard: board.id.into(),
            protocol: 12,
            version: None,
            date: String::new(),
            layers: crate::keycodes::default_layers(&board),
            knobs: vec![[0xAA, 0xA9]; 4],
            light: Some(Light::default()),
            lamp: None,
            macros: vec![0; 64],
            macro_count: 16,
            fidoo: None,
            pictures: vec![],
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
    fn the_keymap_tells_which_firmware_it_is_from() {
        let board = Board::new(Model::Qk61V2);
        let mut s = Snapshot { layers: crate::keycodes::default_layers(&board), ..base() };
        assert_eq!(s.is_newest(&board), Some(false));
        // The newer firmware has the same keys in the same places under its own numbers.
        for code in s.layers[2..].iter_mut().flatten().filter(|c| **c >= 0x7E08 && **c < 0x7E40) {
            let same = |v: &Vendor| *v == board.vendor_keys[0][(*code - 0x7E00) as usize];
            *code = board.vendor_keys[1].iter().position(same).map_or(0, |n| 0x7E00 + n as u16);
        }
        assert_eq!(s.is_newest(&board), Some(true));
        s.layers[2..].iter_mut().for_each(|l| l.fill(TRANSPARENT));
        assert_eq!([None, Some(2), Some(4), Some(6)].map(|version| Snapshot { version, ..s.clone() }.is_newest(&board)), [
            None,
            Some(false),
            None,
            Some(true)
        ]);
    }

    #[test]
    fn a_file_from_another_firmware_is_translated_and_undone_in_one_step() {
        let mut d = Draft::new(base(), Edits::default());
        let mut file = base();
        file.protocol = 11;
        file.layers[0][3..7].copy_from_slice(&[0x7F02, 0x7F01, 0x7F00, 0x7F05]);
        file.macros = vec![0; 80];
        file.macros[..2].copy_from_slice(b"xy");
        d.load(&file, [&[Vendor::Usb, Vendor::Sleep1, Vendor::Battery], &[Vendor::Battery, Vendor::Usb]]);
        assert_eq!([3, 4, 5, 6].map(|c| d.code(cell(0, c))), [0x7E00, 0, 0x7E01, 0], "each firmware numbers its keys anew");
        assert_eq!((d.macros().len(), &d.macros()[..3]), (64, &b"xy\0"[..]));
        d.undo();
        assert_eq!(d.waiting(), 0);
        // Macros that do not fit are left out, not cut.
        file.macros[70] = b'z';
        d.load(&file, [&[], &[]]);
        assert_eq!(d.macro_edit(), None);
        assert_eq!(d.code(cell(0, 3)), 0x7E02, "a key that nobody knows keeps its number");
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
