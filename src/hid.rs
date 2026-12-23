//! Finding the keyboard and talking to its raw HID interface, or to the lamps and media keys of its dongle.

use crate::board::{Board, DONGLE, Model};
use crate::lamps::{CODES, Lamps, Wire};
use crate::via::{Error, PACKET, Result, Transport};
use hidapi::{HidApi, HidDevice};
use std::ffi::CString;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

const VIA_USAGE: (u16, u16) = (0xFF60, 0x61);
const KEYS_USAGE: (u16, u16) = (1, 6);
const MEDIA_USAGE: (u16, u16) = (0x0C, 1);
/// The number of the report with a media key.
const MEDIA_REPORT: u8 = 4;

/// What is plugged in right now.
#[derive(Clone, PartialEq, Debug)]
pub enum Found {
    Nothing,
    /// Only the 2.4 GHz receiver. A keyboard with the Fidoo firmware can be talked to through its door.
    Dongle { door: Option<Door> },
    Cable {
        model: Model,
        path: CString,
        /// Of the firmware, from the USB descriptor.
        version: u16,
    },
}

/// What of the dongle carries the talk: the keyboards, for their lamps, and the media keys.
#[derive(Clone, PartialEq, Debug)]
pub struct Door {
    /// The path and the number of the report with the lamps.
    keyboards: Vec<(CString, u8)>,
    media: CString,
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
        let (mut dongle, mut keyboards, mut media) = (false, vec![], None);
        for d in self.api.device_list() {
            let id = (d.vendor_id(), d.product_id());
            let usage = (d.usage_page(), d.usage());
            if id == DONGLE {
                dongle = true;
                match usage {
                    // The second one shares its interface with the mouse and the media keys, so its reports have numbers.
                    KEYS_USAGE => keyboards.push((d.path().to_owned(), if d.interface_number() == 0 { 0 } else { 6 })),
                    MEDIA_USAGE => media = Some(d.path().to_owned()),
                    _ => {}
                }
            } else if usage == VIA_USAGE
                && let Some(model) = Board::by_usb_id(id.0, id.1)
            {
                return Ok(Found::Cable { model, path: d.path().to_owned(), version: d.release_number() });
            }
        }
        if !dongle {
            return Ok(Found::Nothing);
        }
        keyboards.sort();
        Ok(Found::Dongle { door: media.filter(|_| !keyboards.is_empty()).map(|media| Door { keyboards, media }) })
    }

    pub fn open(&self, path: &CString) -> Result<Link> {
        self.api.open_path(path).map(Link).map_err(io)
    }

    /// Opens the way through the dongle. Whether anybody is there shows the first question.
    pub fn enter(&self, door: &Door, closing: &Arc<AtomicBool>) -> Result<Lamps<Radio>> {
        Ok(Lamps::new(self.radio(door)?, closing.clone()))
    }

    pub fn radio(&self, door: &Door) -> Result<Radio> {
        let lamps: Result<_> = door.keyboards.iter().map(|(path, report)| Lamp::open(&self.api, path, *report)).collect();
        Ok(Radio { lamps: lamps?, media: self.api.open_path(&door.media).map_err(io)? })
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

/// The dongle. Both of its keyboards get the same lamps, because the system does so too.
pub struct Radio {
    lamps: Vec<Lamp>,
    media: HidDevice,
}

impl Wire for Radio {
    fn show(&mut self, lamps: u8) -> Result<()> {
        self.lamps.iter().try_for_each(|l| l.show(lamps))
    }

    fn locks(&mut self) -> u8 {
        system::locks()
    }

    fn code(&mut self, timeout: Duration) -> Result<Option<u8>> {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let mut report = [0u8; 65];
            let n = self.media.read_timeout(&mut report, left.as_millis() as i32).map_err(io)?;
            // The real media keys come the same way and are none of our business.
            if n >= 3 && report[0] == MEDIA_REPORT {
                let code = u16::from_le_bytes([report[1], report[2]]).wrapping_sub(CODES);
                if code < 64 {
                    return Ok(Some(code as u8));
                }
            } else if n == 0 && left.is_zero() {
                return Ok(None);
            }
        }
    }
}

use system::Lamp;

/// Windows keeps the keyboards for itself, but it lights their lamps for anybody who asks its keyboard driver.
#[cfg(windows)]
mod system {
    use super::*;
    use std::ffi::c_void;
    use std::fs::{File, OpenOptions};
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use std::ptr::null_mut;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn DeviceIoControl(
            device: *mut c_void,
            code: u32,
            input: *const c_void,
            input_size: u32,
            output: *mut c_void,
            output_size: u32,
            returned: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetKeyState(key: i32) -> i16;
    }

    const SET_INDICATORS: u32 = 0x000B_0008;

    pub struct Lamp(File);

    impl Lamp {
        pub fn open(_: &HidApi, path: &CString, _: u8) -> Result<Lamp> {
            let path = path.to_string_lossy();
            // Without any rights, because nobody gets those.
            OpenOptions::new().access_mode(0).share_mode(3).open(&*path).map(Lamp).map_err(|e| Error::Io(e.to_string()))
        }

        pub fn show(&self, lamps: u8) -> Result<()> {
            // The driver has its own order: Scroll, Num, Caps.
            let flags = (lamps & 3) << 1 | lamps >> 2 & 1;
            // The number of the keyboard, always 0, and the lamps, two bytes each.
            let input = [0u16, flags as u16];
            let mut returned = 0;
            // SAFETY: the handle is open as long as `self`, and the buffers outlive the call, which waits for its end.
            let done = unsafe {
                DeviceIoControl(self.0.as_raw_handle(), SET_INDICATORS, input.as_ptr().cast(), 4, null_mut(), 0, &mut returned, null_mut())
            };
            if done != 0 { Ok(()) } else { Err(Error::Io(std::io::Error::last_os_error().to_string())) }
        }
    }

    pub fn locks() -> u8 {
        // A thread sees the locks as they were when it asked for the first time, unless it reads messages of a window.
        // So a new one asks.
        let ask = || {
            let keys = [0x90, 0x14, 0x91];
            // SAFETY: only asks for the state of a key.
            keys.iter().enumerate().fold(0, |all, (n, key)| all | ((unsafe { GetKeyState(*key) } & 1) as u8) << n)
        };
        std::thread::spawn(ask).join().unwrap_or(0)
    }
}

/// Linux lets everybody who may open the keyboard write to its lamps.
#[cfg(not(windows))]
mod system {
    use super::*;

    pub struct Lamp(HidDevice, u8);

    impl Lamp {
        pub fn open(api: &HidApi, path: &CString, report: u8) -> Result<Lamp> {
            api.open_path(path).map(|d| Lamp(d, report)).map_err(io)
        }

        pub fn show(&self, lamps: u8) -> Result<()> {
            self.0.write(&[self.1, lamps]).map(drop).map_err(io)
        }
    }

    /// The lamps of all the keyboards show the same, and the system knows how it has set them.
    pub fn locks() -> u8 {
        let on = |name: &str| {
            let lamps = std::fs::read_dir("/sys/class/leds").into_iter().flatten().flatten();
            let ours = lamps.filter(|l| l.file_name().to_string_lossy().ends_with(name));
            ours.filter_map(|l| std::fs::read_to_string(l.path().join("brightness")).ok()).any(|b| b.trim() != "0")
        };
        ["::numlock", "::capslock", "::scrolllock"].iter().enumerate().fold(0, |all, (n, name)| all | (on(name) as u8) << n)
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

    /// Opens the way through the dongle, lights the lamps as they are anyway and listens for a moment. The keyboard
    /// behind it is not asked for anything. `cargo test the_dongle_opens -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_dongle_opens() {
        let mut finder = Finder::new().unwrap();
        let Found::Dongle { door: Some(door) } = finder.look().unwrap() else { panic!("no dongle, or the keyboard is on the cable") };
        println!("{door:#?}");
        let mut radio = finder.radio(&door).unwrap();
        let times = [(); 10].map(|()| {
            let start = Instant::now();
            let locks = radio.locks();
            let asked = start.elapsed();
            radio.show(locks).unwrap();
            (locks, asked, start.elapsed() - asked)
        });
        println!("locks, time to ask for them, time to light the lamps: {times:?}");
        let start = Instant::now();
        println!("heard {:?} in {:?}", radio.code(Duration::from_millis(200)).unwrap(), start.elapsed());
    }
}
