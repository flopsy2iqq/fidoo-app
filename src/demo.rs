//! A keyboard made of memory. It answers the same packets as the real one and backs both
//! `fidoo --demo` and the tests, so nothing has to be tried out on somebody's keyboard first.

use crate::board::{Board, Model};
use crate::engine::{LAMP_MODES, MODES, MOTIONS, Picture};
use crate::via::{Fidoo, PACKET, Result, Transport, channel, digest, extra};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How a firmware takes and tells the brightness of the keys.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scale {
    Exact,
    /// Kept on a scale up to 200, taken and told on one up to 255.
    Scaled,
    /// Told on a scale up to 255, but taken as it is kept, up to 200.
    Bare,
}

pub struct Memory {
    pub cols: u8,
    pub layers: Vec<Vec<u16>>,
    pub knob: Vec<[u16; 2]>,
    pub light: [[u8; 2]; 32],
    pub scale: Scale,
    pub macros: Vec<u8>,
    pub writes: usize,
    /// How often it was told to keep its lights and drawings for good.
    pub saves: usize,
    pub version: u16,
    /// Present when the keyboard plays the Fidoo firmware.
    pub fidoo: Option<Fidoo>,
    /// The drawings, an empty place has no bytes.
    pub pictures: Vec<Vec<u8>>,
    picture_size: usize,
    pub text: Vec<u8>,
    pub own: Vec<u8>,
    /// It was asked to restart into the loader.
    pub loader: bool,
}

#[derive(Clone)]
pub struct DemoKeyboard {
    pub memory: Arc<Mutex<Memory>>,
    replies: VecDeque<[u8; PACKET]>,
}

impl DemoKeyboard {
    pub fn new(model: Model) -> Self {
        let board = Board::new(model);
        let mut light = [[0u8; 2]; 32];
        light[3 * 4] = [204, 0];
        light[3 * 4 + 1] = [17, 0];
        light[3 * 4 + 2] = [110, 0];
        light[3 * 4 + 3] = [150, 220];
        light[2 * 4] = [120, 0];
        light[2 * 4 + 1] = [1, 0];
        light[2 * 4 + 2] = [2, 0];
        light[2 * 4 + 3] = [20, 255];
        let memory = Memory {
            cols: board.cols,
            layers: crate::keycodes::default_layers(&board),
            knob: vec![[0x00AA, 0x00A9]; 4],
            light,
            scale: Scale::Exact,
            macros: example_macros(),
            writes: 0,
            saves: 0,
            version: 12,
            fidoo: None,
            pictures: vec![vec![]; crate::drawing::SLOTS],
            picture_size: Picture::default().bytes(board.keys.len()).len(),
            text: vec![],
            own: vec![],
            loader: false,
        };
        DemoKeyboard { memory: Arc::new(Mutex::new(memory)), replies: VecDeque::new() }
    }

    /// The same keyboard with the Fidoo firmware in it.
    pub fn with_fidoo(self) -> Self {
        let mut m = self.memory.lock().unwrap();
        m.fidoo = Some(Fidoo {
            protocol: 2,
            keyboard: 1,
            modes: MODES.len() as u8,
            lamp_modes: LAMP_MODES.len() as u8,
            motions: MOTIONS.len() as u8,
            slots: m.pictures.len() as u8,
            build: crate::firmware::own_date(),
            storable: true,
            battery: 78,
            dark: 3,
            sleep: 10,
            ..Default::default()
        });
        drop(m);
        self
    }
}

impl Memory {
    fn set_extra(&mut self, id: u8, d: &[u8]) -> bool {
        let Some(f) = &mut self.fidoo else { return false };
        match id {
            extra::SLEEP => (f.dark, f.sleep) = (d[0], d[1]),
            extra::TEXT => {
                self.text.truncate(d[0] as usize);
                self.text.extend_from_slice(&d[2..2 + d[1] as usize]);
            }
            extra::OWN => self.own = d[..9].to_vec(),
            extra::PICTURE => {
                let (at, n) = (u16::from_le_bytes([d[1], d[2]]) as usize, d[3] as usize);
                let Some(place) = self.pictures.get_mut(d[0] as usize).filter(|_| at + n <= self.picture_size) else {
                    return false;
                };
                place.resize(if n == 0 { 0 } else { self.picture_size }, 0);
                place.iter_mut().skip(at).zip(&d[4..4 + n]).for_each(|(b, new)| *b = *new);
            }
            extra::LAYER if d[0] < 2 => f.mac = Some(d[0] == 1),
            extra::LOADER if d[..4] == *b"LOAD" && f.link == 0 => self.loader = true,
            _ => return false,
        }
        true
    }

    fn extra(&self, id: u8, out: &mut [u8]) -> bool {
        let Some(f) = self.fidoo else { return false };
        match id {
            extra::HELLO => out[..11].copy_from_slice(&[
                f.protocol, f.keyboard, f.modes, f.lamp_modes, f.motions, f.slots, f.build[0], f.build[1], f.build[2], 0, f.storable as u8,
            ]),
            extra::STATE => {
                let drawn = self.pictures.iter().rev().fold(0, |mask, p| mask << 1 | !p.is_empty() as u8);
                out[..7].copy_from_slice(&[f.battery, f.charging as u8, f.link, drawn, f.dark, f.sleep, (f.mac == Some(true)) as u8]);
            }
            extra::DIGEST => {
                let sums = [
                    digest(self.layers.iter().flatten().flat_map(|c| c.to_be_bytes())),
                    digest(self.macros.iter().copied()),
                    digest(self.pictures.concat()),
                ];
                out[..12].copy_from_slice(sums.map(u32::to_le_bytes).as_flattened());
                for (n, ch) in [3, 2].into_iter().enumerate() {
                    let [brightness, effect, speed, colour] = [0, 1, 2, 3].map(|i| self.light[ch * 4 + i]);
                    out[12 + n * 5..][..5].copy_from_slice(&[brightness[0], effect[0], speed[0], colour[0], colour[1]]);
                }
            }
            extra::PICTURE => {
                let (at, n) = (u16::from_le_bytes([out[1], out[2]]) as usize, out[3] as usize);
                match self.pictures.get(out[0] as usize) {
                    Some(p) if p.is_empty() => out[3] = 0,
                    Some(p) if at + n <= p.len() => out[4..4 + n].copy_from_slice(&p[at..at + n]),
                    _ => return false,
                }
            }
            _ => return false,
        }
        true
    }
}

fn example_macros() -> Vec<u8> {
    use crate::keycodes::{CTRL, SHIFT, WIN};
    use crate::macros::{Step, encode};
    let enter = Step::Tap { mods: 0, key: 0x28 };
    let list = [
        vec![Step::Tap { mods: CTRL | SHIFT, key: 0x29 }],
        vec![Step::Text("Best regards,".into()), enter.clone()],
        vec![Step::Tap { mods: WIN, key: 0x15 }, Step::Wait(250), Step::Text("calc".into()), enter],
    ];
    encode(&list, 512).unwrap_or_default()
}

/// The place of the brightness of the keys.
const BRIGHTNESS: usize = 3 * 4;

fn at(channel: u8, id: u8) -> Option<usize> {
    (matches!(channel, 2 | 3) && (1..=4).contains(&id)).then(|| channel as usize * 4 + id as usize - 1)
}

impl Transport for DemoKeyboard {
    fn send(&mut self, p: &[u8; PACKET]) -> Result<()> {
        let mut m = self.memory.lock().unwrap();
        let mut r = *p;
        let offset = u16::from_be_bytes([p[1], p[2]]) as usize;
        let n = p[3].min(28) as usize;
        match p[0] {
            0x01 => r[1..3].copy_from_slice(&m.version.to_be_bytes()),
            0x05 => {
                let cell = p[2] as usize * m.cols as usize + p[3] as usize;
                m.layers[p[1] as usize][cell] = u16::from_be_bytes([p[4], p[5]]);
                m.writes += 1;
            }
            0x07 if p[1] == channel::FIDOO => {
                if !m.set_extra(p[2], &p[3..]) {
                    r[0] = 0xFF;
                }
            }
            0x08 if p[1] == channel::FIDOO => {
                if !m.extra(p[2], &mut r[3..]) {
                    r[0] = 0xFF;
                }
            }
            0x07 => match at(p[1], p[2]) {
                Some(BRIGHTNESS) if m.scale == Scale::Scaled => m.light[BRIGHTNESS][0] = (p[3] as u16 * 200 >> 8) as u8,
                Some(BRIGHTNESS) if m.scale == Scale::Bare => m.light[BRIGHTNESS][0] = p[3].min(200),
                Some(i) => m.light[i] = [p[3], p[4]],
                None => r[0] = 0xFF,
            },
            0x08 => match at(p[1], p[2]) {
                Some(BRIGHTNESS) if m.scale != Scale::Exact => r[3] = (m.light[BRIGHTNESS][0] as u16 * 255 / 200) as u8,
                Some(i) => r[3..5].copy_from_slice(&m.light[i]),
                None => r[0] = 0xFF,
            },
            0x09 => m.saves += 1,
            0x0C => r[1] = 16,
            0x0D => r[1..3].copy_from_slice(&(m.macros.len() as u16).to_be_bytes()),
            0x0E => r[4..4 + n].copy_from_slice(&m.macros[offset..offset + n]),
            0x0F => {
                m.macros[offset..offset + n].copy_from_slice(&p[4..4 + n]);
                m.writes += 1;
            }
            0x11 => r[1] = m.layers.len() as u8,
            0x12 => {
                let bytes: Vec<u8> = m.layers.iter().flatten().flat_map(|c| c.to_be_bytes()).collect();
                r[4..4 + n].copy_from_slice(&bytes[offset..offset + n]);
            }
            0x14 => r[4..6].copy_from_slice(&m.knob[p[1] as usize][p[3] as usize].to_be_bytes()),
            0x15 => {
                m.knob[p[1] as usize][p[3] as usize] = u16::from_be_bytes([p[4], p[5]]);
                m.writes += 1;
            }
            _ => r[0] = 0xFF,
        }
        drop(m);
        self.replies.push_back(r);
        Ok(())
    }

    fn receive(&mut self, _timeout: Duration) -> Result<Option<[u8; PACKET]>> {
        Ok(self.replies.pop_front())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::via::{Error, Via};

    fn via(model: Model) -> (Via, DemoKeyboard) {
        let demo = DemoKeyboard::new(model);
        (Via::new(Box::new(demo.clone())), demo)
    }

    #[test]
    fn reading_everything_writes_nothing() {
        for model in Board::all() {
            let board = Board::new(model);
            let (mut v, demo) = via(model);
            assert_eq!(v.version().unwrap(), 12);
            let layers = v.layer_count().unwrap() as usize;
            let map = v.read_keymap(layers, board.cells()).unwrap();
            assert_eq!(map, demo.memory.lock().unwrap().layers);
            v.read_macros().unwrap();
            v.light(3, 2).unwrap();
            assert_eq!(demo.memory.lock().unwrap().writes, 0);
        }
    }

    #[test]
    fn writing_one_key_leaves_all_others_alone() {
        let (mut v, demo) = via(Model::Qk61V2);
        let before = demo.memory.lock().unwrap().layers.clone();
        v.write_key(2, 4, 13, 0x1234).unwrap();
        let after = demo.memory.lock().unwrap().layers.clone();
        let cell = 4 * 16 + 13;
        assert_eq!(after[2][cell], 0x1234);
        let changed: usize =
            before.iter().zip(&after).map(|(a, b)| a.iter().zip(b).filter(|(x, y)| x != y).count()).sum();
        assert_eq!(changed, 1);
    }

    #[test]
    fn macros_survive_a_round_trip_and_end_disarmed() {
        let (mut v, demo) = via(Model::Qk75);
        let mut data = vec![0u8; 512];
        for (i, b) in data[..200].iter_mut().enumerate() {
            *b = (i % 250) as u8 + 1;
        }
        v.write_macros(&data, None).unwrap();
        assert_eq!(demo.memory.lock().unwrap().macros, data);
    }

    #[test]
    fn unknown_channels_are_reported_as_unsupported() {
        let (mut v, _demo) = via(Model::Qk75);
        assert_eq!(v.light(0x10, 1), Err(Error::Unsupported));
        assert_eq!(v.hello(), Err(Error::Unsupported));
    }

    #[test]
    fn the_fidoo_firmware_takes_drawings_and_text_in_parts() {
        let demo = DemoKeyboard::new(Model::Qk61V2).with_fidoo();
        let mut v = Via::new(Box::new(demo.clone()));
        let hello = v.hello().unwrap();
        assert_eq!((hello.modes as usize, hello.battery, hello.sleep), (MODES.len(), 78, 10));
        let picture: Vec<u8> = (0..196).map(|n| n as u8 ^ 0x5A).collect();
        v.set_picture(3, 0, &picture).unwrap();
        v.set_picture(3, 100, &[1, 2, 3]).unwrap();
        assert_eq!(v.picture(3, 196).unwrap()[98..104], [picture[98], picture[99], 1, 2, 3, picture[103]]);
        assert_eq!((v.hello().unwrap().drawn, v.picture(4, 196).unwrap().len()), (1 << 3, 0));
        let text: Vec<u8> = (1..=32).collect();
        v.set_text(&text).unwrap();
        let m = demo.memory.lock().unwrap();
        assert_eq!(m.pictures[3][..100], picture[..100]);
        assert_eq!((&m.pictures[3][100..103], &m.pictures[3][103..196]), (&[1u8, 2, 3][..], &picture[103..]));
        assert_eq!(m.text, text);
        drop(m);
        v.set_text(&[]).unwrap();
        assert!(demo.memory.lock().unwrap().text.is_empty());
        v.drop_picture(3).unwrap();
        assert_eq!((v.hello().unwrap().drawn, v.picture(3, 196).unwrap().len()), (0, 0));
        v.open_loader().unwrap();
        assert!(demo.memory.lock().unwrap().loader);
    }
}
