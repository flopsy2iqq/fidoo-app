//! Rust side of the light engine in `light/`. The same C code runs in the Fidoo firmware, so a preview shows
//! exactly what the keyboard will do.

use crate::board::{Board, FxGroup};
use crate::i18n::tr;

/// The most keys a keyboard may have here, `LIGHT_KEYS` in C.
pub const KEYS: usize = 84;
pub const LAMPS: usize = 3;
pub const TEXT: usize = 32;
/// No mode at all: the dark.
pub const NONE: u8 = 255;

pub type Rgb = [u8; 3];

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub x: u8,
    pub y: u8,
    pub half: u8,
    pub row: u8,
    pub from: u8,
    pub to: u8,
}

#[repr(C)]
struct RawBoard {
    spots: *const Spot,
    keys: u8,
    cols: u8,
    rows: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub hue: u8,
    pub sat: u8,
    pub val: u8,
    pub speed: u8,
}

/// What the modes may show about the keyboard.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub battery: u8,
    pub charging: u8,
    pub caps: u8,
    pub lock: u8,
    pub link: u8,
    length: u8,
    text: [u8; TEXT],
}

/// A picture painted by the user.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    pub motion: u8,
    /// The mode that shows through where nothing is painted, or `NONE`.
    pub under: u8,
    painted: [u8; KEYS.div_ceil(8)],
    keys: [Rgb; KEYS],
}

unsafe extern "C" {
    fn light_state_size() -> u16;
    fn light_start(state: *mut u64, mode: u8, seed: u32);
    fn light_step(state: *mut u64, board: *const RawBoard, facts: *const Facts, look: Look, passed: u16);
    fn light_key(state: *mut u64, picture: *const Picture, key: u8, out: *mut Rgb);
    fn light_press(state: *mut u64, board: *const RawBoard, key: u8);
    fn light_typist(state: *mut u64, board: *const RawBoard) -> u8;
    fn light_lamp_state_size() -> u16;
    fn light_lamp_start(state: *mut u64, mode: u8, seed: u32);
    fn light_lamp_step(
        state: *mut u64,
        facts: *const Facts,
        look: Look,
        passed: u16,
        near: *const Rgb,
        own: *const Rgb,
        out: *mut Rgb,
    );
    fn light_lamp_press(state: *mut u64);
}

/// The places of the keys as the engine wants them.
pub struct Grid {
    pub spots: Vec<Spot>,
    pub cols: u8,
    pub rows: u8,
}

impl Grid {
    pub fn new(board: &Board) -> Grid {
        let (width, _) = board.size();
        let mut heights: Vec<f32> = board.keys.iter().map(|k| k.y).collect();
        heights.sort_by(f32::total_cmp);
        heights.dedup();
        let (cols, rows) = (width.floor() as u8, heights.len() as u8);
        let spot = |k: &crate::board::Key| {
            let row = heights.iter().position(|y| *y == k.y).unwrap_or(0) as u8;
            // A column belongs to the key that lies under its middle.
            let under = |c: &u8| (k.x..k.x + k.w).contains(&(*c as f32 + 0.5));
            let from = (0..cols).find(under).unwrap_or(k.x as u8);
            Spot {
                x: ((k.x + k.w / 2.0) / width * 224.0).round() as u8,
                y: (row as u32 * 64 / (rows as u32 - 1).max(1)) as u8,
                half: ((k.w - 1.0).max(0.0) / 2.0 / width * 224.0).round() as u8,
                row,
                from,
                to: (from..cols).take_while(under).last().unwrap_or(from),
            }
        };
        Grid { spots: board.keys.iter().map(spot).collect(), cols, rows }
    }

    fn raw(&self) -> RawBoard {
        RawBoard { spots: self.spots.as_ptr(), keys: self.spots.len() as u8, cols: self.cols, rows: self.rows }
    }
}

/// The characters of the running text in the order of `light/text.c`.
const GLYPHS: &str = " ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,!?-+:'/=♥АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯІЇЄҐЁ";

/// The text as numbers of glyphs. Characters that cannot be drawn are left out.
pub fn glyphs(text: &str) -> Vec<u8> {
    let number = |c: char| GLYPHS.chars().position(|g| g == c).map(|n| n as u8);
    text.chars().flat_map(char::to_uppercase).filter_map(number).take(TEXT).collect()
}

impl Facts {
    pub fn new(battery: u8, text: &str) -> Facts {
        let numbers = glyphs(text);
        let mut text = [0; TEXT];
        text[..numbers.len()].copy_from_slice(&numbers);
        Facts { battery, charging: 0, caps: 0, lock: 0, link: 1, length: numbers.len() as u8, text }
    }

    /// The running text as numbers of glyphs.
    pub fn text(&self) -> &[u8] {
        &self.text[..self.length as usize]
    }
}

/// The bits of `painted` that no key has. In a frame of a light that the app plays they are all set, so that such a
/// frame is never taken for a drawing of the user.
const LIVE: u8 = !(u8::MAX >> (7 - (KEYS - 1) % 8));
const _: () = assert!(LIVE != 0);

impl Default for Picture {
    fn default() -> Picture {
        Picture { motion: 0, under: NONE, painted: [0; KEYS.div_ceil(8)], keys: [[0; 3]; KEYS] }
    }
}

impl Picture {
    pub fn get(&self, key: usize) -> Option<Rgb> {
        (self.painted[key / 8] >> (key % 8) & 1 == 1).then(|| self.keys[key])
    }

    /// The bytes as they lie in the memory of a keyboard with this many keys.
    pub fn bytes(&self, keys: usize) -> Vec<u8> {
        [self.motion, self.under].iter().chain(&self.painted).chain(self.keys[..keys].as_flattened()).copied().collect()
    }

    /// A frame of a light that the app plays itself, as bytes for the keyboard.
    pub fn live(colours: &[Rgb]) -> Vec<u8> {
        let mut picture = Picture::default();
        colours.iter().enumerate().for_each(|(i, c)| picture.set(i, Some(*c)));
        *picture.painted.last_mut().unwrap() |= LIVE;
        picture.bytes(colours.len())
    }

    /// Whether these bytes, or the first `HEAD` of them, are from such a frame.
    pub fn is_live(bytes: &[u8]) -> bool {
        bytes.get(Picture::HEAD - 1).is_some_and(|b| b & LIVE == LIVE)
    }

    /// What lies before the colours.
    pub const HEAD: usize = 2 + KEYS.div_ceil(8);

    /// The other way round. Bytes of another length are from another keyboard, or there is no drawing.
    pub fn from_bytes(bytes: &[u8], keys: usize) -> Option<Picture> {
        let mut picture = Picture::default();
        let (head, colours) = bytes.split_at_checked(2 + picture.painted.len())?;
        [picture.motion, picture.under] = [head[0], head[1]];
        picture.painted.copy_from_slice(&head[2..]);
        picture.keys.get_mut(..keys)?.as_flattened_mut().get_mut(..colours.len())?.copy_from_slice(colours);
        (keys..KEYS).for_each(|i| picture.set(i, None));
        (colours.len() == keys * 3).then_some(picture)
    }

    pub fn set(&mut self, key: usize, colour: Option<Rgb>) {
        let bit = 1 << (key % 8);
        self.painted[key / 8] = if colour.is_some() { self.painted[key / 8] | bit } else { self.painted[key / 8] & !bit };
        self.keys[key] = colour.unwrap_or_default();
    }
}

fn memory(bytes: u16) -> Box<[u64]> {
    vec![0; (bytes as usize).div_ceil(8)].into()
}

/// A running mode of the keys.
pub struct Player {
    pub mode: u8,
    state: Box<[u64]>,
}

impl Player {
    pub fn new(mode: u8, seed: u32) -> Player {
        // SAFETY: the memory is as large as C says and aligned for everything in it.
        unsafe {
            let mut state = memory(light_state_size());
            light_start(state.as_mut_ptr(), mode, seed);
            Player { mode, state }
        }
    }

    /// Moves on by `passed` milliseconds and gives the colours of all keys.
    pub fn frame(&mut self, grid: &Grid, facts: &Facts, look: Look, passed: u16, picture: Option<&Picture>) -> Vec<Rgb> {
        let (raw, s) = (grid.raw(), self.state.as_mut_ptr());
        let picture = picture.map_or(std::ptr::null(), std::ptr::from_ref);
        // SAFETY: C keeps the pointers to the board and the facts, but follows them only during these calls.
        unsafe {
            light_step(s, &raw, facts, look, passed);
            let colour = |key| {
                let mut out = [0; 3];
                light_key(s, picture, key, &mut out);
                out
            };
            (0..raw.keys).map(colour).collect()
        }
    }

    /// Lets time pass without looking.
    pub fn skip(&mut self, grid: &Grid, facts: &Facts, look: Look, passed: u16) {
        // SAFETY: as above, and until the next step nothing follows the pointers that C has kept.
        unsafe { light_step(self.state.as_mut_ptr(), &grid.raw(), facts, look, passed) }
    }

    pub fn press(&mut self, grid: &Grid, key: u8) {
        // SAFETY: as above.
        unsafe { light_press(self.state.as_mut_ptr(), &grid.raw(), key) }
    }

    /// Lets an imaginary typist press a key.
    pub fn type_something(&mut self, grid: &Grid) {
        // SAFETY: as above.
        let key = unsafe { light_typist(self.state.as_mut_ptr(), &grid.raw()) };
        self.press(grid, key);
    }
}

/// A running mode of the indicator.
pub struct LampPlayer {
    state: Box<[u64]>,
}

impl LampPlayer {
    pub fn new(mode: u8, seed: u32) -> LampPlayer {
        // SAFETY: as in `Player`.
        unsafe {
            let mut state = memory(light_lamp_state_size());
            light_lamp_start(state.as_mut_ptr(), mode, seed);
            LampPlayer { state }
        }
    }

    pub fn frame(
        &mut self,
        facts: &Facts,
        look: Look,
        passed: u16,
        near: Option<&[Rgb; LAMPS]>,
        own: Option<&[Rgb; LAMPS]>,
    ) -> [Rgb; LAMPS] {
        let place = |c: Option<&[Rgb; LAMPS]>| c.map_or(std::ptr::null(), |c| c.as_ptr());
        let mut out = [[0; 3]; LAMPS];
        // SAFETY: C writes three colours and keeps none of the pointers.
        unsafe { light_lamp_step(self.state.as_mut_ptr(), facts, look, passed, place(near), place(own), out.as_mut_ptr()) }
        out
    }

    pub fn press(&mut self) {
        // SAFETY: the state is valid since `new`.
        unsafe { light_lamp_press(self.state.as_mut_ptr()) }
    }
}

/// A mode of the engine. Its place in the list is its number, as in `light/light.h`.
pub struct Mode {
    pub id: &'static str,
    ru: &'static str,
    en: &'static str,
    pub group: FxGroup,
    /// Its natural hue and saturation, if the user may choose others.
    pub colour: Option<(u8, u8)>,
}

impl Mode {
    pub fn name(&self) -> &'static str {
        tr(self.ru, self.en)
    }

    /// Hue, saturation and speed at which the mode looks its best.
    pub fn best(&self) -> [u8; 3] {
        let (hue, sat) = self.colour.unwrap_or((0, 255));
        [hue, sat, 112]
    }

    /// Milliseconds after which the mode has something to show.
    pub fn telling(&self) -> u32 {
        match self.id {
            "minute" => 37_000,
            "nova" => 6_700,
            "patrol" => 6_600,
            _ => 5_300,
        }
    }
}

const fn mode(id: &'static str, ru: &'static str, en: &'static str, group: FxGroup, colour: Option<(u8, u8)>) -> Mode {
    Mode { id, ru, en, group, colour }
}

pub const MODES: [Mode; 56] = {
    use FxGroup::*;
    [
        mode("flame", "Пламя", "Flame", Nature, Some((0, 255))),
        mode("aurora", "Северное сияние", "Northern lights", Nature, None),
        mode("surf", "Прибой", "Surf", Nature, None),
        mode("lava", "Лавовая лампа", "Lava lamp", Nature, Some((225, 255))),
        mode("snow", "Снегопад", "Snowfall", Nature, None),
        mode("storm", "Гроза", "Thunderstorm", Nature, None),
        mode("fireflies", "Светлячки", "Fireflies", Nature, None),
        mode("day", "Сутки", "Day and night", Nature, None),
        mode("aquarium", "Аквариум", "Aquarium", Nature, None),
        mode("volcano", "Вулкан", "Volcano", Nature, Some((0, 255))),
        mode("meteors", "Метеоры", "Meteors", Space, Some((150, 230))),
        mode("hole", "Чёрная дыра", "Black hole", Space, Some((8, 255))),
        mode("orbits", "Орбиты", "Orbits", Space, None),
        mode("warp", "Гиперпрыжок", "Warp jump", Space, Some((160, 230))),
        mode("eclipse", "Затмение", "Eclipse", Space, None),
        mode("nova", "Сверхновая", "Supernova", Space, None),
        mode("plasma", "Плазма", "Plasma", Motion, None),
        mode("stripes", "Диагональ", "Diagonal", Motion, Some((200, 255))),
        mode("chess", "Шахматы", "Chessboard", Motion, None),
        mode("wipe", "Смена кадра", "Scene change", Motion, None),
        mode("lasers", "Лазеры", "Lasers", Motion, None),
        mode("radar", "Радар", "Radar", Motion, Some((92, 255))),
        mode("vessel", "Сосуд", "Vessel", Motion, Some((145, 240))),
        mode("helix", "ДНК", "DNA", Motion, Some((150, 255))),
        mode("minute", "Минута", "One minute", Motion, Some((140, 255))),
        mode("city", "Ночной город", "Night city", Scenes, None),
        mode("equaliser", "Эквалайзер", "Equaliser", Scenes, Some((85, 255))),
        mode("cardio", "Кардиограмма", "Heart monitor", Scenes, Some((88, 255))),
        mode("patrol", "Патруль", "Patrol", Scenes, None),
        mode("garland", "Гирлянда", "String lights", Scenes, None),
        mode("heart", "Сердце", "Heart", Scenes, Some((248, 255))),
        mode("gaze", "Взгляд", "Gaze", Scenes, Some((120, 230))),
        mode("ticker", "Бегущая строка", "Ticker", Scenes, Some((24, 255))),
        mode("glitch", "Помехи", "Interference", Scenes, None),
        mode("fireworks", "Фейерверк", "Fireworks", Scenes, None),
        mode("market", "Биржа", "Stock market", Scenes, None),
        mode("life", "Жизнь", "Life", Games, Some((100, 240))),
        mode("snake", "Змейка", "Snake", Games, Some((88, 245))),
        mode("pong", "Пинг-понг", "Ping-pong", Games, Some((150, 240))),
        mode("blocks", "Падающие блоки", "Falling blocks", Games, None),
        mode("chase", "Погоня", "Chase", Games, None),
        mode("highway", "Трасса", "Highway", Games, Some((145, 230))),
        mode("balls", "Мячи", "Bouncing balls", Games, None),
        mode("trail", "След", "Trail", Typing, Some((128, 255))),
        mode("wildfire", "Пожар", "Wildfire", Typing, Some((0, 255))),
        mode("frost", "Мороз", "Frost", Typing, None),
        mode("palette", "Палитра", "Palette", Typing, Some((0, 240))),
        mode("swarm", "Рой", "Swarm", Typing, Some((36, 250))),
        mode("piano", "Рояль", "Piano", Typing, None),
        mode("shards", "Осколки", "Shards", Typing, Some((140, 245))),
        mode("speedo", "Спидометр", "Speedometer", Typing, None),
        mode("echo", "Эхо", "Echo", Typing, Some((130, 255))),
        mode("spotlight", "Прожектор", "Spotlight", Typing, Some((28, 120))),
        mode("duel", "Дуэль", "Duel", Typing, Some((0, 255))),
        mode("trainer", "Тренажёр", "Trainer", Typing, Some((160, 200))),
        mode("domino", "Домино", "Dominoes", Typing, Some((165, 245))),
    ]
};

pub const LAMP_MODES: [Mode; 22] = {
    use FxGroup::*;
    [
        mode("charge", "Заряд", "Charge", Calm, None),
        mode("carousel", "Карусель", "Carousel", Motion, None),
        mode("pulse", "Пульс", "Heartbeat", Motion, Some((250, 255))),
        mode("candle", "Свеча", "Candle", Nature, None),
        mode("police", "Патруль", "Patrol", Scenes, None),
        mode("comet", "Комета", "Comet", Space, Some((130, 255))),
        mode("filling", "Наполнение", "Filling", Motion, None),
        mode("sparks", "Искры", "Sparks", Nature, Some((10, 255))),
        mode("tempo", "Спидометр", "Speedometer", Typing, None),
        mode("status", "Состояние", "Status", Calm, None),
        mode("answer", "Отклик", "Response", Typing, None),
        mode("mirror", "Отражение", "Reflection", Calm, None),
        mode("morse", "Морзе", "Morse code", Scenes, Some((24, 255))),
        mode("traffic", "Светофор", "Traffic light", Scenes, None),
        mode("metronome", "Метроном", "Metronome", Motion, Some((120, 255))),
        mode("sunset", "Закат", "Sunset", Nature, None),
        mode("aircraft", "Бортовые огни", "Aircraft lights", Scenes, None),
        mode("slots", "Однорукий бандит", "Slot machine", Games, None),
        mode("counter", "Двоичный счёт", "Binary counter", Games, Some((85, 255))),
        mode("neon", "Неон", "Neon", Scenes, Some((228, 255))),
        mode("welding", "Сварка", "Welding", Scenes, None),
        mode("own", "Три цвета", "Three colours", Calm, None),
    ]
};

/// How a painted picture moves.
pub const MOTIONS: [(&str, &str, &str); 8] = [
    ("still", "Неподвижно", "Still"),
    ("breath", "Дыхание", "Breath"),
    ("twinkle", "Мерцание", "Twinkle"),
    ("wave", "Волна", "Wave"),
    ("drift", "Бег", "Drift"),
    ("shift", "Смена цветов", "Colour shift"),
    ("press", "От нажатий", "On key press"),
    ("reveal", "Проявление", "Reveal"),
];

#[cfg(test)]
mod tests;
