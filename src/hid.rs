//! Finding the keyboard and talking to its raw HID interface.

use crate::board::{Board, DONGLE, Model};
use crate::via::{Error, PACKET, Result, Transport};
use hidapi::{HidApi, HidDevice};
use std::ffi::CString;
use std::time::Duration;

const VIA_USAGE: (u16, u16) = (0xFF60, 0x61);

/// What is plugged in right now.
#[derive(Clone, PartialEq, Debug)]
pub enum Found {
    Nothing,
    /// Only the 2.4 GHz receiver. Settings pass through it if the keyboard has the Fidoo firmware.
    Dongle { path: Option<CString> },
    Cable {
        model: Model,
        path: CString,
        /// Of the firmware, from the USB descriptor.
        version: u16,
    },
}

pub struct Finder {
    api: HidApi,
}

impl Finder {
    pub fn new() -> Result<Self> {
        HidApi::disable_device_discovery();
        HidApi::new().map(|api| Finder { api }).map_err(io)
    }

    pub fn look(&mut self) -> Result<Found> {
        self.api.reset_devices().map_err(io)?;
        for model in Board::all() {
            let b = Board::new(model);
            self.api.add_devices(b.vid, b.pid).map_err(io)?;
        }
        self.api.add_devices(DONGLE.0, DONGLE.1).map_err(io)?;
        let mut found = Found::Nothing;
        for d in self.api.device_list() {
            let id = (d.vendor_id(), d.product_id());
            let via = (d.usage_page(), d.usage()) == VIA_USAGE;
            if id == DONGLE {
                if via || found == Found::Nothing {
                    found = Found::Dongle { path: via.then(|| d.path().to_owned()) };
                }
            } else if via
                && let Some(model) = Board::by_usb_id(id.0, id.1)
            {
                return Ok(Found::Cable { model, path: d.path().to_owned(), version: d.release_number() });
            }
        }
        Ok(found)
    }

    pub fn open(&self, path: &CString) -> Result<Link> {
        self.api.open_path(path).map(Link).map_err(io)
    }
}

fn io(e: hidapi::HidError) -> Error {
    Error::Io(e.to_string())
}

pub struct Link(HidDevice);

impl Transport for Link {
    fn send(&mut self, packet: &[u8; PACKET]) -> Result<()> {
        // The first byte is the report number, always zero here.
        let mut report = [0u8; PACKET + 1];
        report[1..].copy_from_slice(packet);
        self.0.write(&report).map(drop).map_err(io)
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<[u8; PACKET]>> {
        let mut packet = [0u8; PACKET];
        let ms = timeout.as_millis().min(i32::MAX as u128) as i32;
        let n = self.0.read_timeout(&mut packet, ms).map_err(io)?;
        Ok((n > 0).then_some(packet))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The search runs all the time while the app waits, so it has to be cheap.
    /// Needs a desktop with USB devices: `cargo test looking -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn looking_for_the_keyboard_is_quick() {
        let mut finder = Finder::new().unwrap();
        let start = std::time::Instant::now();
        let found = (0..10).map(|_| finder.look().unwrap()).last();
        let each = start.elapsed() / 10;
        println!("{found:?}, {each:?} per look");
        assert!(each < Duration::from_millis(100));
    }
}
