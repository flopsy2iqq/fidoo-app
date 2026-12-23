//! The only thread that talks to the keyboard. The window sends orders and receives events.

use crate::board::{Board, Model};
use crate::demo::DemoKeyboard;
use crate::draft::{Light, Place, Snapshot, Spot};
use crate::hid::{Finder, Found};
use crate::store::{Store, now};
use crate::via::{Error, Result, Via, channel, value};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel as pipe};
use std::time::Duration;

const LOOK_EVERY: Duration = Duration::from_millis(1200);
const OLDEST_PROTOCOL: u16 = 11;

pub enum Order {
    /// Writes exactly these keys, after a backup.
    Write { keys: Vec<(Place, u16)>, macros: Option<Vec<u8>> },
    Light { channel: u8, light: Light },
    SaveLight(u8),
    /// Saves a backup of what is in the keyboard now.
    Backup,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Trouble {
    /// The system does not let the app open the keyboard (Linux without a udev rule).
    NoAccess(String),
    /// Firmware with a protocol this app does not know.
    TooOld(u16),
    Link(Error),
    /// No backup, so nothing was written.
    BackupFailed(String),
    /// Written, but the keyboard holds something else in this many places.
    NotKept(usize),
}

pub enum Event {
    Nothing,
    Dongle,
    Connected(Box<Snapshot>),
    /// Fresh content after a write.
    Written(Box<Snapshot>),
    BackedUp,
    Trouble(Trouble),
}

pub struct Worker {
    pub orders: Sender<Order>,
    pub events: Receiver<Event>,
}

pub fn start(demo: Option<Model>, store: Store, wake: impl Fn() + Send + 'static) -> Worker {
    let (orders, order_queue) = pipe();
    let (event_sink, events) = pipe();
    let tell = move |e| {
        let sent = event_sink.send(e).is_ok();
        wake();
        sent
    };
    std::thread::spawn(move || match demo {
        Some(model) => {
            let via = Via::new(Box::new(DemoKeyboard::new(model)));
            serve(&mut Session { via, board: Board::new(model), store }, &order_queue, &tell, || true);
        }
        None => watch(store, &order_queue, &tell),
    });
    Worker { orders, events }
}

/// Waits for a keyboard, serves it until the cable is pulled, waits again.
fn watch(store: Store, orders: &Receiver<Order>, tell: &dyn Fn(Event) -> bool) {
    let mut finder = match Finder::new() {
        Ok(f) => f,
        Err(e) => {
            tell(Event::Trouble(Trouble::Link(e)));
            return;
        }
    };
    let mut last = None;
    loop {
        let found = finder.look().unwrap_or(Found::Nothing);
        if last.as_ref() != Some(&found) {
            let going = match &found {
                Found::Nothing => tell(Event::Nothing),
                Found::Dongle => tell(Event::Dongle),
                Found::Cable { model, path } => match finder.open(path) {
                    Ok(link) => {
                        let via = Via::new(Box::new(link));
                        let mut s = Session { via, board: Board::new(*model), store: store.clone() };
                        if !serve(&mut s, orders, tell, || finder.look().is_ok_and(|f| f == found)) {
                            return;
                        }
                        // The same keyboard may be back already, and it needs a new session.
                        last = None;
                        continue;
                    }
                    Err(e) => tell(Event::Trouble(Trouble::NoAccess(e.to_string()))),
                },
            };
            if !going {
                return;
            }
            last = Some(found);
        }
        // Orders without a keyboard have nowhere to go.
        match orders.recv_timeout(LOOK_EVERY) {
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

struct Session {
    via: Via,
    board: Board,
    store: Store,
}

/// Returns false once the window is closed, true once the keyboard is gone.
fn serve(
    s: &mut Session,
    orders: &Receiver<Order>,
    tell: &dyn Fn(Event) -> bool,
    mut present: impl FnMut() -> bool,
) -> bool {
    let mut held: Option<Order> = None;
    let (mut known, mut told) = (false, false);
    loop {
        if !known {
            // A keyboard that has just been plugged in may need a moment, so a failed read is repeated.
            let event = match s.read() {
                Ok(snapshot) => {
                    known = true;
                    s.keep_original(&snapshot);
                    Some(Event::Connected(Box::new(snapshot)))
                }
                Err(t) => (!std::mem::replace(&mut told, true)).then_some(Event::Trouble(t)),
            };
            if event.is_some_and(|e| !tell(e)) {
                return false;
            }
        }
        let order = match held.take() {
            Some(o) => o,
            None => match orders.recv_timeout(LOOK_EVERY) {
                Ok(o) => o,
                Err(RecvTimeoutError::Disconnected) => return false,
                Err(RecvTimeoutError::Timeout) if present() => continue,
                Err(RecvTimeoutError::Timeout) => return true,
            },
        };
        let outcome = match order {
            Order::Write { keys, macros } => {
                s.write(&keys, macros.as_deref()).map(|fresh| Some(Event::Written(Box::new(fresh))))
            }
            Order::Backup => s.back_up().map(|_| Some(Event::BackedUp)),
            Order::SaveLight(ch) => s.via.save_light(ch).map(|_| None).map_err(Trouble::Link),
            Order::Light { channel, mut light } => {
                // A dragged slider sends many values. Only the newest one matters.
                while let Ok(next) = orders.try_recv() {
                    match next {
                        Order::Light { channel: c, light: l } if c == channel => light = l,
                        other => {
                            held = Some(other);
                            break;
                        }
                    }
                }
                s.set_light(channel, light).map(|_| None).map_err(Trouble::Link)
            }
        };
        let event = outcome.unwrap_or_else(|t| Some(Event::Trouble(t)));
        if let Some(e) = event
            && !tell(e)
        {
            return false;
        }
    }
}

type Outcome<T> = std::result::Result<T, Trouble>;

impl Session {
    fn read(&mut self) -> Outcome<Snapshot> {
        let protocol = self.via.version().map_err(Trouble::Link)?;
        if protocol < OLDEST_PROTOCOL {
            return Err(Trouble::TooOld(protocol));
        }
        self.read_all(protocol).map_err(Trouble::Link)
    }

    fn read_all(&mut self, protocol: u16) -> Result<Snapshot> {
        let layers = self.via.layer_count()?;
        let knobs = match self.board.knob {
            Some(_) => {
                let all: Result<Vec<_>> = (0..layers).map(|l| self.via.read_knob(l).map(|(a, b)| [a, b])).collect();
                optional(all)?.unwrap_or_default()
            }
            None => vec![],
        };
        Ok(Snapshot {
            keyboard: self.board.id.into(),
            protocol,
            date: now(),
            layers: self.via.read_keymap(layers as usize, self.board.cells())?,
            knobs,
            light: optional(self.light(channel::BACKLIGHT))?,
            lamp: if self.board.lamp.is_some() { optional(self.light(channel::LAMP))? } else { None },
            macros: optional(self.via.read_macros())?.unwrap_or_default(),
            macro_count: optional(self.via.macro_count())?.unwrap_or(0),
        })
    }

    fn light(&mut self, ch: u8) -> Result<Light> {
        let [hue, sat] = self.via.light(ch, value::COLOUR)?;
        Ok(Light {
            brightness: self.via.light(ch, value::BRIGHTNESS)?[0],
            effect: self.via.light(ch, value::EFFECT)?[0],
            speed: self.via.light(ch, value::SPEED)?[0],
            hue,
            sat,
        })
    }

    fn set_light(&mut self, ch: u8, l: Light) -> Result<()> {
        self.via.set_light(ch, value::EFFECT, [l.effect, 0])?;
        self.via.set_light(ch, value::BRIGHTNESS, [l.brightness, 0])?;
        self.via.set_light(ch, value::SPEED, [l.speed, 0])?;
        self.via.set_light(ch, value::COLOUR, [l.hue, l.sat])
    }

    /// The very first keymap seen is saved at once, so there is always a way back to it.
    fn keep_original(&self, snapshot: &Snapshot) {
        if self.store.backups(self.board.id).is_empty() {
            // A failure here loses nothing: a write makes its own copy and stops without it.
            let _ = self.store.backup(snapshot);
        }
    }

    fn back_up(&mut self) -> Outcome<Snapshot> {
        let before = self.read()?;
        self.store.backup(&before).map_err(|e| Trouble::BackupFailed(e.to_string()))?;
        Ok(before)
    }

    /// Backup first, then only the changed keys, then a full read to compare.
    fn write(&mut self, keys: &[(Place, u16)], macros: Option<&[u8]>) -> Outcome<Snapshot> {
        let mut expected = self.back_up()?;
        for (p, code) in keys.iter().copied() {
            if expected.get(p).is_none_or(|now| now == code) {
                continue;
            }
            let done = match p.spot {
                Spot::Cell(c) => {
                    let cols = self.board.cols as u16;
                    self.via.write_key(p.layer, (c / cols) as u8, (c % cols) as u8, code)
                }
                Spot::KnobLeft => self.via.write_knob(p.layer, false, code),
                Spot::KnobRight => self.via.write_knob(p.layer, true, code),
            };
            match done {
                // A refused value shows up in the comparison below.
                Ok(()) | Err(Error::Mismatch) => expected.put(p, code),
                Err(e) => return Err(Trouble::Link(e)),
            }
        }
        if let Some(m) = macros.filter(|m| m.len() == expected.macros.len()) {
            self.via.write_macros(m).map_err(Trouble::Link)?;
            expected.macros = m.to_vec();
        }
        let fresh = self.read()?;
        let wrong = expected.places().filter(|p| expected.get(*p) != fresh.get(*p)).count()
            + (expected.macros != fresh.macros) as usize;
        if wrong > 0 { Err(Trouble::NotKept(wrong)) } else { Ok(fresh) }
    }
}

/// A missing feature is not an error, everything else is.
fn optional<T>(r: Result<T>) -> Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(Error::Unsupported) => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::temporary;

    fn session(model: Model, name: &str) -> (Session, DemoKeyboard) {
        let demo = DemoKeyboard::new(model);
        let via = Via::new(Box::new(demo.clone()));
        (Session { via, board: Board::new(model), store: temporary(name) }, demo)
    }

    #[test]
    fn a_write_backs_up_first_and_touches_only_the_chosen_keys() {
        let (mut s, demo) = session(Model::Qk75, "write");
        let before = s.read().unwrap();
        let key = Place { layer: 1, spot: Spot::Cell(20) };
        let knob = Place { layer: 0, spot: Spot::KnobRight };
        let same = Place { layer: 0, spot: Spot::Cell(0) };
        let keys = [(key, 0x1234), (knob, 0x52), (same, before.get(same).unwrap())];
        let fresh = s.write(&keys, None).unwrap();
        assert_eq!((fresh.get(key), fresh.get(knob)), (Some(0x1234), Some(0x52)));
        assert_eq!(demo.memory.lock().unwrap().writes, 2);

        let saved = s.store.backups("qk75");
        assert_eq!(saved.len(), 1);
        let file: Snapshot = crate::store::read(&saved[0].path).unwrap();
        assert_eq!((file.layers, file.knobs, file.macros), (before.layers, before.knobs, before.macros));
    }

    #[test]
    fn no_backup_means_no_write() {
        let (mut s, demo) = session(Model::Qk61V2, "nobackup");
        let blocked = std::env::temp_dir().join(format!("fidoo-test-{}-file", std::process::id()));
        std::fs::write(&blocked, b"not a folder").unwrap();
        s.store = Store::at(blocked);
        let r = s.write(&[(Place { layer: 0, spot: Spot::Cell(0) }, 4)], None);
        assert!(matches!(r, Err(Trouble::BackupFailed(_))));
        assert_eq!(demo.memory.lock().unwrap().writes, 0);
    }

    #[test]
    fn old_firmware_is_left_alone() {
        let (mut s, demo) = session(Model::Qk61V1, "old");
        demo.memory.lock().unwrap().version = 9;
        assert_eq!(s.read(), Err(Trouble::TooOld(9)));
        assert!(s.write(&[(Place { layer: 0, spot: Spot::Cell(0) }, 4)], None).is_err());
        assert_eq!(demo.memory.lock().unwrap().writes, 0);
    }

    #[test]
    fn places_outside_the_keyboard_are_ignored() {
        let (mut s, demo) = session(Model::Qk61V1, "outside");
        s.write(&[(Place { layer: 9, spot: Spot::Cell(0) }, 4)], None).unwrap();
        assert_eq!(demo.memory.lock().unwrap().writes, 0);
    }

    #[test]
    fn the_first_keymap_is_kept_once() {
        let (mut s, demo) = session(Model::Qk75, "original");
        let first = s.read().unwrap();
        s.keep_original(&first);
        demo.memory.lock().unwrap().layers[0][0] = 0x1234;
        let second = s.read().unwrap();
        s.keep_original(&second);
        let saved = s.store.backups("qk75");
        assert_eq!(saved.len(), 1);
        assert_eq!(crate::store::read::<Snapshot>(&saved[0].path).unwrap().layers, first.layers);
    }

    #[test]
    fn two_backups_in_one_second_do_not_collide() {
        let (mut s, _demo) = session(Model::Qk61V2, "twice");
        let snap = s.read().unwrap();
        assert_ne!(s.store.backup(&snap).unwrap(), s.store.backup(&snap).unwrap());
        assert_eq!(s.store.backups("qk61-v2").len(), 2);
    }

    /// Reads the keyboard on the cable twice and saves a copy. Sends no command that changes anything.
    /// `FIDOO_COPY=<folder> cargo test the_real_keyboard -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_real_keyboard_reads_the_same_twice() {
        let mut finder = Finder::new().unwrap();
        let Found::Cable { model, path } = finder.look().unwrap() else { panic!("no keyboard on the cable") };
        let via = Via::new(Box::new(finder.open(&path).unwrap()));
        let store = std::env::var_os("FIDOO_COPY").map_or_else(|| temporary("real"), |d| Store::at(d.into()));
        let mut s = Session { via, board: Board::new(model), store };
        let start = std::time::Instant::now();
        let first = s.read().unwrap();
        println!("{} read in {:?}", s.board.name, start.elapsed());
        println!("protocol {}, {} layers, macros {} x {} bytes", first.protocol, first.layers.len(), first.macro_count, first.macros.len());
        println!("backlight {:?}, strip {:?}", first.light, first.lamp);
        let second = s.read().unwrap();
        assert_eq!((&first.layers, &first.knobs, &first.macros), (&second.layers, &second.knobs, &second.macros));
        println!("copy: {}", s.store.backup(&first).unwrap().display());
    }
}
