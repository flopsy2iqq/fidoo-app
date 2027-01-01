//! A diary for the day when something goes wrong on a computer that nobody here can look at: what was plugged in, what
//! the system has refused, how far an installation has got. It holds no keys, no macros and no names.

use crate::store::now;
use std::fmt::Display;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static DIARY: Mutex<Option<File>> = Mutex::new(None);
/// A longer one begins anew.
const LIMIT: u64 = 256 << 10;

pub fn path(dir: &Path) -> PathBuf {
    dir.join("log.txt")
}

/// Without it `note` does nothing: examples and tests have nothing to tell.
pub fn open(dir: &Path) {
    let path = path(dir);
    let long = fs::metadata(&path).is_ok_and(|m| m.len() > LIMIT);
    let file = fs::create_dir_all(dir).and_then(|()| if long { File::create(&path) } else { OpenOptions::new().create(true).append(true).open(&path) });
    if let Ok(mut diary) = DIARY.lock() {
        *diary = file.ok();
    }
    note(format_args!("Fidoo App {} starts on {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS));
}

pub fn note(what: impl Display) {
    if let Ok(mut diary) = DIARY.lock()
        && let Some(file) = diary.as_mut()
    {
        // The app works without a diary too.
        let _ = writeln!(file, "{} {what}", now());
    }
}
