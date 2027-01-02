//! The window: top bar, pages, the bar with unwritten edits.

use crate::access;
use crate::board::{Board, Model, VENDOR_FIDOO, Vendor};
use crate::draft::{Coming, Draft, Edits, Light, Place, Snapshot, Spot};
use crate::drawing::{Drawing, SLOTS};
use crate::effects;
use crate::engine::{Facts, Grid, Picture};
use crate::firmware::own_date;
use crate::i18n::{is_russian, plural, tr};
use crate::keycodes::{Action, Codec, Legend, Names, layer_name, typed};
use crate::preset::{Preset, Presets, Which};
use crate::stage::Source;
use crate::store::{self, Flashing, Settings, Store};
use crate::ui::motion::{self, ease, enter, follow, progress, switch};
use crate::ui::theme::{self, *};
use crate::ui::{
    device::{DevicePage, only_older},
    install::{Install, Kind, Stage},
    keyboard, keys::KeysPage, keys::usb_code, light::LightPage, macros::MacroPage, presets::PresetPage, share::Sharing, window,
};
use crate::update::{State, Updater, Version};
use crate::via::{Fidoo, channel};
use crate::worker::{self, Event, Example, Order, Trouble, Worker};
use eframe::egui::{self, Frame, Id, Label, Margin, Panel, Rect, RichText, Stroke, StrokeKind, Ui, vec2};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    Nothing,
    /// Only the dongle answers: the keyboard sleeps or its firmware cannot talk through it.
    Dongle,
    Cable,
    /// The keyboard itself answers through the dongle.
    Radio,
}

impl Link {
    /// Whether settings reach the keyboard.
    pub fn works(self) -> bool {
        matches!(self, Link::Cable | Link::Radio)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Light,
    Keys,
    Macros,
    Presets,
    Device,
    About,
}

/// One keyboard being edited.
pub struct Work {
    pub board: Board,
    pub draft: Draft,
    pub spots: Vec<effects::Spot>,
    pub grid: Grid,
    /// What the user has painted. The place in the list is the place in the keyboard's memory.
    pub drawings: Vec<Option<Drawing>>,
    pub presets: Presets,
    vendor: &'static [Vendor],
    /// Lighting at the moment the keyboard was connected.
    pub light_before: (Option<Light>, Option<Light>),
}

impl Work {
    fn new(board: Board, base: Snapshot, edits: Edits, store: &Store) -> Self {
        let light_before = (base.light, base.lamp);
        Work {
            spots: effects::spots(&board),
            grid: Grid::new(&board),
            vendor: board.vendor_keys[0],
            draft: Draft::new(base, edits),
            drawings: store.drawings(board.id),
            presets: store.presets(board.id).checked(&board),
            light_before,
            board,
        }
    }

    pub fn drawing(&self, slot: u8) -> Option<&Drawing> {
        self.drawings.get(slot as usize)?.as_ref()
    }

    /// The drawing as the keyboard keeps it, no bytes for an empty place.
    fn picture(&self, slot: u8) -> Vec<u8> {
        self.drawing(slot).map_or(vec![], |d| d.picture.bytes(self.board.keys.len()))
    }

    /// Places where the drawing is another one than in the keyboard.
    pub fn unsent(&self) -> Vec<u8> {
        let base = self.draft.base();
        let places = base.fidoo.map_or(0, |f| f.slots).min(SLOTS as u8);
        (0..places).filter(|n| self.picture(*n) != base.picture(*n as usize)).collect()
    }

    /// Takes over drawings that only the keyboard has, because they come from another computer.
    /// If the place was full `before`, the drawing has been thrown away here, and the keyboard has not heard of it.
    fn adopt(&mut self, before: Option<&Snapshot>) -> bool {
        let (now, keys) = (self.draft.base(), self.board.keys.len());
        let mut found = false;
        for (slot, mine) in self.drawings.iter_mut().enumerate().filter(|(_, d)| d.is_none()) {
            if before.is_none_or(|b| b.picture(slot).is_empty())
                && let Some(picture) = Picture::from_bytes(now.picture(slot), keys)
            {
                *mine = Some(Drawing { name: format!("{} {}", tr("Рисунок", "Drawing"), slot + 1), picture, keys });
                found = true;
            }
        }
        found
    }

    /// Opens a copy in the draft. `newest` says which firmware of the factory it is from, if it is from one.
    pub fn load(&mut self, copy: &Snapshot, newest: bool) {
        self.draft.load(copy, [numbering(&self.board, copy, newest), self.vendor]);
    }

    /// What this preset would bring to the keys and macros.
    pub fn coming(&self, p: &Preset) -> Coming {
        self.draft.coming(&p.all, [numbering(&self.board, &p.all, p.new_firmware), self.vendor], p.shared)
    }

    /// Whether the screen shows the keys and macros of this preset.
    pub fn shows(&self, p: &Preset) -> bool {
        self.draft.has(&self.coming(p))
    }

    /// Finds a place for the drawing of a preset: where it is already, then a free one, `was` before all others.
    /// If all places are taken, one goes whose drawing a preset keeps. None if there is no such place either, because
    /// a drawing that is nowhere else must not get lost.
    pub fn make_room(&mut self, d: &Drawing, was: u8) -> Option<u8> {
        let all = || std::iter::once(was as usize).chain(0..self.drawings.len()).filter(|n| *n < self.drawings.len());
        let place = |fits: &dyn Fn(Option<&Drawing>) -> bool| all().find(|n| fits(self.drawings[*n].as_ref()));
        if let Some(n) = place(&|x| x.is_some_and(|x| x.picture == d.picture)) {
            return Some(n as u8);
        }
        let n = place(&|x| x.is_none()).or_else(|| place(&|x| x.is_some_and(|x| self.presets.keeps(x))))?;
        self.drawings[n] = Some(d.clone());
        Some(n as u8)
    }

    /// Whether the keyboard itself can play this light on its keys.
    pub fn plays(&self, source: Source) -> bool {
        let fidoo = self.draft.base().fidoo;
        match source {
            Source::Factory(_) => true,
            Source::Mode(n) => fidoo.is_some_and(|f| n < f.modes),
            Source::Drawing(n) => fidoo.is_some_and(|f| n < f.slots),
        }
    }

    /// The same for the indicator.
    pub fn plays_lamp(&self, source: Source) -> bool {
        match source {
            Source::Mode(n) => self.draft.base().fidoo.is_some_and(|f| n < f.lamp_modes),
            _ => true,
        }
    }

    pub fn codec(&self) -> Codec {
        Codec { version: self.draft.base().protocol }
    }

    pub fn names(&self) -> Names {
        let base = self.draft.base();
        Names { codec: self.codec(), vendor: self.vendor, layers: base.layers.len(), macros: base.macro_count }
    }

    /// Where pressing the knob is stored in the keymap.
    pub fn knob_press(&self) -> Option<Spot> {
        self.board.knob.map(|(r, c)| Spot::Cell(r as u16 * self.board.cols as u16 + c as u16))
    }

    /// Keys of this board that type the given USB codes.
    fn held(&self, down: &[u8]) -> Vec<usize> {
        if down.is_empty() {
            return vec![];
        }
        let base = &self.draft.base().layers[0];
        let types = |i: &usize| typed(self.codec(), base[self.board.cell(&self.board.keys[*i])]);
        (0..self.board.keys.len()).filter(|i| types(i).is_some_and(|code| down.contains(&code))).collect()
    }

    /// Whether this firmware has the vendor key at all.
    pub fn has(&self, key: Vendor) -> bool {
        self.vendor.contains(&key)
    }

    /// The key as people know it: by what it types on the first layer.
    pub fn key_name(&self, spot: Spot) -> Legend {
        match spot {
            Spot::Cell(_) => self.names().legend(self.draft.base().get(Place { layer: 0, spot }).unwrap_or_default()),
            Spot::KnobLeft => Legend { main: tr("Влево", "Left").into(), ..Default::default() },
            Spot::KnobRight => Legend { main: tr("Вправо", "Right").into(), ..Default::default() },
        }
    }

    /// Layer name and keycap where the vendor key sits now.
    pub fn find(&self, key: Vendor) -> Option<(String, String)> {
        let code = self.codec().encode(Action::Vendor(self.vendor.iter().position(|v| *v == key)? as u8));
        let layers = self.draft.base().layers.len();
        let cells = self.board.keys.iter().map(|k| Spot::Cell(self.board.cell(k) as u16));
        let mut places = cells.flat_map(|spot| (0..layers).map(move |l| Place { layer: l as u8, spot }));
        let at = places.find(|p| self.draft.code(*p) == code)?;
        Some((layer_name(at.layer as usize, layers), self.key_name(at.spot).main))
    }
}

/// The vendor keys in the order in which the firmware behind this content numbers them. `newest` counts if the
/// content does not tell which firmware of the factory it is from.
pub fn numbering(board: &Board, s: &Snapshot, newest: bool) -> &'static [Vendor] {
    if s.fidoo.is_some() {
        return VENDOR_FIDOO;
    }
    let lists = board.vendor_keys;
    lists[if s.is_newest(board).unwrap_or(newest) { lists.len() - 1 } else { 0 }]
}

/// Keys and macros on their way into the keyboard.
pub type Keymap = (Vec<(Place, u16)>, Option<Vec<u8>>);

struct Toast {
    text: String,
    bad: bool,
    since: Instant,
    until: Instant,
}

/// Height of the bar with unwritten edits.
const EDITS: f32 = 60.0;

const CHANNELS: [u8; 3] = [channel::BACKLIGHT, channel::LAMP, channel::FIDOO];

/// Draws a page once and saves a picture of it. Used for the README and for checking the design.
pub struct Shot {
    pub file: PathBuf,
    pub page: Page,
    /// Matrix cell to select. Also puts a few example edits into the draft.
    pub select: Option<u16>,
    pub ask: bool,
    /// Lights to choose, by the number of the effect.
    pub effect: Option<u8>,
    pub lamp: Option<u8>,
    /// Opens a drawing for painting.
    pub paint: bool,
    /// Installs the Fidoo firmware into the example.
    pub install: bool,
    /// Opens the window for sharing, together with `ask` the one for a file of somebody else.
    pub share: bool,
    /// There is a newer version of the app.
    pub news: bool,
    /// Which frame to save, to look at a movement halfway.
    pub frame: u32,
}

pub struct App {
    pub store: Store,
    pub settings: Settings,
    pub link: Link,
    pub light: LightPage,
    pub keys: KeysPage,
    pub macros: MacroPage,
    pub presets: PresetPage,
    pub device: DevicePage,
    pub sharing: Option<Sharing>,
    /// Undo was asked for while the draft was borrowed.
    pub undo: bool,
    page: Page,
    page_before: Page,
    /// Counts page changes, and the side the last one came from: -1 or 1.
    turns: (f32, f32),
    /// USB codes of the keys that are down right now.
    down: Vec<u8>,
    /// When a wave of light set off over the keyboard: it has just been connected or written.
    wave: f64,
    pub demo: Option<Example>,
    pub worker: Worker,
    pub work: Option<Work>,
    trouble: Option<Trouble>,
    /// The answer of the system to the wish to be let in.
    allowing: Option<Receiver<Result<(), String>>>,
    toast: Option<Toast>,
    asking: bool,
    /// What the question was about. Kept while the dialog goes away.
    asked: Vec<(Place, u16)>,
    /// The question is about the keymap from before the firmware was changed.
    restoring: bool,
    bar_text: String,
    writing: bool,
    /// The preset whose keys are being written.
    putting: Option<String>,
    /// The preset whose keys a sleeping keyboard gets when it wakes up, and those keys and macros.
    due: Option<(String, Keymap)>,
    /// Light channels to store permanently once the user stops moving sliders.
    save_light: [Option<Instant>; 3],
    /// Orders for a keyboard that is asleep.
    unheard: Vec<Order>,
    /// Settings and drawings to write to the disk, for the same reason.
    save_files: Option<Instant>,
    kept_edits: Edits,
    shot: Option<(Shot, u32)>,
    pub update: Updater,
}

impl App {
    pub fn new(ctx: &egui::Context, store: Store, demo: Option<Example>, shot: Option<Shot>) -> Self {
        theme::install(ctx);
        let mut settings = store.settings();
        settings.open |= store.had_fidoo(Board::new(Model::Qk61V2).id);
        motion::set_calm(settings.calm);
        let work = match demo {
            Some(_) => None,
            None => settings.keyboard.as_deref().and_then(|id| {
                let board = Board::new(Board::by_id(id)?);
                let base = store.last_seen(id).filter(|s| s.fits(&board))?;
                Some(Work::new(board, base, store.edits(id), &store))
            }),
        };
        App {
            worker: start(ctx, demo, &store),
            kept_edits: work.as_ref().map(|w| w.draft.edits()).unwrap_or_default(),
            page: shot.as_ref().map_or(Page::Light, |s| s.page),
            page_before: Page::About,
            turns: (0.0, 1.0),
            down: vec![],
            wave: f64::NEG_INFINITY,
            shot: shot.map(|s| (s, 0)),
            update: Updater::new(),
            link: Link::Nothing,
            light: Default::default(),
            keys: Default::default(),
            macros: Default::default(),
            presets: Default::default(),
            device: Default::default(),
            sharing: None,
            undo: false,
            trouble: None,
            allowing: None,
            toast: None,
            asking: false,
            asked: vec![],
            restoring: false,
            bar_text: String::new(),
            writing: false,
            putting: None,
            due: None,
            save_light: [None; 3],
            unheard: vec![],
            save_files: None,
            store,
            settings,
            demo,
            work,
        }
    }

    pub fn say(&mut self, text: &str, bad: bool) {
        let since = Instant::now();
        self.toast = Some(Toast { text: text.into(), bad, since, until: since + Duration::from_secs(if bad { 7 } else { 4 }) });
    }

    pub fn order(&mut self, order: Order) {
        // The worker thread lives as long as the window, so a failed send means it has crashed.
        if self.worker.orders.send(order).is_err() {
            self.say(tr("Связь с клавиатурой прервалась, перезапустите программу", "Lost the keyboard link, restart the app"), true);
        }
    }

    pub fn keep_settings(&mut self) {
        if let Err(e) = self.store.save_settings(&self.settings) {
            self.say(&format!("{} {e}", tr("Настройки не сохранились:", "Settings were not saved:")), true);
        }
    }

    /// Writes settings, drawings and the draft to the disk once the user has stopped changing them.
    pub fn keep_soon(&mut self) {
        self.save_files = Some(Instant::now() + Duration::from_millis(800));
    }

    /// Shows a light change on the keyboard at once. Without a link it stays in the draft.
    pub fn send_light(&mut self, work: &mut Work, ch: u8, light: Light) {
        if !self.link.works() {
            return;
        }
        self.order(Order::Light { channel: ch, light });
        work.draft.light_written();
        self.save_later(ch);
    }

    fn save_later(&mut self, ch: u8) {
        let place = CHANNELS.iter().position(|c| *c == ch).unwrap_or(0);
        self.save_light[place] = Some(Instant::now() + Duration::from_millis(1200));
    }

    /// Changes something that only the Fidoo firmware has, if it is there. A sleeping keyboard gets it later.
    pub fn send_extra(&mut self, work: &Work, order: Order) {
        if work.draft.base().fidoo.is_none() {
            return;
        }
        if self.link.works() {
            self.order(order);
            self.save_later(channel::FIDOO);
        } else {
            order.wait_in(&mut self.unheard);
        }
    }

    /// Sends a drawing that the keyboard does not have like this, or the news that it is gone.
    pub fn send_picture(&mut self, work: &mut Work, slot: u8) {
        if self.link.works() && work.unsent().contains(&slot) {
            let bytes = work.picture(slot);
            work.draft.picture_written(slot as usize, bytes.clone());
            self.send_extra(work, Order::Picture { slot, bytes });
        }
    }

    /// Sends all light settings and drawings that were changed without a link.
    fn send_lights(&mut self, work: &mut Work) {
        for slot in work.unsent() {
            self.send_picture(work, slot);
        }
        let (keys, lamp) = work.draft.light_edits();
        if let Some(l) = keys {
            self.send_light(work, channel::BACKLIGHT, l);
        }
        if let Some(l) = lamp {
            self.send_light(work, channel::LAMP, l);
        }
    }

    /// The keyboard has the Fidoo firmware and is behind the dongle, but it does not answer.
    pub fn asleep(&self, work: &Work) -> bool {
        self.link == Link::Dongle && !self.shut() && work.draft.base().fidoo.is_some_and(|f| f.answers_by_radio())
    }

    /// The system does not let the app open what is plugged in.
    pub fn shut(&self) -> bool {
        matches!(self.trouble, Some(Trouble::NoAccess { .. }))
    }

    /// The keyboard answers again: it gets what was changed in the meantime.
    fn catch_up(&mut self, woke: bool) {
        let Some(mut work) = self.work.take() else { return };
        for order in std::mem::take(&mut self.unheard) {
            if let (Order::Sleep { dark, sleep }, Some(f)) = (&order, work.draft.base().fidoo) {
                work.draft.refresh(Fidoo { dark: *dark, sleep: *sleep, ..f });
            }
            self.send_extra(&work, order);
        }
        if woke {
            self.send_lights(&mut work);
        }
        // Edits that came in between want to be asked about, as always.
        if let Some((name, keymap)) = self.due.take()
            && woke
            && keymap == (work.draft.key_edits(), work.draft.macro_edit())
        {
            self.write_preset(&work, name);
        }
        self.work = Some(work);
    }

    /// Writes the draft without a question, because the user has just chosen the preset that it is from. A keyboard
    /// that sleeps gets it later, and without a link it stays in the draft.
    pub fn write_preset(&mut self, work: &Work, name: String) {
        let (keys, macros) = (work.draft.key_edits(), work.draft.macro_edit());
        if work.draft.waiting() == 0 {
            self.say(&on(&name), false);
        } else if self.link.works() {
            (self.writing, self.putting) = (true, Some(name));
            self.order(Order::Write { keys, macros, switches: true });
        } else if self.asleep(work) {
            self.say(tr("Нажмите любую клавишу на клавиатуре, и пресет включится", "Press any key on the keyboard to put the preset on"), false);
            self.due = Some((name, (keys, macros)));
        } else {
            self.say(tr("Пресет открыт в черновике и ждёт кабеля", "The preset is open in the draft and waits for the cable"), false);
        }
    }

    pub fn is_writing(&self) -> bool {
        self.writing
    }

    /// The preset whose keys are on their way into the keyboard.
    pub fn putting(&self) -> Option<&str> {
        self.putting.as_deref()
    }

    /// What the ticker and the Morse code say.
    pub fn text(&self) -> &str {
        self.settings.text.as_deref().unwrap_or(tr("ПРИВЕТ, FIDOO ♥", "HELLO, FIDOO ♥"))
    }

    /// What the light modes may show about the keyboard.
    pub fn facts(&self, work: &Work, text: &str) -> Facts {
        let fidoo = work.draft.base().fidoo;
        let mut facts = Facts::new(fidoo.map_or(70, |f| f.battery), text);
        if let Some(f) = fidoo {
            (facts.charging, facts.link) = (f.charging as u8, f.link);
        }
        facts
    }

    fn listen_to_worker(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        while let Ok(event) = self.worker.events.try_recv() {
            self.trouble = None;
            match event {
                Event::Nothing => self.link = Link::Nothing,
                Event::Dongle => self.link = Link::Dongle,
                Event::Connected { snapshot, radio } => {
                    // The keyboard comes back with its own light.
                    self.light.on_air = false;
                    if !self.link.works() {
                        self.wave = now;
                    }
                    let light = (snapshot.light, snapshot.lamp);
                    let woke = radio && self.work.as_ref().is_some_and(|w| self.asleep(w));
                    self.link = if radio { Link::Radio } else { Link::Cable };
                    if let Some(job) = &mut self.device.install {
                        // A key that was held during a restart may never have been let go for the system.
                        self.down.clear();
                        job.missed();
                    }
                    self.connected(*snapshot);
                    if let Some(w) = &mut self.work {
                        w.light_before = light;
                    }
                    self.catch_up(woke);
                }
                Event::State(f) => {
                    if let Some(w) = &mut self.work {
                        w.draft.refresh(f);
                    }
                    if self.link == Link::Dongle {
                        (self.link, self.wave) = (Link::Radio, now);
                        self.catch_up(true);
                    }
                }
                Event::Asleep => self.link = Link::Dongle,
                Event::Written(s) => {
                    self.writing = false;
                    self.wave = now;
                    // Whoever writes between the copy and the flashing wants the new keymap back, not the old one.
                    if let Some(f) = &mut self.settings.flashing
                        && let Ok(copy) = self.store.backup(&s)
                    {
                        f.copy = copy;
                        self.keep_settings();
                    }
                    self.connected(*s);
                    let restored = self.device.install.as_mut().filter(|j| j.stage == Stage::Restoring);
                    match (self.putting.take(), restored) {
                        (_, Some(job)) => job.turn(Stage::Done),
                        (Some(name), _) => self.say(&on(&name), false),
                        _ => self.say(tr("Записано. Прежняя раскладка сохранена в копиях", "Written. The previous keymap is in the copies"), false),
                    }
                }
                Event::BackedUp(path) => {
                    let waits = self.device.install.as_ref().is_some_and(Install::wants_copy);
                    if waits && let Some(work) = self.work.take() {
                        self.copied(ctx, &work, path);
                        self.work = Some(work);
                    } else {
                        self.say(tr("Копия сохранена", "Copy saved"), false);
                    }
                }
                Event::Trouble(t) => {
                    (self.writing, self.putting) = (false, None);
                    let text = match &t {
                        Trouble::NoAccess { .. } | Trouble::TooOld(_) => {
                            let dongle = matches!(t, Trouble::NoAccess { dongle: true, .. });
                            self.link = if dongle { Link::Dongle } else { Link::Nothing };
                            self.trouble = Some(t);
                            continue;
                        }
                        Trouble::Link(e) => {
                            let text = if self.link == Link::Radio {
                                tr("Клавиатура не ответила. Нажмите на ней любую клавишу и повторите", "The keyboard did not answer. Press any key on it and try again")
                            } else {
                                tr("Клавиатура не ответила. Проверьте кабель и режим", "The keyboard did not answer. Check the cable and mode")
                            };
                            format!("{text} ({e})")
                        }
                        Trouble::BackupFailed(e) => {
                            format!("{} {e}", tr("Копия не сохранилась, поэтому запись отменена:", "The copy failed, so nothing was written:"))
                        }
                        Trouble::NotKept(n) => {
                            format!("{} {n}", tr("Клавиатура приняла не всё. Не совпало:", "The keyboard did not keep everything. Differences:"))
                        }
                    };
                    match &mut self.device.install {
                        // The keyboard may restart before it has answered.
                        Some(job) if matches!(job.stage, Stage::Opening { asked: Some(_) }) => {}
                        // There is another copy, and the keymap can be sent again.
                        Some(job) if job.stage == Stage::Copying && matches!(t, Trouble::Link(_)) => job.mute = true,
                        Some(job) if job.stage == Stage::Restoring && matches!(t, Trouble::Link(_)) => job.resend = Some(Instant::now()),
                        Some(job) if matches!(job.stage, Stage::Copying | Stage::Restoring) => job.turn(Stage::Failed(text)),
                        _ => self.say(&text, true),
                    }
                }
            }
        }
    }

    fn connected(&mut self, s: Snapshot) {
        let Some(board) = Board::by_id(&s.keyboard).map(Board::new).filter(|b| s.fits(b)) else {
            self.say(tr("Клавиатура прислала незнакомую раскладку", "The keyboard sent an unknown layout"), true);
            self.link = Link::Nothing;
            return;
        };
        // What is not on the disk yet may belong to another keyboard.
        if self.save_files.is_some() {
            self.save_all();
        }
        let same = self.work.as_ref().filter(|w| w.board.model == board.model);
        let before = same.map(|w| w.draft.base().clone()).or_else(|| self.store.last_seen(board.id));
        if let Err(e) = self.store.remember(&s) {
            self.say(&format!("{} {e}", tr("Не удалось сохранить:", "Could not save:")), true);
        }
        if self.settings.keyboard.as_deref() != Some(board.id) {
            self.settings.keyboard = Some(board.id.into());
            self.keep_settings();
        }
        if s.fidoo.is_some() && !self.settings.open {
            self.settings.open = true;
            self.keep_settings();
        }
        match self.work.as_mut().filter(|w| w.board.model == board.model) {
            Some(w) => w.draft.rebase(s),
            None => {
                let edits = if self.demo.is_some() { Edits::default() } else { self.store.edits(board.id) };
                self.keys.follow(s.fidoo.and_then(|f| f.mac));
                self.work = Some(Work::new(board, s, edits, &self.store));
                (self.light, self.presets) = (LightPage::default(), PresetPage::default());
                self.unheard.clear();
            }
        }
        if self.work.as_mut().is_some_and(|w| w.adopt(before.as_ref())) {
            self.keep_soon();
        }
        if self.device.install.as_ref().is_some_and(Install::is_waiting) {
            self.copy_again();
        } else {
            self.after_flashing();
        }
    }

    /// The keyboard may have come back with another firmware. If its keymap is another one too, the copy from before
    /// goes into the draft, and the app asks whether to write it. If the app has installed the firmware itself, it writes
    /// without a question, because this is the keymap that was there a minute ago.
    fn after_flashing(&mut self) {
        let Some(f) = self.settings.flashing.clone() else { return };
        let Some(mut work) = self.work.take() else { return };
        let over = self.bring_back(f, &mut work);
        self.work = Some(work);
        if over {
            self.settings.flashing = None;
            self.keep_settings();
            if let Some(job) = self.device.install.as_mut().filter(|j| j.is_past_the_loader()) {
                job.turn(Stage::Failed(tr("копия раскладки не прочиталась", "the copy of the keymap could not be read").into()));
            }
        }
    }

    /// Returns false as long as nothing has happened to the keyboard.
    fn bring_back(&mut self, f: Flashing, work: &mut Work) -> bool {
        let installing = self.device.install.is_some();
        if let (true, Ok(mut copy)) = (installing || store::is_fresh(&f.since), store::read::<Snapshot>(&f.copy)) {
            if !copy.fits(&work.board) {
                // Another keyboard.
                return false;
            }
            let now = work.draft.base();
            let other = matches!((copy.version, now.version), (Some(a), Some(b)) if a != b);
            let flashed = other || copy.fidoo.map(|f| f.made()) != now.fidoo.map(|f| f.made());
            let same = (&copy.layers, &copy.knobs, &copy.macros) == (&now.layers, &now.knobs, &now.macros);
            let mine = match self.device.install.as_mut().filter(|j| j.is_past_the_loader()) {
                Some(job) if !job.kind.is_in(now) => {
                    job.refused();
                    return false;
                }
                job => job.is_some(),
            };
            if same && !flashed && !mine {
                // Nothing has happened to it yet.
                return false;
            }
            if now.fidoo.is_none() {
                // Behind the dongle nobody will tell which of the factory's it is.
                self.settings.new_firmware = now.is_newest(&work.board).unwrap_or(self.settings.new_firmware);
            }
            work.vendor = numbering(&work.board, now, self.settings.new_firmware);
            if let Some(mut all) = f.all.and_then(|a| a.checked(&work.board)) {
                // A light that this firmware does not have would play only on the screen.
                all.all.light = all.all.light.filter(|l| work.plays(Source::of(l.effect)));
                all.all.lamp = all.all.lamp.filter(|l| work.plays_lamp(Source::of(l.effect)));
                self.wear(work, &all);
            }
            let edits = (work.draft.key_edits(), work.draft.macro_edit());
            if mine {
                work.load(&copy, f.new_firmware);
                let lost = work.draft.waiting() > 0;
                let (keys, macros) = (work.draft.key_edits(), work.draft.macro_edit());
                if lost {
                    self.writing = true;
                    self.order(Order::Write { keys: keys.clone(), macros: macros.clone(), switches: false });
                }
                if let Some(job) = &mut self.device.install {
                    job.back = Some((keys, macros));
                    job.turn(if lost { Stage::Restoring } else { Stage::Done });
                }
            }
            // What the user has not written yet stays in the draft.
            for (p, code) in edits.0 {
                copy.put(p, code);
            }
            copy.macros = edits.1.unwrap_or(copy.macros);
            work.load(&copy, f.new_firmware);
            if mine {
                return true;
            }
            if work.draft.waiting() > 0 {
                (self.asking, self.restoring, self.asked) = (true, true, work.draft.key_edits());
            } else {
                self.say(tr("Новая прошивка работает, раскладка на месте", "The new firmware works, the keymap is in place"), false);
            }
        }
        true
    }

    /// Writes settings, drawings and the draft to the disk.
    fn save_all(&mut self) {
        self.save_files = None;
        self.keep_settings();
        let Some(w) = &self.work else { return };
        let drawings = self.store.save_drawings(w.board.id, &w.drawings);
        let draft = if self.demo.is_none() { self.store.save_edits(w.board.id, &self.kept_edits) } else { Ok(()) };
        if let Err(e) = drawings {
            self.say(&format!("{} {e}", tr("Рисунки не сохранились:", "The drawings were not saved:")), true);
        }
        if let Err(e) = draft {
            self.say(&format!("{} {e}", tr("Черновик не сохранился:", "The draft was not saved:")), true);
        }
    }

    /// The keyboard or the window is about to go. What was waiting for the user to stop moving sliders gets done now.
    pub fn finish(&mut self) {
        self.light.live = None;
        if std::mem::take(&mut self.light.on_air) {
            self.order(Order::Rest);
        }
        if self.save_files.is_some() {
            self.save_all();
        }
        for (i, ch) in CHANNELS.into_iter().enumerate() {
            if self.save_light[i].take().is_some() {
                self.order(Order::SaveLight(ch));
            }
        }
        // Once nobody can send orders any more, the thread does those that are left and ends.
        self.worker.orders = std::sync::mpsc::channel().0;
        let wait = || {
            let limit = Instant::now() + Duration::from_millis(1500);
            while self.worker.events.recv_timeout(limit.saturating_duration_since(Instant::now())).is_ok() {}
        };
        wait();
        // It may be in the middle of a long talk through the dongle and has to put the lamps right.
        self.worker.closing.store(true, std::sync::atomic::Ordering::Relaxed);
        wait();
    }

    fn after_frame(&mut self, ctx: &egui::Context) {
        if let Some(at) = self.save_files {
            if at <= Instant::now() {
                self.save_all();
            } else {
                ctx.request_repaint_after(at - Instant::now());
            }
        }
        for (i, ch) in CHANNELS.into_iter().enumerate() {
            match self.save_light[i] {
                Some(at) if at <= Instant::now() => {
                    self.save_light[i] = None;
                    self.order(Order::SaveLight(ch));
                }
                Some(at) => ctx.request_repaint_after(at - Instant::now()),
                None => {}
            }
        }
        if let Some(w) = &self.work {
            let edits = w.draft.edits();
            if edits != self.kept_edits {
                self.kept_edits = edits;
                self.keep_soon();
            }
        }
        if let Some((shot, frames)) = &mut self.shot {
            *frames += 1;
            if *frames == 6 && let Some(cell) = shot.select {
                self.keys.select(Spot::Cell(cell));
                if let Some(w) = &mut self.work {
                    let at = |layer, c| Place { layer, spot: Spot::Cell(c) };
                    w.draft.set(&[(at(0, cell), 0x2129), (at(2, 39), 0xA9), (at(2, 38), 0xAA)]);
                }
                self.asking = shot.ask && !shot.share;
            }
            if *frames == 6 && let Some(mut w) = self.work.take() {
                let (effect, lamp, paint) = (shot.effect, shot.lamp, shot.paint);
                let (share, ask) = (shot.share, shot.ask);
                if shot.news {
                    self.update.state = State::Newer(Version::own());
                }
                self.show_off(&mut w, effect, lamp, paint);
                if self.page == Page::Presets {
                    self.example_presets(&mut w);
                }
                if share {
                    self.example_sharing(&mut w, ask);
                }
                self.work = Some(w);
            }
            if self.shot.as_ref().is_some_and(|(shot, frames)| shot.install && *frames == 20) {
                self.install(&ctx, Kind::Fidoo);
            }
            let Some((shot, frames)) = &mut self.shot else { return };
            if *frames == shot.frame {
                let file = shot.file.clone();
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |image| {
                    let [w, h] = image.resolution();
                    let bytes: Vec<u8> = image.pixels().iter().flat_map(|p| p.to_array()).collect();
                    let saved = image::save_buffer(&file, &bytes, w as u32, h as u32, image::ColorType::Rgba8);
                    std::process::exit(saved.is_err() as i32);
                })));
            }
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        window::handle(ui, ui.max_rect().expand2(vec2(24.0, 0.0)));
        let news = self.update.state != State::Quiet;
        let narrow = news || ui.available_width() < 1120.0;
        let tight = news && ui.available_width() < 1120.0;
        ui.horizontal_centered(|ui| {
            sign(ui, 28.0, self.pressed(ui.ctx()));
            ui.add_space(2.0);
            ui.label(RichText::new("Fidoo App").font(strong(16.0)));
            ui.add_space(if tight { 12.0 } else if narrow { 20.0 } else { 30.0 });
            ui.spacing_mut().item_spacing.x = if tight { 13.0 } else if narrow { 18.0 } else { 26.0 };
            let pages = [
                (Page::Light, tr("Подсветка", "Lighting")),
                (Page::Keys, tr("Клавиши", "Keys")),
                (Page::Macros, tr("Макросы", "Macros")),
                (Page::Presets, tr("Пресеты", "Presets")),
                (Page::Device, tr("Настройки", "Settings")),
                (Page::About, tr("О программе", "About")),
            ];
            // Without a keyboard or its firmware there is only the start screen and the last page.
            let closed = self.work.as_ref().is_none_or(|w| self.needs_firmware(w));
            let skip = if closed { pages.len() - 1 } else { 0 };
            let row = Tabs::new(ui, "pages", 14.5);
            for (page, name) in pages.into_iter().skip(skip) {
                if row.tab(ui, name, self.page == page).clicked() {
                    let back = closed && self.page == page;
                    self.go(if back { Page::Light } else { page });
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                window::buttons(ui);
                ui.add_space(16.0);
                self.status(ui, narrow);
                if news {
                    ui.add_space(6.0);
                    self.update_button(ui);
                }
            });
        });
    }

    /// Nothing may be cut off when the app starts anew.
    fn is_busy(&self) -> bool {
        self.writing || self.device.install.is_some()
    }

    fn tend_update(&mut self, ctx: &egui::Context) {
        if self.shot.is_some() {
            return;
        }
        if let Some((words, bad)) = self.update.tend(ctx, !self.settings.alone) {
            self.say(&words, bad);
        }
        if self.update.state == State::Ready && !self.is_busy() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Glows while there is a newer version of the app, and then tells how much of it is here.
    pub fn update_button(&mut self, ui: &mut Ui) {
        match self.update.state {
            State::Quiet => {}
            State::Newer(version) => {
                let under = ui.painter().add(egui::Shape::Noop);
                let r = primary(ui, tr("Обновить", "Update"));
                ui.painter().set(under, glow(ui.ctx(), r.rect));
                let words = format!("{} {version}", tr("Вышла Fidoo App", "There is Fidoo App"));
                if r.on_hover_text(words).clicked() {
                    self.update.load(ui.ctx());
                }
            }
            State::Loading(part) => {
                ui.label(RichText::new(format!("{part}%")).font(strong(14.0)));
                ui.add(egui::Spinner::new().size(16.0));
            }
            State::Ready => {
                ui.add(egui::Spinner::new().size(16.0));
            }
        }
    }

    /// The key in the sign goes down together with the real ones. From 0 to 1.
    pub fn pressed(&self, ctx: &egui::Context) -> f32 {
        let down = !self.down.is_empty();
        switch(ctx, Id::unique("sign"), down, if down { 0.05 } else { 0.18 })
    }

    fn status(&mut self, ui: &mut Ui, narrow: bool) {
        ui.spacing_mut().item_spacing.x = 10.0;
        let name = self.work.as_ref().map_or("", |w| w.board.name);
        let name = if narrow { name.trim_start_matches("CIDOO ") } else { name };
        let fidoo = self.work.as_ref().and_then(|w| w.draft.base().fidoo);
        // In a small window a newer version of the app needs the room.
        let news = self.update.state != State::Quiet;
        if let (true, Some(f)) = (self.link.works() && !(news && self.demo.is_some()), fidoo) {
            battery(ui, f.battery, f.charging);
            ui.add_space(6.0);
        }
        if self.demo.is_some() && self.shot.is_none() {
            // Everybody knows what is connected here, and the way out needs the room.
            let words = if news { tr("Выйти", "Leave") } else { tr("Выйти из примера", "Leave the example") };
            if link(ui, words).clicked() {
                self.switch(ui.ctx(), None);
            }
            return;
        }
        let text = match self.link {
            Link::Cable | Link::Radio => name,
            _ if self.shut() => tr("Нет доступа", "No access"),
            Link::Dongle if fidoo.is_some_and(|f| f.answers_by_radio()) => tr("Клавиатура не отвечает", "The keyboard does not answer"),
            Link::Dongle => tr("Через донгл", "Over the dongle"),
            Link::Nothing => tr("Не подключена", "Not connected"),
        };
        if !news || !self.link.works() || ui.available_width() > 180.0 {
            ui.label(RichText::new(text).color(MUTED));
        }
        // A small lamp: lit on the cable, an outline over the dongle, dark without a keyboard.
        let (rect, _) = ui.allocate_exact_size(square(8.0), egui::Sense::hover());
        let lit = switch(ui.ctx(), Id::unique("lamp"), self.link.works(), 0.4);
        let ring = switch(ui.ctx(), Id::unique("lamp-ring"), self.link == Link::Dongle, 0.4);
        ui.painter().rect_filled(rect, 2, LINE.lerp_to_gamma(TEXT, lit).gamma_multiply(1.0 - ring));
        ui.painter().rect_stroke(rect, 2, Stroke::new(1.5, TEXT.gamma_multiply(ring)), StrokeKind::Inside);
    }

    /// Starts over with the real keyboard or with an example.
    fn switch(&mut self, ctx: &egui::Context, demo: Option<Example>) {
        self.finish();
        let store = if demo.is_some() { demo_store() } else { Store::open() };
        let update = std::mem::replace(&mut self.update, Updater::of(None, None));
        *self = App::new(ctx, store, demo, None);
        self.update = update;
    }

    fn welcome(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() / 2.0 - 220.0).max(20.0));
            sign(ui, 116.0, self.pressed(ui.ctx()).max(self.inviting(ui.ctx())));
            ui.add_space(22.0);
            if let Some(t) = self.trouble.clone() {
                self.explain(ui, &t);
                return;
            }
            headline(ui, tr("Подключите клавиатуру кабелем", "Connect the keyboard by cable"));
            let text = match self.link {
                Link::Dongle => tr(
                    "Донгл виден, но с заводской прошивкой он передаёт только нажатия. Один раз подключите кабель и переведите переключатель в режим кабеля. Если в клавиатуре прошивка Fidoo, просто нажмите на ней любую клавишу.",
                    "The dongle is here, but with the factory firmware it carries key presses only. Plug the cable in once and set the switch to cable mode. If the keyboard has the Fidoo firmware, just press any key on it.",
                ),
                _ => tr(
                    "Переключатель на клавиатуре поставьте в режим кабеля. Fidoo сама найдёт её и прочитает раскладку. При подключении в клавиатуру ничего не записывается.",
                    "Set the switch on the keyboard to cable mode. Fidoo finds it and reads the keymap. Nothing is written to the keyboard when it connects.",
                ),
            };
            paragraph(ui, text);
            ui.add_space(30.0);
            muted(ui, tr("Или посмотрите на примере", "Or look at an example"));
            let boards = Board::all().map(Board::new);
            ui.allocate_ui_with_layout(vec2(396.0, 40.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                for b in boards {
                    if quiet(ui, b.name).clicked() {
                        self.switch(ui.ctx(), Some(Example { model: b.model, fidoo: b.model == Model::Qk61V2 }));
                    }
                }
            });
        });
    }

    /// While the app waits for a keyboard, the big key on the start screen presses itself now and then.
    fn inviting(&self, ctx: &egui::Context) -> f32 {
        const EVERY: f32 = 2.6;
        if motion::is_calm() || self.trouble.is_some() {
            return 0.0;
        }
        let t = (ctx.input(|i| i.time) % EVERY as f64) as f32;
        ctx.request_repaint_after(Duration::from_secs_f32(if t < 0.5 { 0.0 } else { EVERY - t }));
        match t {
            0.0..0.08 => t / 0.08,
            0.08..0.2 => 1.0,
            0.2..0.5 => 1.0 - ease((t - 0.2) / 0.3),
            _ => 0.0,
        }
    }

    fn explain(&mut self, ui: &mut Ui, t: &Trouble) {
        match t {
            Trouble::TooOld(v) => {
                headline(ui, tr("Прошивка слишком старая", "The firmware is too old"));
                let text = tr("Fidoo понимает протокол VIA с версии 11. Здесь версия", "Fidoo needs VIA protocol 11 or newer. This one has");
                paragraph(ui, &format!("{text} {v}."));
            }
            Trouble::NoAccess { dongle, why } if cfg!(target_os = "linux") => {
                headline(ui, blocked(*dongle));
                paragraph(ui, tr(
                    "Это нужно один раз. Система спросит пароль, и программа сразу увидит клавиатуру.",
                    "This is needed once. The system asks for the password, and the app sees the keyboard at once.",
                ));
                ui.add_space(8.0);
                self.allow(ui);
                ui.add_space(14.0);
                muted(ui, tr("Или выполните это в терминале:", "Or run this in a terminal:"));
                ui.add(Label::new(RichText::new(access::command()).monospace()).wrap().selectable(true));
                if quiet(ui, tr("Скопировать команду", "Copy the command")).clicked() {
                    ui.ctx().copy_text(access::command());
                }
                muted(ui, why);
            }
            _ => {
                headline(ui, tr("Клавиатура занята", "The keyboard is busy"));
                paragraph(ui, tr(
                    "Закройте VIA и вкладки с ней, затем подключите кабель заново.",
                    "Close VIA and its browser tabs, then plug the cable in again.",
                ));
            }
        }
    }

    /// The button that lets the app in on Linux.
    fn allow(&mut self, ui: &mut Ui) {
        if let Some(answer) = self.allowing.as_ref().map(|a| a.try_recv()) {
            match answer {
                Err(TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr("Жду пароль…", "Waiting for the password…"));
                    });
                    return;
                }
                Ok(Ok(())) => self.say(tr(
                    "Доступ открыт. Если связи нет, выньте донгл или кабель и вставьте снова",
                    "Access is open. If there is still no link, plug the dongle or the cable in again",
                ), false),
                Ok(Err(e)) => self.say(&format!("{} {e}", tr("Не вышло:", "Failed:")), true),
                Err(TryRecvError::Disconnected) => {}
            }
            self.allowing = None;
        }
        if primary(ui, tr("Разрешить доступ", "Allow access")).clicked() {
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                // The window may be closed by then.
                let _ = tx.send(access::allow());
                ctx.request_repaint();
            });
            self.allowing = Some(rx);
        }
    }

    /// Whether the keyboard has an older build of the Fidoo firmware than the app and the user may want to hear of it.
    fn has_news(&self, work: &Work) -> bool {
        work.draft.base().fidoo.is_some_and(|f| f.is_outdated())
            && self.settings.later != Some(own_date())
            && self.device.install.is_none()
            && self.has_firmware()
    }

    /// Whether the app stays closed until the Fidoo firmware is in the keyboard.
    fn needs_firmware(&self, work: &Work) -> bool {
        work.board.model == Model::Qk61V2 && work.draft.base().fidoo.is_none() && !self.settings.open && self.has_firmware()
    }

    /// The first thing that the owner of a QK61 V2 sees, and the only one until the firmware is in.
    fn first_steps(&mut self, ui: &mut Ui, work: &Work) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() / 2.0 - 250.0).max(20.0));
            sign(ui, 116.0, self.pressed(ui.ctx()).max(self.inviting(ui.ctx())));
            ui.add_space(22.0);
            if let Some(t) = self.trouble.clone() {
                self.explain(ui, &t);
                return;
            }
            let free = self.device.install.is_none();
            if self.link != Link::Cable {
                headline(ui, tr("Подключите клавиатуру кабелем", "Connect the keyboard by cable"));
                paragraph(ui, tr(
                    "Осталось поставить прошивку Fidoo, а она ставится только по кабелю. Переключатель на клавиатуре поставьте в режим кабеля.",
                    "The Fidoo firmware is all that is missing, and it goes in over the cable only. Set the switch on the keyboard to cable mode.",
                ));
                // Only an installation that was cut off leaves a keyboard that does not start.
                if self.settings.flashing.is_some() {
                    ui.add_space(26.0);
                    muted(ui, tr("Кабель вставлен, а клавиатура молчит?", "The cable is in, but the keyboard is silent?"));
                    if quiet(ui, tr("Поставить прошивку ещё раз", "Install the firmware again")).clicked() && free {
                        self.install(ui.ctx(), Kind::Fidoo);
                    }
                }
                return;
            }
            headline(ui, tr("Поставьте прошивку Fidoo", "Install the Fidoo firmware"));
            paragraph(ui, tr(
                "С ней открывается вся программа: 56 новых режимов, игры, рисунки, время сна и настройка через донгл. Раскладка, макросы и подсветка сначала сохранятся, а потом вернутся на место.",
                "It opens the whole app: 56 new modes, games, drawings, sleep times and settings over the dongle. The keymap, macros and lighting are saved first and come back afterwards.",
            ));
            ui.add_space(22.0);
            if primary(ui, tr("Это QK61 V2, установить", "It is a QK61 V2, install")).clicked() && free {
                self.install(ui.ctx(), Kind::Fidoo);
            }
            ui.add_space(14.0);
            muted(ui, tr(
                "Прошивка своя, не от CIDOO, и пока пробная. Заводскую можно вернуть в настройках.",
                "The firmware is our own, not CIDOO's, and still a trial build. The factory's can be brought back in the settings.",
            ));
            if let Some(text) = only_older(work) {
                muted(ui, text);
            }
            ui.add_space(22.0);
            muted(ui, tr(
                "У QK61 V2 справа индикатор из трёх огоньков. Если его нет, ставить эту прошивку нельзя.",
                "A QK61 V2 has an indicator of three lights on the right. Without it, this firmware must not go in.",
            ));
            if link(ui, tr("У меня первая QK61", "Mine is the first QK61")).clicked() && free {
                self.settings.open = true;
                self.keep_settings();
            }
        });
    }

    /// Why there is no link, or that there is a newer firmware. Stands above the pages.
    fn notice(&mut self, ui: &mut Ui) {
        let (text, blocked) = match &self.trouble {
            Some(Trouble::NoAccess { dongle, .. }) if cfg!(target_os = "linux") => (blocked(*dongle).to_owned(), true),
            Some(Trouble::TooOld(v)) => (format!("{} {v}", tr("Прошивка слишком старая, протокол VIA", "The firmware is too old, VIA protocol")), false),
            Some(_) => (tr("Клавиатура занята: закройте VIA и вкладки с ней", "The keyboard is busy: close VIA and its browser tabs").to_owned(), false),
            None => (tr("Для клавиатуры есть новая прошивка Fidoo", "There is a newer Fidoo firmware for the keyboard").to_owned(), false),
        };
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new(text).font(strong(14.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if blocked {
                    self.allow(ui);
                    if quiet(ui, tr("Скопировать команду", "Copy the command")).clicked() {
                        ui.ctx().copy_text(access::command());
                    }
                } else if self.trouble.is_none() {
                    if primary(ui, tr("Обновить", "Update")).clicked() {
                        self.install(ui.ctx(), Kind::Fidoo);
                    }
                    if quiet(ui, tr("Позже", "Later")).clicked() {
                        self.settings.later = Some(own_date());
                        self.keep_settings();
                    }
                }
            });
        });
    }

    /// `leaving` means that there is nothing left to write and the bar is on its way out.
    fn edits_bar(&mut self, ui: &mut Ui, work: &mut Work, leaving: bool) {
        let waiting = work.draft.waiting();
        let only_drawings = waiting == 0 && work.draft.light_edits() == (None, None);
        ui.horizontal_centered(|ui| {
            let text = if leaving {
                std::mem::take(&mut self.bar_text)
            } else if only_drawings {
                tr("Рисунки ещё не в клавиатуре", "The drawings are not in the keyboard yet").into()
            } else if waiting == 0 {
                tr("Подсветка, выбранная без кабеля, ещё не в клавиатуре", "Lighting picked without the cable is not in the keyboard yet").into()
            } else if is_russian() {
                let word = plural(waiting, "изменение", "изменения", "изменений");
                format!("{waiting} {word} в черновике, клавиатура пока прежняя")
            } else {
                format!("{waiting} unwritten {}, the keyboard is unchanged", if waiting == 1 { "edit" } else { "edits" })
            };
            ui.label(RichText::new(&text).font(strong(14.0)));
            self.bar_text = text;
            if leaving {
                return;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.writing {
                    ui.spinner();
                    ui.label(tr("Пишу и проверяю…", "Writing and checking…"));
                    return;
                }
                if self.asleep(work) {
                    let text = tr("Нажмите любую клавишу на клавиатуре, чтобы записать", "Press any key on the keyboard to write");
                    ui.label(RichText::new(text).color(MUTED));
                } else if !self.link.works() {
                    ui.label(RichText::new(tr("Подключите кабель, чтобы записать", "Plug in the cable to write")).color(MUTED));
                } else if primary(ui, tr("Записать в клавиатуру", "Write to the keyboard")).clicked() {
                    self.send_lights(work);
                    (self.asking, self.restoring) = (waiting > 0, false);
                    self.asked = work.draft.key_edits();
                }
                if !only_drawings && quiet(ui, tr("Сбросить", "Discard")).clicked() {
                    work.draft.discard();
                    if let Some(l) = work.draft.base().light {
                        work.draft.set_light(l);
                    }
                    if let Some(l) = work.draft.base().lamp {
                        work.draft.set_lamp(l);
                    }
                }
            });
        });
    }

    /// Shows what is about to change and asks once more.
    fn ask(&mut self, ctx: &egui::Context, work: &Work) {
        let id = Id::unique("write");
        let shown = switch(ctx, id.with("shown"), self.asking, if self.asking { 0.2 } else { 0.12 });
        if shown == 0.0 && !self.asking {
            return;
        }
        let keys = self.asked.clone();
        let names = work.names();
        let layers = work.draft.base().layers.len();
        let answer = dialog(ctx, id, shown, 520.0, |ui| {
            if self.restoring {
                title(ui, tr("Вернуть раскладку?", "Bring the keymap back?"));
                muted(ui, tr(
                    "После прошивки раскладка в клавиатуре другая. В списке то, что вернётся из копии, снятой перед прошивкой. Нынешняя раскладка сначала тоже сохранится в копию.",
                    "After the flashing the keyboard has another keymap. The list shows what comes back from the copy made before. The current keymap is saved as a copy first too.",
                ));
            } else {
                title(ui, tr("Записать в клавиатуру?", "Write to the keyboard?"));
                muted(ui, tr(
                    "Изменится только то, что в списке. Нынешняя раскладка сначала сохранится в копию.",
                    "Only what is listed changes. The current keymap is saved as a copy first.",
                ));
            }
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(270.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                for (p, code) in &keys {
                    let was = work.draft.base().get(*p).unwrap_or_default();
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(54.0, 36.0), egui::Sense::hover());
                        let legend = work.key_name(p.spot);
                        Cap { legend: &legend, mood: Mood::of(Tone::Grey) }.paint(ui.painter(), rect);
                        let (rect, _) = ui.allocate_exact_size(vec2(92.0, 36.0), egui::Sense::hover());
                        let layer = layer_name(p.layer as usize, layers);
                        ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, layer, normal(13.0), MUTED);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(names.describe(*code));
                            ui.label(RichText::new(names.describe(was)).color(MUTED).size(12.5).strikethrough());
                        });
                    });
                }
                if work.draft.macro_edit().is_some() {
                    ui.label(tr("Макросы тоже изменятся.", "The macros change too."));
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let yes = primary(ui, if self.restoring { tr("Вернуть", "Bring back") } else { tr("Записать", "Write") }).clicked();
                let no = quiet(ui, tr("Не сейчас", "Not now")).clicked();
                (yes, no)
            })
            .inner
        });
        let (yes, no) = answer.inner;
        if !self.asking {
            return;
        }
        if yes {
            self.writing = true;
            self.order(Order::Write { keys, macros: work.draft.macro_edit(), switches: false });
        }
        if yes || no || answer.should_close() || !self.link.works() {
            self.asking = false;
        }
    }

    /// `bar` is the height that the bar with edits takes at the moment.
    fn body(&mut self, ui: &mut Ui, work: &mut Work, bar: f32) {
        let behind = self.turns.0 - follow(ui.ctx(), Id::unique("turns"), self.turns.0, 0.24);
        let part = (1.0 - behind).clamp(0.0, 1.0);
        // The next page comes from the side its tab is on.
        let side = vec2(18.0 * self.turns.1, 0.0);
        match self.page {
            Page::Macros => enter(ui, part, side, |ui| self.macro_page(ui, work)),
            Page::Presets => enter(ui, part, side, |ui| self.preset_page(ui, work)),
            Page::Device => enter(ui, part, side, |ui| self.device_page(ui, work)),
            Page::About => enter(ui, part, side, |ui| self.about_page(ui)),
            Page::Light | Page::Keys => {
                let room = ui.available_size();
                // The keyboard does not change its size when the bar comes and goes.
                let width = keyboard::width_for_height(&work.board, (room.y + bar - EDITS) * 0.5).min(room.x);
                let left = (room.x - width) / 2.0;
                let layers = self.page == Page::Keys;
                // Both pages share one keyboard, so it stays and only the rest changes.
                let shared = matches!(self.page_before, Page::Light | Page::Keys);
                let (whole, rest) = if shared { (1.0, part) } else { (part, 1.0) };
                enter(ui, whole, side, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.add_space(left);
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            let top = ui.cursor().top();
                            if layers {
                                enter(ui, rest, vec2(0.0, 0.0), |ui| self.layer_tabs(ui, work));
                            }
                            let gap = follow(ui.ctx(), Id::unique("keyboard-top"), if layers { 42.0 } else { 8.0 }, 0.24);
                            ui.add_space(top + gap - ui.cursor().top());
                            if layers { self.key_editor(ui, work, width) } else { self.glowing_keyboard(ui, work, width) }
                        });
                    });
                    ui.add_space(14.0);
                    enter(ui, rest, side, |ui| if layers { self.keys_panel(ui, work) } else { self.light_panel(ui, work) });
                });
            }
        }
    }

    /// How far the wave of light has got, while there is one.
    pub fn wave(&self, ctx: &egui::Context) -> Option<f32> {
        progress(ctx, self.wave, 0.9)
    }

    pub fn shows_page(&self, page: Page) -> bool {
        self.page == page
    }

    /// Only a picture is being taken.
    pub fn is_posing(&self) -> bool {
        self.shot.is_some()
    }

    /// Whether any key is down, as far as the window hears about it.
    pub fn is_key_down(&self) -> bool {
        !self.down.is_empty()
    }

    /// Keys of the board that are down right now.
    pub fn held(&self, work: &Work) -> Vec<usize> {
        work.held(&self.down)
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let Some(t) = &self.toast else { return };
        let left = t.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.toast = None;
            return;
        }
        // It comes up from the bottom edge and goes back there.
        let (age, left) = (t.since.elapsed().as_secs_f32(), left.as_secs_f32());
        let shown = if motion::is_calm() { 1.0 } else { ease(age / 0.22).min(ease(left / 0.18)) };
        ctx.request_repaint_after(Duration::from_secs_f32(if shown < 1.0 { 0.0 } else { (left - 0.18).max(0.0) }));
        let place = egui::Area::new(Id::unique("toast")).fade_in(false).order(egui::Order::Foreground);
        place.anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -80.0 + 26.0 * (1.0 - shown))).show(ctx, |ui| {
            ui.multiply_opacity(shown);
            let (fill, ink) = if t.bad { (RED, INK) } else { (TEXT, INK) };
            Frame::new().fill(fill).corner_radius(6).inner_margin(vec2(16.0, 10.0)).show(ui, |ui| {
                ui.label(RichText::new(&t.text).font(strong(14.0)).color(ink));
            });
        });
    }
}

fn blocked(dongle: bool) -> &'static str {
    if dongle {
        tr("Система не пускает программу к донглу", "The system keeps the app away from the dongle")
    } else {
        tr("Система не пускает программу к клавиатуре", "The system keeps the app away from the keyboard")
    }
}

fn headline(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(strong(28.0)));
    ui.add_space(4.0);
}

fn paragraph(ui: &mut Ui, text: &str) {
    ui.scope(|ui| {
        ui.set_max_width(560.0);
        let job = egui::text::LayoutJob::simple(text.into(), normal(15.0), MUTED, 560.0);
        ui.add(Label::new(egui::text::LayoutJob { halign: egui::Align::Center, ..job }));
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }

    /// The equaliser goes on while the window is minimised, also with a keyboard that was unplugged for a while.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().visible() == Some(false)) {
            self.listen_to_worker(ctx);
            if let Some(work) = self.work.take() {
                self.attend(&work);
                self.work = Some(work);
            }
        }
    }

    /// Nobody's mouse gets into the pictures of the app.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        if self.shot.is_some() {
            input.events.clear();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.finish();
        self.update.hand_over();
    }
}

impl App {
    #[cfg(test)]
    pub fn work(&self) -> Option<&Work> {
        self.work.as_ref()
    }

    /// Puts this light on the keys as a click on it does.
    #[cfg(test)]
    pub fn show_mode(&mut self, source: Source) {
        let mut work = self.work.take().unwrap();
        let mut light = self.light.keys(&work);
        self.change(&mut light, source, false);
        self.light_keys(&mut work, light);
        self.work = Some(work);
    }

    #[cfg(test)]
    pub fn work_mut(&mut self) -> &mut Work {
        self.work.as_mut().unwrap()
    }

    pub fn go(&mut self, page: Page) {
        if page != self.page {
            self.turns = (self.turns.0 + 1.0, if page as u8 > self.page as u8 { 1.0 } else { -1.0 });
            self.page_before = std::mem::replace(&mut self.page, page);
        }
    }

    /// Remembers which keys are down, as far as the window hears about them.
    fn watch_keys(&mut self, ctx: &egui::Context) {
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    egui::Event::Key { key, physical_key, pressed, .. } => {
                        let Some(code) = usb_code(physical_key.unwrap_or(*key)) else { continue };
                        self.down.retain(|c| *c != code);
                        if *pressed {
                            self.down.push(code);
                        }
                    }
                    egui::Event::WindowFocused(false) => self.down.clear(),
                    _ => {}
                }
            }
        });
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.listen_to_loader(&ctx);
        self.listen_to_worker(&ctx);
        self.watch_keys(&ctx);
        self.tend_update(&ctx);
        self.contents(ui, &ctx);
        window::edges(ui);
        // Half a firmware is none, and the loader would have to be opened once more.
        let writing = self.device.install.as_ref().is_some_and(|j| j.stage == Stage::Writing);
        if writing && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.say(tr("Прошивка ещё записывается, окно закроется после неё", "The firmware is still being written, close the window afterwards"), true);
        }
        self.show_toast(&ctx);
        self.after_frame(&ctx);
    }

    fn contents(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let top = Frame::new().fill(BACK).inner_margin(Margin { left: 24, ..Margin::ZERO });
        Panel::top("top").exact_size(64.0).show_separator_line(false).frame(top).show(ui, |ui| self.top_bar(ui));

        let Some(mut work) = self.work.take() else {
            let frame = Frame::new().fill(BACK).inner_margin(Margin::symmetric(24, 0));
            egui::CentralPanel::default().frame(frame).show(ui, |ui| match self.page {
                Page::About => self.about_page(ui),
                _ => self.welcome(ui),
            });
            return;
        };
        work.vendor = numbering(&work.board, work.draft.base(), self.settings.new_firmware && self.demo.is_none());
        if self.needs_firmware(&work) {
            let frame = Frame::new().fill(BACK).inner_margin(Margin::symmetric(24, 0));
            egui::CentralPanel::default().frame(frame).show(ui, |ui| match self.page {
                Page::About => self.about_page(ui),
                _ => self.first_steps(ui, &work),
            });
            self.install_dialog(ctx, &mut work);
            self.work = Some(work);
            return;
        }
        self.attend(&work);
        if self.trouble.is_some() || self.has_news(&work) {
            let frame = Frame::new().fill(PANEL).inner_margin(Margin::symmetric(24, 0));
            Panel::top("notice").exact_size(EDITS).show_separator_line(false).frame(frame).show(ui, |ui| self.notice(ui));
        }
        let light = work.draft.light_edits() != (None, None) || !work.unsent().is_empty();
        // A keyboard that is only asleep gets the light by itself.
        let edited = work.draft.waiting() > 0 || light && !self.asleep(&work);
        let bar = (EDITS * switch(ctx, Id::unique("edits"), edited, if edited { 0.24 } else { 0.16 })).round();
        if bar > 0.0 {
            let panel = Panel::bottom("edits").exact_size(bar).show_separator_line(false).frame(Frame::new().fill(PANEL));
            panel.show(ui, |ui| {
                // The content has its full height from the start and comes up together with the edge of the bar.
                let whole = Rect::from_min_size(ui.max_rect().min, vec2(ui.max_rect().width(), EDITS));
                let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(whole.shrink2(vec2(24.0, 0.0))));
                self.edits_bar(&mut inside, &mut work, !edited);
            });
        }
        let frame = Frame::new().fill(BACK).inner_margin(Margin { left: 24, right: 24, top: 4, bottom: 18 });
        egui::CentralPanel::default().frame(frame).show(ui, |ui| self.body(ui, &mut work, bar));
        self.ask(ctx, &work);
        self.install_dialog(ctx, &mut work);
        self.share_dialog(ctx, &mut work);
        let alone = self.device.install.is_none() && !self.asking && self.sharing.as_ref().is_none_or(|s| s.leaving);
        if alone {
            self.take_dropped(ctx, &work);
        }
        let typing = ctx.memory(|m| m.focused().is_some());
        let shortcut = !typing && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
        if std::mem::take(&mut self.undo) || shortcut {
            work.draft.undo();
        }
        let catching = match self.page {
            Page::Keys => self.keys.is_listening(),
            Page::Macros => self.macros.is_listening(),
            _ => false,
        };
        if !typing && !catching && alone && let Some(n) = digit(ctx) {
            self.put_on(&mut work, Which::Mine(n));
        }
        self.work = Some(work);
    }
}

/// A light around a button that swells up now and then.
fn glow(ctx: &egui::Context, rect: Rect) -> egui::Shape {
    const EVERY: f32 = 3.0;
    const SWELLS: f32 = 1.4;
    let t = (ctx.input(|i| i.time) % EVERY as f64) as f32;
    let part = if motion::is_calm() || t > SWELLS { 0.0 } else { (t / SWELLS * std::f32::consts::PI).sin() };
    if !motion::is_calm() {
        if t > SWELLS {
            ctx.request_repaint_after(Duration::from_secs_f32(EVERY - t));
        } else {
            animate(ctx);
        }
    }
    let color = TEXT.gamma_multiply(0.22 + 0.3 * part);
    egui::Shadow { offset: [0, 0], blur: 14 + (8.0 * part) as u8, spread: 0, color }.as_shape(rect, 6).into()
}

/// Ctrl and a digit, counted from zero.
fn digit(ctx: &egui::Context) -> Option<usize> {
    use egui::Key::*;
    let keys = [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9];
    ctx.input_mut(|i| keys.into_iter().position(|k| i.consume_key(egui::Modifiers::COMMAND, k)))
}

/// What the app says when a preset is on.
pub fn on(name: &str) -> String {
    if is_russian() { format!("Включён пресет «{name}»") } else { format!("“{name}” is on") }
}

pub fn start(ctx: &egui::Context, demo: Option<Example>, store: &Store) -> Worker {
    let ctx = ctx.clone();
    worker::start(demo, store.clone(), move || ctx.request_repaint())
}

/// The charge as a small battery with the number beside it. The row runs from right to left.
fn battery(ui: &mut Ui, percent: u8, charging: bool) {
    let text = if charging { format!("{percent}% +") } else { format!("{percent}%") };
    let low = percent < 15 && !charging;
    ui.label(RichText::new(text).color(if low { RED } else { MUTED }));
    let (rect, _) = ui.allocate_exact_size(vec2(25.0, 12.0), egui::Sense::hover());
    let body = Rect::from_min_size(rect.min, vec2(22.0, 12.0));
    let p = ui.painter();
    p.rect_stroke(body, 3, Stroke::new(1.5, MUTED), StrokeKind::Inside);
    p.rect_filled(Rect::from_min_size(body.right_center() + vec2(1.0, -2.5), vec2(2.0, 5.0)), 1, MUTED);
    let full = body.shrink(3.5);
    let inside = Rect::from_min_size(full.min, vec2(full.width() * percent as f32 / 100.0, full.height()));
    p.rect_filled(inside, 1, if low { RED } else { TEXT });
}

/// The example never touches the files of the real keyboard.
pub fn demo_store() -> Store {
    Store::at(std::env::temp_dir().join("fidoo-example"))
}

/// Opens a folder or a web page with the system's own program.
pub fn open_outside(what: &OsStr) {
    let program = if cfg!(windows) { "explorer" } else { "xdg-open" };
    // Nothing sensible can be done when the system has no file manager.
    let _ = std::process::Command::new(program).arg(what).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Model;
    use crate::drawing::Start;

    #[test]
    fn drawings_from_another_computer_are_taken_over_and_deleted_ones_stay_deleted() {
        let board = Board::new(Model::Qk61V2);
        let keys = board.keys.len();
        let picture = |s: Start| s.picture(&Board::new(Model::Qk61V2));
        let base = |pictures: Vec<Vec<u8>>| Snapshot {
            keyboard: board.id.into(),
            protocol: 12,
            version: None,
            date: String::new(),
            layers: crate::keycodes::default_layers(&board),
            knobs: vec![],
            light: None,
            lamp: None,
            macros: vec![],
            macro_count: 0,
            fidoo: Some(Fidoo { slots: 8, ..Default::default() }),
            pictures,
        };
        let mut pictures = vec![vec![]; SLOTS];
        pictures[1] = picture(Start::Neon).bytes(keys);
        pictures[2] = picture(Start::Ocean).bytes(keys);
        pictures[3] = vec![1, 2, 3];
        let mut drawings = vec![None; SLOTS];
        drawings[2] = Some(Drawing { name: "Mine".into(), picture: picture(Start::Sunset), keys });
        let store = store::temporary("work");
        store.save_drawings("qk61-v2", &drawings).unwrap();
        let mut work = Work::new(Board::new(Model::Qk61V2), base(pictures.clone()), Edits::default(), &store);

        let mut emptied = work.draft.base().clone();
        assert!(!work.adopt(Some(&emptied)), "place 1 was full before, so it has been cleared here");
        assert_eq!(work.unsent(), [1, 2, 3]);
        emptied.pictures[1].clear();
        assert!(work.adopt(Some(&emptied)));
        assert_eq!(work.drawing(1).map(|d| d.picture), Some(picture(Start::Neon)));
        assert_eq!(work.drawing(2).map(|d| d.name.as_str()), Some("Mine"), "nothing here gets replaced");
        assert_eq!((work.drawing(3), work.unsent()), (None, vec![2, 3]), "bytes of another length are no drawing");
    }
}
