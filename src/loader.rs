//! The loader of the QK61 V2. It shows up as a small USB drive, takes the firmware as an ordinary copy of a file and
//! restarts the keyboard by itself.

use crate::i18n::tr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// What the thread that waits for the loader has to tell.
#[derive(Clone, PartialEq, Debug)]
pub enum Step {
    /// The loader is there, and the file is on its way.
    Open,
    /// The loader has got everything and has restarted the keyboard.
    Closed,
    Failed(String),
}

/// Waits until the loader opens, unless told to stop, and puts the file there.
pub fn install(file: &Path, stop: &AtomicBool, tell: impl Fn(Step)) {
    while !stop.load(Relaxed) && !system::is_here() {
        std::thread::sleep(Duration::from_millis(200));
    }
    if stop.load(Relaxed) {
        return;
    }
    tell(Step::Open);
    tell(match put(file) {
        Ok(()) => Step::Closed,
        Err(e) => Step::Failed(e),
    });
}

/// The same for a keyboard that is only an example.
pub fn pretend(stop: &AtomicBool, tell: impl Fn(Step)) {
    // Tests need some time for the step before the loader opens, but not for the writing.
    let (opening, writing) = if cfg!(test) { (2000, 300) } else { (6000, 6000) };
    std::thread::sleep(Duration::from_millis(opening));
    if !stop.load(Relaxed) {
        tell(Step::Open);
        std::thread::sleep(Duration::from_millis(writing));
        tell(Step::Closed);
    }
}

fn put(file: &Path) -> Result<(), String> {
    let copied = system::copy(file);
    // The loader may restart before the system has finished its list of files. So its end counts, not what the system
    // says about the copy.
    let patience = Duration::from_secs(if copied.is_ok() { 40 } else { 8 });
    if within(patience, || (!system::is_here()).then_some(())).is_some() {
        return Ok(());
    }
    Err(copied.err().unwrap_or_else(|| tr("загрузчик взял файл, но не закрылся", "the loader took the file but did not close").into()))
}

/// Asks again and again until there is an answer or the time is over.
fn within<T>(time: Duration, mut ask: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + time;
    loop {
        let answer = ask();
        if answer.is_some() || Instant::now() > end {
            return answer;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn no_drive() -> String {
    tr("система не показала диск загрузчика", "the system did not show the drive of the loader").into()
}

#[cfg(windows)]
mod system {
    use super::*;
    use std::ptr::null_mut;

    #[link(name = "cfgmgr32")]
    unsafe extern "system" {
        fn CM_Get_Device_ID_List_SizeW(size: *mut u32, filter: *const u16, flags: u32) -> u32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetDiskFreeSpaceExW(root: *const u16, free: *mut u64, size: *mut u64, all_free: *mut u64) -> i32;
        fn SetThreadErrorMode(mode: u32, before: *mut u32) -> i32;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    pub fn is_here() -> bool {
        plugged("USB\\VID_03EB&PID_2045")
    }

    /// Whether a device with this name is plugged in right now.
    pub fn plugged(id: &str) -> bool {
        const PRESENT: u32 = 0x100;
        const BY_NAME: u32 = 1;
        let (filter, mut size) = (wide(id), 0);
        // SAFETY: both pointers outlive the call, which only counts.
        let done = unsafe { CM_Get_Device_ID_List_SizeW(&mut size, filter.as_ptr(), PRESENT | BY_NAME) };
        // Even an empty list has a character: its end.
        done == 0 && size > 1
    }

    /// No other removable drive is smaller than a megabyte.
    fn drive() -> Option<PathBuf> {
        const REMOVABLE: u32 = 2;
        // SAFETY: an empty card reader must not open a window of the system, and only this thread is told so.
        unsafe { SetThreadErrorMode(1, null_mut()) };
        // SAFETY: takes nothing and returns a number.
        let letters = unsafe { GetLogicalDrives() };
        (0..26u8).filter(|n| letters >> n & 1 == 1).find_map(|n| {
            let root = format!("{}:\\", (b'A' + n) as char);
            let (name, mut free, mut size) = (wide(&root), 0, 0);
            // SAFETY: the name ends with a zero and outlives the calls, as the two numbers do.
            let small = unsafe {
                GetDriveTypeW(name.as_ptr()) == REMOVABLE
                    && GetDiskFreeSpaceExW(name.as_ptr(), &mut free, &mut size, null_mut()) != 0
                    && size < 1 << 20
            };
            small.then(|| root.into())
        })
    }

    pub fn copy(file: &Path) -> Result<(), String> {
        let drive = within(Duration::from_secs(60), drive).ok_or_else(no_drive)?;
        std::fs::copy(file, drive.join(file.file_name().unwrap_or_default())).map(drop).map_err(|e| e.to_string())
    }
}

#[cfg(not(windows))]
mod system {
    use super::*;
    use std::ffi::OsString;
    use std::fs::File;
    use std::os::unix::ffi::OsStringExt;
    use std::process::Command;

    pub fn is_here() -> bool {
        device().is_some()
    }

    /// The drive as the system knows it, for example `/dev/sdb`.
    fn device() -> Option<PathBuf> {
        let number = |dir: &Path, name: &str| u16::from_str_radix(std::fs::read_to_string(dir.join(name)).ok()?.trim(), 16).ok();
        let ours = |dir: &Path| (number(dir, "idVendor"), number(dir, "idProduct")) == (Some(0x03EB), Some(0x2045));
        std::fs::read_dir("/sys/block").ok()?.flatten().find_map(|disk| {
            let place = disk.path().join("device").canonicalize().ok()?;
            place.ancestors().any(ours).then(|| Path::new("/dev").join(disk.file_name()))
        })
    }

    /// Where the drive is mounted.
    pub fn mounted(list: &str, device: &Path) -> Option<PathBuf> {
        let line = list.lines().find(|l| l.split(' ').next().is_some_and(|d| Path::new(d) == device))?;
        // Spaces and the like are written as three octal digits.
        let (mut name, mut rest) = (vec![], line.split(' ').nth(1)?.as_bytes());
        while let Some((first, after)) = rest.split_first() {
            let code = (*first == b'\\').then(|| std::str::from_utf8(after.get(..3)?).ok()).flatten();
            match code.and_then(|c| u8::from_str_radix(c, 8).ok()) {
                Some(byte) => (name.push(byte), rest = &after[3..]).0,
                None => (name.push(*first), rest = after).0,
            }
        }
        Some(OsString::from_vec(name).into())
    }

    fn folder(device: &Path) -> Option<PathBuf> {
        mounted(&std::fs::read_to_string("/proc/self/mounts").ok()?, device)
    }

    /// Lets the desktop mount the drive, as a click in its file manager would. That needs no password.
    fn mount(device: &Path) -> Option<PathBuf> {
        folder(device).or_else(|| {
            let asked = Command::new("udisksctl").args(["mount", "--no-user-interaction", "-b"]).arg(device).output();
            // The desktop may have been quicker, so the answer does not matter, only what is there now.
            asked.ok().and_then(|_| folder(device))
        })
    }

    pub fn copy(file: &Path) -> Result<(), String> {
        let device = within(Duration::from_secs(20), device).ok_or_else(no_drive)?;
        copy_to(&device, file)
    }

    pub fn copy_to(device: &Path, file: &Path) -> Result<(), String> {
        // The node of the device appears a moment after the device.
        if let Some(dir) = within(Duration::from_secs(6), || mount(device)) {
            let copy = || {
                let mut to = File::create(dir.join(file.file_name().unwrap_or_default()))?;
                std::io::copy(&mut File::open(file)?, &mut to)?;
                // The loader waits for the last byte, and the system would take its time.
                to.sync_all()
            };
            return copy().map_err(|e| e.to_string());
        }
        // Systems without udisks, with a password then.
        const SCRIPT: &str = r#"d=$(mktemp -d) && mount -t vfat "$1" "$d" && cp "$2" "$d/" && sync; r=$?; umount "$d"; rmdir "$d"; exit $r"#;
        let paths = [device, file].map(|p| p.to_string_lossy().into_owned());
        crate::access::as_root(&["sh", "-c", SCRIPT, "sh", &paths[0], &paths[1]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn windows_knows_what_is_plugged_in() {
        // Every Windows has its volume manager, even one without any USB, and nobody has the other device.
        assert!(system::plugged("ROOT\\VOLMGR") && !system::plugged("USB\\VID_03EB&PID_FFFF"));
    }

    #[test]
    fn nobody_waits_for_ever() {
        let stop = AtomicBool::new(true);
        install(Path::new("nothing.bin"), &stop, |s| panic!("{s:?}"));
        assert_eq!(within(Duration::from_millis(150), || None::<()>), None);
    }

    #[cfg(not(windows))]
    #[test]
    fn a_drive_with_a_space_in_its_name_is_found() {
        let list = "/dev/sda1 / ext4 rw 0 0\n/dev/sdb /run/media/user/NO\\040NAME vfat rw 0 0\n";
        assert_eq!(system::mounted(list, Path::new("/dev/sdb")), Some("/run/media/user/NO NAME".into()));
        assert_eq!(system::mounted(list, Path::new("/dev/sd")), None);
    }

    /// Puts the file from `FIDOO_FILE` on the loader that is open, or that opens within a minute.
    /// `FIDOO_FILE=<firmware> cargo test the_open_loader -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_open_loader_takes_a_file() {
        let Some(file) = std::env::var_os("FIDOO_FILE") else { return };
        let (start, stop) = (Instant::now(), AtomicBool::new(false));
        std::thread::scope(|s| {
            s.spawn(|| {
                install(Path::new(&file), &stop, |step| {
                    println!("{:7.3} {step:?}", start.elapsed().as_secs_f64());
                    assert!(!matches!(step, Step::Failed(_)));
                });
                stop.store(true, Relaxed);
            });
            within(Duration::from_secs(60), || stop.load(Relaxed).then_some(()));
            stop.store(true, Relaxed);
        });
    }
}
