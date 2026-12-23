//! Pictures painted on the keys: how they are kept, ready ones to start from and quick ways to fill them.

use crate::board::Board;
use crate::effects::hsv;
use crate::engine::{KEYS, MODES, MOTIONS, NONE, Picture, Rgb};
use crate::i18n::tr;
use crate::keycodes::default_layers;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

/// As many drawings fit into the memory of a keyboard.
pub const SLOTS: usize = 8;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(from = "Plain", into = "Plain")]
pub struct Drawing {
    pub name: String,
    pub picture: Picture,
    /// The number of keys it was painted for.
    pub keys: usize,
}

/// The form in files: modes and motions by name, colours as on web pages.
#[derive(Serialize, Deserialize)]
struct Plain {
    name: String,
    #[serde(default)]
    motion: String,
    #[serde(default)]
    under: Option<String>,
    keys: Vec<Option<String>>,
}

impl From<Plain> for Drawing {
    fn from(p: Plain) -> Drawing {
        let mut picture = Picture::default();
        picture.motion = MOTIONS.iter().position(|m| m.0 == p.motion).unwrap_or(0) as u8;
        picture.under = MODES.iter().position(|m| Some(m.id) == p.under.as_deref()).map_or(NONE, |n| n as u8);
        let colour = |text: &str| {
            let [_, r, g, b] = u32::from_str_radix(text.strip_prefix('#')?, 16).ok()?.to_be_bytes();
            Some([r, g, b])
        };
        for (i, key) in p.keys.iter().take(KEYS).enumerate() {
            picture.set(i, key.as_deref().and_then(colour));
        }
        Drawing { name: p.name.chars().take(40).collect(), picture, keys: p.keys.len().min(KEYS) }
    }
}

impl From<Drawing> for Plain {
    fn from(d: Drawing) -> Plain {
        let text = |[r, g, b]: Rgb| format!("#{r:02x}{g:02x}{b:02x}");
        Plain {
            motion: MOTIONS[d.picture.motion as usize % MOTIONS.len()].0.into(),
            under: MODES.get(d.picture.under as usize).map(|m| m.id.into()),
            keys: (0..d.keys).map(|i| d.picture.get(i).map(text)).collect(),
            name: d.name,
        }
    }
}

/// Keys that can be painted in one go.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Area {
    #[default]
    All,
    Letters,
    Digits,
    Wasd,
    Arrows,
    Edge,
    Rest,
}

const LETTERS: RangeInclusive<u16> = 0x04..=0x1D;
const DIGITS: RangeInclusive<u16> = 0x1E..=0x27;
const WASD: [u16; 4] = [0x1A, 0x04, 0x16, 0x07];

impl Area {
    pub const ALL: [Area; 7] = {
        use Area::*;
        [All, Letters, Digits, Wasd, Arrows, Edge, Rest]
    };

    pub fn name(self) -> &'static str {
        match self {
            Area::All => tr("Всё", "All"),
            Area::Letters => tr("Буквы", "Letters"),
            Area::Digits => tr("Цифры", "Digits"),
            Area::Wasd => "WASD",
            Area::Arrows => tr("Стрелки", "Arrows"),
            Area::Edge => tr("Рамка", "Frame"),
            Area::Rest => tr("Остальное", "The rest"),
        }
    }

    /// The keys it covers, by what they type in the usual layout.
    pub fn keys(self, board: &Board) -> Vec<usize> {
        let codes = &default_layers(board)[0];
        let (width, height) = board.size();
        let inside = |i: &usize| {
            let k = &board.keys[*i];
            let code = codes[board.cell(k)];
            match self {
                Area::All => true,
                Area::Letters => LETTERS.contains(&code),
                Area::Digits => DIGITS.contains(&code),
                Area::Wasd => WASD.contains(&code),
                Area::Arrows => (0x4F..=0x52).contains(&code),
                Area::Edge => k.x == 0.0 || k.y == 0.0 || k.x + k.w >= width || k.y + 1.0 >= height,
                Area::Rest => !LETTERS.contains(&code) && !DIGITS.contains(&code),
            }
        };
        (0..board.keys.len()).filter(inside).collect()
    }
}

/// Colours one after another, `t` runs from 0 to 1.
pub fn ramp(stops: &[Rgb], t: f32) -> Rgb {
    let at = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
    let first = (at as usize).min(stops.len().saturating_sub(2));
    let (a, b) = (stops[first], stops[(first + 1).min(stops.len() - 1)]);
    std::array::from_fn(|n| (a[n] as f32 + (b[n] as f32 - a[n] as f32) * (at - first as f32)).round() as u8)
}

/// Something to start a drawing from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start {
    Blank,
    Rainbow,
    Sunset,
    Ocean,
    Neon,
    Shooter,
}

impl Start {
    pub const ALL: [Start; 6] = {
        use Start::*;
        [Blank, Rainbow, Sunset, Ocean, Neon, Shooter]
    };

    pub fn name(self) -> &'static str {
        match self {
            Start::Blank => tr("Чистый лист", "Blank"),
            Start::Rainbow => tr("Радуга", "Rainbow"),
            Start::Sunset => tr("Закат", "Sunset"),
            Start::Ocean => tr("Океан", "Ocean"),
            Start::Neon => tr("Неон", "Neon"),
            Start::Shooter => tr("Для игр", "Gaming"),
        }
    }

    pub fn picture(self, board: &Board) -> Picture {
        let mut picture = Picture::default();
        if self == Start::Blank {
            return picture;
        }
        let (width, height) = board.size();
        for (i, k) in board.keys.iter().enumerate() {
            let (x, y) = ((k.x + k.w / 2.0) / width, k.y / (height - 1.0));
            picture.set(i, Some(match self {
                Start::Rainbow => hsv(x * 224.0, 255.0, 1.0),
                Start::Sunset => ramp(&[[60, 10, 120], [200, 20, 110], [255, 80, 30], [255, 190, 40]], y),
                Start::Ocean => ramp(&[[190, 255, 250], [0, 200, 220], [0, 90, 255], [20, 20, 160]], x * 0.35 + y * 0.65),
                Start::Neon => ramp(&[[255, 0, 130], [120, 0, 255], [0, 220, 255]], x),
                _ => [0, 14, 60],
            }));
        }
        if self == Start::Shooter {
            for i in Area::Wasd.keys(board) {
                picture.set(i, Some([255, 30, 0]));
            }
            // Left hand: Q E R F, digits up to 5, Shift, Ctrl and the space bar.
            let near = [0x14, 0x08, 0x15, 0x09, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0xE1, 0xE0, 0x2C];
            let codes = &default_layers(board)[0];
            for (i, k) in board.keys.iter().enumerate() {
                if near.contains(&codes[board.cell(k)]) {
                    picture.set(i, Some([255, 150, 0]));
                }
            }
        }
        picture
    }
}

/// The key and all keys of the same colour that touch it directly or through each other.
pub fn patch(board: &Board, picture: &Picture, key: usize) -> Vec<usize> {
    let touches = |a: usize, b: usize| {
        let (a, b) = (&board.keys[a], &board.keys[b]);
        let beside = a.y == b.y && ((a.x + a.w - b.x).abs() < 0.3 || (b.x + b.w - a.x).abs() < 0.3);
        let above = (a.y - b.y).abs() < 1.4 && a.y != b.y && a.x + a.w - 0.3 > b.x && b.x + b.w - 0.3 > a.x;
        beside || above
    };
    let mut found = vec![key];
    let mut next = 0;
    while next < found.len() {
        let from = found[next];
        for i in 0..board.keys.len() {
            if !found.contains(&i) && picture.get(i) == picture.get(key) && touches(from, i) {
                found.push(i);
            }
        }
        next += 1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_survives_the_file() {
        let board = Board::new(crate::board::Model::Qk61V2);
        let mut picture = Start::Neon.picture(&board);
        picture.set(7, None);
        picture.set(8, Some([0, 0, 0]));
        (picture.motion, picture.under) = (3, 11);
        let drawing = Drawing { name: "Моё ♥".into(), picture, keys: board.keys.len() };
        let text = serde_json::to_string(&drawing).unwrap();
        assert!(text.contains(r#""motion":"wave""#) && text.contains(r#""under":"hole""#), "{text}");
        assert_eq!(serde_json::from_str::<Drawing>(&text).unwrap(), drawing);
    }

    #[test]
    fn a_strange_file_becomes_a_harmless_drawing() {
        let many = vec!["\"#ff0000\""; 500].join(",");
        let d: Drawing = serde_json::from_str(&format!(r#"{{"name":"x","motion":"?","under":"no","keys":[{many}]}}"#)).unwrap();
        assert_eq!((d.keys, d.picture.motion, d.picture.under), (KEYS, 0, NONE));
        let d: Drawing = serde_json::from_str(r##"{"name":"x","keys":["#12","red","#zzzzzz","#ff112233",null]}"##).unwrap();
        assert_eq!(d.keys, 5);
        assert_eq!((d.picture.get(1), d.picture.get(2), d.picture.get(4)), (None, None, None));
    }

    #[test]
    fn areas_know_their_keys() {
        for model in Board::all() {
            let board = Board::new(model);
            let count = |a: Area| a.keys(&board).len();
            assert_eq!((count(Area::Letters), count(Area::Digits), count(Area::Wasd)), (26, 10, 4), "{}", board.name);
            assert_eq!(count(Area::Rest) + 36, board.keys.len());
            assert_eq!(count(Area::Arrows), if model == crate::board::Model::Qk75 { 4 } else { 0 });
        }
        assert_eq!(Area::Edge.keys(&Board::new(crate::board::Model::Qk61V2)).len(), 14 + 2 * 3 + 8);
    }

    #[test]
    fn filling_stops_at_other_colours() {
        let board = Board::new(crate::board::Model::Qk61V2);
        let mut picture = Picture::default();
        assert_eq!(patch(&board, &picture, 30).len(), 61, "everything hangs together");
        for i in 14..28 {
            picture.set(i, Some([9, 9, 9]));
        }
        assert_eq!(patch(&board, &picture, 0).len(), 14, "a painted row is a wall");
        assert_eq!(patch(&board, &picture, 20).len(), 14);
        assert_eq!(patch(&board, &picture, 60).len(), 33);
    }

    #[test]
    fn a_ramp_goes_through_all_its_colours() {
        let stops = [[0, 0, 0], [100, 0, 0], [100, 200, 0]];
        assert_eq!([0.0, 0.25, 0.5, 0.75, 1.0].map(|t| ramp(&stops, t)), [[0; 3], [50, 0, 0], [100, 0, 0], [100, 100, 0], [100, 200, 0]]);
        assert_eq!(ramp(&stops[..1], 0.7), [0; 3]);
    }
}
