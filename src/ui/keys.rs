//! Keymap editor. Every change lands in the draft; the keyboard is written only from the bar below.

use super::keyboard::{self, Hand, Look, Scene};
use super::theme::*;
use crate::app::{App, Work};
use crate::draft::{Place, Spot};
use crate::i18n::tr;
use crate::keycodes::{self as kc, Action, Codec, Group, Names, TYPING_ROWS, layer_name};
use crate::via::Fidoo;
use crate::worker::Order;
use eframe::egui::{self, Id, Rect, RichText, Sense, Ui, pos2, vec2};

pub struct KeysPage {
    layer: u8,
    spot: Option<Spot>,
    group: Group,
    query: String,
    listening: bool,
    /// Modifiers seen while listening.
    held: u8,
}

impl Default for KeysPage {
    fn default() -> Self {
        KeysPage { layer: 0, spot: None, group: Group::Typing, query: String::new(), listening: false, held: 0 }
    }
}

impl KeysPage {
    pub fn select(&mut self, spot: Spot) {
        self.spot = Some(spot);
    }

    /// Shows the bottom layer that the keyboard types from, unless an Fn layer is on the screen.
    pub fn follow(&mut self, mac: Option<bool>) {
        if self.layer < 2 {
            self.layer = (mac == Some(true)) as u8;
        }
    }

    /// The next key that is pressed goes into the keymap.
    pub fn is_listening(&self) -> bool {
        self.listening
    }

    /// Opens the picker at the given group.
    pub fn offer(&mut self, group: Group) {
        self.group = group;
        self.query.clear();
    }
}

/// What a key does while it is held down.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hold {
    Nothing,
    Mods(u8),
    Layer(u8),
}

/// The plain key inside an action, if it has one.
fn tap_of(a: Action) -> Option<u8> {
    match a {
        Action::Key(key) | Action::Combo { key, .. } | Action::HoldMod { key, .. } | Action::HoldLayer { key, .. } => {
            Some(key)
        }
        _ => None,
    }
}

fn hold_of(a: Action) -> Hold {
    match a {
        Action::HoldMod { mods, .. } => Hold::Mods(mods),
        Action::HoldLayer { layer, .. } => Hold::Layer(layer),
        _ => Hold::Nothing,
    }
}

/// Puts a new key in place and keeps what the old one did when held.
fn with_tap(codec: Codec, current: u16, new: u16) -> u16 {
    let Action::Key(key) = codec.decode(new) else { return new };
    if key >= 0xE0 {
        return new;
    }
    codec.encode(match codec.decode(current) {
        Action::HoldMod { mods, .. } => Action::HoldMod { mods, key },
        Action::HoldLayer { layer, .. } => Action::HoldLayer { layer, key },
        _ => Action::Key(key),
    })
}

fn with_hold(key: u8, hold: Hold) -> Action {
    match hold {
        Hold::Nothing | Hold::Mods(0) => Action::Key(key),
        Hold::Mods(mods) => Action::HoldMod { mods, key },
        Hold::Layer(layer) => Action::HoldLayer { layer, key },
    }
}

/// The layer that shows through where this one is transparent.
fn below(layer: u8, layers: usize) -> Option<u8> {
    match (layer, layers) {
        (0, _) => None,
        (2 | 3, 4) => Some(layer - 2),
        _ => Some(0),
    }
}

impl App {
    fn place(&self, spot: Spot) -> Place {
        Place { layer: self.keys.layer, spot }
    }

    pub fn layer_tabs(&mut self, ui: &mut Ui, work: &mut Work) {
        let layers = work.draft.base().layers.len();
        let fidoo = work.draft.base().fidoo;
        let mode = fidoo.and_then(|f| f.mac).filter(|_| layers == 4);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 22.0;
            let row = Tabs::new(ui, "layers", 14.0);
            for l in 0..layers {
                let r = row.tab(ui, &layer_name(l, layers), self.keys.layer as usize == l);
                if work.draft.layer_changes(l) > 0 {
                    let mark = Rect::from_center_size(r.rect.right_top() + vec2(5.0, 9.0), square(5.0));
                    ui.painter().rect_filled(mark, 1, TEXT);
                }
                if r.clicked() {
                    self.keys.layer = l as u8;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let (Some(mac), Some(f)) = (mode, fidoo) {
                    let text = if mac {
                        tr("Включить режим Windows", "Switch to the Windows mode")
                    } else {
                        tr("Включить режим Mac", "Switch to the Mac mode")
                    };
                    let hint = tr(
                        "У клавиатуры два режима, и в каждом свой нижний слой: Windows или Mac.",
                        "The keyboard has two modes, each with its own bottom layer: Windows or Mac.",
                    );
                    if link(ui, text).on_hover_text(hint).clicked() {
                        work.draft.refresh(Fidoo { mac: Some(!mac), ..f });
                        self.keys.follow(Some(!mac));
                        self.send_extra(work, Order::Layer { mac: !mac });
                    }
                }
                if work.draft.can_undo() && link(ui, tr("Отменить последнее", "Undo")).clicked() {
                    self.undo = true;
                }
                let hint = tr("Сохранить слои в файл для других", "Save the layers to a file for others");
                if link(ui, tr("Поделиться", "Share")).on_hover_text(hint).clicked() {
                    self.share_keys(work);
                }
            });
        });
    }

    pub fn key_editor(&mut self, ui: &mut Ui, work: &mut Work, width: f32) {
        let names = work.names();
        let layers = work.draft.base().layers.len();
        let base = below(self.keys.layer, layers);
        let (selected, layer) = (self.keys.spot, self.keys.layer);
        let places: Vec<Place> = {
            let cell = |k| Spot::Cell(work.board.cell(k) as u16);
            work.board.keys.iter().map(|k| Place { layer, spot: cell(k) }).collect()
        };
        let turned = matches!(selected, Some(Spot::KnobLeft | Spot::KnobRight));
        let held = self.held(work);
        let scene = Scene { hand: Hand::Moves, held: &held, wave: self.wave(ui.ctx()), ..Default::default() };
        let touched = keyboard::show(ui, &work.board, width, scene, |i| {
            let p = places[i];
            let code = work.draft.code(p);
            let through = code == kc::TRANSPARENT;
            let shown = match base {
                Some(layer) if through => work.draft.code(Place { layer, ..p }),
                _ => code,
            };
            let tone = if selected == Some(p.spot) || (turned && work.knob_press() == Some(p.spot)) {
                Tone::White
            } else if through || code == kc::NONE {
                Tone::Dim
            } else {
                Tone::Grey
            };
            Look { legend: names.legend(shown), tone, changed: work.draft.is_changed(p) }
        });
        if let Some(i) = touched.hovered {
            let text = names.describe(work.draft.code(places[i]));
            let id = ui.scope_id().with("tip");
            egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), id, egui::PopupAnchor::Pointer)
                .gap(14.0)
                .show(|ui| ui.label(text));
        }
        if let Some(i) = touched.clicked {
            self.keys.spot = Some(places[i].spot);
        }
        if let Some((from, to)) = touched.dropped {
            work.draft.swap(places[from], places[to]);
            self.keys.spot = Some(places[to].spot);
        }
    }

    pub fn keys_panel(&mut self, ui: &mut Ui, work: &mut Work) {
        self.listen(ui, work);
        let base = work.draft.base();
        let guess = base.layers.len() == 4 && base.fidoo.is_none_or(|f| f.mac.is_none());
        let size = ui.available_size();
        let side = 330.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui(vec2(side, size.y), |ui| {
                ui.set_width(side);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    let area = egui::ScrollArea::vertical().id_salt("key").auto_shrink(false);
                    area.show(ui, |ui| match self.keys.spot {
                        Some(spot) => self.inspector(ui, work, self.place(spot)),
                        None => help(ui, guess),
                    });
                });
            });
            ui.add_space(36.0);
            let rest = ui.available_width();
            ui.vertical(|ui| {
                ui.set_max_width(rest);
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                self.picker(ui, work);
            });
        });
    }

    fn inspector(&mut self, ui: &mut Ui, work: &mut Work, at: Place) {
        let names = work.names();
        let code = work.draft.code(at);
        let action = names.codec.decode(code);
        let turning = matches!(at.spot, Spot::KnobLeft | Spot::KnobRight);
        let turns = !work.draft.base().knobs.is_empty();
        if let Some(press) = work.knob_press().filter(|p| turns && (turning || *p == at.spot)) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 20.0;
                let row = Tabs::new(ui, "knob", 13.5);
                let parts = [
                    (Spot::KnobLeft, tr("Влево", "Left")),
                    (press, tr("Нажатие", "Press")),
                    (Spot::KnobRight, tr("Вправо", "Right")),
                ];
                for (spot, name) in parts {
                    if row.tab(ui, name, at.spot == spot).clicked() {
                        self.keys.spot = Some(spot);
                    }
                }
            });
        }
        ui.horizontal_top(|ui| {
            let legend = names.legend(code);
            let (rect, _) = ui.allocate_exact_size(vec2(66.0, 68.0), Sense::hover());
            Cap { legend: &legend, mood: Mood::of(Tone::White) }.paint(ui.painter(), rect);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(names.describe(code)).font(strong(16.0))).wrap());
                if work.draft.is_changed(at) {
                    let was = work.draft.base().get(at).unwrap_or_default();
                    ui.horizontal_wrapped(|ui| {
                        muted(ui, format!("{}: {}", tr("Было", "Was"), names.describe(was)));
                        if link(ui, tr("Вернуть", "Put back")).clicked() {
                            work.draft.restore(at);
                        }
                    });
                }
            });
        });

        if let Some(key) = tap_of(action).filter(|k| *k < 0xE0) {
            let layers = work.draft.base().layers.len();
            if let Some(a) = extras(ui, action, key, turning, at.layer, layers) {
                work.draft.set(&[(at, names.codec.encode(a))]);
            }
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(16.0, 6.0);
            let text = if self.keys.listening {
                tr("Жду нажатия…", "Press a key…")
            } else {
                tr("Задать нажатием", "Set by pressing")
            };
            let hint = tr("Нажмите на любой клавиатуре клавишу, которая здесь нужна", "Press the wanted key on any keyboard");
            if link(ui, text).on_hover_text(hint).clicked() {
                self.keys.listening = !self.keys.listening;
            }
            let main = tr("Как на основном слое", "Same as the main layer");
            if at.layer > 0 && code != kc::TRANSPARENT && link(ui, main).clicked() {
                work.draft.set(&[(at, kc::TRANSPARENT)]);
            }
            if code != kc::NONE && link(ui, tr("Отключить", "Disable")).clicked() {
                work.draft.set(&[(at, kc::NONE)]);
            }
        });
    }

    fn assign(&mut self, work: &mut Work, code: u16) {
        if let Some(spot) = self.keys.spot {
            let at = self.place(spot);
            let codec = work.codec();
            work.draft.set(&[(at, with_tap(codec, work.draft.code(at), code))]);
        }
        self.keys.listening = false;
    }

    /// Takes the next key press as the new action.
    fn listen(&mut self, ui: &mut Ui, work: &mut Work) {
        if !self.keys.listening {
            self.keys.held = 0;
        } else if let Some((mods, key)) = catch(ui, &mut self.keys.held) {
            let action = if mods == 0 { Action::Key(key) } else { Action::Combo { mods, key } };
            self.assign(work, work.codec().encode(action));
        }
    }

    fn picker(&mut self, ui: &mut Ui, work: &mut Work) {
        let names = work.names();
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(15.0, 0.0);
            let row = Tabs::new(ui, "actions", 13.5);
            for g in Group::ALL.into_iter().filter(|g| !names.is_empty(*g)) {
                if row.tab(ui, g.name(), self.keys.group == g && self.keys.query.is_empty()).clicked() {
                    self.keys.group = g;
                    self.keys.query.clear();
                }
            }
        });
        let hint = tr("Найти действие: громче, снимок экрана, F13", "Find an action: louder, print screen, F13");
        let search = egui::TextEdit::singleline(&mut self.keys.query).hint_text(hint).margin(vec2(10.0, 7.0));
        ui.add(search.desired_width(ui.available_width()));
        let enabled = self.keys.spot.is_some();
        egui::ScrollArea::vertical().id_salt("actions").auto_shrink(false).show(ui, |ui| {
            if !self.keys.query.trim().is_empty() {
                let found = names.search(&self.keys.query);
                if found.is_empty() {
                    muted(ui, tr("Ничего не нашлось. Попробуйте другое слово.", "Nothing found. Try another word."));
                }
                chosen = tiles(ui, &names, &found, enabled);
            } else if self.keys.group == Group::Typing {
                chosen = typing(ui, &names, enabled);
            } else if self.keys.group == Group::Navigation {
                chosen = caps(ui, &names, &names.group(Group::Navigation), enabled);
            } else {
                chosen = tiles(ui, &names, &names.group(self.keys.group), enabled);
            }
        });
        if let Some(code) = chosen {
            self.assign(work, code);
        }
    }
}

pub const MODS: [(u8, &str); 4] = [(kc::CTRL, "Ctrl"), (kc::SHIFT, "Shift"), (kc::ALT, "Alt"), (kc::WIN, "Win")];

/// Switches one modifier. Without modifiers the "right-hand" mark means nothing and is dropped.
fn switched(mods: u8, bit: u8) -> u8 {
    let m = mods ^ bit;
    if m & 0x0F == 0 { 0 } else { m }
}

/// What the key does besides typing itself: a second role when held, modifiers sent along with it.
fn extras(ui: &mut Ui, action: Action, key: u8, turning: bool, layer: u8, layers: usize) -> Option<Action> {
    let mut new = None;
    // A knob clicks, it cannot be held in a turned position.
    if !turning {
        let hold = hold_of(action);
        let held = if let Hold::Mods(m) = hold { m } else { 0 };
        muted(ui, tr("Если держать, работает как", "When held, works as"));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            if toggle(ui, tr("Обычная", "Plain"), hold == Hold::Nothing).clicked() {
                new = Some(with_hold(key, Hold::Nothing));
            }
            for (bit, name) in MODS {
                if toggle(ui, name, held & bit != 0).clicked() {
                    new = Some(with_hold(key, Hold::Mods(switched(held, bit))));
                }
            }
            for l in (1..layers.min(16)).filter(|l| *l != layer as usize) {
                let name = format!("{} {}", tr("Слой", "Layer"), layer_name(l, layers));
                if toggle(ui, &name, hold == Hold::Layer(l as u8)).clicked() {
                    new = Some(with_hold(key, Hold::Layer(l as u8)));
                }
            }
        });
    }
    let with = if let Action::Combo { mods, .. } = action { mods } else { 0 };
    muted(ui, tr("Нажимать вместе с", "Press together with"));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (bit, name) in MODS {
            if toggle(ui, name, with & bit != 0).clicked() {
                let mods = switched(with, bit);
                new = Some(if mods == 0 { Action::Key(key) } else { Action::Combo { mods, key } });
            }
        }
    });
    new
}

/// `guess` means that nobody knows from which of the two bottom layers the keyboard types.
fn help(ui: &mut Ui, guess: bool) {
    title(ui, tr("Выберите клавишу", "Pick a key"));
    ui.label(tr(
        "Щёлкните клавишу на клавиатуре сверху, затем действие справа.",
        "Click a key on the keyboard above, then an action on the right.",
    ));
    ui.add_space(4.0);
    muted(ui, tr("Перетащите одну клавишу на другую, и они поменяются местами.", "Drag one key onto another to swap them."));
    muted(ui, tr(
        "Клавиатура не меняется, пока вы не нажмёте «Записать в клавиатуру». Перед записью программа сама сохранит копию.",
        "The keyboard does not change until you press “Write to the keyboard”. The app saves a copy first.",
    ));
    if guess {
        muted(ui, tr(
            "У Windows и Mac свои слои, а печатает клавиатура только по одному. Если правка не сработала, сделайте её и на втором.",
            "Windows and Mac have layers of their own, and the keyboard types from only one. If an edit has no effect, make it on the other one too.",
        ));
    }
}

fn key_button(ui: &mut Ui, names: &Names, code: u16, size: egui::Vec2, enabled: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let legend = names.legend(code);
    let tone = if enabled { Tone::Grey } else { Tone::Dim };
    let id = Id::unique(("choice", code));
    let mood = Mood::follow(ui.ctx(), id, tone, enabled && r.hovered(), r.is_pointer_button_down_on());
    Cap { legend: &legend, mood }.paint(ui.painter(), rect.shrink(1.5));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, names.describe(code)));
    r.on_hover_text(names.describe(code)).clicked()
}

/// A whole small keyboard: letters are easier to find where they always are.
fn typing(ui: &mut Ui, names: &Names, enabled: bool) -> Option<u16> {
    let mut chosen = None;
    let unit = ((ui.available_width() - 4.0) / 15.0).min(48.0);
    let tall = ((ui.available_height() - 2.0) / 6.0).clamp(30.0, unit);
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    for row in TYPING_ROWS {
        ui.horizontal(|ui| {
            for (code, w) in row {
                if key_button(ui, names, *code, vec2(unit * w, tall), enabled) {
                    chosen = Some(*code);
                }
            }
        });
    }
    chosen
}

fn caps(ui: &mut Ui, names: &Names, codes: &[u16], enabled: bool) -> Option<u16> {
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(1.0, 1.0);
        for code in codes {
            if key_button(ui, names, *code, vec2(58.0, 44.0), enabled) {
                chosen = Some(*code);
            }
        }
    });
    chosen
}

/// Actions whose name says more than a keycap can.
fn tiles(ui: &mut Ui, names: &Names, codes: &[u16], enabled: bool) -> Option<u16> {
    let mut chosen = None;
    let width = ui.available_width() - 14.0;
    let columns = (width / 225.0).floor().max(1.0);
    let size = vec2(((width - (columns - 1.0) * 10.0) / columns).floor(), 46.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 6.0);
        for code in codes {
            let (rect, r) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
            let hovered = enabled && r.hovered();
            let legend = names.legend(*code);
            let key = Rect::from_min_size(rect.min + vec2(1.0, 1.0), vec2(62.0, 44.0));
            let tone = if enabled { Tone::Grey } else { Tone::Dim };
            let mood = Mood::follow(ui.ctx(), Id::unique(("choice", *code)), tone, hovered, r.is_pointer_button_down_on());
            Cap { legend: &legend, mood }.paint(ui.painter(), key);
            let ink = MUTED.lerp_to_gamma(TEXT, mood.hover);
            let mut job = egui::text::LayoutJob::simple(names.describe(*code), normal(12.5), ink, size.x - 76.0);
            job.wrap.max_rows = 2;
            let g = ui.painter().layout_job(job);
            ui.painter().galley(pos2(key.right() + 10.0, rect.center().y - g.size().y / 2.0), g, ink);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, names.describe(*code)));
            if r.clicked() {
                chosen = Some(*code);
            }
        }
    });
    chosen
}

/// Waits for a key press and hides it from the rest of the window. Returns the modifiers and the key.
/// A modifier pressed and released alone counts as a key of its own.
/// `held` keeps the modifiers that are down, one bit for each of the codes E0 to E7.
pub fn catch(ui: &Ui, held: &mut u8) -> Option<(u8, u8)> {
    use egui::Event::{Copy, Cut, Key, Paste, Text};
    let mut found = None;
    ui.input_mut(|i| {
        i.events.retain(|e| {
            let (hit, keep) = match e {
                Key { key, physical_key, pressed, repeat: false, modifiers, .. } => {
                    let code = usb_code(physical_key.unwrap_or(*key));
                    (code.and_then(|code| one_key(held, code, *pressed, *modifiers)), false)
                }
                // Ctrl+C and its neighbours arrive as commands instead of keys.
                Copy => (Some((kc::CTRL, 0x06)), false),
                Cut => (Some((kc::CTRL, 0x1B)), false),
                Paste(_) => (Some((kc::CTRL, 0x19)), false),
                Key { .. } | Text(_) => (None, false),
                _ => (None, true),
            };
            found = found.or(hit);
            keep
        });
    });
    if found.is_some() {
        *held = 0;
    }
    found
}

fn one_key(held: &mut u8, code: u8, pressed: bool, modifiers: egui::Modifiers) -> Option<(u8, u8)> {
    if code >= 0xE0 {
        let bit = 1 << (code - 0xE0);
        let alone = !pressed && *held & bit != 0;
        *held = if pressed { *held | bit } else { *held & !bit };
        return alone.then_some((0, code));
    }
    if !pressed {
        return None;
    }
    let (left, right) = (*held & 0x0F, *held >> 4);
    let known = [(modifiers.ctrl, kc::CTRL), (modifiers.shift, kc::SHIFT), (modifiers.alt, kc::ALT)];
    let mods = known.iter().filter(|m| m.0).fold(left | right, |all, m| all | m.1);
    let side = if left == 0 && right != 0 { kc::RIGHT } else { 0 };
    Some((mods | side, code))
}

/// USB keycode of a key reported by the window system.
pub fn usb_code(key: egui::Key) -> Option<u8> {
    use egui::Key::*;
    let name = key.name();
    if let [c @ b'A'..=b'Z'] = name.as_bytes() {
        return Some(c - b'A' + 0x04);
    }
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
        return match n {
            1..=12 => Some(0x39 + n),
            13..=24 => Some(0x5B + n),
            _ => None,
        };
    }
    Some(match key {
        Num1 => 0x1E,
        Num2 => 0x1F,
        Num3 => 0x20,
        Num4 => 0x21,
        Num5 => 0x22,
        Num6 => 0x23,
        Num7 => 0x24,
        Num8 => 0x25,
        Num9 => 0x26,
        Num0 => 0x27,
        Enter => 0x28,
        Escape => 0x29,
        Backspace => 0x2A,
        Tab => 0x2B,
        Space => 0x2C,
        Minus => 0x2D,
        Equals | Plus => 0x2E,
        OpenBracket => 0x2F,
        CloseBracket => 0x30,
        Backslash => 0x31,
        Semicolon => 0x33,
        Quote => 0x34,
        Backtick => 0x35,
        Comma => 0x36,
        Period => 0x37,
        Slash => 0x38,
        Insert => 0x49,
        Home => 0x4A,
        PageUp => 0x4B,
        Delete => 0x4C,
        End => 0x4D,
        PageDown => 0x4E,
        ArrowRight => 0x4F,
        ArrowLeft => 0x50,
        ArrowDown => 0x51,
        ArrowUp => 0x52,
        CapsLock => 0x39,
        PrintScreen => 0x46,
        ScrollLock => 0x47,
        Pause => 0x48,
        NumLock => 0x53,
        IntlBackslash => 0x64,
        ControlLeft => 0xE0,
        ShiftLeft => 0xE1,
        AltLeft => 0xE2,
        SuperLeft => 0xE3,
        ControlRight => 0xE4,
        ShiftRight => 0xE5,
        AltRight => 0xE6,
        SuperRight => 0xE7,
        LaunchMail => 0xB1,
        LaunchApp2 => 0xB2,
        LaunchApp1 => 0xB3,
        BrowserSearch => 0xB4,
        BrowserHome => 0xB5,
        BrowserBack => 0xB6,
        BrowserForward => 0xB7,
        BrowserStop => 0xB8,
        BrowserRefresh => 0xB9,
        BrowserFavorites => 0xBA,
        AudioVolumeMute => 0xA8,
        AudioVolumeUp => 0xA9,
        AudioVolumeDown => 0xAA,
        MediaTrackNext => 0xAB,
        MediaTrackPrevious => 0xAC,
        MediaStop => 0xAD,
        MediaPlayPause => 0xAE,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: Codec = Codec { version: 12 };

    #[test]
    fn choosing_a_new_key_keeps_the_hold_action() {
        let caps_ctrl = C.encode(Action::HoldMod { mods: kc::CTRL, key: 0x39 });
        assert_eq!(C.decode(with_tap(C, caps_ctrl, 0x29)), Action::HoldMod { mods: kc::CTRL, key: 0x29 });
        let space_fn = C.encode(Action::HoldLayer { layer: 2, key: 0x2C });
        assert_eq!(C.decode(with_tap(C, space_fn, 0x28)), Action::HoldLayer { layer: 2, key: 0x28 });
        assert_eq!(with_tap(C, caps_ctrl, 0xE0), 0xE0);
        assert_eq!(with_tap(C, caps_ctrl, 0x7820), 0x7820);
        assert_eq!(with_tap(C, 0x0106, 0x29), 0x29);
    }

    #[test]
    fn switching_off_the_last_modifier_leaves_a_plain_key() {
        let mods = switched(switched(kc::RIGHT | kc::CTRL, kc::ALT), kc::CTRL);
        assert_eq!(mods, kc::RIGHT | kc::ALT);
        assert_eq!(with_hold(4, Hold::Mods(switched(mods, kc::ALT))), Action::Key(4));
    }

    #[test]
    fn pressed_keys_map_to_usb_codes() {
        use egui::Key;
        let pairs = [(Key::A, 0x04), (Key::Z, 0x1D), (Key::F1, 0x3A), (Key::F12, 0x45), (Key::F13, 0x68), (Key::F24, 0x73)];
        for (key, code) in pairs {
            assert_eq!(usb_code(key), Some(code), "{key:?}");
        }
        assert_eq!(usb_code(Key::F25), None);
    }

    #[test]
    fn fn_layers_look_through_to_their_own_system() {
        assert_eq!([0, 1, 2, 3].map(|l| below(l, 4)), [None, Some(0), Some(0), Some(1)]);
    }
}
