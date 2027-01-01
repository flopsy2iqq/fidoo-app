//! The VIA raw HID protocol: 32-byte requests, 32-byte replies that echo the command.
//! The Fidoo firmware adds a channel of its own to it, see `docs/PROTOCOL.md`.

use crate::engine::Rgb;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::time::{Duration, Instant};

pub const PACKET: usize = 32;
/// Payload bytes a buffer command can carry next to its four header bytes.
const CHUNK: usize = 28;
const REPLY_TIMEOUT: Duration = Duration::from_millis(700);
/// Bytes of a drawing that go into one packet.
pub const PICTURE_PART: usize = 25;

pub mod channel {
    pub const LAMP: u8 = 2;
    pub const BACKLIGHT: u8 = 3;
    /// Only in the Fidoo firmware. Everybody else answers that there is no such channel.
    pub const FIDOO: u8 = 0x46;
}

pub mod value {
    pub const BRIGHTNESS: u8 = 1;
    pub const EFFECT: u8 = 2;
    pub const SPEED: u8 = 3;
    pub const COLOUR: u8 = 4;
}

/// Values of the Fidoo channel.
pub mod extra {
    pub const HELLO: u8 = 1;
    pub const STATE: u8 = 2;
    pub const SLEEP: u8 = 3;
    pub const TEXT: u8 = 4;
    pub const OWN: u8 = 5;
    pub const PICTURE: u8 = 6;
    pub const LOADER: u8 = 7;
    pub const LAYER: u8 = 8;
    pub const DIGEST: u8 = 9;
}

/// What the Fidoo firmware tells about itself and the keyboard.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Fidoo {
    /// The version of the channel of Fidoo. From 2 on the keyboard answers through the dongle.
    pub protocol: u8,
    /// `Board::fidoo` of the keyboard it was made for.
    pub keyboard: u8,
    /// How many modes of the keys and of the indicator, motions and drawings it knows.
    pub modes: u8,
    pub lamp_modes: u8,
    pub motions: u8,
    pub slots: u8,
    /// Year after 2000, month and day of the build.
    pub build: [u8; 3],
    /// Whether it keeps its settings when the power goes. The first builds could not on real keyboards.
    pub storable: bool,
    /// Percent.
    pub battery: u8,
    pub charging: bool,
    /// 0 for the cable, 1 for the dongle, 2 to 4 for Bluetooth.
    pub link: u8,
    /// Minutes without a key press until the lights go out and until the keyboard sleeps, 0 for never.
    pub dark: u8,
    pub sleep: u8,
    /// Bit n is set while place n holds a drawing.
    pub drawn: u8,
    /// Whether the keyboard is in the mode for the Mac and not in the one for Windows, so that another layer lies at
    /// the bottom. The first builds do not tell it.
    pub mac: Option<bool>,
}

impl Fidoo {
    pub fn answers_by_radio(&self) -> bool {
        self.protocol >= 2
    }

    /// Whether the app comes with a newer build.
    pub fn is_outdated(&self) -> bool {
        self.build < crate::firmware::own_date() || !self.answers_by_radio()
    }

    /// Which build it is. Two builds of one day may still speak another protocol.
    pub fn made(&self) -> (u8, [u8; 3]) {
        (self.protocol, self.build)
    }
}

/// What the keyboard holds, in short, so that nobody has to read all of it to know whether it has changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Digest {
    pub keys: u32,
    pub macros: u32,
    pub pictures: u32,
    /// Brightness, effect, speed, hue and saturation of the keys and of the indicator.
    pub lights: [[u8; 5]; 2],
}

/// FNV-1a with 32 bits.
pub fn digest(bytes: impl IntoIterator<Item = u8>) -> u32 {
    bytes.into_iter().fold(0x811C_9DC5, |sum: u32, b| (sum ^ b as u32).wrapping_mul(0x0100_0193))
}

mod cmd {
    pub const VERSION: u8 = 0x01;
    pub const SET_KEY: u8 = 0x05;
    pub const LIGHT_SET: u8 = 0x07;
    pub const LIGHT_GET: u8 = 0x08;
    pub const LIGHT_SAVE: u8 = 0x09;
    pub const MACRO_COUNT: u8 = 0x0C;
    pub const MACRO_SIZE: u8 = 0x0D;
    pub const MACRO_READ: u8 = 0x0E;
    pub const MACRO_WRITE: u8 = 0x0F;
    pub const LAYER_COUNT: u8 = 0x11;
    pub const KEYMAP_READ: u8 = 0x12;
    pub const KNOB_READ: u8 = 0x14;
    pub const KNOB_WRITE: u8 = 0x15;
    pub const UNHANDLED: u8 = 0xFF;
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The cable was pulled or the system refused the transfer.
    Io(String),
    /// Nothing came back in time.
    Silent,
    /// The firmware does not know this command.
    Unsupported,
    /// The keyboard kept a different value than the one that was sent.
    Mismatch,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Silent => f.write_str("no reply"),
            Error::Unsupported => f.write_str("unsupported command"),
            Error::Mismatch => f.write_str("read-back mismatch"),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub trait Transport: Send {
    fn send(&mut self, packet: &[u8; PACKET]) -> Result<()>;
    /// Waits up to `timeout` for one report.
    fn receive(&mut self, timeout: Duration) -> Result<Option<[u8; PACKET]>>;
    /// Nothing more will be asked for a while.
    fn rest(&mut self) {}
    /// Whether a keyboard that did not answer may answer now.
    fn calls(&mut self) -> bool {
        true
    }
}

/// The parts of `new` that are not in `old`, in pieces of up to `size` bytes, and their places.
pub fn changes<'a>(new: &'a [u8], old: Option<&[u8]>, size: usize) -> Vec<(usize, &'a [u8])> {
    let old = old.filter(|o| o.len() == new.len());
    let pieces = new.chunks(size).enumerate().map(|(n, piece)| (n * size, piece));
    pieces
        .filter_map(|(at, piece)| {
            let Some(old) = old.map(|o| &o[at..at + piece.len()]) else { return Some((at, piece)) };
            let other = |i: &usize| old[*i] != piece[*i];
            let (first, last) = ((0..piece.len()).find(other)?, (0..piece.len()).rfind(other)?);
            Some((at + first, &piece[first..=last]))
        })
        .collect()
}

pub struct Via {
    link: Box<dyn Transport>,
}

impl Via {
    pub fn new(link: Box<dyn Transport>) -> Self {
        Via { link }
    }

    pub fn rest(&mut self) {
        self.link.rest();
    }

    pub fn calls(&mut self) -> bool {
        self.link.calls()
    }

    /// Whether the way to the keyboard still leads somewhere. Costs nothing and sends nothing.
    pub fn is_whole(&mut self) -> bool {
        self.link.receive(Duration::ZERO).is_ok()
    }

    /// Sends a request and waits for the reply that echoes its first `echo` bytes.
    fn ask(&mut self, head: &[u8], body: &[u8], echo: usize) -> Result<[u8; PACKET]> {
        let mut packet = [0u8; PACKET];
        packet[..head.len()].copy_from_slice(head);
        packet[head.len()..head.len() + body.len()].copy_from_slice(body);
        while self.link.receive(Duration::ZERO)?.is_some() {}
        self.link.send(&packet)?;
        let deadline = Instant::now() + REPLY_TIMEOUT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::Silent);
            }
            let Some(reply) = self.link.receive(left)? else { continue };
            if reply[..echo] == packet[..echo] {
                return Ok(reply);
            }
            if reply[0] == cmd::UNHANDLED && reply[1..echo] == packet[1..echo] {
                return Err(Error::Unsupported);
            }
        }
    }

    pub fn version(&mut self) -> Result<u16> {
        let r = self.ask(&[cmd::VERSION], &[], 1)?;
        Ok(u16::from_be_bytes([r[1], r[2]]))
    }

    pub fn layer_count(&mut self) -> Result<u8> {
        Ok(self.ask(&[cmd::LAYER_COUNT], &[], 1)?[1])
    }

    fn read_buffer(&mut self, command: u8, total: usize) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(total);
        while out.len() < total {
            let n = CHUNK.min(total - out.len());
            let [hi, lo] = (out.len() as u16).to_be_bytes();
            let r = self.ask(&[command, hi, lo, n as u8], &[], 4)?;
            out.extend_from_slice(&r[4..4 + n]);
        }
        Ok(out)
    }

    /// Reads all layers. Each layer is `cells` keycodes in matrix order.
    pub fn read_keymap(&mut self, layers: usize, cells: usize) -> Result<Vec<Vec<u16>>> {
        let raw = self.read_buffer(cmd::KEYMAP_READ, layers * cells * 2)?;
        let codes: Vec<u16> = raw.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect();
        Ok(codes.chunks(cells).map(<[u16]>::to_vec).collect())
    }

    /// Changes one key and checks the value the keyboard reports back.
    pub fn write_key(&mut self, layer: u8, row: u8, col: u8, code: u16) -> Result<()> {
        let [hi, lo] = code.to_be_bytes();
        let r = self.ask(&[cmd::SET_KEY, layer, row, col], &[hi, lo], 4)?;
        if r[4..6] == [hi, lo] { Ok(()) } else { Err(Error::Mismatch) }
    }

    /// Knob actions of a layer: (turn left, turn right).
    pub fn read_knob(&mut self, layer: u8) -> Result<(u16, u16)> {
        let mut side = |clockwise: u8| -> Result<u16> {
            let r = self.ask(&[cmd::KNOB_READ, layer, 0, clockwise], &[], 4)?;
            Ok(u16::from_be_bytes([r[4], r[5]]))
        };
        Ok((side(0)?, side(1)?))
    }

    pub fn write_knob(&mut self, layer: u8, clockwise: bool, code: u16) -> Result<()> {
        self.ask(&[cmd::KNOB_WRITE, layer, 0, clockwise as u8], &code.to_be_bytes(), 4).map(drop)
    }

    pub fn light(&mut self, channel: u8, id: u8) -> Result<[u8; 2]> {
        let r = self.ask(&[cmd::LIGHT_GET, channel, id], &[], 3)?;
        Ok([r[3], r[4]])
    }

    /// Applies a light setting at once. It is lost on power-off until `save_light`.
    pub fn set_light(&mut self, channel: u8, id: u8, data: [u8; 2]) -> Result<()> {
        self.ask(&[cmd::LIGHT_SET, channel, id], &data, 3).map(drop)
    }

    pub fn save_light(&mut self, channel: u8) -> Result<()> {
        self.ask(&[cmd::LIGHT_SAVE, channel], &[], 2).map(drop)
    }

    /// Asks whether the Fidoo firmware is in the keyboard. Any other one says that it does not know this channel.
    pub fn hello(&mut self) -> Result<Fidoo> {
        let r = self.ask(&[cmd::LIGHT_GET, channel::FIDOO, extra::HELLO], &[], 3)?;
        let mut f = Fidoo {
            protocol: r[3],
            keyboard: r[4],
            modes: r[5],
            lamp_modes: r[6],
            motions: r[7],
            slots: r[8],
            build: [r[9], r[10], r[11]],
            storable: r[13] != 0,
            ..Default::default()
        };
        self.state(&mut f)?;
        Ok(f)
    }

    /// Where the program lies in the flash memory and how long it is.
    #[cfg(test)]
    pub fn inside(&mut self) -> Result<(u32, u32)> {
        let r = self.ask(&[cmd::LIGHT_GET, channel::FIDOO, extra::HELLO], &[], 3)?;
        Ok(((r[12] as u32) << 12, u32::from_le_bytes([r[14], r[15], r[16], 0])))
    }

    /// Firmware that answers through the dongle knows this.
    pub fn digest(&mut self) -> Result<Digest> {
        let r = self.ask(&[cmd::LIGHT_GET, channel::FIDOO, extra::DIGEST], &[], 3)?;
        let [keys, macros, pictures] = [3, 7, 11].map(|n| u32::from_le_bytes([r[n], r[n + 1], r[n + 2], r[n + 3]]));
        Ok(Digest { keys, macros, pictures, lights: [15, 20].map(|n| [r[n], r[n + 1], r[n + 2], r[n + 3], r[n + 4]]) })
    }

    /// Reads again what can change without the app: the charge, the connection, the times of sleep, the layer at the
    /// bottom.
    pub fn state(&mut self, f: &mut Fidoo) -> Result<()> {
        // What the first builds do not fill in comes back as it was sent.
        let filler: &[u8] = if f.answers_by_radio() { &[] } else { &[0, 0, 0, 0, 0, 0, 0xFF] };
        let r = self.ask(&[cmd::LIGHT_GET, channel::FIDOO, extra::STATE], filler, 3)?;
        (f.battery, f.charging, f.link, f.drawn, f.dark, f.sleep) = (r[3].min(100), r[4] != 0, r[5], r[6], r[7], r[8]);
        f.mac = (r[9] < 2).then_some(r[9] == 1);
        Ok(())
    }

    /// Changes one of the settings that only the Fidoo firmware has.
    pub fn set_extra(&mut self, id: u8, data: &[u8]) -> Result<()> {
        self.ask(&[cmd::LIGHT_SET, channel::FIDOO, id], data, 3).map(drop)
    }

    pub fn set_text(&mut self, glyphs: &[u8]) -> Result<()> {
        // An empty text is one empty part.
        let parts: Vec<&[u8]> = if glyphs.is_empty() { vec![&[]] } else { glyphs.chunks(27).collect() };
        for (n, part) in parts.into_iter().enumerate() {
            let head = [n as u8 * 27, part.len() as u8];
            self.set_extra(extra::TEXT, &[&head, part].concat())?;
        }
        Ok(())
    }

    /// Sends bytes of a drawing, starting at `offset` in its memory.
    pub fn set_picture(&mut self, slot: u8, offset: usize, bytes: &[u8]) -> Result<()> {
        for (n, part) in bytes.chunks(PICTURE_PART).enumerate() {
            let [lo, hi] = ((offset + n * PICTURE_PART) as u16).to_le_bytes();
            self.set_extra(extra::PICTURE, &[&[slot, lo, hi, part.len() as u8], part].concat())?;
        }
        Ok(())
    }

    /// Throws a drawing away.
    pub fn drop_picture(&mut self, slot: u8) -> Result<()> {
        self.set_extra(extra::PICTURE, &[slot, 0, 0, 0])
    }

    /// Reads a drawing back. Nothing comes out of an empty place.
    pub fn picture(&mut self, slot: u8, size: usize) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(size);
        while out.len() < size {
            let n = PICTURE_PART.min(size - out.len());
            let [lo, hi] = (out.len() as u16).to_le_bytes();
            let r = self.ask(&[cmd::LIGHT_GET, channel::FIDOO, extra::PICTURE, slot, lo, hi], &[n as u8], 6)?;
            if r[6] as usize != n {
                return Ok(vec![]);
            }
            out.extend_from_slice(&r[7..7 + n]);
        }
        Ok(out)
    }

    /// Restarts the keyboard. Its loader starts first, and with Esc held down it stays and shows up as a drive. The
    /// firmware does it only on the cable.
    pub fn open_loader(&mut self) -> Result<()> {
        self.set_extra(extra::LOADER, b"LOAD")
    }

    pub fn set_own(&mut self, colours: [Rgb; 3]) -> Result<()> {
        self.set_extra(extra::OWN, colours.as_flattened())
    }

    pub fn macro_count(&mut self) -> Result<u8> {
        Ok(self.ask(&[cmd::MACRO_COUNT], &[], 1)?[1])
    }

    pub fn read_macros(&mut self) -> Result<Vec<u8>> {
        let r = self.ask(&[cmd::MACRO_SIZE], &[], 1)?;
        self.read_buffer(cmd::MACRO_READ, u16::from_be_bytes([r[1], r[2]]) as usize)
    }

    /// Replaces the macro memory, but sends only what is not the same in `old`. The last byte is written as non-zero
    /// first and cleared at the end: the firmware refuses to play macros while it is set, so a pulled cable cannot
    /// leave half a macro armed.
    pub fn write_macros(&mut self, data: &[u8], old: Option<&[u8]>) -> Result<()> {
        let Some(last) = data.len().checked_sub(1) else { return Ok(()) };
        let mut put = |offset: usize, bytes: &[u8]| {
            let [hi, lo] = (offset as u16).to_be_bytes();
            self.ask(&[cmd::MACRO_WRITE, hi, lo, bytes.len() as u8], bytes, 4).map(drop)
        };
        put(last, &[0xFF])?;
        let old = old.filter(|o| o.len() == data.len()).map(|o| &o[..last]);
        for (at, part) in changes(&data[..last], old, CHUNK) {
            put(at, part)?;
        }
        put(last, &[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digest_is_the_one_that_the_keyboard_tells() {
        // From the table of its authors. The test of the firmware has the same one.
        assert_eq!((digest(*b""), digest(*b"foobar")), (0x811C_9DC5, 0xBF9C_F968));
    }

    #[test]
    fn only_what_has_changed_is_sent() {
        let old: Vec<u8> = (0..60).collect();
        let mut new = old.clone();
        assert_eq!(changes(&new, Some(&old), 25), []);
        (new[3], new[7], new[59]) = (99, 98, 97);
        assert_eq!(changes(&new, Some(&old), 25), [(3, &[99, 4, 5, 6, 98][..]), (59, &[97][..])]);
        assert_eq!(changes(&new, None, 25).iter().map(|c| (c.0, c.1.len())).collect::<Vec<_>>(), [(0, 25), (25, 25), (50, 10)]);
        assert_eq!(changes(&new, Some(&old[1..]), 60).len(), 1, "something of another length says nothing");
    }
}
