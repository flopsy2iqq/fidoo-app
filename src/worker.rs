//! The only thread that talks to the keyboard. The window sends orders and receives events.

use crate::board::{Board, Model};
use crate::demo::DemoKeyboard;
use crate::draft::{Light, Place, Snapshot, Spot};
use crate::drawing::SLOTS;
use crate::engine::{Picture, Rgb};
use crate::firmware::dotted;
use crate::hid::{Door, Finder, Found};
use crate::log;
use crate::stage::Source;
use crate::store::{Borrowed, Store, now};
use crate::via::{Error, Fidoo, PICTURE_PART, Result, Transport, Via, changes, channel, digest, extra, value};
use std::collections::VecDeque;
use std::ffi::CString;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel as pipe};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LOOK_EVERY: Duration = Duration::from_millis(1200);
const OLDEST_PROTOCOL: u16 = 11;
/// How soon to look for the next frame of a light that the app plays itself.
const FRAME: Duration = Duration::from_millis(4);
/// How many looks at most lie between two questions to a keyboard behind the dongle. When it connects it calls only
/// once, and if that gets lost, somebody is sitting there and waits.
const LONGEST_PAUSE: u32 = 4;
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
    /// Writes exactly these keys, after a backup. Whoever `switches` between presets comes by the same keymaps again
    /// and again, and then one copy of each is enough.
    Write { keys: Vec<(Place, u16)>, macros: Option<Vec<u8>>, switches: bool },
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
    /// Which layer lies at the bottom: the one for the Mac or the one for Windows.
    Layer { mac: bool },
    /// The app plays the light of the keys itself from now on. The frames come over the `Screen`, and this light is
    /// what the keyboard gets back in the end.
    Play(Light),
    /// The keyboard plays its own light again.
    Rest,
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
            (Play(_) | Rest, Play(_) | Rest) => true,
            (Sleep { .. }, Sleep { .. }) | (Text(_), Text(_)) | (Own(_), Own(_)) | (Layer { .. }, Layer { .. }) => true,
            _ => false,
        }
    }

    /// Whether somebody waits for the end of it, so that it cannot just get lost or be done later.
    fn wants_answer(&self) -> bool {
        matches!(self, Order::Write { .. } | Order::Backup)
    }

    /// Puts the order behind all that wait for a keyboard to wake up.
    pub fn wait_in(self, line: &mut Vec<Order>) {
        line.retain(|older| !self.replaces(older));
        line.push(self);
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Trouble {
    /// The system does not let the app open the keyboard or its dongle (Linux without a udev rule).
    NoAccess { dongle: bool, why: String },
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

/// The newest frame of a light that the app plays itself. The keyboard skips those that it has no time for.
#[derive(Clone, Default)]
pub struct Screen(Arc<Mutex<Option<Vec<Rgb>>>>);

impl Screen {
    pub fn show(&self, colours: Vec<Rgb>) {
        *self.0.lock().unwrap() = Some(colours);
    }

    fn take(&self) -> Option<Vec<Rgb>> {
        self.0.lock().unwrap().take()
    }
}

pub struct Worker {
    pub orders: Sender<Order>,
    pub events: Receiver<Event>,
    pub screen: Screen,
    /// Makes a long talk through the dongle end soon and in order.
    pub closing: Arc<AtomicBool>,
}

pub fn start(demo: Option<Example>, store: Store, wake: impl Fn() + Send + 'static) -> Worker {
    let (orders, order_queue) = pipe();
    let (event_sink, events) = pipe();
    let tell = move |e| {
        let sent = event_sink.send(e).is_ok();
        wake();
        sent
    };
    let closing = Arc::new(AtomicBool::new(false));
    let end = closing.clone();
    let screen = Screen::default();
    let frames = screen.clone();
    std::thread::spawn(move || match demo {
        Some(Example { model, fidoo }) => {
            let keyboard = DemoKeyboard::new(model);
            let link = Box::new(if fidoo { keyboard.with_fidoo() } else { keyboard });
            let mut s = Session::new(Via::new(link), Board::new(model), store);
            serve(&mut s, &order_queue, &mut VecDeque::new(), &frames, &tell, || true);
        }
        None => match Finder::new() {
            Ok(mut finder) => watch(&mut finder, store, &order_queue, &frames, &tell, &end),
            Err(e) => drop(tell(Event::Trouble(Trouble::Link(e)))),
        },
    });
    Worker { orders, events, screen, closing }
}

/// Where the keyboards are found: the system, or a test that plays it.
trait Bus {
    fn look(&mut self) -> Result<Found>;
    fn open(&self, path: &CString) -> Result<Box<dyn Transport>>;
    fn enter(&self, door: &Door, closing: &Arc<AtomicBool>) -> Result<Box<dyn Transport>>;

    /// The time between two looks.
    fn every(&self) -> Duration {
        LOOK_EVERY
    }
}

impl Bus for Finder {
    fn look(&mut self) -> Result<Found> {
        Finder::look(self)
    }

    fn open(&self, path: &CString) -> Result<Box<dyn Transport>> {
        Ok(Box::new(Finder::open(self, path)?))
    }

    fn enter(&self, door: &Door, closing: &Arc<AtomicBool>) -> Result<Box<dyn Transport>> {
        Ok(Box::new(Finder::enter(self, door, closing)?))
    }
}

/// How often a keyboard behind the dongle is asked before it has called. The lamps of one without the Fidoo firmware
/// flicker at every question, so the app soon leaves it alone, unless it knows that this keyboard can answer.
fn patience(store: &Store) -> u32 {
    let answers = |m| store.last_seen(Board::new(m).id).and_then(|s| s.fidoo).is_some_and(|f| f.answers_by_radio());
    if Board::all().into_iter().any(answers) { u32::MAX } else { 3 }
}

/// Linux opens a new device to the user a moment after it has appeared, so the first refusal does not count.
fn refuse(times: &mut u32, dongle: bool, e: Error) -> Option<Event> {
    *times += 1;
    (*times == 2).then(|| Event::Trouble(Trouble::NoAccess { dongle, why: e.to_string() }))
}

/// Waits for a keyboard, serves it until it is gone, waits again.
fn watch(
    bus: &mut dyn Bus,
    store: Store,
    orders: &Receiver<Order>,
    frames: &Screen,
    tell: &dyn Fn(Event) -> bool,
    closing: &Arc<AtomicBool>,
) {
    let mut last = None;
    // The way through the dongle, how many looks to wait there before the next question, and how many are left.
    let mut line: Option<Box<dyn Transport>> = None;
    let (mut wait, mut pause, mut left) = (0u32, 1, 0);
    // How many times in a row the system has refused to open what is there.
    let mut refused = 0;
    // How many times in a row it was open but could not be read, and whether the window knows.
    let (mut unread, mut told) = (0, false);
    // Orders that nobody has got to yet.
    let mut held = VecDeque::new();
    loop {
        let found = bus.look().unwrap_or(Found::Nothing);
        let news = last.as_ref() != Some(&found);
        if news {
            (line, wait, pause, left) = (None, 0, 1, patience(&store));
            (refused, unread, told) = (0, 0, false);
            log::note(format_args!("plugged in: {found}"));
        }
        let mut event = match &found {
            Found::Nothing if news => Some(Event::Nothing),
            Found::Dongle { .. } if news => Some(Event::Dongle),
            _ => None,
        };
        let session = match &found {
            Found::Nothing => None,
            Found::Dongle { door } => {
                // A keyboard with the Fidoo firmware calls when it wakes up. Without a call the questions become rare.
                let called = line.as_mut().is_some_and(|l| l.calls());
                if let (None, Some(door)) = (&line, door) {
                    match bus.enter(door, closing) {
                        Ok(l) => {
                            line = Some(l);
                            // The way in has just been opened, so the questions begin anew.
                            if std::mem::take(&mut refused) > 0 {
                                (wait, pause, left) = (0, 1, patience(&store));
                                event = Some(Event::Dongle);
                            }
                        }
                        Err(e) => event = refuse(&mut refused, true, e).or(event),
                    }
                }
                if line.is_some() && (called || wait == 0 && left > 0) {
                    (wait, pause, left) = (pause, (pause * 2).min(LONGEST_PAUSE), left.saturating_sub(1));
                    let session = line.take().and_then(|l| Session::by_radio(Via::new(l), &store));
                    // Somebody has to listen all the time, because the keyboard calls only once.
                    if session.is_none() && let Some(door) = door {
                        line = bus.enter(door, closing).ok();
                    }
                    session
                } else {
                    wait = wait.saturating_sub(1);
                    None
                }
            }
            Found::Cable { model, path, version } => match bus.open(path) {
                Ok(link) => {
                    refused = 0;
                    let s = Session::new(Via::new(link), Board::new(*model), store.clone());
                    Some(Session { version: Some(*version), ..s })
                }
                Err(e) => {
                    event = refuse(&mut refused, false, e);
                    None
                }
            },
        };
        if let Some(mut s) = session {
            match serve(&mut s, orders, &mut held, frames, tell, || bus.look().is_ok_and(|f| f == found)) {
                End::Window => return,
                End::Keyboard => {
                    log::note("the way to the keyboard has ended");
                    // The same keyboard may be back already, and it needs a new session.
                    last = None;
                    continue;
                }
                End::Unread(t) => {
                    log::note(format_args!("it cannot be read: {t:?}"));
                    unread += 1;
                    // A keyboard that has just been plugged in may need a moment.
                    if !told && (unread > 1 || matches!(t, Trouble::TooOld(_))) {
                        told = true;
                        if !tell(if s.radio { Event::Dongle } else { Event::Nothing }) {
                            return;
                        }
                        event = Some(Event::Trouble(t));
                    }
                }
            }
        }
        if let Some(Event::Trouble(t @ Trouble::NoAccess { .. })) = &event {
            log::note(format_args!("the system refuses: {t:?}"));
        }
        if event.is_some_and(|e| !tell(e)) {
            return;
        }
        last = Some(found);
        let next = match orders.recv_timeout(bus.every()) {
            Ok(o) => Some(o),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // Orders without a keyboard have nowhere to go.
        for order in held.drain(..).chain(next) {
            if order.wants_answer() && !tell(Event::Trouble(Trouble::Link(Error::Silent))) {
                return;
            }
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
    /// `fidoo` has just been asked for.
    fresh: bool,
    /// Behind the dongle: what the keyboard holds as far as the app knows.
    copy: Option<Snapshot>,
    /// Lights of the keys and of the indicator as the keyboard has them, to send only what changes.
    lights: [Option<Light>; 2],
    /// The same for the drawings, an empty place has no bytes. Nothing is known about a place after a broken transfer.
    pictures: [Option<Vec<u8>>; SLOTS],
    /// Whether the firmware takes the brightness of the keys on another scale than it tells it. The first change
    /// shows it.
    bare: Option<bool>,
    /// The app plays the light of the keys itself. The frames lie in the keyboard like a drawing, but only until the
    /// power goes: nothing may tell it to save before all is back in its place.
    live: Option<Borrowed>,
    /// Channels of light to save after that.
    due: Vec<u8>,
}

/// Why nobody serves the keyboard any more.
enum End {
    /// The window is closed.
    Window,
    /// The keyboard is gone or asleep, or the way to it is broken and has to be opened anew.
    Keyboard,
    /// It is there, but what it holds could not be read.
    Unread(Trouble),
}

/// Whether the way to the keyboard itself is broken. That never gets better, not even if the keyboard is there again.
fn is_broken<T>(r: &Result<T>) -> bool {
    matches!(r, Err(Error::Io(_)))
}

/// Orders that are left over at the end stay in `held`.
fn serve(
    s: &mut Session,
    orders: &Receiver<Order>,
    held: &mut VecDeque<Order>,
    frames: &Screen,
    tell: &dyn Fn(Event) -> bool,
    mut present: impl FnMut() -> bool,
) -> End {
    let snapshot = match s.read() {
        Ok(snapshot) => snapshot,
        // It has fallen asleep, and it is up to the caller when to ask again.
        Err(Trouble::Link(Error::Silent)) if s.radio => return End::Keyboard,
        Err(t) => return End::Unread(t),
    };
    s.keep_original(&snapshot);
    log::note(format_args!(
        "read {} {}, firmware {:?}, Fidoo {:?}",
        s.board.name,
        if s.radio { "through the dongle" } else { "on the cable" },
        snapshot.version.map(dotted),
        snapshot.fidoo.map(|f| f.made()),
    ));
    if !tell(Event::Connected { snapshot: Box::new(snapshot), radio: s.radio }) {
        return End::Window;
    }
    // What a sleeping keyboard has not heard.
    let mut missed = vec![];
    let mut asleep = false;
    let mut looks = 0;
    let mut asked = Instant::now();
    loop {
        let mut order = match held.pop_front() {
            Some(o) => o,
            None => match orders.try_recv().or_else(|_| {
                s.via.rest();
                orders.recv_timeout(if s.live.is_some() { FRAME } else { LOOK_EVERY })
            }) {
                Ok(o) => o,
                Err(RecvTimeoutError::Disconnected) => {
                    // The note on the disk helps the next time if this fails.
                    let _ = s.rest();
                    return End::Window;
                }
                Err(RecvTimeoutError::Timeout) if s.live.is_some() => {
                    let shown = frames.take().map_or(Ok(()), |colours| s.frame(&colours));
                    // To look for the keyboard takes longer than a frame, so a question takes the place of it.
                    let state = if asked.elapsed() < LOOK_EVERY {
                        Ok(None)
                    } else {
                        asked = Instant::now();
                        s.state()
                    };
                    if is_broken(&shown) || is_broken(&state) || (shown.is_err() || state.is_err()) && !present() {
                        return End::Keyboard;
                    }
                    if let Ok(Some((f, true))) = state
                        && !tell(Event::State(f))
                    {
                        return End::Window;
                    }
                    continue;
                }
                // A keyboard that was away for a moment looks the same, but the way to it is another one.
                Err(RecvTimeoutError::Timeout) if !present() || !s.via.is_whole() => return End::Keyboard,
                Err(RecvTimeoutError::Timeout) => {
                    looks += 1;
                    if looks % LOOKS_PER_STATE != 0 && !(asleep && s.via.calls()) {
                        continue;
                    }
                    let event = match s.state() {
                        Ok(state) => {
                            held.extend(missed.drain(..));
                            // An answer also says that it is awake again.
                            state.filter(|f| f.1 || std::mem::take(&mut asleep)).map(|f| Event::State(f.0))
                        }
                        Err(Error::Io(_)) => return End::Keyboard,
                        Err(Error::Silent) if s.radio => (!std::mem::replace(&mut asleep, true)).then_some(Event::Asleep),
                        Err(_) => None,
                    };
                    if event.is_some_and(|e| !tell(e)) {
                        return End::Window;
                    }
                    continue;
                }
            },
        };
        if held.is_empty() {
            order = newest(order, orders, held);
        }
        let can_wait = !order.wants_answer() && !matches!(order, Order::Loader);
        let event = match s.obey(&order) {
            Err(Trouble::Link(Error::Silent)) if s.radio && can_wait => {
                order.wait_in(&mut missed);
                (!std::mem::replace(&mut asleep, true)).then_some(Event::Asleep)
            }
            Err(t) => {
                log::note(format_args!("an order has failed: {t:?}"));
                let broken = matches!(t, Trouble::Link(Error::Io(_)));
                if !tell(Event::Trouble(t)) {
                    return End::Window;
                }
                if broken {
                    return End::Keyboard;
                }
                None
            }
            Ok(event) => event,
        };
        if event.is_some_and(|e| !tell(e)) {
            return End::Window;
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
        Session {
            via,
            board,
            store,
            radio: false,
            version: None,
            fidoo: None,
            fresh: false,
            copy: None,
            lights: [None; 2],
            pictures: Default::default(),
            bare: None,
            live: None,
            due: vec![],
        }
    }

    /// Asks behind the dongle. Only the Fidoo firmware answers there, and only while the keyboard is awake.
    fn by_radio(mut via: Via, store: &Store) -> Option<Session> {
        let fidoo = via.hello().ok()?;
        let model = Board::by_fidoo(fidoo.keyboard)?;
        Some(Session { radio: true, fidoo: Some(fidoo), fresh: true, ..Session::new(via, Board::new(model), store.clone()) })
    }

    fn obey(&mut self, order: &Order) -> Outcome<Option<Event>> {
        let done = match order {
            Order::Write { keys, macros, switches } => {
                let fresh = self.write(keys, macros.as_deref(), *switches)?;
                return Ok(Some(Event::Written(Box::new(fresh))));
            }
            Order::Backup => {
                let now = self.read()?;
                return self.keep(&now).map(|path| Some(Event::BackedUp(path)));
            }
            Order::SaveLight(ch) if self.live.is_some() => {
                self.due.retain(|c| c != ch);
                self.due.push(*ch);
                Ok(())
            }
            Order::SaveLight(ch) => self.via.save_light(*ch),
            Order::Light { channel, light } => match &mut self.live {
                // The next frame brings the brightness along.
                Some(l) if *channel == channel::BACKLIGHT => {
                    l.light = *light;
                    self.note();
                    Ok(())
                }
                _ => self.set_light(*channel, *light),
            },
            Order::Picture { slot, bytes } => match &mut self.live {
                Some(l) if l.slot == *slot => {
                    l.before.clone_from(bytes);
                    self.note();
                    Ok(())
                }
                _ => self.set_picture(*slot, bytes),
            },
            Order::Play(light) => self.play(*light),
            Order::Rest => self.rest(),
            Order::Sleep { dark, sleep } => self.via.set_extra(extra::SLEEP, &[*dark, *sleep]),
            Order::Text(glyphs) => self.via.set_text(glyphs),
            Order::Own(colours) => self.via.set_own(*colours),
            // The first builds of the firmware do not know this one.
            Order::Layer { mac } => optional(self.via.set_extra(extra::LAYER, &[*mac as u8])).map(drop),
            // The keyboard saves everything before it restarts.
            Order::Loader => self.rest().and_then(|()| self.via.open_loader()),
        };
        done.map(|()| None).map_err(Trouble::Link)
    }

    /// What the Fidoo firmware says about itself now, and whether that is news.
    fn state(&mut self) -> Result<Option<(Fidoo, bool)>> {
        let Some(mut now) = self.fidoo else { return Ok(None) };
        self.via.state(&mut now)?;
        self.hide(&mut now);
        let news = self.fidoo.replace(now) != Some(now);
        Ok(Some((now, news)))
    }

    /// Finds a place for the frames. The first of them changes the light.
    fn play(&mut self, light: Light) -> Result<()> {
        if let Some(l) = &mut self.live {
            l.light = light;
            self.note();
            return Ok(());
        }
        let Some(places) = self.fidoo.map(|f| f.slots.min(SLOTS as u8)).filter(|n| *n > 0 && !self.radio) else { return Ok(()) };
        let is_free = |n: &u8| self.pictures[*n as usize].as_ref().is_some_and(Vec::is_empty);
        let slot = (0..places).rev().find(is_free).unwrap_or(places - 1);
        let before = match &self.pictures[slot as usize] {
            Some(p) => p.clone(),
            None => self.via.picture(slot, self.picture_size())?,
        };
        self.live = Some(Borrowed { slot, before, light });
        self.note();
        Ok(())
    }

    fn picture_size(&self) -> usize {
        Picture::default().bytes(self.board.keys.len()).len()
    }

    /// Writes down what has to go back into its place.
    fn note(&self) {
        if let Some(l) = &self.live {
            // Without the note the frames still betray themselves, only the light from before is not known then.
            let _ = self.store.borrow(self.board.id, l);
        }
    }

    fn frame(&mut self, colours: &[Rgb]) -> Result<()> {
        let Some(l) = self.live.as_ref().filter(|_| colours.len() == self.board.keys.len()) else { return Ok(()) };
        let (slot, light) = (l.slot, Light { effect: Source::Drawing(l.slot).number(), ..l.light });
        self.set_picture(slot, &Picture::live(colours))?;
        self.set_light(channel::BACKLIGHT, light)
    }

    fn rest(&mut self) -> Result<()> {
        let Some(Borrowed { slot, before, light }) = self.live.clone() else { return Ok(()) };
        self.set_light(channel::BACKLIGHT, light)?;
        self.set_picture(slot, &before)?;
        self.live = None;
        self.store.give_back(self.board.id);
        // The keyboard's own keys for the light make it save too, and then it has kept a frame.
        self.due.push(channel::FIDOO);
        std::mem::take(&mut self.due).into_iter().try_for_each(|ch| self.via.save_light(ch))
    }

    /// Puts back what was left behind when the app or the cable was gone in the middle.
    fn tidy(&mut self) -> Result<()> {
        let note = self.store.borrowed(self.board.id);
        // Every question through the dongle takes a while.
        if self.radio && note.is_none() {
            return Ok(());
        }
        let fidoo = match self.fidoo {
            Some(f) => f,
            None => match self.via.hello() {
                Ok(f) => f,
                Err(Error::Unsupported) => {
                    self.store.give_back(self.board.id);
                    return Ok(());
                }
                Err(e) => return Err(e),
            },
        };
        let radio = self.radio;
        for slot in (0..fidoo.slots.min(SLOTS as u8)).filter(|n| fidoo.drawn >> n & 1 == 1) {
            let note = note.as_ref().filter(|n| n.slot == slot);
            if radio && note.is_none() || !Picture::is_live(&self.via.picture(slot, Picture::HEAD)?) {
                continue;
            }
            let now = self.light(channel::BACKLIGHT)?;
            if now.effect == Source::Drawing(slot).number() {
                self.set_light(channel::BACKLIGHT, note.map_or(Light { effect: Source::Factory(1).number(), ..now }, |n| n.light))?;
            }
            self.set_picture(slot, note.map_or(&[], |n| &n.before))?;
            self.via.save_light(channel::FIDOO)?;
            self.fresh = false;
        }
        self.store.give_back(self.board.id);
        Ok(())
    }

    /// Nobody outside has to know which place the frames have borrowed.
    fn hide(&self, f: &mut Fidoo) {
        if let Some(l) = &self.live {
            f.drawn = f.drawn & !(1 << l.slot) | (!l.before.is_empty() as u8) << l.slot;
        }
    }

    fn read(&mut self) -> Outcome<Snapshot> {
        if self.live.is_none() {
            match self.tidy() {
                // Old firmware may keep quiet about things it does not know.
                Err(Error::Silent) if !self.radio => {}
                done => done.map_err(Trouble::Link)?,
            }
        }
        let mut s = self.look()?;
        if let Some(l) = &self.live {
            s.light = Some(l.light);
            if let Some(p) = s.pictures.get_mut(l.slot as usize) {
                p.clone_from(&l.before);
            }
            if let Some(f) = &mut s.fidoo {
                self.hide(f);
            }
        }
        Ok(s)
    }

    fn look(&mut self) -> Outcome<Snapshot> {
        if self.radio
            && let Some(s) = self.recall().map_err(Trouble::Link)?
        {
            self.copy = Some(s.clone());
            return Ok(s);
        }
        let protocol = self.via.version().map_err(Trouble::Link)?;
        if protocol < OLDEST_PROTOCOL {
            return Err(Trouble::TooOld(protocol));
        }
        let s = self.read_all(protocol).map_err(Trouble::Link)?;
        self.copy = self.radio.then(|| s.clone());
        Ok(s)
    }

    /// Reading all of it through the dongle takes half a minute. So the keyboard tells the digests of what it holds,
    /// and what has not changed since the last time comes from the copy.
    fn recall(&mut self) -> Result<Option<Snapshot>> {
        let last = self.copy.clone().or_else(|| self.store.last_seen(self.board.id)).filter(|s| s.fits(&self.board) && s.knobs.is_empty());
        let (Some(mut s), Some(mut fidoo)) = (last, self.fidoo.filter(Fidoo::answers_by_radio)) else { return Ok(None) };
        if !std::mem::take(&mut self.fresh) {
            self.via.state(&mut fidoo)?;
            self.fidoo = Some(fidoo);
        }
        let held = self.via.digest()?;
        if digest(s.layers.iter().flatten().flat_map(|c| c.to_be_bytes())) != held.keys {
            s.layers = self.via.read_keymap(s.layers.len(), self.board.cells())?;
        }
        if digest(s.macros.iter().copied()) != held.macros {
            s.macros = self.via.read_macros()?;
        }
        self.pictures = Default::default();
        if digest(s.pictures.concat()) == held.pictures {
            self.pictures.iter_mut().zip(&s.pictures).for_each(|(known, p)| *known = Some(p.clone()));
        }
        s.pictures = self.all_pictures()?;
        self.lights = held.lights.map(|[brightness, effect, speed, hue, sat]| Some(Light { brightness, effect, speed, hue, sat }));
        [s.light, s.lamp] = self.lights;
        (s.date, s.version, s.fidoo) = (now(), None, Some(fidoo));
        Ok(Some(s))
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
        let size = self.picture_size();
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
        // Until all of it has arrived, nothing is known for sure. The factory's lights and those of Fidoo do not share
        // their speed, so after a change from one to the other the old one says nothing.
        let kind = |l: Light| Source::of(l.effect).is_factory();
        let was = self.lights[(ch == channel::LAMP) as usize].take().filter(|w| kind(*w) == kind(l));
        let new = |same: fn(&Light, &Light) -> bool| was.is_none_or(|w| !same(&w, &l));
        if new(|a, b| a.effect == b.effect) {
            self.via.set_light(ch, value::EFFECT, [l.effect, 0])?;
        }
        if new(|a, b| a.brightness == b.brightness) {
            self.set_brightness(ch, l.brightness)?;
        }
        if new(|a, b| a.speed == b.speed) {
            self.via.set_light(ch, value::SPEED, [l.speed, 0])?;
        }
        if new(|a, b| (a.hue, a.sat) == (b.hue, b.sat)) {
            self.via.set_light(ch, value::COLOUR, [l.hue, l.sat])?;
        }
        self.lights[(ch == channel::LAMP) as usize] = Some(l);
        Ok(())
    }

    /// Every firmware tells the brightness of the keys on a scale up to 255 and keeps it on one up to 200. Most take
    /// it on the first scale too, but 0.0.6 of the QK61 V2 takes it on the second.
    fn set_brightness(&mut self, ch: u8, wanted: u8) -> Result<()> {
        let mut put = |v: u8| self.via.set_light(ch, value::BRIGHTNESS, [v, 0]);
        let kept = (wanted as u16 * 200).div_ceil(255) as u8;
        if ch != channel::BACKLIGHT || self.bare == Some(false) {
            return put(wanted);
        }
        if self.bare == Some(true) {
            return put(kept);
        }
        put(wanted)?;
        if (8..=250).contains(&wanted) {
            let bare = self.via.light(ch, value::BRIGHTNESS)?[0] > wanted + 1;
            self.bare = Some(bare);
            if bare {
                self.via.set_light(ch, value::BRIGHTNESS, [kept, 0])?;
            }
        }
        Ok(())
    }

    /// Sends the parts of the drawing that the keyboard does not have yet.
    fn set_picture(&mut self, slot: u8, bytes: &[u8]) -> Result<()> {
        let Some(known) = self.pictures.get_mut(slot as usize) else { return Ok(()) };
        // Until all of it has arrived, nothing is known for sure.
        let was = known.take();
        if bytes.is_empty() {
            self.via.drop_picture(slot)?;
        }
        for (at, part) in changes(bytes, was.as_deref(), PICTURE_PART) {
            self.via.set_picture(slot, at, part)?;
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

    fn keep(&self, now: &Snapshot) -> Outcome<PathBuf> {
        self.store.backup(now).map_err(|e| Trouble::BackupFailed(e.to_string()))
    }

    /// Backup first, then only the changed keys, then a full read to compare. `switches` as in the order.
    fn write(&mut self, keys: &[(Place, u16)], macros: Option<&[u8]>, switches: bool) -> Outcome<Snapshot> {
        let mut expected = self.read()?;
        if !(switches && self.store.has_backup(&expected)) {
            self.keep(&expected)?;
        }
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
        if let Some(m) = macros.filter(|m| m.len() == expected.macros.len() && **m != expected.macros) {
            self.via.write_macros(m, Some(&expected.macros)).map_err(Trouble::Link)?;
            expected.macros = m.to_vec();
        }
        self.copy = self.radio.then(|| expected.clone());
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
    use crate::hid::Radio;
    use crate::lamps::Lamps;
    use crate::lamps::tests::Air;
    use crate::store::temporary;
    use std::sync::atomic::Ordering::Relaxed;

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
        let fresh = s.write(&keys, None, false).unwrap();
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
        let r = s.write(&[(Place { layer: 0, spot: Spot::Cell(0) }, 4)], None, false);
        assert!(matches!(r, Err(Trouble::BackupFailed(_))));
        assert_eq!(demo.memory.lock().unwrap().writes, 0);
    }

    #[test]
    fn old_firmware_is_left_alone() {
        let (mut s, demo) = session(Model::Qk61V1, "old");
        demo.memory.lock().unwrap().version = 9;
        assert_eq!(s.read(), Err(Trouble::TooOld(9)));
        assert!(s.write(&[(Place { layer: 0, spot: Spot::Cell(0) }, 4)], None, false).is_err());
        assert_eq!(demo.memory.lock().unwrap().writes, 0);
    }

    #[test]
    fn places_outside_the_keyboard_are_ignored() {
        let (mut s, demo) = session(Model::Qk61V1, "outside");
        s.write(&[(Place { layer: 9, spot: Spot::Cell(0) }, 4)], None, false).unwrap();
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

    /// How many frames a real keyboard on the cable could show in a second. It only asks, and an answer takes
    /// as long as the news of a change does.
    #[test]
    #[ignore]
    fn how_fast_the_real_keyboard_answers() {
        let mut finder = Finder::new().unwrap();
        let Found::Cable { model, path, .. } = finder.look().unwrap() else { panic!("no keyboard on the cable") };
        let mut via = Via::new(Box::new(finder.open(&path).unwrap()));
        let mut f = via.hello().unwrap();
        let mut times: Vec<f32> = (0..400)
            .map(|_| {
                let start = Instant::now();
                via.state(&mut f).unwrap();
                start.elapsed().as_secs_f32() * 1000.0
            })
            .collect();
        times.sort_by(f32::total_cmp);
        let whole = Picture::default().bytes(Board::new(model).keys.len()).len().div_ceil(PICTURE_PART) as f32;
        let mean = times.iter().sum::<f32>() / times.len() as f32;
        println!("{:.2} ms, half {:.2}, the slowest {:.2}, {:.0} whole frames in a second", mean, times[200], times[399], 1000.0 / mean / whole);
    }

    const SNAKE: Light = Light { effect: 137, brightness: 200, speed: 112, hue: 88, sat: 245 };

    /// A keyboard with the Fidoo firmware that shows the snake, and a session on the cable that has read it.
    fn playing(name: &str) -> (Session, DemoKeyboard) {
        let demo = DemoKeyboard::new(Model::Qk61V2).with_fidoo();
        let mut s = Session::new(Via::new(Box::new(demo.clone())), Board::new(Model::Qk61V2), temporary(name));
        s.read().unwrap();
        s.obey(&Order::Light { channel: channel::BACKLIGHT, light: SNAKE }).unwrap();
        (s, demo)
    }

    fn effect(demo: &DemoKeyboard) -> u8 {
        demo.memory.lock().unwrap().light[3 * 4 + 1][0]
    }

    #[test]
    fn a_light_of_the_app_leaves_nothing_behind() {
        let (mut s, demo) = playing("live");
        let before = s.read().unwrap();
        s.obey(&Order::Play(SNAKE)).unwrap();
        assert_eq!(effect(&demo), 137, "it changes with the first frame");
        s.frame(&[[1, 2, 3]; 61]).unwrap();
        s.frame(&[[9; 3]; 61]).unwrap();
        assert_eq!(effect(&demo), 207, "the last free place");
        assert_eq!(demo.memory.lock().unwrap().pictures[7], Picture::live(&[[9; 3]; 61]));

        // Nobody else gets to see it, and nothing is saved.
        assert_eq!(s.read().unwrap(), Snapshot { date: s.read().unwrap().date, ..before.clone() });
        assert!(s.state().unwrap().is_none_or(|(f, _)| f.drawn == 0));
        s.write(&[(Place { layer: 1, spot: Spot::Cell(20) }, 0x1234)], None, false).unwrap();
        s.obey(&Order::SaveLight(channel::LAMP)).unwrap();
        assert_eq!(demo.memory.lock().unwrap().saves, 0);

        // The brightness changes on the way, and a drawing of the user goes to the very place that is borrowed.
        let light = Light { brightness: 90, ..SNAKE };
        s.obey(&Order::Light { channel: channel::BACKLIGHT, light }).unwrap();
        s.obey(&Order::Picture { slot: 7, bytes: vec![5; 196] }).unwrap();
        s.frame(&[[8; 3]; 61]).unwrap();
        assert_eq!((effect(&demo), demo.memory.lock().unwrap().light[3 * 4][0]), (207, 90));

        s.obey(&Order::Rest).unwrap();
        let now = s.read().unwrap();
        assert_eq!((now.light, effect(&demo)), (Some(light), 137));
        assert_eq!(demo.memory.lock().unwrap().pictures[7], [5; 196]);
        assert_eq!(demo.memory.lock().unwrap().saves, 2, "the indicator, and what the keyboard may have saved itself");
        assert!(s.store.borrowed("qk61-v2").is_none());
        s.frame(&[[7; 3]; 61]).unwrap();
        assert_eq!(effect(&demo), 137, "a late frame changes nothing");
    }

    #[test]
    fn a_full_keyboard_gets_its_drawing_back() {
        let (mut s, demo) = playing("live-full");
        let all: Vec<Vec<u8>> = (1..=8).map(|n| vec![n; 196]).collect();
        demo.memory.lock().unwrap().pictures.clone_from(&all);
        s.pictures = Default::default();
        s.obey(&Order::Play(SNAKE)).unwrap();
        s.frame(&[[9; 3]; 61]).unwrap();
        assert_ne!(demo.memory.lock().unwrap().pictures, all);
        assert_eq!(s.read().unwrap().pictures, all);
        s.obey(&Order::Rest).unwrap();
        assert_eq!(demo.memory.lock().unwrap().pictures, all);
    }

    /// The app has crashed or the cable was pulled while it played.
    #[test]
    fn what_was_left_behind_is_cleaned_up_the_next_time() {
        let (mut s, demo) = playing("live-crash");
        demo.memory.lock().unwrap().pictures[2] = vec![3; 196];
        s.obey(&Order::Play(SNAKE)).unwrap();
        s.frame(&[[9; 3]; 61]).unwrap();
        let again = |store: Store| Session::new(Via::new(Box::new(demo.clone())), Board::new(Model::Qk61V2), store);
        let mut next = again(s.store.clone());
        let seen = next.read().unwrap();
        assert_eq!((seen.light, effect(&demo)), (Some(SNAKE), 137));
        assert_eq!((seen.picture(7).len(), seen.picture(2).len()), (0, 196));
        assert!(next.store.borrowed("qk61-v2").is_none());

        // On another computer nobody knows what light there was.
        s.obey(&Order::Play(SNAKE)).unwrap();
        s.pictures = Default::default();
        s.lights = [None; 2];
        s.frame(&[[9; 3]; 61]).unwrap();
        let seen = again(temporary("live-elsewhere")).read().unwrap();
        assert_eq!((seen.light.map(|l| l.effect), seen.picture(7).len(), seen.picture(2).len()), (Some(1), 0, 196));
    }

    #[test]
    fn an_old_note_does_not_cost_a_drawing() {
        let (mut s, demo) = playing("live-note");
        s.store.borrow("qk61-v2", &Borrowed { slot: 7, before: vec![], light: SNAKE }).unwrap();
        // Meanwhile the user has painted something there with another computer.
        demo.memory.lock().unwrap().pictures[7] = vec![3; 196];
        s.pictures = Default::default();
        assert_eq!(s.read().unwrap().picture(7), [3; 196]);
        assert!(s.store.borrowed("qk61-v2").is_none());
    }

    #[test]
    fn frames_reach_the_keyboard_until_the_window_closes() {
        let (mut s, demo) = playing("live-serve");
        let (orders, queue) = pipe();
        let (sink, _events) = pipe();
        let screen = Screen::default();
        let frames = screen.clone();
        let served = std::thread::spawn(move || serve(&mut s, &queue, &mut VecDeque::new(), &frames, &|e| sink.send(e).is_ok(), || true));
        orders.send(Order::Play(SNAKE)).unwrap();
        for n in 1..=20 {
            screen.show(vec![[n; 3]; 61]);
            std::thread::sleep(Duration::from_millis(20));
        }
        let limit = Instant::now() + Duration::from_secs(10);
        while demo.memory.lock().unwrap().pictures[7] != Picture::live(&[[20; 3]; 61]) {
            assert!(Instant::now() < limit);
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(orders);
        assert!(matches!(served.join().unwrap(), End::Window));
        assert_eq!((effect(&demo), demo.memory.lock().unwrap().pictures[7].len()), (137, 0));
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
        let demo = DemoKeyboard::new(Model::Qk61V2).with_fidoo();
        let link = Drowsy(demo.clone(), Default::default());
        let mut s = Session::by_radio(Via::new(Box::new(link.clone())), &temporary("drowsy")).unwrap();
        let (orders, queue) = pipe();
        let (sink, events) = pipe();
        let served = std::thread::spawn(move || serve(&mut s, &queue, &mut VecDeque::new(), &Screen::default(), &|e| sink.send(e).is_ok(), || true));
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
        // On a busy computer the last orders may not even have been tried before that, and they go through at once.
        assert!(matches!(next(), Event::State(_)), "it answers again");
        drop(orders);
        assert!(matches!(served.join().unwrap(), End::Window), "what is left gets done before the end");
        let m = demo.memory.lock().unwrap();
        assert_eq!((m.light[3 * 4 + 1][0], m.light[3 * 4][0], &m.text[..]), (7, 90, &[3, 4, 5][..]));
        assert_eq!(m.fidoo.map(|f| (f.dark, f.sleep)), Some((1, 60)));
    }

    /// The way through the lamps, where every byte costs time: what is known already is not read again.
    #[test]
    fn through_the_dongle_only_the_news_is_read() {
        let demo = DemoKeyboard::new(Model::Qk61V2).with_fidoo();
        demo.memory.lock().unwrap().pictures[5] = vec![3; 196];
        let store = temporary("radio");
        let mut cable = Session::new(Via::new(Box::new(demo.clone())), Board::new(Model::Qk61V2), store.clone());
        let known = cable.read().unwrap();
        let air = Air::new(demo.clone());
        let enter = || Session::by_radio(Via::new(Box::new(Lamps::new(air.clone(), Default::default()))), &store).unwrap();
        let steps = |s: &mut Session, what: &dyn Fn(&mut Session)| {
            let before = air.far().shown.len();
            what(s);
            air.far().shown.len() - before
        };
        let same = |a: &Snapshot, b: &Snapshot| {
            assert_eq!((&a.layers, &a.macros, &a.pictures), (&b.layers, &b.macros, &b.pictures));
            assert_eq!((a.light, a.lamp, a.fidoo), (b.light, b.lamp, b.fidoo));
        };

        // Nobody has seen this keyboard before.
        let mut s = enter();
        let long = steps(&mut s, &|s| same(&s.read().unwrap(), &known));
        drop(s);
        store.remember(&known).unwrap();
        let mut s = enter();
        let short = steps(&mut s, &|s| same(&s.read().unwrap(), &known));
        assert!(long > 1000 && short < 30, "{long} and {short} changes of the lamps");

        // One key and one macro.
        let key = Place { layer: 1, spot: Spot::Cell(20) };
        let mut macros = known.macros.clone();
        macros[70] = b'x';
        let write = steps(&mut s, &|s| {
            let fresh = s.write(&[(key, 0x1234)], Some(&macros), true).unwrap();
            assert_eq!((fresh.get(key), &fresh.macros), (Some(0x1234), &macros));
        });
        assert!(write < 220, "{write} changes of the lamps");
        assert_eq!(store.backups("qk61-v2").len(), 1);
        assert_eq!(demo.memory.lock().unwrap().layers[1][20], 0x1234);

        // Somebody changes the keyboard over the cable, on another computer.
        demo.memory.lock().unwrap().layers[3][7] = 0x4321;
        demo.memory.lock().unwrap().pictures.swap(5, 6);
        demo.memory.lock().unwrap().light[3 * 4 + 1] = [101, 0];
        let news = s.read().unwrap();
        assert_eq!((news.layers[3][7], news.light.unwrap().effect), (0x4321, 101));
        assert_eq!((news.picture(5).len(), news.picture(6)), (0, &[3u8; 196][..]));
    }

    /// What is plugged in, as the system shows it to the app.
    struct Plugs {
        found: Found,
        keyboard: DemoKeyboard,
        /// Whether what has been opened last still leads to the keyboard.
        whole: Arc<AtomicBool>,
        /// So many of the next ones are broken from the start.
        broken: u32,
        air: Air,
        looks: u32,
    }

    #[derive(Clone)]
    struct Desk(Arc<Mutex<Plugs>>);

    struct Cord(DemoKeyboard, Arc<AtomicBool>);

    impl Transport for Cord {
        fn send(&mut self, packet: &[u8; crate::via::PACKET]) -> Result<()> {
            if self.1.load(Relaxed) { self.0.send(packet) } else { Err(Error::Io("the device is gone".into())) }
        }

        fn receive(&mut self, timeout: Duration) -> Result<Option<[u8; crate::via::PACKET]>> {
            if self.1.load(Relaxed) { self.0.receive(timeout) } else { Err(Error::Io("the device is gone".into())) }
        }
    }

    impl Bus for Desk {
        fn look(&mut self) -> Result<Found> {
            let mut p = self.0.lock().unwrap();
            p.looks += 1;
            Ok(p.found.clone())
        }

        fn open(&self, _: &CString) -> Result<Box<dyn Transport>> {
            let mut p = self.0.lock().unwrap();
            p.whole = Arc::new(AtomicBool::new(p.broken == 0));
            p.broken = p.broken.saturating_sub(1);
            Ok(Box::new(Cord(p.keyboard.clone(), p.whole.clone())))
        }

        fn enter(&self, _: &Door, closing: &Arc<AtomicBool>) -> Result<Box<dyn Transport>> {
            Ok(Box::new(Lamps::new(self.0.lock().unwrap().air.clone(), closing.clone())))
        }

        fn every(&self) -> Duration {
            Duration::from_millis(20)
        }
    }

    const ON_THE_CABLE: fn() -> Found = || Found::Cable { model: Model::Qk61V2, path: c"cable".into(), version: 7 };

    impl Desk {
        fn with(found: Found, keyboard: DemoKeyboard) -> Desk {
            let air = Air::new(keyboard.clone());
            Desk(Arc::new(Mutex::new(Plugs { found, keyboard, whole: Default::default(), broken: 0, air, looks: 0 })))
        }

        fn plugs(&self) -> std::sync::MutexGuard<'_, Plugs> {
            self.0.lock().unwrap()
        }

        fn watched(&self, store: &Store) -> (Sender<Order>, Receiver<Event>) {
            let ((orders, queue), (sink, events)) = (pipe(), pipe());
            let (mut bus, store) = (self.clone(), store.clone());
            std::thread::spawn(move || watch(&mut bus, store, &queue, &Screen::default(), &|e| sink.send(e).is_ok(), &Default::default()));
            (orders, events)
        }
    }

    fn hear(events: &Receiver<Event>, what: &str, is_it: impl Fn(&Event) -> bool) {
        let end = Instant::now() + Duration::from_secs(6);
        while Instant::now() < end {
            if events.recv_timeout(Duration::from_millis(50)).is_ok_and(|e| is_it(&e)) {
                return;
            }
        }
        panic!("never heard: {what}");
    }

    fn is_connected(e: &Event) -> bool {
        matches!(e, Event::Connected { .. })
    }

    #[test]
    fn a_keyboard_that_was_away_for_a_moment_is_opened_anew() {
        let desk = Desk::with(ON_THE_CABLE(), DemoKeyboard::new(Model::Qk61V2));
        let (orders, events) = desk.watched(&temporary("blink"));
        hear(&events, "the keyboard", is_connected);
        // It was back before anybody has looked, so it is the same as before for the system.
        desk.plugs().whole.store(false, Relaxed);
        hear(&events, "the keyboard once more", is_connected);
        orders.send(Order::Backup).unwrap();
        hear(&events, "the copy", |e| matches!(e, Event::BackedUp(_)));
    }

    #[test]
    fn a_way_that_was_broken_from_the_start_is_not_kept() {
        let desk = Desk::with(ON_THE_CABLE(), DemoKeyboard::new(Model::Qk61V2));
        desk.plugs().broken = 3;
        let (_orders, events) = desk.watched(&temporary("broken"));
        hear(&events, "the keyboard", is_connected);
    }

    #[test]
    fn whoever_waits_for_an_answer_gets_one_without_a_keyboard_too() {
        let desk = Desk::with(Found::Nothing, DemoKeyboard::new(Model::Qk61V2));
        let (orders, events) = desk.watched(&temporary("nobody"));
        for order in [Order::Backup, Order::Write { keys: vec![], macros: None, switches: false }] {
            orders.send(order).unwrap();
            hear(&events, "that there is nobody", |e| matches!(e, Event::Trouble(Trouble::Link(Error::Silent))));
        }
    }

    /// It calls only once when it connects, and the call can get lost.
    #[test]
    fn a_keyboard_that_comes_to_the_dongle_late_is_found_soon() {
        let keyboard = DemoKeyboard::new(Model::Qk61V2).with_fidoo();
        let store = temporary("late");
        let mut cable = Session::new(Via::new(Box::new(keyboard.clone())), Board::new(Model::Qk61V2), store.clone());
        store.remember(&cable.read().unwrap()).unwrap();
        let desk = Desk::with(Found::Dongle { door: Some(Door::example()) }, keyboard);
        desk.plugs().air.far().asleep = true;
        let (_orders, events) = desk.watched(&store);
        hear(&events, "the dongle", |e| matches!(e, Event::Dongle));
        while desk.plugs().looks < 70 {
            std::thread::sleep(Duration::from_millis(5));
        }
        let before = desk.plugs().looks;
        desk.plugs().air.far().asleep = false;
        hear(&events, "the keyboard", is_connected);
        let looks = desk.plugs().looks - before;
        assert!(looks <= 7, "it took {looks} looks, each of them more than a second");
    }

    #[test]
    fn the_lamps_of_a_keyboard_that_cannot_answer_do_not_flicker() {
        let store = temporary("patience");
        assert_eq!(patience(&store), 3, "nobody knows what is behind the dongle");
        let see = |demo: DemoKeyboard| {
            let mut s = Session::new(Via::new(Box::new(demo)), Board::new(Model::Qk61V2), store.clone());
            store.remember(&s.read().unwrap()).unwrap();
        };
        see(DemoKeyboard::new(Model::Qk61V2));
        assert_eq!(patience(&store), 3, "it may have got another firmware on another computer");
        see(DemoKeyboard::new(Model::Qk61V2).with_fidoo());
        assert_eq!(patience(&store), u32::MAX);
    }

    #[test]
    fn the_keys_get_as_bright_as_asked_whatever_scale_the_firmware_takes() {
        use crate::demo::Scale::*;
        for scale in [Exact, Scaled, Bare] {
            let (mut s, demo) = session(Model::Qk61V2, "scale");
            demo.memory.lock().unwrap().scale = scale;
            s.light(channel::BACKLIGHT).unwrap();
            for brightness in [255, 0, 3, 255, 40, 204, 128, 200, 230, 255, 1, 90] {
                s.set_light(channel::BACKLIGHT, Light { brightness, ..Default::default() }).unwrap();
                let now = s.via.light(channel::BACKLIGHT, value::BRIGHTNESS).unwrap()[0];
                assert!(now.abs_diff(brightness) <= 3, "{brightness} turned into {now}, {scale:?}");
                // The indicator has a scale of its own, which nothing touches.
                s.set_light(channel::LAMP, Light { brightness: brightness.min(200), ..Default::default() }).unwrap();
                assert_eq!(demo.memory.lock().unwrap().light[2 * 4][0], brightness.min(200));
            }
        }
    }

    /// The keyboard on the cable. Copies go to the folder in `FIDOO_COPY`.
    fn real() -> (Finder, Session) {
        let mut finder = Finder::new().unwrap();
        let Found::Cable { model, path, version } = finder.look().unwrap() else { panic!("no keyboard on the cable") };
        let via = Via::new(Box::new(finder.open(&path).unwrap()));
        let store = std::env::var_os("FIDOO_COPY").map_or_else(|| temporary("real"), |d| Store::at(d.into()));
        (finder, Session { version: Some(version), ..Session::new(via, Board::new(model), store) })
    }

    /// Puts one key on the keyboard on the cable, after a copy of everything. Does nothing without `FIDOO_KEY`.
    /// `FIDOO_COPY=<folder> FIDOO_KEY=<layer>,<cell>,<code>, all in hex, cargo test one_key -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn one_key_on_the_real_keyboard() {
        let Ok(wish) = std::env::var("FIDOO_KEY") else { return };
        let [layer, cell, code] = [0, 1, 2].map(|n| u16::from_str_radix(wish.split(',').nth(n).unwrap(), 16).unwrap());
        let place = Place { layer: layer as u8, spot: Spot::Cell(cell) };
        let (_finder, mut s) = real();
        let before = s.read().unwrap();
        // This makes the copy first and compares every key and macro afterwards.
        let fresh = s.write(&[(place, code)], None, false).unwrap();
        println!("{place:?}: was {:04X?}, is {:04X?}", before.get(place), fresh.get(place));
        assert_eq!((before.light, before.lamp), (fresh.light, fresh.lamp));
        println!("copy: {}", s.store.backups(s.board.id)[0].path.display());
    }

    /// What has to be written into the keyboard on the cable to make it like the copy in `FIDOO_BACK`, whichever
    /// firmware each of the two has.
    fn back() -> Option<(Finder, Session, Snapshot, Snapshot, Vec<(Place, u16)>, Option<Vec<u8>>)> {
        use crate::app::numbering;
        let copy: Snapshot = crate::store::read(std::env::var_os("FIDOO_BACK")?.as_ref()).unwrap();
        let (finder, mut s) = real();
        let now = s.read().unwrap();
        assert!(copy.fits(&s.board), "the copy is from another keyboard");
        let mut draft = crate::draft::Draft::new(now.clone(), Default::default());
        draft.load(&copy, [&copy, &now].map(|x| numbering(&s.board, x, true)));
        let (keys, macros) = (draft.key_edits(), draft.macro_edit());
        Some((finder, s, copy, now, keys, macros))
    }

    /// Compares the keyboard on the cable with a copy from before the flashing. Sends no command that changes anything.
    /// `FIDOO_BACK=<file> cargo test what_flashing_has -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn what_flashing_has_changed_in_the_real_keyboard() {
        let Some((_finder, mut s, copy, now, keys, macros)) = back() else { return };
        println!("firmware {} instead of {:?}", crate::firmware::dotted(s.version.unwrap()), copy.version);
        if let Some(f) = now.fidoo {
            let (place, size) = s.via.inside().unwrap();
            println!("{f:?}\nprogram at {place:#x}, {size} bytes, up to {:#x}", place + size);
        }
        println!("backlight {:?}\n     was  {:?}\nstrip     {:?}\n     was  {:?}", now.light, copy.light, now.lamp, copy.lamp);
        println!("{} keys are not as before, macros are {}", keys.len(), if macros.is_some() { "not either" } else { "as before" });
        for (p, code) in keys {
            println!("  {p:?}: {:04X?}, should be {code:04X}", now.get(p).unwrap());
        }
    }

    /// Brings a whole copy back into the keyboard on the cable: keys, macros and lights. Does nothing without
    /// `FIDOO_BACK`. `FIDOO_COPY=<folder> FIDOO_BACK=<file> cargo test a_copy_goes_back -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn a_copy_goes_back_into_the_real_keyboard() {
        let Some((_finder, mut s, copy, _, keys, macros)) = back() else { return };
        s.write(&keys, macros.as_deref(), false).unwrap();
        for (ch, light) in [(channel::BACKLIGHT, copy.light), (channel::LAMP, copy.lamp)] {
            if let Some(light) = light {
                s.set_light(ch, light).unwrap();
                s.via.save_light(ch).unwrap();
            }
        }
        let now = s.read().unwrap();
        // The firmware keeps the brightness more coarsely than it reports it, so the last digits may differ.
        println!("{} keys written\nlights were {:?} {:?}\nlights are  {:?} {:?}", keys.len(), copy.light, copy.lamp, now.light, now.lamp);
        drop(s);
        let (_, _, _, _, keys, macros) = back().unwrap();
        assert!(keys.is_empty() && macros.is_none(), "something is still different: {keys:?}");
    }

    /// Sends the keyboard on the cable into its loader, like the button in the app. Whoever does this has to have a
    /// firmware file at hand or pull the cable afterwards. `FIDOO_LOADER=1 cargo test the_loader_opens -- --ignored`
    #[test]
    #[ignore]
    fn the_loader_opens_on_the_real_keyboard() {
        if std::env::var_os("FIDOO_LOADER").is_none() {
            return;
        }
        let (mut finder, mut s) = real();
        s.via.open_loader().unwrap();
        let start = std::time::Instant::now();
        while matches!(finder.look(), Ok(Found::Cable { .. })) {
            assert!(start.elapsed() < Duration::from_secs(5), "it is still here");
            std::thread::sleep(Duration::from_millis(50));
        }
        println!("the keyboard left after {:?}", start.elapsed());
    }

    /// Puts a drawing into the last place of the keyboard on the cable, restarts the keyboard and looks whether the
    /// drawing and everything else is still there. That place has to be empty, and afterwards it is empty again.
    /// `FIDOO_RESTART=1 cargo test a_restart_ -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn a_restart_loses_nothing_in_the_real_keyboard() {
        if std::env::var_os("FIDOO_RESTART").is_none() {
            return;
        }
        let (mut finder, mut s) = real();
        let slot = s.read().unwrap().fidoo.expect("the Fidoo firmware is needed").slots - 1;
        assert!(s.pictures[slot as usize].as_ref().is_some_and(Vec::is_empty), "there is a drawing in the last place");
        let mut drawing = Picture::default();
        (0..s.board.keys.len()).for_each(|i| drawing.set(i, Some([i as u8 * 4, 255 - i as u8, 90])));
        s.set_picture(slot, &drawing.bytes(s.board.keys.len())).unwrap();
        s.via.save_light(channel::FIDOO).unwrap();
        // The part of the settings that belongs to the factory's program is saved three seconds after a change.
        std::thread::sleep(Duration::from_secs(4));
        let before = s.read().unwrap();
        s.via.open_loader().unwrap();
        let start = std::time::Instant::now();
        for there in [false, true] {
            while matches!(finder.look(), Ok(Found::Cable { .. })) != there {
                assert!(start.elapsed() < Duration::from_secs(10), "the keyboard is {}", if there { "gone" } else { "still here" });
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        println!("the keyboard was back after {:?}", start.elapsed());
        std::thread::sleep(Duration::from_millis(500));
        let (_finder, mut s) = real();
        let after = s.read().unwrap();
        s.via.drop_picture(slot).unwrap();
        println!("{:?}\n{:?}\n{:?}", after.fidoo, after.light, after.lamp);
        assert_eq!(after.pictures, before.pictures, "the drawings");
        assert_eq!((after.light, after.lamp), (before.light, before.lamp), "the lights");
        assert_eq!((&after.layers, &after.macros), (&before.layers, &before.macros), "the keys");
        let kept = |s: &Snapshot| s.fidoo.map(|f| (f.mac, f.dark, f.sleep, f.drawn));
        assert_eq!(kept(&after), kept(&before), "the mode, the times, the places with drawings");
    }

    /// Puts the layer for Windows (0) or for the Mac (1) at the bottom of the keyboard on the cable.
    /// `FIDOO_LAYER=1 cargo test the_base_layer -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_base_layer_of_the_real_keyboard() {
        let Some(layer) = std::env::var("FIDOO_LAYER").ok().and_then(|l| l.parse::<u8>().ok()) else { return };
        let (_finder, mut s) = real();
        let before = s.read().unwrap().fidoo.expect("not the Fidoo firmware");
        s.via.set_extra(extra::LAYER, &[layer]).unwrap();
        let after = s.state().unwrap().unwrap().0;
        println!("the mode for the Mac was on: {:?}, is: {:?}", before.mac, after.mac);
        assert_eq!(after.mac, Some(layer == 1));
    }

    /// Shows every light of the Fidoo firmware on the keyboard on the cable for a moment and measures how long it takes
    /// to answer meanwhile: a slow answer means slow keys. Nothing is saved, and the light from before comes back.
    /// `FIDOO_SHOW=1 cargo test every_light_of -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn every_light_of_the_real_keyboard() {
        if std::env::var_os("FIDOO_SHOW").is_none() {
            return;
        }
        let (_finder, mut s) = real();
        let now = s.read().unwrap();
        let (f, light, lamp) = (now.fidoo.expect("the Fidoo firmware is needed"), now.light.unwrap(), now.lamp.unwrap());
        let answers = |s: &mut Session, what: String| {
            std::thread::sleep(Duration::from_millis(300));
            let mut times = [(); 60].map(|()| {
                let start = std::time::Instant::now();
                s.via.state(&mut { f }).unwrap();
                start.elapsed().as_micros() as f32 / 1000.0
            });
            times.sort_by(f32::total_cmp);
            println!("{what:<14} {:5.1} ms, at most {:5.1}", times[30], times[59]);
        };
        answers(&mut s, "before".into());
        for (ch, before, count) in [(channel::BACKLIGHT, light, f.modes), (channel::LAMP, lamp, f.lamp_modes)] {
            for n in 0..count {
                s.set_light(ch, Light { effect: 100 + n, brightness: 200, speed: 128, ..before }).unwrap();
                answers(&mut s, format!("{} {n}", if ch == channel::LAMP { "indicator" } else { "keys" }));
            }
            s.set_light(ch, before).unwrap();
        }
        answers(&mut s, "after".into());
    }

    /// Reads the keyboard on the cable twice and saves a copy. Sends no command that changes anything.
    /// `FIDOO_COPY=<folder> cargo test the_real_keyboard -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_real_keyboard_reads_the_same_twice() {
        let (_finder, mut s) = real();
        let start = std::time::Instant::now();
        let first = s.read().unwrap();
        println!("{} read in {:?}", s.board.name, start.elapsed());
        println!("firmware {}", crate::firmware::dotted(s.version.unwrap()));
        println!("protocol {}, {} layers, macros {} x {} bytes", first.protocol, first.layers.len(), first.macro_count, first.macros.len());
        println!("backlight {:?}, strip {:?}", first.light, first.lamp);
        let second = s.read().unwrap();
        assert_eq!((&first.layers, &first.knobs, &first.macros), (&second.layers, &second.knobs, &second.macros));
        println!("copy: {}", s.store.backup(&first).unwrap().display());
    }

    /// The real dongle that writes down everything that passes, with the time.
    struct Noted {
        radio: Radio,
        file: std::fs::File,
        start: std::time::Instant,
        /// How often it was silent. Every talk that begins anew waits for that.
        begun: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl Noted {
        fn note(&mut self, what: std::fmt::Arguments) {
            use std::io::Write;
            writeln!(self.file, "{:10.4} {what}", self.start.elapsed().as_secs_f64()).unwrap();
        }
    }

    impl crate::lamps::Wire for Noted {
        fn show(&mut self, lamps: u8) -> Result<()> {
            self.note(format_args!("lamps {lamps}"));
            self.radio.show(lamps)
        }

        fn locks(&mut self) -> u8 {
            self.radio.locks()
        }

        fn code(&mut self, timeout: Duration) -> Result<Option<u8>> {
            let code = self.radio.code(timeout)?;
            match code {
                Some(c) => self.note(format_args!("code {c:02x}")),
                None if !timeout.is_zero() => {
                    self.note(format_args!("nothing for {timeout:?}"));
                    self.begun.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                None => {}
            }
            Ok(code)
        }

    }

    /// Waits until the keyboard is behind the dongle, reads all of it there and compares it with the copy in
    /// `FIDOO_BACK`. What it writes is what is there already. The whole talk goes to the file `FIDOO_NOTES`.
    #[test]
    #[ignore]
    fn the_real_dongle_talks() {
        use std::time::Instant;
        let (Some(copy), Some(notes)) = (std::env::var_os("FIDOO_BACK"), std::env::var_os("FIDOO_NOTES")) else { return };
        let copy: Snapshot = crate::store::read(copy.as_ref()).unwrap();
        let mut finder = Finder::new().unwrap();
        let start = Instant::now();
        let door = loop {
            if let Ok(Found::Dongle { door: Some(d) }) = finder.look() {
                break d;
            }
            assert!(start.elapsed() < Duration::from_secs(1200), "nobody has moved the switch");
            std::thread::sleep(Duration::from_millis(300));
        };
        println!("switched");
        let begun = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let radio = finder.radio(&door).unwrap();
        let file = std::fs::File::create(notes).unwrap();
        let mut line = Lamps::new(Noted { radio, file, start: Instant::now(), begun: begun.clone() }, Default::default());
        let start = Instant::now();
        while !line.calls() && start.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(50));
        }
        println!("the keyboard called after {:?}", start.elapsed());

        let store = temporary("dongle");
        let mut s = Session::by_radio(Via::new(Box::new(line)), &store).expect("no answer to the first question");
        println!("{:?}", s.fidoo.unwrap());
        let time = |what: &str, s: &mut Session, f: &mut dyn FnMut(&mut Session)| {
            let (start, before) = (Instant::now(), begun.load(Relaxed));
            f(s);
            println!("{what}: {:?}, silent {} times", start.elapsed(), begun.load(Relaxed) - before);
        };
        let mut all = None;
        time("all of it", &mut s, &mut |s| all = Some(s.read().unwrap()));
        let all = all.unwrap();
        println!("lights {:?} {:?}\n  were {:?} {:?}", all.light, all.lamp, copy.light, copy.lamp);
        assert_eq!((&all.layers, &all.macros), (&copy.layers, &copy.macros), "not as in the copy");
        time("only the news", &mut s, &mut |s| {
            let again = s.read().unwrap();
            assert_eq!((again.layers, again.macros, again.light), (all.layers.clone(), all.macros.clone(), all.light));
        });
        time("a key", &mut s, &mut |s| s.via.write_key(0, 0, 0, all.layers[0][0]).unwrap());
        let brightness = all.light.unwrap().brightness;
        time("a light", &mut s, &mut |s| s.via.set_light(channel::BACKLIGHT, value::BRIGHTNESS, [brightness, 0]).unwrap());

        let (before, mut times) = (begun.load(Relaxed), vec![]);
        for n in 0..100 {
            let start = Instant::now();
            s.state().unwrap();
            times.push(start.elapsed().as_millis());
            if n % 10 == 9 {
                s.via.rest();
            }
        }
        times.sort();
        println!("100 small questions: {}, {}, {} ms (the fastest, the middle, the slowest)", times[0], times[50], times[99]);
        println!("silent {} times", begun.load(Relaxed) - before);
    }

    /// The thread of the app itself with the real keyboard, wherever it is, and with a copy of what the app remembers
    /// in the folder `FIDOO_SEEN`. Tells what the window would hear in `FIDOO_SECONDS`, and then how long the end takes.
    #[test]
    #[ignore]
    fn the_real_app_thread_tells() {
        use std::time::Instant;
        let Some(seen) = std::env::var_os("FIDOO_SEEN") else { return };
        let seconds = std::env::var("FIDOO_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(40);
        let store = temporary("thread");
        for m in Board::all() {
            if let Some(s) = Store::at((&seen).into()).last_seen(Board::new(m).id) {
                println!("known: {} of {}, {:?}", s.keyboard, s.date, s.fidoo);
                store.remember(&s).unwrap();
            }
        }
        let start = Instant::now();
        let worker = start_real(&store);
        while start.elapsed() < Duration::from_secs(seconds) {
            let Ok(event) = worker.events.recv_timeout(Duration::from_millis(200)) else { continue };
            let what = match event {
                Event::Nothing => "nothing is connected".to_owned(),
                Event::Dongle => "a dongle".to_owned(),
                Event::Connected { snapshot, radio } => {
                    store.remember(&snapshot).unwrap();
                    format!("connected, over the dongle: {radio}, {:?}, {:?}", snapshot.light, snapshot.fidoo)
                }
                Event::State(f) => format!("state {f:?}"),
                Event::Asleep => "it does not answer".to_owned(),
                Event::Written(_) => "written".to_owned(),
                Event::BackedUp(p) => format!("copy {p:?}"),
                Event::Trouble(t) => format!("trouble {t:?}"),
            };
            println!("{:8.3} {what}", start.elapsed().as_secs_f64());
        }
        let start = Instant::now();
        let Worker { orders, events, .. } = worker;
        drop(orders);
        while events.recv_timeout(Duration::from_secs(5)).is_ok() {}
        println!("ended after {:?}", start.elapsed());
    }

    fn start_real(store: &Store) -> Worker {
        start(None, store.clone(), || {})
    }
}
