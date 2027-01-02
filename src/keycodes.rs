//! QMK keycodes as things a person can read, pick and search for.

use crate::board::{Board, Model, Vendor};
use crate::i18n::{is_russian, tr};

pub const NONE: u16 = 0x0000;
pub const TRANSPARENT: u16 = 0x0001;
/// Erases the memory of the keyboard together with the keymap.
pub const ERASE: u16 = 0x7C03;
/// Esc that types a tilde together with Shift.
const GRAVE_ESC: u16 = 0x7C16;

/// The plain key that a short press of this code sends, if any.
pub fn typed(codec: Codec, code: u16) -> Option<u8> {
    match codec.decode(code) {
        _ if code == GRAVE_ESC => Some(0x29),
        Action::Key(key) | Action::Combo { key, .. } | Action::HoldMod { key, .. } | Action::HoldLayer { key, .. } => Some(key),
        _ => None,
    }
}

pub const CTRL: u8 = 0x01;
pub const SHIFT: u8 = 0x02;
pub const ALT: u8 = 0x04;
pub const WIN: u8 = 0x08;
/// Marks the modifiers as the right-hand ones.
pub const RIGHT: u8 = 0x10;

/// What a keycode does. `encode` and `decode` are exact inverses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Nothing,
    /// Falls through to the layer below.
    Transparent,
    Key(u8),
    /// One press sends a combination such as Ctrl+C.
    Combo { mods: u8, key: u8 },
    /// Tap sends the key, hold acts as a modifier.
    HoldMod { mods: u8, key: u8 },
    /// Tap sends the key, hold opens a layer.
    HoldLayer { layer: u8, key: u8 },
    LayerWhileHeld(u8),
    LayerToggle(u8),
    LayerSwitch(u8),
    LayerDefault(u8),
    LayerOnce(u8),
    LayerTapToggle(u8),
    ModOnce(u8),
    Macro(u8),
    Vendor(u8),
    Other(u16),
}

/// Keycode numbers that moved between VIA protocol versions.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Codec {
    pub version: u16,
}

impl Codec {
    fn macro_base(self) -> u16 {
        if self.version >= 12 { 0x7700 } else { 0x7702 }
    }

    fn vendor_base(self) -> u16 {
        if self.version >= 12 { 0x7E00 } else { 0x7F00 }
    }

    pub fn decode(self, code: u16) -> Action {
        let low = code as u8;
        let mods = (code >> 8) as u8 & 0x1F;
        let layer = low & 0x1F;
        let (macros, vendor) = (self.macro_base(), self.vendor_base());
        match code {
            NONE => Action::Nothing,
            TRANSPARENT => Action::Transparent,
            0x0002..=0x00FF => Action::Key(low),
            0x0100..=0x1FFF => Action::Combo { mods, key: low },
            0x2000..=0x3FFF => Action::HoldMod { mods, key: low },
            0x4000..=0x4FFF => Action::HoldLayer { layer: (code >> 8) as u8 & 0x0F, key: low },
            0x5200..=0x521F => Action::LayerSwitch(layer),
            0x5220..=0x523F => Action::LayerWhileHeld(layer),
            0x5240..=0x525F => Action::LayerDefault(layer),
            0x5260..=0x527F => Action::LayerToggle(layer),
            0x5280..=0x529F => Action::LayerOnce(layer),
            0x52A0..=0x52BF => Action::ModOnce(layer),
            0x52C0..=0x52DF => Action::LayerTapToggle(layer),
            c if (macros..macros + 16).contains(&c) => Action::Macro((c - macros) as u8),
            c if (vendor..vendor + 32).contains(&c) => Action::Vendor((c - vendor) as u8),
            c => Action::Other(c),
        }
    }

    pub fn encode(self, action: Action) -> u16 {
        match action {
            Action::Nothing => NONE,
            Action::Transparent => TRANSPARENT,
            Action::Key(k) => k as u16,
            Action::Combo { mods, key } => (mods as u16) << 8 | key as u16,
            Action::HoldMod { mods, key } => 0x2000 | (mods as u16) << 8 | key as u16,
            Action::HoldLayer { layer, key } => 0x4000 | (layer as u16) << 8 | key as u16,
            Action::LayerSwitch(l) => 0x5200 | l as u16,
            Action::LayerWhileHeld(l) => 0x5220 | l as u16,
            Action::LayerDefault(l) => 0x5240 | l as u16,
            Action::LayerToggle(l) => 0x5260 | l as u16,
            Action::LayerOnce(l) => 0x5280 | l as u16,
            Action::ModOnce(m) => 0x52A0 | m as u16,
            Action::LayerTapToggle(l) => 0x52C0 | l as u16,
            Action::Macro(n) => self.macro_base() + n as u16,
            Action::Vendor(n) => self.vendor_base() + n as u16,
            Action::Other(c) => c,
        }
    }
}

type Named = (u16, &'static str, &'static str, &'static str);

/// Keycode, keycap text, Russian and English description.
const BASIC: &[Named] = &[
    (0x28, "Enter", "Enter, ввод", "Enter"),
    (0x29, "Esc", "Esc, отмена", "Esc, cancel"),
    (0x2A, "Backspace", "Backspace, стереть слева", "Backspace, erase to the left"),
    (0x2B, "Tab", "Tab, табуляция", "Tab"),
    (0x2C, "Space", "Пробел", "Space"),
    (0x2D, "-", "Минус", "Minus"),
    (0x2E, "=", "Равно", "Equals"),
    (0x2F, "[", "Скобка [, буква Х", "Left bracket"),
    (0x30, "]", "Скобка ], буква Ъ", "Right bracket"),
    (0x31, "\\", "Обратная косая черта", "Backslash"),
    (0x33, ";", "Точка с запятой, буква Ж", "Semicolon"),
    (0x34, "'", "Кавычка, буква Э", "Quote"),
    (0x35, "`", "Тильда, буква Ё", "Grave accent"),
    (0x36, ",", "Запятая, буква Б", "Comma"),
    (0x37, ".", "Точка, буква Ю", "Dot"),
    (0x38, "/", "Косая черта", "Slash"),
    (0x39, "Caps", "Caps Lock", "Caps Lock"),
    (0x3A, "F1", "", ""),
    (0x3B, "F2", "", ""),
    (0x3C, "F3", "", ""),
    (0x3D, "F4", "", ""),
    (0x3E, "F5", "", ""),
    (0x3F, "F6", "", ""),
    (0x40, "F7", "", ""),
    (0x41, "F8", "", ""),
    (0x42, "F9", "", ""),
    (0x43, "F10", "", ""),
    (0x44, "F11", "", ""),
    (0x45, "F12", "", ""),
    (0x46, "PrtSc", "Print Screen, снимок экрана", "Print Screen, screenshot"),
    (0x47, "ScrLk", "Scroll Lock", "Scroll Lock"),
    (0x48, "Pause", "Pause, пауза", "Pause"),
    (0x49, "Ins", "Insert, вставка", "Insert"),
    (0x4A, "Home", "Home, в начало", "Home, to the start"),
    (0x4B, "PgUp", "Page Up, страница вверх", "Page Up"),
    (0x4C, "Del", "Delete, удалить", "Delete"),
    (0x4D, "End", "End, в конец", "End, to the end"),
    (0x4E, "PgDn", "Page Down, страница вниз", "Page Down"),
    (0x4F, "→", "Стрелка вправо", "Arrow right"),
    (0x50, "←", "Стрелка влево", "Arrow left"),
    (0x51, "↓", "Стрелка вниз", "Arrow down"),
    (0x52, "↑", "Стрелка вверх", "Arrow up"),
    (0x53, "NumLk", "Num Lock", "Num Lock"),
    (0x54, "Num /", "Цифровой блок: разделить", "Numpad divide"),
    (0x55, "Num *", "Цифровой блок: умножить", "Numpad multiply"),
    (0x56, "Num −", "Цифровой блок: минус", "Numpad minus"),
    (0x57, "Num +", "Цифровой блок: плюс", "Numpad plus"),
    (0x58, "Num Enter", "Цифровой блок: ввод", "Numpad Enter"),
    (0x59, "Num 1", "Цифровой блок", "Numpad"),
    (0x5A, "Num 2", "Цифровой блок", "Numpad"),
    (0x5B, "Num 3", "Цифровой блок", "Numpad"),
    (0x5C, "Num 4", "Цифровой блок", "Numpad"),
    (0x5D, "Num 5", "Цифровой блок", "Numpad"),
    (0x5E, "Num 6", "Цифровой блок", "Numpad"),
    (0x5F, "Num 7", "Цифровой блок", "Numpad"),
    (0x60, "Num 8", "Цифровой блок", "Numpad"),
    (0x61, "Num 9", "Цифровой блок", "Numpad"),
    (0x62, "Num 0", "Цифровой блок", "Numpad"),
    (0x63, "Num .", "Цифровой блок: точка", "Numpad dot"),
    (0x64, "ISO \\", "Дополнительная клавиша ISO", "Extra ISO key"),
    (0x65, "Menu", "Контекстное меню", "Context menu"),
    (0x68, "F13", "", ""),
    (0x69, "F14", "", ""),
    (0x6A, "F15", "", ""),
    (0x6B, "F16", "", ""),
    (0x6C, "F17", "", ""),
    (0x6D, "F18", "", ""),
    (0x6E, "F19", "", ""),
    (0x6F, "F20", "", ""),
    (0x70, "F21", "", ""),
    (0x71, "F22", "", ""),
    (0x72, "F23", "", ""),
    (0x73, "F24", "", ""),
    (0xA5, "Power", "Выключить компьютер", "Power off the computer"),
    (0xA6, "Sleep", "Усыпить компьютер", "Put the computer to sleep"),
    (0xA7, "Wake", "Разбудить компьютер", "Wake the computer"),
    (0xA8, "Mute", "Выключить звук", "Mute"),
    (0xA9, "Vol +", "Громче", "Volume up"),
    (0xAA, "Vol −", "Тише", "Volume down"),
    (0xAB, "Next", "Следующий трек", "Next track"),
    (0xAC, "Prev", "Предыдущий трек", "Previous track"),
    (0xAD, "Stop", "Остановить музыку", "Stop playback"),
    (0xAE, "Play", "Музыка: пуск и пауза", "Play or pause"),
    (0xAF, "Player", "Открыть плеер", "Open the media player"),
    (0xB0, "Eject", "Извлечь диск", "Eject"),
    (0xB1, "Mail", "Открыть почту", "Open mail"),
    (0xB2, "Calc", "Открыть калькулятор", "Open the calculator"),
    (0xB3, "My PC", "Открыть «Мой компьютер»", "Open My Computer"),
    (0xB4, "Search", "Браузер: поиск", "Browser search"),
    (0xB5, "WWW", "Браузер: домашняя страница", "Browser home"),
    (0xB6, "WWW ←", "Браузер: назад", "Browser back"),
    (0xB7, "WWW →", "Браузер: вперёд", "Browser forward"),
    (0xB8, "WWW ×", "Браузер: остановить загрузку", "Browser stop"),
    (0xB9, "Reload", "Браузер: обновить", "Browser refresh"),
    (0xBA, "Fav", "Браузер: избранное", "Browser favourites"),
    (0xBB, "Fwd", "Перемотка вперёд", "Fast forward"),
    (0xBC, "Rew", "Перемотка назад", "Rewind"),
    (0xBD, "Scr +", "Экран ярче", "Screen brighter"),
    (0xBE, "Scr −", "Экран темнее", "Screen dimmer"),
    (0xC1, "Mission", "macOS: все окна", "macOS Mission Control"),
    (0xC2, "Launch", "macOS: Launchpad", "macOS Launchpad"),
    (0xCD, "Ms ↑", "Курсор вверх", "Pointer up"),
    (0xCE, "Ms ↓", "Курсор вниз", "Pointer down"),
    (0xCF, "Ms ←", "Курсор влево", "Pointer left"),
    (0xD0, "Ms →", "Курсор вправо", "Pointer right"),
    (0xD1, "Btn L", "Левая кнопка мыши", "Left mouse button"),
    (0xD2, "Btn R", "Правая кнопка мыши", "Right mouse button"),
    (0xD3, "Btn M", "Средняя кнопка мыши", "Middle mouse button"),
    (0xD4, "Btn 4", "Кнопка мыши «назад»", "Mouse back button"),
    (0xD5, "Btn 5", "Кнопка мыши «вперёд»", "Mouse forward button"),
    (0xD9, "Whl ↑", "Колесо вверх", "Wheel up"),
    (0xDA, "Whl ↓", "Колесо вниз", "Wheel down"),
    (0xDB, "Whl ←", "Колесо влево", "Wheel left"),
    (0xDC, "Whl →", "Колесо вправо", "Wheel right"),
    (0xE0, "Ctrl", "Левый Ctrl", "Left Ctrl"),
    (0xE1, "Shift", "Левый Shift", "Left Shift"),
    (0xE2, "Alt", "Левый Alt", "Left Alt"),
    (0xE3, "Win", "Левый Win", "Left Win"),
    (0xE4, "R Ctrl", "Правый Ctrl", "Right Ctrl"),
    (0xE5, "R Shift", "Правый Shift", "Right Shift"),
    (0xE6, "R Alt", "Правый Alt", "Right Alt"),
    (0xE7, "R Win", "Правый Win", "Right Win"),
];

/// Firmware features outside the basic range.
const SPECIAL: &[Named] = &[
    (0x7820, "RGB", "Подсветка: включить или выключить", "Backlight on or off"),
    (0x7821, "RGB →", "Подсветка: следующий эффект", "Backlight: next effect"),
    (0x7822, "RGB ←", "Подсветка: предыдущий эффект", "Backlight: previous effect"),
    (0x7823, "Hue +", "Подсветка: следующий оттенок", "Backlight: next hue"),
    (0x7824, "Hue −", "Подсветка: предыдущий оттенок", "Backlight: previous hue"),
    (0x7825, "Sat +", "Подсветка: насыщеннее", "Backlight: more saturated"),
    (0x7826, "Sat −", "Подсветка: бледнее", "Backlight: paler"),
    (0x7827, "RGB ↑", "Подсветка: ярче", "Backlight: brighter"),
    (0x7828, "RGB ↓", "Подсветка: темнее", "Backlight: dimmer"),
    (0x7829, "Spd +", "Подсветка: быстрее", "Backlight: faster"),
    (0x782A, "Spd −", "Подсветка: медленнее", "Backlight: slower"),
    (GRAVE_ESC, "Esc", "Esc, а с Shift или Win тильда", "Esc, with Shift or Win a tilde"),
    (0x7C73, "Word", "Заглавные до конца слова", "Capitals until the word ends"),
    (ERASE, "Erase", "Стереть память клавиатуры вместе с раскладкой", "Erase keyboard memory with the keymap"),
    (0x7C00, "Boot", "Перезапустить клавиатуру", "Restart the keyboard"),
];

/// Symbols printed above the main one on number and punctuation keys.
const SHIFTED: &[(u8, &str)] = &[
    (0x1E, "!"),
    (0x1F, "@"),
    (0x20, "#"),
    (0x21, "$"),
    (0x22, "%"),
    (0x23, "^"),
    (0x24, "&"),
    (0x25, "*"),
    (0x26, "("),
    (0x27, ")"),
    (0x2D, "_"),
    (0x2E, "+"),
    (0x2F, "{"),
    (0x30, "}"),
    (0x31, "|"),
    (0x33, ":"),
    (0x34, "\""),
    (0x35, "~"),
    (0x36, "<"),
    (0x37, ">"),
    (0x38, "?"),
];

fn find(table: &'static [Named], code: u16) -> Option<&'static Named> {
    table.iter().find(|n| n.0 == code)
}

fn basic_label(key: u8) -> String {
    match key {
        0x04..=0x1D => ((b'A' + key - 0x04) as char).to_string(),
        0x1E..=0x26 => ((b'1' + key - 0x1E) as char).to_string(),
        0x27 => "0".into(),
        _ => find(BASIC, key as u16).map_or_else(|| format!("0x{key:02X}"), |n| n.1.to_string()),
    }
}

fn basic_text(key: u8) -> String {
    match find(BASIC, key as u16) {
        Some(n) if !n.2.is_empty() => tr(n.2, n.3).to_string(),
        _ => basic_label(key),
    }
}

pub fn mods_label(mods: u8) -> String {
    let names: Vec<_> = [(CTRL, "Ctrl"), (SHIFT, "Shift"), (ALT, "Alt"), (WIN, "Win")]
        .iter()
        .filter(|(bit, _)| mods & bit != 0)
        .map(|(_, name)| *name)
        .collect();
    names.join("+")
}

fn quoted(text: &str, name: &str) -> String {
    if is_russian() { format!("{text} «{name}»") } else { format!("{text} “{name}”") }
}

/// Four layers are the CIDOO default: a Windows pair and a Mac pair.
pub fn layer_name(layer: usize, layers: usize) -> String {
    match (layer, layers) {
        (0, 4) => "Windows".into(),
        (1, 4) => "Mac".into(),
        (2, 4) => "Fn Windows".into(),
        (3, 4) => "Fn Mac".into(),
        _ => format!("{} {}", tr("Слой", "Layer"), layer + 1),
    }
}

/// Text for a keycap.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Legend {
    pub main: String,
    /// Second symbol of the same key, printed in the upper right corner.
    pub alt: String,
    /// What the key does when held, or which layer it opens. Printed at the bottom.
    pub small: String,
}

/// Everything needed to put a keycode into words for one particular keyboard.
#[derive(Clone, Copy)]
pub struct Names {
    pub codec: Codec,
    pub vendor: &'static [Vendor],
    pub layers: usize,
    pub macros: u8,
}

impl Names {
    pub fn legend(&self, code: u16) -> Legend {
        let layer = |l: u8| layer_name(l as usize, self.layers);
        let one = |main: String| Legend { main, ..Default::default() };
        let held = |main: String, small: String| Legend { main, small, alt: String::new() };
        let marked = |alt: &str, l: u8| Legend { main: "Fn".into(), alt: alt.into(), small: layer(l) };
        match self.codec.decode(code) {
            Action::Nothing | Action::Transparent => Legend::default(),
            Action::Key(k) => {
                let alt = SHIFTED.iter().find(|s| s.0 == k).map_or("", |s| s.1);
                Legend { main: basic_label(k), alt: alt.into(), small: String::new() }
            }
            Action::Combo { mods, key } => one(format!("{}+{}", mods_label(mods), basic_label(key))),
            Action::HoldMod { mods, key } => held(basic_label(key), mods_label(mods)),
            Action::HoldLayer { layer: l, key } => held(basic_label(key), layer(l)),
            Action::LayerWhileHeld(l) => marked("", l),
            Action::LayerToggle(l) => marked(tr("вкл", "on"), l),
            Action::LayerTapToggle(l) => marked("5×", l),
            Action::LayerOnce(l) => marked("1×", l),
            Action::LayerSwitch(l) | Action::LayerDefault(l) => one(layer(l)),
            Action::ModOnce(m) => Legend { main: mods_label(m), alt: "1×".into(), small: String::new() },
            Action::Macro(n) => one(format!("M{}", n + 1)),
            Action::Vendor(n) => match self.vendor.get(n as usize) {
                Some(v) => one(v.text().0.into()),
                None => one(format!("C{n}")),
            },
            Action::Other(GRAVE_ESC) => Legend { main: "Esc".into(), alt: "~".into(), small: String::new() },
            Action::Other(c) => one(find(SPECIAL, c).map_or_else(|| format!("{c:04X}"), |n| n.1.to_string())),
        }
    }

    pub fn describe(&self, code: u16) -> String {
        let layer = |l: u8| layer_name(l as usize, self.layers);
        match self.codec.decode(code) {
            Action::Nothing => tr("Ничего не делает", "Does nothing").into(),
            Action::Transparent => tr("Как на основном слое", "Same as on the main layer").into(),
            Action::Key(k) => basic_text(k),
            Action::Combo { mods, key } => format!("{}+{}", mods_label(mods), basic_label(key)),
            Action::HoldMod { mods, key } => {
                let (tap, held) = (basic_label(key), mods_label(mods));
                if is_russian() { format!("{tap}, при удержании {held}") } else { format!("{tap}, {held} when held") }
            }
            Action::HoldLayer { layer: l, key } => {
                let (tap, held) = (basic_label(key), layer(l));
                if is_russian() {
                    format!("{tap}, при удержании слой «{held}»")
                } else {
                    format!("{tap}, layer “{held}” when held")
                }
            }
            Action::LayerWhileHeld(l) => {
                quoted(tr("Пока держишь: слой", "While held: layer"), &layer(l))
            }
            Action::LayerToggle(l) => {
                quoted(tr("Включить или выключить слой", "Turn on or off layer"), &layer(l))
            }
            Action::LayerTapToggle(l) => {
                quoted(tr("Пока держишь или пять нажатий: слой", "While held or five taps: layer"), &layer(l))
            }
            Action::LayerSwitch(l) => quoted(tr("Перейти на слой", "Go to layer"), &layer(l)),
            Action::LayerDefault(l) => quoted(tr("Сделать основным слой", "Make default layer"), &layer(l)),
            Action::LayerOnce(l) => {
                quoted(tr("Слой на одно нажатие", "Layer for one key press"), &layer(l))
            }
            Action::ModOnce(m) => format!("{} {}", mods_label(m), tr("на одно нажатие", "for one key press")),
            Action::Macro(n) => format!("{} {}", tr("Макрос", "Macro"), n + 1),
            Action::Vendor(n) => match self.vendor.get(n as usize) {
                Some(v) => v.text().1.into(),
                None => format!("{} {n}", tr("Функция CIDOO", "CIDOO function")),
            },
            Action::Other(c) => {
                find(SPECIAL, c).map_or_else(|| format!("{} {c:04X}", tr("Код", "Code")), |n| tr(n.2, n.3).to_string())
            }
        }
    }

    /// Everything the picker offers in a group, in display order.
    pub fn group(&self, group: Group) -> Vec<u16> {
        let e = |a: Action| self.codec.encode(a);
        let layers = 0..self.layers as u8;
        match group {
            Group::Typing => vec![],
            Group::Navigation => vec![
                0x52, 0x51, 0x50, 0x4F, 0x4A, 0x4D, 0x4B, 0x4E, 0x49, 0x4C, 0x46, 0x47, 0x48, 0x65, 0x7C16, 0x7C73,
                0x68, 0x69, 0x6A, 0x6B, 0x6C, 0x6D, 0x6E, 0x6F, 0x70, 0x71, 0x72, 0x73, 0x53, 0x54, 0x55, 0x56, 0x57,
                0x58, 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, 0x60, 0x61, 0x62, 0x63,
            ],
            Group::Media => vec![
                0xA8, 0xAA, 0xA9, 0xAE, 0xAC, 0xAB, 0xAD, 0xBC, 0xBB, 0xAF, 0xBE, 0xBD, 0xB2, 0xB3, 0xB1, 0xB5, 0xB4,
                0xB6, 0xB7, 0xB9, 0xB8, 0xBA, 0xA6, 0xA5, 0xA7, 0xC1, 0xC2,
            ],
            Group::Mouse => {
                vec![0xD1, 0xD2, 0xD3, 0xD4, 0xD5, 0xCD, 0xCE, 0xCF, 0xD0, 0xD9, 0xDA, 0xDB, 0xDC]
            }
            Group::Light => {
                let mut v: Vec<u16> = (0x7820..=0x782A).collect();
                v.extend(self.vendor_codes(|x| x.is_light()));
                v
            }
            Group::Layers => layers
                .clone()
                .map(Action::LayerWhileHeld)
                .chain(layers.clone().map(Action::LayerToggle))
                .chain(layers.clone().map(Action::LayerSwitch))
                .chain(layers.map(Action::LayerOnce))
                .map(e)
                .collect(),
            Group::Keyboard => self.vendor_codes(|x| !x.is_light()),
            Group::Macros => (0..self.macros.min(16)).map(|n| e(Action::Macro(n))).collect(),
        }
    }

    pub fn is_empty(&self, group: Group) -> bool {
        group != Group::Typing && self.group(group).is_empty()
    }

    /// Vendor keys worth offering. The factory reset key erases the keymap, so it is shown but never offered.
    fn vendor_codes(&self, keep: impl Fn(Vendor) -> bool) -> Vec<u16> {
        let codes = self.vendor.iter().enumerate().filter(|(_, v)| **v != Vendor::FactoryReset && keep(**v));
        codes.map(|(n, _)| self.codec.encode(Action::Vendor(n as u8))).collect()
    }

    /// Finds actions whose keycap text or description contains the query.
    pub fn search(&self, query: &str) -> Vec<u16> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return vec![];
        }
        let typing = (0x04..=0x39u16).chain(0x3A..=0x45).chain(0xE0..=0xE7).filter(|c| *c != 0x32);
        let rest = Group::ALL.iter().flat_map(|g| self.group(*g));
        let mut hits: Vec<(bool, u16)> = typing
            .chain(rest)
            .filter_map(|c| {
                let label = self.legend(c).main.to_lowercase();
                let hit = label.contains(&q) || self.describe(c).to_lowercase().contains(&q);
                hit.then_some((label != q, c))
            })
            .collect();
        hits.sort_by_key(|h| h.0);
        hits.into_iter().map(|h| h.1).collect()
    }
}

impl Vendor {
    fn is_light(self) -> bool {
        use Vendor::*;
        matches!(
            self,
            ColourTest | LightToggle | LampToggle | LampNext | LampPrev | LampHueUp | LampHueDown | LampSatUp
                | LampSatDown | LampUp | LampDown | LampFaster | LampSlower
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Typing,
    Navigation,
    Media,
    Mouse,
    Light,
    Layers,
    Keyboard,
    Macros,
}

impl Group {
    pub const ALL: [Group; 8] = [
        Group::Typing,
        Group::Navigation,
        Group::Media,
        Group::Mouse,
        Group::Light,
        Group::Layers,
        Group::Keyboard,
        Group::Macros,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Group::Typing => tr("Буквы, цифры", "Letters, digits"),
            Group::Navigation => tr("Стрелки, F13+", "Arrows, F13+"),
            Group::Media => tr("Звук, система", "Sound, system"),
            Group::Mouse => tr("Мышь", "Mouse"),
            Group::Light => tr("Подсветка", "Backlight"),
            Group::Layers => tr("Слои", "Layers"),
            Group::Keyboard => tr("Связь", "Connection"),
            Group::Macros => tr("Макросы", "Macros"),
        }
    }
}

/// Rows of the small keyboard in the picker: (keycode, width).
pub const TYPING_ROWS: [&[(u16, f32)]; 6] = [
    &[
        (0x29, 1.0), (0x3A, 1.0), (0x3B, 1.0), (0x3C, 1.0), (0x3D, 1.0), (0x3E, 1.0), (0x3F, 1.0), (0x40, 1.0),
        (0x41, 1.0), (0x42, 1.0), (0x43, 1.0), (0x44, 1.0), (0x45, 1.0), (0x4C, 2.0),
    ],
    &[
        (0x35, 1.0), (0x1E, 1.0), (0x1F, 1.0), (0x20, 1.0), (0x21, 1.0), (0x22, 1.0), (0x23, 1.0), (0x24, 1.0),
        (0x25, 1.0), (0x26, 1.0), (0x27, 1.0), (0x2D, 1.0), (0x2E, 1.0), (0x2A, 2.0),
    ],
    &[
        (0x2B, 1.5), (0x14, 1.0), (0x1A, 1.0), (0x08, 1.0), (0x15, 1.0), (0x17, 1.0), (0x1C, 1.0), (0x18, 1.0),
        (0x0C, 1.0), (0x12, 1.0), (0x13, 1.0), (0x2F, 1.0), (0x30, 1.0), (0x31, 1.5),
    ],
    &[
        (0x39, 1.75), (0x04, 1.0), (0x16, 1.0), (0x07, 1.0), (0x09, 1.0), (0x0A, 1.0), (0x0B, 1.0), (0x0D, 1.0),
        (0x0E, 1.0), (0x0F, 1.0), (0x33, 1.0), (0x34, 1.0), (0x28, 2.25),
    ],
    &[
        (0xE1, 2.25), (0x1D, 1.0), (0x1B, 1.0), (0x06, 1.0), (0x19, 1.0), (0x05, 1.0), (0x11, 1.0), (0x10, 1.0),
        (0x36, 1.0), (0x37, 1.0), (0x38, 1.0), (0xE5, 2.75),
    ],
    &[
        (0xE0, 1.25), (0xE3, 1.25), (0xE2, 1.25), (0x2C, 6.25), (0xE6, 1.25), (0xE7, 1.25), (0x65, 1.25),
        (0xE4, 1.25),
    ],
];

/// The Fn layer for Windows as the QK61 V2 comes from the factory.
const FN_V2: [[u16; 16]; 6] = [
    [0x35, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [0, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x7E09, 0, 0],
    [0x2B, 0x7E01, 0x7E02, 0x7E03, 0x7E00, 0x46, 0x47, 0x48, 0x0C, 0x12, 0x13, 0x782A, 0x7829, 0x7821, 0, 0],
    [0x39, 0x5200, 0x5201, 0x07, 0x09, 0x49, 0x4A, 0x4B, 0x0E, 0x0F, 0x7824, 0x7823, 0, 0x28, 0, 0],
    [0xE1, 0, 0x7E0B, 0x7E0D, 0x7826, 0x7825, 0x4C, 0x4D, 0x4E, 0x7828, 0x7827, 0x52, 0, 0x7E05, 0, 0],
    [0xE0, 0x7E06, 0xE2, 0, 0, 0x7E08, 0, 0, 0, 0x50, 0x51, 0x4F, 0, 0, 0, 0],
];
/// What the row with the digits does in the Fn layer for a Mac.
const FN_MAC_V2: [u16; 12] = [0xBE, 0xBD, 0xC1, 0xC2, 0x22, 0x23, 0xAC, 0xAE, 0xAB, 0xA8, 0xAA, 0xA9];

/// A plain layout in the CIDOO style. Only the demo keyboard uses it, never a real one.
pub fn default_layers(board: &Board) -> Vec<Vec<u16>> {
    let codec = Codec { version: 12 };
    let mut layers = vec![vec![TRANSPARENT; board.cells()]; 4];
    let main: Vec<u16> = TYPING_ROWS[1..5].iter().flat_map(|r| r.iter().map(|k| k.0)).collect();
    let small = board.keys.len() == 61;
    let keys: Vec<_> = if small { board.keys.iter().collect() } else { board.keys.iter().filter(|k| k.x < 14.0).collect() };
    let (top, rest) = if small { (0, &keys[..]) } else { (13, &keys[13..]) };
    let fn_layer = |mac: u8| codec.encode(Action::LayerWhileHeld(2 + mac));
    for mac in 0..2u8 {
        let layer = &mut layers[mac as usize];
        for (key, code) in rest.iter().zip(&main) {
            layer[board.cell(key)] = *code;
        }
        if small {
            layer[board.cell(keys[0])] = 0x7C16;
        }
        for (i, key) in keys[..top].iter().enumerate() {
            layer[board.cell(key)] = TYPING_ROWS[0][i].0;
        }
        let bottom = if mac == 0 { [0xE0, 0xE3, 0xE2, 0x2C, 0xE6] } else { [0xE0, 0xE2, 0xE3, 0x2C, 0xE7] };
        let tail: &[u16] = if small { &[0x65, 0xE4] } else { &[] };
        let row = bottom.into_iter().chain(tail.iter().copied()).chain([fn_layer(mac)]);
        for (key, code) in rest.iter().skip(main.len()).zip(row) {
            layer[board.cell(key)] = code;
        }
        if !small {
            let side = [(2, 14, 0x4C), (0, 15, 0xA8), (2, 15, 0x4A), (3, 14, 0x4D), (3, 15, 0x4B), (4, 14, 0x52)];
            let arrows = [(4, 15, 0x4E), (5, 13, 0x50), (5, 14, 0x51), (5, 15, 0x4F)];
            for (r, c, code) in side.into_iter().chain(arrows) {
                layer[r * board.cols as usize + c] = code;
            }
        }
    }
    for layer in &mut layers[2..] {
        for (i, key) in rest.iter().take(13).enumerate() {
            layer[board.cell(key)] = if i == 0 { 0x35 } else { 0x39 + i as u16 };
        }
        for (i, key) in rest.iter().skip(15).take(4).enumerate() {
            layer[board.cell(key)] = codec.encode(Action::Vendor([1, 2, 3, 0][i]));
        }
        for (i, code) in [0x7829, 0x782A, 0x7821].into_iter().enumerate() {
            layer[board.cell(rest[25 + i])] = code;
        }
    }
    if board.model == Model::Qk61V2 {
        layers[2] = FN_V2.concat();
        layers[3] = FN_V2.concat();
        layers[3][17..29].copy_from_slice(&FN_MAC_V2);
        layers[3][81..83].copy_from_slice(&[0xE2, 0xE3]);
    }
    layers
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(model: Model) -> Names {
        Names { codec: Codec { version: 12 }, vendor: Board::new(model).vendor_keys[0], layers: 4, macros: 16 }
    }

    #[test]
    fn every_possible_code_survives_decode_and_encode() {
        for version in [11, 12] {
            let codec = Codec { version };
            for code in 0..=u16::MAX {
                assert_eq!(codec.encode(codec.decode(code)), code, "version {version}, code {code:04X}");
            }
        }
    }

    #[test]
    fn known_codes_read_correctly() {
        let c = Codec { version: 12 };
        assert_eq!(c.decode(0x5222), Action::LayerWhileHeld(2));
        assert_eq!(c.decode(0x4104), Action::HoldLayer { layer: 1, key: 0x04 });
        assert_eq!(c.decode(0x2129), Action::HoldMod { mods: CTRL, key: 0x29 });
        assert_eq!(c.decode(0x0106), Action::Combo { mods: CTRL, key: 0x06 });
        assert_eq!(c.decode(0x7E05), Action::Vendor(5));
        assert_eq!(Codec { version: 11 }.decode(0x7F05), Action::Vendor(5));
        assert_eq!(Codec { version: 11 }.encode(Action::Macro(0)), 0x7702);
    }

    #[test]
    fn everything_offered_has_a_label_and_a_description() {
        for model in Board::all() {
            let n = names(model);
            for code in Group::ALL.iter().flat_map(|g| n.group(*g)) {
                assert!(!n.legend(code).main.is_empty(), "{code:04X}");
                assert!(!n.describe(code).is_empty(), "{code:04X}");
            }
        }
    }

    #[test]
    fn search_finds_by_meaning() {
        let n = names(Model::Qk61V2);
        assert!(n.search("громче").contains(&0xA9));
        assert_eq!(n.search("удалить")[0], 0x4C);
        assert!(n.search("снимок").contains(&0x46));
        assert_eq!(n.search("a")[0], 0x04);
        assert!(n.search("  ").is_empty());
    }

    #[test]
    fn default_layers_fill_every_physical_key() {
        for model in Board::all() {
            let b = Board::new(model);
            let layers = default_layers(&b);
            for key in &b.keys {
                assert_ne!(layers[0][b.cell(key)], TRANSPARENT, "{} {key:?}", b.name);
            }
        }
    }
}
