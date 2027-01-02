//! Presets: all that a keyboard does and shows, kept under a name to be put on again in one go.

use crate::board::{Board, Model};
use crate::draft::{Light, Snapshot};
use crate::drawing::Drawing;
use crate::keycodes::{Action, Codec};
use crate::macros;
use crate::engine::Rgb;
use crate::stage::Source;
use crate::store;
use crate::via::Fidoo;
use serde::{Deserialize, Serialize};
use std::path::Path;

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
    /// It was made to be passed on. Layers, lights and macros may be missing, and its macros go next to those that the
    /// keyboard has.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    /// The times of sleep are not a part of it. `all.fidoo` is there nevertheless, because it tells how to read the keys.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_times: bool,
}

/// What of a preset goes into a file or comes out of it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Parts {
    /// Under the keys and the indicator, together with the drawing and the text they show.
    pub light: bool,
    pub layers: Vec<bool>,
    /// Those on the keys of these layers.
    pub macros: bool,
    pub times: bool,
}

impl Parts {
    pub fn is_nothing(&self) -> bool {
        !self.light && !self.times && !self.layers.contains(&true)
    }
}

/// Why nothing can be taken from a file.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Refusal {
    Strange,
    /// It holds only what a later version of the app knows.
    Newer,
    /// It is for another keyboard, which a drawing does not name.
    Other(Option<Model>),
}

/// The largest files of this app have some 100 KB. Whoever drops a film on the window should not wait for it.
const LARGEST: u64 = 1 << 20;

/// How a part lies in its file. Up to version 0.1.8 the app knew only whole presets. It would empty the memory for
/// macros if none came along, so it must not take a part for a preset.
#[derive(Serialize, Deserialize)]
struct Parcel<T> {
    shared: T,
}

/// Writes what is passed on.
pub fn save(path: &Path, p: &Preset) -> std::io::Result<()> {
    store::write(path, &Parcel { shared: p })
}

/// Reads a preset, a copy of a keymap or a drawing that somebody has passed on. `newest` is for copies that do not
/// tell which firmware of the factory they are from, and `light` is how bright and fast a drawing is going to be.
pub fn open(path: &Path, board: &Board, newest: bool, light: Light) -> Result<Preset, Refusal> {
    if !std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= LARGEST) {
        return Err(Refusal::Strange);
    }
    let around = |name: String, all| Preset {
        name,
        all,
        new_firmware: newest,
        drawing: None,
        text: None,
        own: None,
        shared: false,
        no_times: false,
    };
    let p = if let Ok(Parcel { shared }) = store::read::<Parcel<Preset>>(path) {
        Preset { shared: true, ..shared }
    } else if let Ok(p) = store::read::<Preset>(path) {
        p
    } else if let Ok(copy) = store::read::<Snapshot>(path) {
        around(path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), copy)
    } else if let Ok(d) = store::read::<Drawing>(path) {
        if d.keys != board.keys.len() {
            return Err(Refusal::Other(None));
        }
        let light = Some(Light { effect: Source::Drawing(0).number(), ..light });
        let all = Snapshot { light, ..Snapshot::nothing(board) };
        Preset { drawing: Some(d.clone()), shared: true, no_times: true, ..around(d.name, all) }
    } else {
        return Err(Refusal::Strange);
    };
    let model = Board::by_id(&p.all.keyboard).ok_or(Refusal::Strange)?;
    if model != board.model {
        return Err(Refusal::Other(Some(model)));
    }
    let p = p.checked(board).ok_or(Refusal::Strange)?;
    if p.parts().is_nothing() { Err(Refusal::Newer) } else { Ok(p) }
}

pub const LONGEST_NAME: usize = 32;

impl Preset {
    /// Goes through what comes from a file. A keymap of another keyboard is refused, and lights that this version of
    /// the app does not know are left out.
    pub fn checked(mut self, board: &Board) -> Option<Preset> {
        let fits = if self.shared { self.all.fits_in_part(board) } else { self.all.fits(board) };
        if !fits {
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

    /// The times until the lights go out and until the keyboard sleeps.
    pub fn times(&self) -> Option<(u8, u8)> {
        self.all.fidoo.filter(|_| !self.no_times).map(|f| (f.dark, f.sleep))
    }

    /// Numbers of the macros on the keys of these layers, without empty ones.
    pub fn macros_on(&self, layers: &[bool]) -> Vec<u8> {
        let (all, codec) = (&self.all, Codec { version: self.all.protocol });
        let chosen = || all.places().filter(|p| layers.get(p.layer as usize) == Some(&true)).filter_map(|p| all.get(p));
        let list = macros::split(&all.macros, all.macro_count.min(16) as usize);
        let used = |n: &u8| !list[*n as usize].is_empty() && chosen().any(|code| codec.decode(code) == Action::Macro(*n));
        (0..list.len() as u8).filter(used).collect()
    }

    /// All that is in it.
    pub fn parts(&self) -> Parts {
        let layers: Vec<bool> = self.all.layers.iter().map(|l| !l.is_empty()).collect();
        Parts {
            light: self.all.light.is_some() || self.all.lamp.is_some(),
            macros: !self.macros_on(&layers).is_empty(),
            layers,
            times: self.times().is_some(),
        }
    }

    /// Only these parts of it, to be passed on. What nobody has asked for is not in there either: macros that are on
    /// no key, the charge, the date.
    pub fn only(&self, parts: &Parts) -> Preset {
        let all = &self.all;
        let keys = parts.layers.contains(&true);
        let layers = all.layers.iter().enumerate();
        let layers = layers.map(|(l, codes)| if parts.layers.get(l) == Some(&true) { codes.clone() } else { vec![] }).collect();
        let used = if parts.macros { self.macros_on(&parts.layers) } else { vec![] };
        let mut list = macros::split(&all.macros, all.macro_count as usize);
        for (n, m) in list.iter_mut().enumerate() {
            if !used.contains(&(n as u8)) {
                m.clear();
            }
        }
        let times = self.times().filter(|_| parts.times);
        let fidoo = all.fidoo.filter(|_| keys || times.is_some()).map(|f| {
            let (dark, sleep) = times.unwrap_or_default();
            Fidoo { dark, sleep, battery: 0, charging: false, link: 0, drawn: 0, mac: None, ..f }
        });
        // Without the other layers the keys may no longer tell which firmware numbers them.
        let newest = Board::by_id(&all.keyboard).and_then(|m| all.is_newest(&Board::new(m)));
        Preset {
            name: self.name.clone(),
            all: Snapshot {
                keyboard: all.keyboard.clone(),
                protocol: all.protocol,
                version: all.version.filter(|_| keys),
                date: String::new(),
                layers,
                knobs: if keys { all.knobs.clone() } else { vec![] },
                light: all.light.filter(|_| parts.light),
                lamp: all.lamp.filter(|_| parts.light),
                macros: if used.is_empty() { vec![] } else { macros::chain(&list) },
                macro_count: all.macro_count,
                fidoo,
                pictures: vec![],
            },
            new_firmware: newest.unwrap_or(self.new_firmware),
            drawing: self.drawing.clone().filter(|_| parts.light),
            text: self.text.clone().filter(|_| parts.light),
            own: self.own.filter(|_| parts.light),
            shared: true,
            no_times: times.is_none(),
        }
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
        Preset { name: name.into(), all, new_firmware: false, drawing: None, text: None, own: None, shared: false, no_times: false }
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

    /// A preset with two macros, of which one is on a key of the third layer.
    fn rich(board: &Board) -> Preset {
        let mut p = preset(board, "rich");
        p.all.layers[2][5] = 0x7701;
        p.all.macros = b"my password\0hello\0\0\0".to_vec();
        p.all.date = "2027-01-02 12:00:00".into();
        p.all.fidoo = Some(crate::via::Fidoo { battery: 77, dark: 5, sleep: 9, mac: Some(true), ..Default::default() });
        p
    }

    #[test]
    fn only_what_was_chosen_is_passed_on() {
        let board = Board::new(Model::Qk61V2);
        let p = rich(&board);
        let all = Parts { light: true, layers: vec![true; 4], macros: true, times: true };
        assert_eq!(p.parts(), all);

        let whole = p.only(&all);
        assert!(whole.shared && whole.clone().checked(&board).is_some());
        assert_eq!(whole.all.macros, [&b"\0hello\0"[..], &[0; 14]].concat(), "the other macro is on no key");
        assert_eq!((whole.parts(), whole.times()), (all, Some((5, 9))));
        let fidoo = whole.all.fidoo.unwrap();
        assert_eq!((whole.all.date.as_str(), fidoo.battery, fidoo.mac), ("", 0, None), "nobody has asked for that");

        let parts = Parts { light: true, layers: vec![false; 4], ..Default::default() };
        let light = p.only(&parts);
        assert_eq!(light.parts(), parts);
        assert!(light.all.macros.is_empty() && light.all.fidoo.is_none());
        assert!(light.checked(&board).is_some(), "a part is as good as a whole");

        let parts = Parts { layers: vec![false, false, true, false], ..Default::default() };
        let keys = p.only(&parts);
        assert_eq!(keys.parts(), parts);
        assert_eq!((keys.all.light, keys.times(), keys.all.macros.len()), (None, None, 0));
        assert!(keys.all.fidoo.is_some(), "without it nobody could read the keys");
        assert_eq!(keys.all.layers[2], p.all.layers[2]);
        assert_eq!((p.macros_on(&[true; 4]), p.macros_on(&[true, true, false, true])), (vec![1], vec![]));
    }

    #[test]
    fn every_file_of_the_app_can_be_opened_and_others_are_refused() {
        let (board, other) = (Board::new(Model::Qk61V2), Board::new(Model::Qk75));
        let store = crate::store::temporary("open");
        let path = store.dir().join("file.json");
        let light = Light { brightness: 99, ..Default::default() };
        let open = |board| super::open(&path, board, false, light);
        let only_light = Parts { light: true, ..Default::default() };
        let p = rich(&board);

        crate::store::write(&path, &p).unwrap();
        assert_eq!(open(&board), Ok(p.clone()), "presets of earlier versions");
        assert_eq!(open(&other), Err(Refusal::Other(Some(Model::Qk61V2))));
        save(&path, &p.only(&only_light)).unwrap();
        assert!(open(&board).unwrap().parts().light);
        // Version 0.1.8 would take it for a whole preset and empty the memory for macros.
        assert!(store::read::<Preset>(&path).is_err(), "earlier versions refuse it");

        crate::store::write(&path, &p.all).unwrap();
        let copy = open(&board).unwrap();
        assert_eq!((copy.name.as_str(), &copy.all), ("file", &p.all), "a copy of a keymap is called like its file");

        let picture = Start::Sunset.picture(&board);
        crate::store::write(&path, &Drawing { name: "Sunset".into(), picture, keys: board.keys.len() }).unwrap();
        let drawing = open(&board).unwrap();
        assert_eq!((drawing.name.as_str(), drawing.all.light.unwrap().brightness), ("Sunset", 99));
        assert!(drawing.shared && drawing.drawing.is_some_and(|d| d.picture == picture));
        assert_eq!(open(&other), Err(Refusal::Other(None)));

        let mut later = p.only(&only_light);
        later.all.light = Some(Light { effect: 199, ..light });
        save(&path, &later).unwrap();
        assert_eq!(open(&board), Err(Refusal::Newer));

        for bytes in [&b"{}"[..], b"", b"PNG", &vec![b' '; LARGEST as usize + 1]] {
            std::fs::write(&path, bytes).unwrap();
            assert_eq!(open(&board), Err(Refusal::Strange));
        }
        std::fs::remove_dir_all(store.dir()).unwrap();
        assert_eq!(open(&board), Err(Refusal::Strange));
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
