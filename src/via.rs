//! The VIA raw HID protocol: 32-byte requests, 32-byte replies that echo the command.

use std::fmt;
use std::time::{Duration, Instant};

pub const PACKET: usize = 32;
/// Payload bytes a buffer command can carry next to its four header bytes.
const CHUNK: usize = 28;
const REPLY_TIMEOUT: Duration = Duration::from_millis(700);

pub mod channel {
    pub const LAMP: u8 = 2;
    pub const BACKLIGHT: u8 = 3;
}

pub mod value {
    pub const BRIGHTNESS: u8 = 1;
    pub const EFFECT: u8 = 2;
    pub const SPEED: u8 = 3;
    pub const COLOUR: u8 = 4;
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
}

pub struct Via {
    link: Box<dyn Transport>,
}

impl Via {
    pub fn new(link: Box<dyn Transport>) -> Self {
        Via { link }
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

    pub fn macro_count(&mut self) -> Result<u8> {
        Ok(self.ask(&[cmd::MACRO_COUNT], &[], 1)?[1])
    }

    pub fn read_macros(&mut self) -> Result<Vec<u8>> {
        let r = self.ask(&[cmd::MACRO_SIZE], &[], 1)?;
        self.read_buffer(cmd::MACRO_READ, u16::from_be_bytes([r[1], r[2]]) as usize)
    }

    /// Replaces the macro memory. The last byte is written as non-zero first and cleared at the end:
    /// the firmware refuses to play macros while it is set, so a pulled cable cannot leave half a macro armed.
    pub fn write_macros(&mut self, data: &[u8]) -> Result<()> {
        let Some(last) = data.len().checked_sub(1) else { return Ok(()) };
        let mut put = |offset: usize, bytes: &[u8]| {
            let [hi, lo] = (offset as u16).to_be_bytes();
            self.ask(&[cmd::MACRO_WRITE, hi, lo, bytes.len() as u8], bytes, 4).map(drop)
        };
        put(last, &[0xFF])?;
        for (i, part) in data[..last].chunks(CHUNK).enumerate() {
            put(i * CHUNK, part)?;
        }
        put(last, &[0])
    }
}
