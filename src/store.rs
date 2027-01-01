//! Files the app keeps: backups, the last seen keyboard, unfinished edits and settings.

use crate::draft::{Edits, Light, Snapshot};
use crate::drawing::{Drawing, SLOTS};
use crate::engine::Rgb;
use crate::preset::{Preset, Presets};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::{fs, io};

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub russian: Option<bool>,
    /// `Board::id` of the keyboard seen last.
    pub keyboard: Option<String>,
    /// The QK61 V2 has the 2026 firmware with another set of vendor keys.
    pub new_firmware: bool,
    /// Nothing moves on the screen.
    pub calm: bool,
    /// Hue, saturation and speed of every light mode the user has changed, by its id.
    pub looks: BTreeMap<String, [u8; 3]>,
    /// The running text and the message in Morse code.
    pub text: Option<String>,
    /// The three colours of the indicator, from top to bottom.
    pub own: Option<[Rgb; 3]>,
    pub flashing: Option<Flashing>,
    /// The build of the Fidoo firmware that the user does not want to hear about now.
    pub later: Option<[u8; 3]>,
    /// The app opens with the factory's firmware in a QK61 V2 too. At first it does not, but the Fidoo firmware has been
    /// in the keyboard, so whoever has the other one wants it, or the keyboard is the first QK61 with the same USB id.
    pub open: bool,
    /// The equaliser does not listen to the computer.
    pub deaf: bool,
    /// The app does not look for newer versions of itself.
    pub alone: bool,
}

/// What the app has pushed aside in the keyboard to play a light itself. It is on the disk in case the app or the
/// cable is gone before it has been put back.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Borrowed {
    /// The place for drawings that the frames go to, and the drawing that lies there otherwise.
    pub slot: u8,
    pub before: Vec<u8>,
    pub light: Light,
}

/// What to remember while the keyboard gets another firmware, because the keymap may be gone afterwards.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Flashing {
    /// The copy with the keymap.
    pub copy: PathBuf,
    /// When the steps were shown. After a day nobody is flashing any more.
    pub since: String,
    /// `Settings::new_firmware` at the time of the copy.
    pub new_firmware: bool,
    /// All that the copy lacks: the lights, the texts, the times.
    #[serde(default)]
    pub all: Option<Box<Preset>>,
}

#[derive(Clone)]
pub struct Store {
    dir: PathBuf,
}

pub struct Backup {
    pub path: PathBuf,
    pub date: String,
}

impl Store {
    /// A `fidoo-data` folder next to the program wins, so the app can live on a flash drive.
    pub fn open() -> Self {
        let portable = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("fidoo-data")));
        let dir = portable.filter(|p| p.is_dir()).unwrap_or_else(|| user_data().join("fidoo-app"));
        Store { dir }
    }

    pub fn at(dir: PathBuf) -> Self {
        Store { dir }
    }

    pub fn settings(&self) -> Settings {
        read(&self.dir.join("settings.json")).unwrap_or_default()
    }

    pub fn save_settings(&self, s: &Settings) -> io::Result<()> {
        write(&self.dir.join("settings.json"), s)
    }

    pub fn last_seen(&self, keyboard: &str) -> Option<Snapshot> {
        read(&self.dir.join(format!("{keyboard}.json"))).ok()
    }

    pub fn remember(&self, s: &Snapshot) -> io::Result<()> {
        write(&self.dir.join(format!("{}.json", s.keyboard)), s)
    }

    pub fn edits(&self, keyboard: &str) -> Edits {
        read(&self.dir.join(format!("{keyboard}-edits.json"))).unwrap_or_default()
    }

    pub fn save_edits(&self, keyboard: &str, e: &Edits) -> io::Result<()> {
        write(&self.dir.join(format!("{keyboard}-edits.json")), e)
    }

    /// The drawings of a keyboard. An empty place is a free place in its memory.
    pub fn drawings(&self, keyboard: &str) -> Vec<Option<Drawing>> {
        let mut list: Vec<Option<Drawing>> = self.made(&format!("{keyboard}-drawings.json"));
        list.resize(SLOTS, None);
        list
    }

    /// Reads what the user has made. A damaged file is put aside, so that the next save does not replace it.
    fn made<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        let path = self.dir.join(name);
        read(&path).unwrap_or_else(|_| {
            // A missing one cannot be put aside, and that is fine.
            let _ = fs::rename(&path, path.with_extension("broken"));
            T::default()
        })
    }

    /// Unchecked, as they lie on the disk.
    pub fn presets(&self, keyboard: &str) -> Presets {
        self.made(&format!("{keyboard}-presets.json"))
    }

    pub fn save_presets(&self, keyboard: &str, presets: &Presets) -> io::Result<()> {
        write(&self.dir.join(format!("{keyboard}-presets.json")), presets)
    }

    pub fn save_drawings(&self, keyboard: &str, list: &[Option<Drawing>]) -> io::Result<()> {
        write(&self.dir.join(format!("{keyboard}-drawings.json")), &list)
    }

    pub fn borrowed(&self, keyboard: &str) -> Option<Borrowed> {
        read(&self.dir.join(format!("{keyboard}-live.json"))).ok()
    }

    pub fn borrow(&self, keyboard: &str, b: &Borrowed) -> io::Result<()> {
        write(&self.dir.join(format!("{keyboard}-live.json")), b)
    }

    /// Everything is back in its place.
    pub fn give_back(&self, keyboard: &str) {
        // Usually there is nothing to remove.
        let _ = fs::remove_file(self.dir.join(format!("{keyboard}-live.json")));
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn backup_dir(&self) -> PathBuf {
        self.dir.join("backups")
    }

    /// Writes a new backup file and reads it back. Existing files are never replaced.
    pub fn backup(&self, s: &Snapshot) -> io::Result<PathBuf> {
        let stamp: String = s.date.chars().map(|c| if c.is_ascii_digit() { c } else { '-' }).collect();
        let mut free = (1..1000).map(|n| {
            let suffix = if n == 1 { String::new() } else { format!("-{n}") };
            self.backup_dir().join(format!("{}_{stamp}{suffix}.json", s.keyboard))
        });
        let path = free.find(|p| !p.exists()).ok_or(io::ErrorKind::AlreadyExists)?;
        write(&path, s)?;
        if read::<Snapshot>(&path)? != *s {
            return Err(io::Error::other("backup differs from the keyboard"));
        }
        Ok(path)
    }

    fn copies(&self, keyboard: &str) -> impl Iterator<Item = (PathBuf, Snapshot)> {
        let start = format!("{keyboard}_");
        let files = fs::read_dir(self.backup_dir()).into_iter().flatten().flatten().map(|e| e.path());
        files
            .filter(move |p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&start)))
            .filter_map(|path| read(&path).ok().map(|s| (path, s)))
    }

    /// Whether the Fidoo firmware has ever been in this keyboard, as far as the copies tell.
    pub fn had_fidoo(&self, keyboard: &str) -> bool {
        self.copies(keyboard).any(|(_, s)| s.fidoo.is_some())
    }

    /// Whether one of the copies already holds these keys and macros.
    pub fn has_backup(&self, s: &Snapshot) -> bool {
        // The firmware decides what some of the numbers mean.
        let same = |c: &Snapshot| {
            (c.protocol, c.version, c.fidoo.is_some()) == (s.protocol, s.version, s.fidoo.is_some())
                && (&c.layers, &c.knobs, &c.macros) == (&s.layers, &s.knobs, &s.macros)
        };
        self.copies(&s.keyboard).any(|(_, c)| same(&c))
    }

    /// Newest first.
    pub fn backups(&self, keyboard: &str) -> Vec<Backup> {
        let mut list: Vec<Backup> = self.copies(keyboard).map(|(path, s)| Backup { path, date: s.date }).collect();
        list.sort_by(|a, b| (&b.date, &b.path).cmp(&(&a.date, &a.path)));
        list
    }
}

fn user_data() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let known = if cfg!(windows) {
        var("APPDATA")
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share")))
    };
    known.unwrap_or_else(std::env::temp_dir)
}

pub fn read<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub fn write<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    put(path, &serde_json::to_vec(value)?)
}

/// Writes to a neighbour file first and gives it the name once the disk really has it. The system likes to put that
/// off, and a power cut in between leaves a file of the right length with nothing but zeros in it.
pub fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if fs::read(path).is_ok_and(|now| now == bytes) {
        return Ok(());
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    // Two windows of the app may save at the same moment.
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create(&temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, path)?;
    // The name counts as well. Not every file system can be asked for that, and the bytes are safe by now.
    let named = if cfg!(windows) { fs::OpenOptions::new().write(true).open(path) } else { fs::File::open(dir) };
    let _ = named.and_then(|f| f.sync_all());
    Ok(())
}

const DATE: &str = "%Y-%m-%d %H:%M:%S";

pub fn now() -> String {
    chrono::Local::now().format(DATE).to_string()
}

/// Whether this moment was less than a day ago.
pub fn is_fresh(date: &str) -> bool {
    let age = chrono::NaiveDateTime::parse_from_str(date, DATE).map(|d| chrono::Local::now().naive_local() - d);
    age.is_ok_and(|a| a < chrono::TimeDelta::days(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_replaced_as_a_whole_and_damaged_copies_are_not_offered() {
        let store = temporary("files");
        let path = store.dir().join("sub").join("file.json");
        for text in ["first", "second, longer", "3"] {
            write(&path, &text).unwrap();
            assert_eq!(read::<String>(&path).unwrap(), text);
        }
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1, "nothing else stays behind");
        fs::create_dir_all(store.backup_dir()).unwrap();
        fs::write(store.backup_dir().join("qk61-v2_2026-12-23-17-13-26.json"), [0; 1920]).unwrap();
        assert!(store.backups("qk61-v2").is_empty());
        fs::remove_dir_all(store.dir()).unwrap();
    }
}

#[cfg(test)]
pub fn temporary(name: &str) -> Store {
    let dir = std::env::temp_dir().join(format!("fidoo-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    Store::at(dir)
}
