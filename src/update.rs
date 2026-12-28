//! Looks at the page of the app on GitHub for a newer version, and on a click puts it in the place of the running one.
//! The new file has to match the checksum of its release and to start on this computer. Until then the old one stays.

use crate::firmware::{agent, sha};
use crate::i18n::tr;
use eframe::egui::Context;
use std::ffi::OsStr;
use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// How long to wait before looking again, and after a failure.
const EVERY: Duration = Duration::from_secs(6 * 3600);
const AFTER_FAILURE: Duration = Duration::from_secs(20 * 60);

/// The file of a release that belongs to this system.
#[cfg(windows)]
const FILE: &str = "fidoo-app-windows-x64.exe";
#[cfg(not(windows))]
const FILE: &str = "fidoo-app-linux-x64";
const SUMS: &str = "SHA256SUMS.txt";
const LARGEST: u64 = 64 << 20;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version([u32; 3]);

impl Version {
    /// "0.1.7" and nothing else.
    fn parse(text: &str) -> Option<Version> {
        let mut parts = text.split('.').map(|n| n.parse().ok());
        let version = Version([parts.next()??, parts.next()??, parts.next()??]);
        // This also turns away signs and leading zeros.
        (parts.next().is_none() && version.to_string() == text).then_some(version)
    }

    pub fn own() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version([0; 3]))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}

/// Where the releases of a published build are. A build from the source code does not replace itself. The checks of
/// this project give a page of their own when they build the app, see `.github/update.sh`.
fn page() -> Option<String> {
    let published = option_env!("FIDOO_FIRMWARE_SHA").is_some_and(|s| s.len() == 64) && cfg!(target_arch = "x86_64");
    let other = option_env!("FIDOO_PAGE").filter(|p| !p.is_empty());
    other.or(published.then_some(env!("CARGO_PKG_REPOSITORY"))).map(str::to_owned)
}

/// The number of the newest release, from the address that GitHub leads to.
fn latest(page: &str) -> Result<Version, String> {
    let reply = agent(false).get(format!("{page}/releases/latest")).call().map_err(|e| e.to_string())?;
    let address = reply.headers().get("location").and_then(|l| l.to_str().ok()).unwrap_or_default();
    let version = address.rsplit_once("/releases/tag/v").and_then(|(_, v)| Version::parse(v));
    version.ok_or_else(|| "no version on the page".into())
}

/// The checksum of a file in the output of `sha256sum`. Before the name comes a space, and then another or a star.
fn sum_of<'a>(sums: &'a str, file: &str) -> Option<&'a str> {
    let sum = sums.lines().find_map(|l| l.split_once(' ').filter(|(_, name)| name.strip_prefix([' ', '*']) == Some(file)))?.0;
    (sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then_some(sum)
}

fn get(address: &str, most: u64, mut tell: impl FnMut(u8)) -> Result<Vec<u8>, String> {
    let mut reply = agent(true).get(address).call().map_err(|e| e.to_string())?;
    let all = reply.body().content_length().unwrap_or(0).min(most);
    let mut reader = reply.body_mut().with_config().limit(most).reader();
    let (mut data, mut part) = (Vec::with_capacity(all as usize), vec![0; 64 << 10]);
    loop {
        match reader.read(&mut part).map_err(|e| e.to_string())? {
            0 => return Ok(data),
            n => data.extend_from_slice(&part[..n]),
        }
        tell((data.len() as u64 * 100).checked_div(all).unwrap_or(0).min(100) as u8);
    }
}

/// A name in the same folder, so that a file can change its name to that of the app.
fn beside(exe: &Path, ending: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or(OsStr::new("fidoo-app")).to_owned();
    name.push(ending);
    exe.with_file_name(name)
}

/// Whether the file runs here and is what it should be. On an old Linux it may miss something that it needs.
fn starts(file: &Path, version: Version) -> bool {
    let run = || Command::new(file).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = run() else { return false };
    // The first start may take a while, because a virus scanner reads the file.
    let limit = Instant::now() + Duration::from_secs(30);
    let ended = loop {
        match child.try_wait() {
            Ok(None) if Instant::now() < limit => std::thread::sleep(Duration::from_millis(30)),
            Ok(Some(status)) => break status.success(),
            _ => {
                // It hangs, and there is nothing more to learn from it.
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let mut said = String::new();
    ended && child.stdout.is_some_and(|mut o| o.read_to_string(&mut said).is_ok()) && said.trim() == version.to_string()
}

/// Puts the new file in the place of the app. Windows does not overwrite a running program, but it may get another name.
fn swap(new: &Path, exe: &Path) -> io::Result<()> {
    if cfg!(windows) {
        let old = beside(exe, ".old");
        std::fs::rename(exe, &old)?;
        return std::fs::rename(new, exe).inspect_err(|_| {
            // Back to how it was. If even that fails, both files are still in the folder.
            let _ = std::fs::rename(&old, exe);
        });
    }
    std::fs::rename(new, exe)
}

fn load(page: &str, version: Version, exe: &Path, starts: fn(&Path, Version) -> bool, tell: impl FnMut(u8)) -> Result<(), String> {
    let from = format!("{page}/releases/download/v{version}");
    let sums = String::from_utf8(get(&format!("{from}/{SUMS}"), 64 << 10, |_| {})?).map_err(|e| e.to_string())?;
    let sum = sum_of(&sums, FILE).ok_or_else(|| tr("в выпуске нет файла для этой системы", "the release has no file for this system"))?;
    let data = get(&format!("{from}/{FILE}"), LARGEST, tell)?;
    if sha(&data) != sum {
        return Err(tr("файл скачался с ошибкой", "the file was damaged on the way").into());
    }
    let new = beside(exe, ".new");
    let put = || {
        std::fs::write(&new, &data)
            .and_then(|_| std::fs::set_permissions(&new, std::fs::metadata(exe)?.permissions()))
            .map_err(|e| format!("{} {e}", tr("в папку программы нельзя записать:", "the folder of the app cannot be written:")))?;
        if !starts(&new, version) {
            return Err(tr("новая версия на этой системе не запускается", "the new version does not start on this system").into());
        }
        swap(&new, exe).map_err(|e| e.to_string())
    };
    put().inspect_err(|_| {
        // It may not even be there.
        let _ = std::fs::remove_file(&new);
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    /// Nothing newer is known.
    Quiet,
    Newer(Version),
    /// How much of it is here, in percent.
    Loading(u8),
    /// The new version is in its place and starts as soon as this one is gone.
    Ready,
}

enum News {
    Latest(Result<Version, String>),
    Part(u8),
    Loaded(Result<(), String>),
}

pub struct Updater {
    pub state: State,
    page: Option<String>,
    exe: Option<PathBuf>,
    /// The version that is on its way.
    version: Version,
    news: Option<Receiver<News>>,
    next: Instant,
    /// The user has asked and wants to hear the answer.
    curious: bool,
}

impl Updater {
    pub fn new() -> Updater {
        Updater::of(page(), std::env::current_exe().ok())
    }

    pub fn of(page: Option<String>, exe: Option<PathBuf>) -> Updater {
        let (version, next) = (Version::own(), Instant::now());
        Updater { state: State::Quiet, page, exe, version, news: None, next, curious: false }
    }

    /// Whether this build looks for newer ones at all.
    pub fn is_able(&self) -> bool {
        self.page.is_some() && self.exe.is_some()
    }

    pub fn is_looking(&self) -> bool {
        self.news.is_some() && self.state == State::Quiet
    }

    fn run(&mut self, ctx: &Context, work: impl FnOnce(&dyn Fn(News)) + Send + 'static) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            work(&|news| {
                // The window may be closed by now.
                let _ = tx.send(news);
                ctx.request_repaint();
            });
        });
        self.news = Some(rx);
    }

    /// Asks for the newest version now.
    pub fn look(&mut self, ctx: &Context, curious: bool) {
        let Some(page) = self.page.clone().filter(|_| self.news.is_none() && self.state != State::Ready) else { return };
        self.curious = curious;
        self.next = Instant::now() + EVERY;
        self.run(ctx, move |tell| tell(News::Latest(latest(&page))));
    }

    /// The click on the button.
    pub fn load(&mut self, ctx: &Context) {
        let (State::Newer(version), Some(page), Some(exe)) = (self.state, self.page.clone(), self.exe.clone()) else { return };
        (self.state, self.version) = (State::Loading(0), version);
        self.run(ctx, move |tell| {
            let mut before = 0;
            let done = load(&page, version, &exe, starts, |part| {
                if part != std::mem::replace(&mut before, part) {
                    tell(News::Part(part));
                }
            });
            tell(News::Loaded(done));
        });
    }

    /// Takes in what the threads have found out and looks for a new version when it is time. Returns what the user
    /// should hear, and whether it is bad.
    pub fn tend(&mut self, ctx: &Context, wanted: bool) -> Option<(String, bool)> {
        if wanted && self.state == State::Quiet && self.next <= Instant::now() {
            self.look(ctx, false);
        }
        let mut words = None;
        while let Some(news) = self.news.as_ref().and_then(|n| n.try_recv().ok()) {
            if !matches!(news, News::Part(_)) {
                self.news = None;
            }
            match news {
                News::Latest(Ok(v)) if v > Version::own() => self.state = State::Newer(v),
                News::Latest(Ok(_)) => {
                    self.state = State::Quiet;
                    words = Some((tr("У вас последняя версия", "This is the latest version").into(), false)).filter(|_| self.curious);
                }
                News::Latest(Err(e)) => {
                    self.next = Instant::now() + AFTER_FAILURE;
                    let text = format!("{} {e}", tr("Не вышло узнать о новой версии:", "Could not look for a new version:"));
                    words = Some((text, true)).filter(|_| self.curious);
                }
                News::Part(part) => self.state = State::Loading(part),
                News::Loaded(Ok(())) => self.state = State::Ready,
                News::Loaded(Err(e)) => {
                    self.state = State::Newer(self.version);
                    words = Some((format!("{} {e}", tr("Программа не обновилась:", "The app was not updated:")), true));
                }
            }
        }
        words
    }

    /// Starts the new version. This one has to be about to end.
    pub fn hand_over(&self) {
        if let (State::Ready, Some(exe)) = (self.state, &self.exe) {
            let args = std::env::args_os().skip(1).filter(|a| a != UPDATED);
            // If it does not start now, the user can still start it.
            let _ = Command::new(exe).args(args).arg(UPDATED).spawn();
        }
    }
}

/// Tells the new version that it has just taken the place of an older one.
pub const UPDATED: &str = "--updated";

/// Removes what an update has left behind. The older version may need a moment to end.
pub fn tidy() {
    let Some(old) = page().and(std::env::current_exe().ok()).map(|exe| beside(&exe, ".old")).filter(|o| o.exists()) else { return };
    std::thread::spawn(move || {
        for _ in 0..40 {
            if std::fs::remove_file(&old).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

/// The same without a window: `fidoo-app --update`.
pub fn by_hand() -> Result<String, String> {
    let (Some(page), Ok(exe)) = (page(), std::env::current_exe()) else { return Err("this build does not update itself".into()) };
    let version = latest(&page)?;
    if version <= Version::own() {
        return Ok(format!("{} is the latest version", Version::own()));
    }
    load(&page, version, &exe, starts, |_| {})?;
    Ok(format!("updated to {version}"))
}

/// A page with releases on this computer, for tests.
#[cfg(test)]
pub mod stand_in {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    /// The newest release, its list of checksums and its file. Returns the address.
    pub fn page(version: &'static str, sums: String, file: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let page = format!("http://{}/app", listener.local_addr().unwrap());
        let own = page.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let lines = BufReader::new(stream.try_clone().unwrap()).lines().map(|l| l.unwrap());
                let head: Vec<String> = lines.take_while(|l| !l.is_empty()).collect();
                let path = head[0].split(' ').nth(1).unwrap().to_owned();
                let (first, body) = if path == "/app/releases/latest" {
                    (format!("302 Found\r\nLocation: {own}/releases/tag/v{version}"), vec![])
                } else if path == format!("/app/releases/download/v{version}/{SUMS}") {
                    ("200 OK".into(), sums.clone().into_bytes())
                } else if path == format!("/app/releases/download/v{version}/{FILE}") {
                    ("200 OK".into(), file.clone())
                } else {
                    ("404 Not Found".into(), vec![])
                };
                let head = format!("HTTP/1.1 {first}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(&body)).unwrap();
            }
        });
        page
    }

    pub fn sums(file: &[u8]) -> String {
        format!("{}  fidoo-firmware-qk61-v2.bin\n{}  {FILE}\n", "0".repeat(64), sha(file))
    }

    /// A folder with an app in it.
    pub fn installed(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fidoo-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("my fidoo.exe");
        std::fs::write(&exe, "old").unwrap();
        exe
    }
}

#[cfg(test)]
mod tests {
    use super::stand_in::{installed, page as offer, sums};
    use super::*;

    fn names(exe: &Path) -> Vec<String> {
        let dir = std::fs::read_dir(exe.parent().unwrap()).unwrap();
        let mut names: Vec<_> = dir.map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        let v = |t| Version::parse(t).unwrap();
        assert!(v("0.1.10") > v("0.1.9") && v("0.2.0") > v("0.1.99") && v("1.0.0") > v("0.9.9"));
        assert_eq!(v("0.1.7").to_string(), "0.1.7");
        assert_eq!(Version::own().to_string(), env!("CARGO_PKG_VERSION"));
        for text in ["", "0.1", "0.1.7.1", "0.1.x", "v0.1.7", "0.1.+7", "0.01.7", "0.1.7-beta", "0.1.99999999999"] {
            assert_eq!(Version::parse(text), None, "{text}");
        }
    }

    #[test]
    fn only_the_right_line_gives_the_checksum() {
        let sum = "a".repeat(64);
        let list = format!("{}  other\n{sum}  {FILE}\nshort  third\n", "b".repeat(64));
        assert_eq!(sum_of(&list, FILE), Some(sum.as_str()));
        assert_eq!(sum_of(&format!("{sum} *{FILE}\n"), FILE), Some(sum.as_str()));
        assert_eq!(sum_of(&list, "third"), None);
        assert_eq!(sum_of(&list, "fourth"), None);
    }

    #[test]
    fn a_newer_version_takes_the_place_of_the_app() {
        let exe = installed("newer");
        let file = vec![7u8; 300_000];
        let page = offer("9.9.9", sums(&file), file.clone());
        let version = latest(&page).unwrap();
        assert!(version > Version::own());
        let mut parts = vec![];
        load(&page, version, &exe, |new, v| new.is_file() && v.to_string() == "9.9.9", |p| parts.push(p)).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), file);
        assert!(parts.is_sorted() && parts.last() == Some(&100));
        assert!(!names(&exe).contains(&"my fidoo.exe.new".into()));
    }

    #[test]
    fn whatever_goes_wrong_the_old_app_stays() {
        let file = b"new".to_vec();
        let whole = |_: &Path, _| true;
        let cases: [(&str, String, fn(&Path, Version) -> bool); 4] = [
            ("damaged", sums(b"something else"), whole),
            ("without-a-file", format!("{}  other\n", "0".repeat(64)), whole),
            ("without-a-list", String::new(), whole),
            ("does-not-start", sums(&file), |_, _| false),
        ];
        for (name, sums, starts) in cases {
            let exe = installed(name);
            let page = offer("9.9.9", sums, file.clone());
            assert!(load(&page, latest(&page).unwrap(), &exe, starts, |_| {}).is_err(), "{name}");
            assert_eq!(std::fs::read(&exe).unwrap(), b"old", "{name}");
            assert_eq!(names(&exe), ["my fidoo.exe"], "{name}");
        }
        assert!(latest("http://127.0.0.1:9/app").is_err());
    }

    #[test]
    fn a_file_that_is_no_program_does_not_start() {
        let exe = installed("no-program");
        assert!(!starts(&exe, Version::own()));
    }

    /// Needs the network: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn the_real_page_tells_the_newest_version() {
        assert!(latest(env!("CARGO_PKG_REPOSITORY")).unwrap() >= Version::parse("0.1.6").unwrap());
    }
}
