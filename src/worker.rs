//! The only thread that talks to the keyboard. The window sends orders and receives events.

use crate::board::{Board, Model};
use crate::demo::DemoKeyboard;
use crate::draft::{Light, Place, Snapshot, Spot};
use crate::drawing::SLOTS;
use crate::engine::{Picture, Rgb};
use crate::hid::{Finder, Found};
use crate::store::{Store, now};
use crate::via::{Error, Fidoo, PICTURE_PART, Result, Via, channel, extra, value};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel as pipe};
use std::time::Duration;

const LOOK_EVERY: Duration = Duration::from_millis(1200);
const OLDEST_PROTOCOL: u16 = 11;
/// The charge is asked for in every this many quiet looks.
const LOOKS_PER_STATE: u32 = 25;

/// A keyboard made of memory to try the app with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Example {
    pub model: Model,
    /// With the Fidoo firmware in it.
    pub fidoo: bool,
}

pub enum Order {
    /// Writes exactly these keys, after a backup.
    Write { keys: Vec<(Place, u16)>, macros: Option<Vec<u8>> },
    Light { channel: u8, light: Light },
    SaveLight(u8),
    /// The bytes of a drawing as they lie in the memory of the keyboard. No bytes throw it away.
    Picture { slot: u8, bytes: Vec<u8> },
    /// Minutes until the lights go out and until the keyboard sleeps.
    Sleep { dark: u8, sleep: u8 },
    /// Glyph numbers of the running text.
    Text(Vec<u8>),
    /// The user's three colours of the indicator.
    Own([Rgb; 3]),
    /// Saves a backup of what is in the keyboard now.
    Backup,
    /// Restarts the keyboard into its loader.
    Loader,
}

impl Order {
    /// Whether an older order has lost its point, because this one is about the same thing.
    pub fn replaces(&self, older: &Order) -> bool {
        use Order::*;
        match (self, older) {
            (Light { channel: a, .. }, Light { channel: b, .. }) | (SaveLight(a), SaveLight(b)) => a == b,
            (Picture { slot: a, .. }, Picture { slot: b, .. }) => a == b,
            (Sleep { .. }, Sleep { .. }) | (Text(_), Text(_)) | (Own(_), Own(_)) => true,
            _ => false,
        }
    }

    /// Puts the order behind all that wait for a keyboard to wake up.
    pub fn wait_in(self, line: &mut Vec<Order>) {
        line.retain(|older| !self.replaces(older));
        line.push(self);
    }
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
    /// `radio` means that it answers through the dongle.
    Connected { snapshot: Box<Snapshot>, radio: bool },
    /// The charge and the like have changed.
    State(Fidoo),
    /// The keyboard is behind the dongle but does not answer: it sleeps.
    Asleep,
    /// Fresh content after a write.
    Written(Box<Snapshot>),
    BackedUp(PathBuf),
    Trouble(Trouble),
}

pub struct Worker {
    pub orders: Sender<Order>,
    pub events: Receiver<Event>,
}

pub fn start(demo: Option<Example>, store: Store, wake: impl Fn() + Send + 'static) -> Worker {
    let (orders, order_queue) = pipe();
    let (event_sink, events) = pipe();
    let tell = move |e| {
        let sent = event_sink.send(e).is_ok();
        wake();
        sent
    };
    std::thread::spawn(move || match demo {
        Some(Example { model, fidoo }) => {
            let keyboard = DemoKeyboard::new(model);
            let link = Box::new(if fidoo { keyboard.with_fidoo() } else { keyboard });
            serve(&mut Session::new(Via::new(link), Board::new(model), store), &order_queue, &tell, || true);
        }
        None => watch(store, &order_queue, &tell),
    });
    Worker { orders, events }
}

/// Waits for a keyboard, serves it until it is gone, waits again.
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
        let news = last.as_ref() != Some(&found);
        let mut event = None;
        let session = match &found {
            Found::Nothing => {
                event = Some(Event::Nothing);
                None
            }
            Found::Dongle { path } => {
                event = Some(Event::Dongle);
                // The keyboard may wake up at any time, so this door is tried again and again.
                path.as_ref().and_then(|p| finder.open(p).ok()).and_then(|link| Session::by_radio(Via::new(Box::new(link)), &store))
            }
            Found::Cable { model, path, version } if news => match finder.open(path) {
                Ok(link) => {
                    let s = Session::new(Via::new(Box::new(link)), Board::new(*model), store.clone());
                    Some(Session { version: Some(*version), ..s })
                }
                Err(e) => {
                    event = Some(Event::Trouble(Trouble::NoAccess(e.to_string())));
                    None
                }
            },
            Found::Cable { .. } => None,
        };
        if let Some(mut s) = session {
            if !serve(&mut s, orders, tell, || finder.look().is_ok_and(|f| f == found)) {
                return;
            }
            // The same keyboard may be back already, and it needs a new session.
            last = None;
            continue;
        }
        if news && event.is_some_and(|e| !tell(e)) {
            return;
        }
        last = Some(found);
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
    /// The link goes through the dongle, so silence means sleep and not a pulled cable.
    radio: bool,
    /// Only the cable tells it.
    version: Option<u16>,
    fidoo: Option<Fidoo>,
    /// Lights of the keys and of the indicator as the keyboard has them, to send only what changes.
    lights: [Option<Light>; 2],
    /// The same for the drawings, an empty place has no bytes. Nothing is known about a place after a broken transfer.
    pictures: [Option<Vec<u8>>; SLOTS],
}

/// Returns false once the window is closed, true once the keyboard is gone.
fn serve(
    s: &mut Session,
    orders: &Receiver<Order>,
    tell: &dyn Fn(Event) -> bool,
    mut present: impl FnMut() -> bool,
) -> bool {
    let mut held = VecDeque::new();
    // What a sleeping keyboard has not heard.
    let mut missed = vec![];
    let (mut known, mut told, mut asleep) = (false, false, false);
    let mut looks = 0;
    loop {
        if !known {
            // A keyboard that has just been plugged in may need a moment, so a failed read is repeated.
            let event = match s.read() {
                Ok(snapshot) => {
                    known = true;
                    s.keep_original(&snapshot);
                    Some(Event::Connected { snapshot: Box::new(snapshot), radio: s.radio })
                }
                Err(t) => (!std::mem::replace(&mut told, true)).then_some(Event::Trouble(t)),
            };
            if event.is_some_and(|e| !tell(e)) {
                return false;
            }
        }
        let mut order = match held.pop_front() {
            Some(o) => o,
            None => match orders.recv_timeout(LOOK_EVERY) {
                Ok(o) => o,
                Err(RecvTimeoutError::Disconnected) => return false,
                Err(RecvTimeoutError::Timeout) if !present() => return true,
                Err(RecvTimeoutError::Timeout) => {
                    looks += 1;
                    if !known || !asleep && looks % LOOKS_PER_STATE != 0 {
                        continue;
                    }
                    let event = match s.state() {
                        Ok(state) => {
                            held.extend(missed.drain(..));
                            // An answer also says that it is awake again.
                            state.filter(|f| f.1 || std::mem::take(&mut asleep)).map(|f| Event::State(f.0))
                        }
                        Err(Error::Silent) if s.radio => (!std::mem::replace(&mut asleep, true)).then_some(Event::Asleep),
                        Err(_) => None,
                    };
                    if event.is_some_and(|e| !tell(e)) {
                        return false;
                    }
                    continue;
                }
            },
        };
        if held.is_empty() {
            order = newest(order, orders, &mut held);
        }
        let can_wait = !matches!(order, Order::Write { .. } | Order::Backup | Order::Loader);
        let event = match s.obey(&order) {
            Err(Trouble::Link(Error::Silent)) if s.radio && can_wait => {
                order.wait_in(&mut missed);
                (!std::mem::replace(&mut asleep, true)).then_some(Event::Asleep)
            }
            Err(t) => Some(Event::Trouble(t)),
            Ok(event) => event,
        };
        if event.is_some_and(|e| !tell(e)) {
            return false;
        }
    }
}

/// A dragged slider or brush sends many orders of the same kind. Only the last one matters.
fn newest(mut order: Order, orders: &Receiver<Order>, held: &mut VecDeque<Order>) -> Order {
    while let Ok(next) = orders.try_recv() {
        if !next.replaces(&order) {
            held.push_back(next);
            break;
        }
        order = next;
    }
    order
}

type Outcome<T> = std::result::Result<T, Trouble>;

impl Session {
    fn new(via: Via, board: Board, store: Store) -> Session {
        Session { via, board, store, radio: false, version: None, fidoo: None, lights: [None; 2], pictures: Default::default() }
    }

    /// Asks behind the dongle. Only the Fidoo firmware answers there, and only while the keyboard is awake.
    fn by_radio(mut via: Via, store: &Store) -> Option<Session> {
        let model = Board::by_fidoo(via.hello().ok()?.keyboard)?;
        Some(Session { radio: true, ..Session::new(via, Board::new(model), store.clone()) })
    }

    fn obey(&mut self, order: &Order) -> Outcome<Option<Event>> {
        let done = match order {
            Order::Write { keys, macros } => {
                let fresh = self.write(keys, macros.as_deref())?;
                return Ok(Some(Event::Written(Box::new(fresh))));
            }
            Order::Backup => return self.back_up().map(|(_, path)| Some(Event::BackedUp(path))),
            Order::SaveLight(ch) => self.via.save_light(*ch),
            Order::Light { channel, light } => self.set_light(*channel, *light),
            Order::Picture { slot, bytes } => self.set_picture(*slot, bytes),
            Order::Sleep { dark, sleep } => self.via.set_extra(extra::SLEEP, &[*dark, *sleep]),
            Order::Text(glyphs) => self.via.set_text(glyphs),
            Order::Own(colours) => self.via.set_own(*colours),
            Order::Loader => self.via.open_loader(),
        };
        done.map(|()| None).map_err(Trouble::Link)
    }

    /// What the Fidoo firmware says about itself now, and whether that is news.
    fn state(&mut self) -> Result<Option<(Fidoo, bool)>> {
        let Some(mut now) = self.fidoo else { return Ok(None) };
        self.via.state(&mut now)?;
        let news = self.fidoo.replace(now) != Some(now);
        Ok(Some((now, news)))
    }

    fn read(&mut self) -> Outcome<Snapshot> {
        let protocol = self.via.version().map_err(Trouble::Link)?;
        if protocol < OLDEST_PROTOCOL {
            return Err(Trouble::TooOld(protocol));
        }
        self.read_all(protocol).map_err(Trouble::Link)
    }

    fn read_all(&mut self, protocol: u16) -> Result<Snapshot> {
        self.fidoo = match self.via.hello() {
            // Old firmware may keep quiet about things it does not know.
            Err(Error::Silent) if !self.radio => None,
            hello => optional(hello)?,
        };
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
            version: self.version,
            date: now(),
            layers: self.via.read_keymap(layers as usize, self.board.cells())?,
            knobs,
            light: optional(self.light(channel::BACKLIGHT))?,
            lamp: if self.board.lamp.is_some() { optional(self.light(channel::LAMP))? } else { None },
            macros: optional(self.via.read_macros())?.unwrap_or_default(),
            macro_count: optional(self.via.macro_count())?.unwrap_or(0),
            fidoo: self.fidoo,
            pictures: self.all_pictures()?,
        })
    }

    /// The drawings in the keyboard. It takes a while to read one, so only those are read that are not known yet.
    fn all_pictures(&mut self) -> Result<Vec<Vec<u8>>> {
        let Some(fidoo) = self.fidoo else { return Ok(vec![]) };
        let size = Picture::default().bytes(self.board.keys.len()).len();
        let mut all = vec![];
        for (slot, known) in (0..fidoo.slots).zip(&mut self.pictures) {
            let empty = fidoo.drawn >> slot & 1 == 0;
            let now = match known.take().filter(|k| k.is_empty() == empty) {
                Some(k) => k,
                None if empty => vec![],
                None => self.via.picture(slot, size)?,
            };
            all.push(known.insert(now).clone());
        }
        Ok(all)
    }

    fn light(&mut self, ch: u8) -> Result<Light> {
        let [hue, sat] = self.via.light(ch, value::COLOUR)?;
        let light = Light {
            brightness: self.via.light(ch, value::BRIGHTNESS)?[0],
            effect: self.via.light(ch, value::EFFECT)?[0],
            speed: self.via.light(ch, value::SPEED)?[0],
            hue,
            sat,
        };
        self.lights[(ch == channel::LAMP) as usize] = Some(light);
        Ok(light)
    }

    fn set_light(&mut self, ch: u8, l: Light) -> Result<()> {
        // Until all of it has arrived, nothing is known for sure.
        let was = self.lights[(ch == channel::LAMP) as usize].take();
        let mut put = |id, data: [u8; 2], same: fn(&Light, &Light) -> bool| match was {
            Some(w) if same(&w, &l) => Ok(()),
            _ => self.via.set_light(ch, id, data),
        };
        put(value::EFFECT, [l.effect, 0], |a, b| a.effect == b.effect)?;
        put(value::BRIGHTNESS, [l.brightness, 0], |a, b| a.brightness == b.brightness)?;
        put(value::SPEED, [l.speed, 0], |a, b| a.speed == b.speed)?;
        put(value::COLOUR, [l.hue, l.sat], |a, b| (a.hue, a.sat) == (b.hue, b.sat))?;
        self.lights[(ch == channel::LAMP) as usize] = Some(l);
        Ok(())
    }

    /// Sends the parts of the drawing that the keyboard does not have yet.
    fn set_picture(&mut self, slot: u8, bytes: &[u8]) -> Result<()> {
        let Some(known) = self.pictures.get_mut(slot as usize) else { return Ok(()) };
        // Until all of it has arrived, nothing is known for sure.
        let was = known.take().filter(|k| k.len() == bytes.len());
        if bytes.is_empty() {
            self.via.drop_picture(slot)?;
        }
        for (n, part) in bytes.chunks(PICTURE_PART).enumerate() {
            let at = n * PICTURE_PART;
            if was.as_ref().is_none_or(|w| w[at..at + part.len()] != *part) {
                self.via.set_picture(slot, at, part)?;
            }
        }
        *known = Some(bytes.to_vec());
        Ok(())
    }

    /// The very first keymap seen is saved at once, so there is always a way back to it.
    fn keep_original(&self, snapshot: &Snapshot) {
        if self.store.backups(self.board.id).is_empty() {
            // A failure here loses nothing: a write makes its own copy and stops without it.
            let _ = self.store.backup(snapshot);
        }
    }

    fn back_up(&mut self) -> Outcome<(Snapshot, PathBuf)> {
        let before = self.read()?;
        let path = self.store.backup(&before).map_err(|e| Trouble::BackupFailed(e.to_string()))?;
        Ok((before, path))
    }

    /// Backup first, then only the changed keys, then a full read to compare.
    fn write(&mut self, keys: &[(Place, u16)], macros: Option<&[u8]>) -> Outcome<Snapshot> {
        let (mut expected, _) = self.back_up()?;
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
        (Session::new(via, Board::new(model), temporary(name)), demo)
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

    #[test]
    fn a_brush_stroke_sends_only_what_it_changed() {
        let demo = DemoKeyboard::new(Model::Qk61V2).with_fidoo();
        let mut s = Session::new(Via::new(Box::new(demo.clone())), Board::new(Model::Qk61V2), temporary("stroke"));
        assert_eq!(s.read().unwrap().fidoo.map(|f| f.battery), Some(78));
        let mut bytes = vec![7u8; 196];
        s.set_picture(2, &bytes).unwrap();
        // Another program changes the first part, and the stroke touches only the last one.
        demo.memory.lock().unwrap().pictures[2][0] = 99;
        bytes[190] = 1;
        s.set_picture(2, &bytes).unwrap();
        let first = demo.memory.lock().unwrap().pictures[2][..196].to_vec();
        assert_eq!((first[0], first[190]), (99, 1));
        // Another place in the memory gets all of it.
        s.set_picture(3, &bytes).unwrap();
        assert_eq!(demo.memory.lock().unwrap().pictures[3][..196], bytes[..]);
    }

    #[test]
    fn drawings_are_read_once_and_known_from_then_on() {
        let demo = DemoKeyboard::new(Model::Qk61V2).with_fidoo();
        demo.memory.lock().unwrap().pictures[5] = vec![3; 196];
        let mut s = Session::new(Via::new(Box::new(demo.clone())), Board::new(Model::Qk61V2), temporary("pictures"));
        let first = s.read().unwrap();
        assert_eq!((first.pictures.len(), first.picture(5), first.picture(6)), (SLOTS, &[3u8; 196][..], &[][..]));
        s.set_picture(6, &[4; 196]).unwrap();
        s.set_picture(5, &[]).unwrap();
        // The keyboard has lost one, and somebody else has painted another.
        demo.memory.lock().unwrap().pictures[6].clear();
        demo.memory.lock().unwrap().pictures[0] = vec![9; 196];
        let second = s.read().unwrap();
        assert_eq!(second.pictures, demo.memory.lock().unwrap().pictures);
        assert_eq!((second.picture(0).len(), second.picture(5).len(), second.picture(6).len()), (196, 0, 0));
    }

    /// The dongle with a keyboard behind it that falls asleep and wakes up.
    #[derive(Clone)]
    struct Drowsy(DemoKeyboard, std::sync::Arc<std::sync::atomic::AtomicBool>);

    impl crate::via::Transport for Drowsy {
        fn send(&mut self, packet: &[u8; crate::via::PACKET]) -> Result<()> {
            if self.1.load(std::sync::atomic::Ordering::Relaxed) { Ok(()) } else { self.0.send(packet) }
        }

        fn receive(&mut self, timeout: Duration) -> Result<Option<[u8; crate::via::PACKET]>> {
            let reply = self.0.receive(timeout)?;
            if reply.is_none() {
                std::thread::sleep(timeout.min(Duration::from_millis(5)));
            }
            Ok(reply)
        }
    }

    #[test]
    fn a_keyboard_that_wakes_up_gets_everything_it_has_missed() {
        use std::sync::atomic::Ordering::Relaxed;
        let demo = DemoKeyboard::new(Model::Qk61V2).with_fidoo();
        let link = Drowsy(demo.clone(), Default::default());
        let mut s = Session::by_radio(Via::new(Box::new(link.clone())), &temporary("drowsy")).unwrap();
        let (orders, queue) = pipe();
        let (sink, events) = pipe();
        let served = std::thread::spawn(move || serve(&mut s, &queue, &|e| sink.send(e).is_ok(), || true));
        let next = || events.recv_timeout(Duration::from_secs(20)).unwrap();
        assert!(matches!(next(), Event::Connected { radio: true, .. }));

        link.1.store(true, Relaxed);
        let light = Light { effect: 7, brightness: 90, ..Default::default() };
        orders.send(Order::Light { channel: channel::BACKLIGHT, light }).unwrap();
        assert!(matches!(next(), Event::Asleep));
        orders.send(Order::Text(vec![1, 2])).unwrap();
        orders.send(Order::Text(vec![3, 4, 5])).unwrap();
        orders.send(Order::Sleep { dark: 1, sleep: 60 }).unwrap();
        std::thread::sleep(Duration::from_millis(2500));
        link.1.store(false, Relaxed);
        assert!(matches!(next(), Event::State(f) if f.sleep == 10), "it answers again");
        drop(orders);
        assert!(!served.join().unwrap(), "what is left gets done before the end");
        let m = demo.memory.lock().unwrap();
        assert_eq!((m.light[3 * 4 + 1][0], m.light[3 * 4][0], &m.text[..]), (7, 90, &[3, 4, 5][..]));
        assert_eq!(m.fidoo.map(|f| (f.dark, f.sleep)), Some((1, 60)));
    }

    /// Reads the keyboard on the cable twice and saves a copy. Sends no command that changes anything.
    /// `FIDOO_COPY=<folder> cargo test the_real_keyboard -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_real_keyboard_reads_the_same_twice() {
        let mut finder = Finder::new().unwrap();
        let Found::Cable { model, path, version } = finder.look().unwrap() else { panic!("no keyboard on the cable") };
        let via = Via::new(Box::new(finder.open(&path).unwrap()));
        let store = std::env::var_os("FIDOO_COPY").map_or_else(|| temporary("real"), |d| Store::at(d.into()));
        let mut s = Session { version: Some(version), ..Session::new(via, Board::new(model), store) };
        let start = std::time::Instant::now();
        let first = s.read().unwrap();
        println!("{} read in {:?}", s.board.name, start.elapsed());
        println!("firmware {}", crate::firmware::dotted(version));
        println!("protocol {}, {} layers, macros {} x {} bytes", first.protocol, first.layers.len(), first.macro_count, first.macros.len());
        println!("backlight {:?}, strip {:?}", first.light, first.lamp);
        let second = s.read().unwrap();
        assert_eq!((&first.layers, &first.knobs, &first.macros), (&second.layers, &second.knobs, &second.macros));
        println!("copy: {}", s.store.backup(&first).unwrap().display());
    }
}
