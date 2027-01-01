//! Finding the keyboard and talking to its raw HID interface, or to the lamps and media keys of its dongle.

use crate::board::{Board, DONGLE, Model};
use crate::firmware::dotted;
use crate::lamps::{CODES, Lamps, Wire};
use crate::via::{Error, PACKET, Result, Transport};
use hidapi::{HidApi, HidDevice};
use std::ffi::CString;
use std::fmt;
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

impl fmt::Display for Found {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Found::Nothing => f.write_str("nothing"),
            Found::Dongle { door } => write!(f, "the dongle, with a way through it: {}", door.is_some()),
            Found::Cable { model, version, .. } => write!(f, "{model:?} on the cable, firmware {}", dotted(*version)),
        }
    }
}

/// What of the dongle carries the talk: the keyboards, for their lamps, and the media keys.
#[derive(Clone, PartialEq, Debug)]
pub struct Door {
    keyboards: Vec<CString>,
    media: CString,
}

#[cfg(test)]
impl Door {
    pub fn example() -> Door {
        Door { keyboards: vec![c"keys".into()], media: c"media".into() }
    }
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
        if cfg!(windows) {
            for model in Board::all() {
                let b = Board::new(model);
                self.api.add_devices(b.vid, b.pid).map_err(io)?;
            }
            self.api.add_devices(DONGLE.0, DONGLE.1).map_err(io)?;
        } else {
            // On Linux every search goes through all the devices, whatever it is for.
            self.api.add_devices(0, 0).map_err(io)?;
        }
        let (mut dongle, mut keyboards, mut media) = (false, vec![], None);
        for d in self.api.device_list() {
            let id = (d.vendor_id(), d.product_id());
            let usage = (d.usage_page(), d.usage());
            if id == DONGLE {
                dongle = true;
                match usage {
                    KEYS_USAGE => keyboards.push(d.path().to_owned()),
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
        let mut link = self.api.open_path(path).map(Link).map_err(io)?;
        // Windows also opens what it lets nobody read, and then no answer would ever come.
        link.receive(Duration::ZERO)?;
        Ok(link)
    }

    /// Opens the way through the dongle. Whether anybody is there shows the first question.
    pub fn enter(&self, door: &Door, closing: &Arc<AtomicBool>) -> Result<Lamps<Radio>> {
        Ok(Lamps::new(self.radio(door)?, closing.clone()))
    }

    pub fn radio(&self, door: &Door) -> Result<Radio> {
        let lamps: Result<_> = door.keyboards.iter().map(|path| Lamp::open(&self.api, path)).collect();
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
        pub fn open(_: &HidApi, path: &CString) -> Result<Lamp> {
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

    /// The keyboard and the number of its report with the lamps.
    pub struct Lamp(HidDevice, u8);

    impl Lamp {
        pub fn open(api: &HidApi, path: &CString) -> Result<Lamp> {
            let device = api.open_path(path).map_err(io)?;
            let mut about = [0; hidapi::MAX_REPORT_DESCRIPTOR_SIZE];
            let size = device.get_report_descriptor(&mut about).map_err(io)?;
            Ok(Lamp(device, lamp_report(&about[..size]).unwrap_or(0)))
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

/// The number of the report that lights the lamps, as the keyboard describes it itself. 0 means that its reports have
/// no numbers.
#[cfg(any(test, not(windows)))]
fn lamp_report(mut about: &[u8]) -> Option<u8> {
    const LAMPS: u32 = 8;
    let (mut page, mut report) = (0, 0);
    while let Some((head, rest)) = about.split_first() {
        let size = [0, 1, 2, 4][(head & 3) as usize];
        let value = rest.get(..size)?.iter().rev().fold(0, |v, b| v << 8 | *b as u32);
        match head & 0xFC {
            0x04 => page = value,
            0x84 => report = value as u8,
            0x90 if page == LAMPS => return Some(report),
            _ => {}
        }
        about = &rest[size..];
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How the two keyboards of the dongle describe themselves. The second one shares its interface with the mouse,
    /// the power keys and the media keys.
    const PLAIN: &[u8] = &[
        0x05, 1, 0x09, 6, 0xA1, 1, 0x05, 7, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0, 0x25, 1, 0x95, 8, 0x75, 1, 0x81, 2, 0x95, 1, 0x75, 8,
        0x81, 1, 0x05, 7, 0x19, 0, 0x29, 0xFF, 0x15, 0, 0x26, 0xFF, 0, 0x95, 6, 0x75, 8, 0x81, 0, 0x05, 8, 0x19, 1, 0x29, 5, 0x95,
        5, 0x75, 1, 0x91, 2, 0x95, 1, 0x75, 3, 0x91, 1, 0xC0,
    ];
    const SHARED: &[u8] = &[
        0x05, 1, 0x09, 2, 0xA1, 1, 0x85, 2, 0x09, 1, 0xA1, 0, 0x05, 9, 0x19, 1, 0x29, 8, 0x15, 0, 0x25, 1, 0x95, 8, 0x75, 1, 0x81,
        2, 0x05, 1, 0x09, 0x30, 0x09, 0x31, 0x15, 0x81, 0x25, 0x7F, 0x95, 2, 0x75, 8, 0x81, 6, 0x09, 0x38, 0x95, 1, 0x81, 6, 0x05,
        0x0C, 0x0A, 0x38, 2, 0x81, 6, 0xC0, 0xC0, 0x05, 1, 0x09, 0x80, 0xA1, 1, 0x85, 3, 0x19, 1, 0x2A, 0xB7, 0, 0x15, 1, 0x26, 0xB7,
        0, 0x95, 1, 0x75, 16, 0x81, 0, 0xC0, 0x05, 0x0C, 0x09, 1, 0xA1, 1, 0x85, 4, 0x19, 1, 0x2A, 0xA0, 2, 0x15, 1, 0x26, 0xA0, 2,
        0x95, 1, 0x75, 16, 0x81, 0, 0xC0, 0x05, 1, 0x09, 6, 0xA1, 1, 0x85, 6, 0x05, 7, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0, 0x25, 1,
        0x95, 8, 0x75, 1, 0x81, 2, 0x05, 7, 0x19, 0, 0x29, 0xEF, 0x15, 0, 0x25, 1, 0x95, 0xF0, 0x75, 1, 0x81, 2, 0x05, 8, 0x19, 1,
        0x29, 5, 0x95, 5, 0x75, 1, 0x91, 2, 0x95, 1, 0x75, 3, 0x91, 1, 0xC0,
    ];

    #[test]
    fn a_keyboard_tells_which_report_lights_its_lamps() {
        assert_eq!((lamp_report(PLAIN), lamp_report(SHARED)), (Some(0), Some(6)));
        assert_eq!((lamp_report(&[]), lamp_report(&PLAIN[..40]), lamp_report(&[0x05])), (None, None, None));
    }

    /// The dongle of the QK61 V2 made by the kernel of Linux itself, with a keyboard made of memory behind it.
    /// Everything between them and the app is real. Needs root and the module `uhid`, and stays for `FIDOO_SECONDS`.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn the_kernel_makes_a_dongle() {
        use crate::demo::DemoKeyboard;
        use crate::lamps::tests::Air;
        use std::fs::{File, OpenOptions};
        use std::io::{Read, Write};
        // From `linux/uhid.h`.
        const OUTPUT: u32 = 6;
        const CREATE: u32 = 11;
        const INPUT: u32 = 12;
        const DATA: usize = 4096;
        let plug = |about: &[u8]| -> File {
            let mut event = CREATE.to_le_bytes().to_vec();
            event.extend(b"Fidoo test dongle");
            event.resize(4 + 128 + 64 + 64, 0);
            event.extend((about.len() as u16).to_le_bytes());
            event.extend(3u16.to_le_bytes());
            for number in [DONGLE.0 as u32, DONGLE.1 as u32, 1, 0] {
                event.extend(number.to_le_bytes());
            }
            event.extend(about);
            event.resize(4 + 128 + 64 + 64 + 4 + 16 + DATA, 0);
            let mut device = OpenOptions::new().read(true).write(true).open("/dev/uhid").unwrap();
            device.write_all(&event).unwrap();
            device
        };
        let air = Air::new(DemoKeyboard::new(Model::Qk61V2).with_fidoo());
        air.far().locks = 0;
        let devices = [plug(PLAIN), plug(SHARED)];
        for device in &devices {
            let (mut device, mut media, air) = (device.try_clone().unwrap(), devices[1].try_clone().unwrap(), air.clone());
            std::thread::spawn(move || {
                let mut event = vec![0; 4 + 4372];
                while device.read(&mut event).is_ok() {
                    let size = u16::from_le_bytes([event[4 + DATA], event[5 + DATA]]) as usize;
                    if u32::from_le_bytes(event[..4].try_into().unwrap()) != OUTPUT || size == 0 {
                        continue;
                    }
                    let codes = {
                        let mut far = air.far();
                        far.see(event[3 + size]);
                        std::mem::take(&mut far.codes)
                    };
                    // The keyboard looks at its lamps only now and then.
                    if !codes.is_empty() {
                        std::thread::sleep(Duration::from_millis(4));
                    }
                    for code in codes {
                        let [low, high] = (CODES + code as u16).to_le_bytes();
                        let mut input = INPUT.to_le_bytes().to_vec();
                        input.extend([3, 0, MEDIA_REPORT, low, high]);
                        media.write_all(&input).unwrap();
                        std::thread::sleep(Duration::from_millis(2));
                    }
                }
            });
        }
        let seconds = std::env::var("FIDOO_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(30);
        std::thread::sleep(Duration::from_secs(seconds));
        println!("the lamps changed {} times", air.far().seen);
    }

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
