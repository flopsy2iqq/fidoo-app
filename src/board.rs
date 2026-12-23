//! Built-in descriptions of the supported keyboards, so nobody has to load a JSON file.

use crate::i18n::tr;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Model {
    Qk61V1,
    Qk61V2,
    Qk75,
}

/// One physical key: its place in the switch matrix and on the desk (in key units).
#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub row: u8,
    pub col: u8,
    pub x: f32,
    pub y: f32,
    pub w: f32,
}

pub struct Board {
    pub model: Model,
    pub id: &'static str,
    pub name: &'static str,
    pub vid: u16,
    pub pid: u16,
    pub rows: u8,
    pub cols: u8,
    pub keys: Vec<Key>,
    /// Matrix position of the key drawn as a round knob.
    pub knob: Option<(u8, u8)>,
    pub effects: &'static [Fx],
    pub lamp: Option<Lamp>,
    /// Vendor keycodes, one list per known firmware generation, newest last.
    pub vendor_keys: &'static [&'static [Vendor]],
    /// The number of this keyboard in the Fidoo firmware, if there can be one for it.
    pub fidoo: Option<u8>,
}

/// The separate light: the indicator at the right edge of V2, the underglow of V1.
pub struct Lamp {
    pub effects: &'static [(&'static str, &'static str)],
    pub max_brightness: u8,
    pub max_speed: u8,
}

/// The shared 2.4 GHz receiver. It does not say which keyboard is paired with it.
pub const DONGLE: (u16, u16) = (0x36B0, 0x3002);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fx {
    Off,
    Solid,
    AlphasMods,
    GradientUpDown,
    GradientLeftRight,
    Breathing,
    BandSat,
    BandVal,
    PinwheelSat,
    PinwheelVal,
    SpiralSat,
    SpiralVal,
    CycleAll,
    CycleLeftRight,
    CycleUpDown,
    CycleOutIn,
    CycleOutInDual,
    Chevron,
    CyclePinwheel,
    CycleSpiral,
    DualBeacon,
    RainbowBeacon,
    RainbowPinwheels,
    Flower,
    Raindrops,
    Jellybean,
    HueBreathing,
    HuePendulum,
    HueWave,
    PixelFlow,
    DigitalRain,
    Heatmap,
    ReactiveSimple,
    Reactive,
    ReactiveWide,
    ReactiveMultiWide,
    ReactiveCross,
    ReactiveMultiCross,
    ReactiveNexus,
    ReactiveMultiNexus,
    Splash,
    MultiSplash,
    SolidSplash,
    SolidMultiSplash,
    Starlight,
    StarlightDualHue,
    StarlightDualSat,
    Riverflow,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FxGroup {
    Calm,
    Rainbow,
    Motion,
    Nature,
    Space,
    Scenes,
    Games,
    Typing,
}

impl FxGroup {
    pub const ALL: [FxGroup; 8] = {
        use FxGroup::*;
        [Calm, Rainbow, Motion, Nature, Space, Scenes, Games, Typing]
    };

    pub fn name(self) -> &'static str {
        match self {
            FxGroup::Calm => tr("Спокойные", "Calm"),
            FxGroup::Rainbow => tr("Радуга", "Rainbow"),
            FxGroup::Motion => tr("Движение", "Motion"),
            FxGroup::Nature => tr("Стихии", "Elements"),
            FxGroup::Space => tr("Космос", "Space"),
            FxGroup::Scenes => tr("Сцены", "Scenes"),
            FxGroup::Games => tr("Игры", "Games"),
            FxGroup::Typing => tr("От нажатий", "On key press"),
        }
    }
}

impl Fx {
    pub fn name(self) -> &'static str {
        let (ru, en) = self.names();
        tr(ru, en)
    }

    /// In Russian and in English.
    pub fn names(self) -> (&'static str, &'static str) {
        use Fx::*;
        match self {
            Off => ("Выключено", "Off"),
            Solid => ("Чистый цвет", "Pure colour"),
            AlphasMods => ("Две зоны", "Two zones"),
            GradientUpDown => ("Горизонт", "Horizon"),
            GradientLeftRight => ("Перелив", "Drift"),
            Breathing => ("Дыхание", "Breath"),
            BandSat => ("Белый луч", "White beam"),
            BandVal => ("Сканер", "Scanner"),
            PinwheelSat => ("Турбина", "Turbine"),
            PinwheelVal => ("Лопасти", "Blades"),
            SpiralSat => ("Туманность", "Nebula"),
            SpiralVal => ("Воронка", "Vortex"),
            CycleAll => ("Хамелеон", "Chameleon"),
            CycleLeftRight => ("Спектр", "Spectrum"),
            CycleUpDown => ("Водопад", "Cascade"),
            CycleOutIn => ("Портал", "Portal"),
            CycleOutInDual => ("Два портала", "Twin portals"),
            Chevron => ("Стрела", "Arrowhead"),
            CyclePinwheel => ("Калейдоскоп", "Kaleidoscope"),
            CycleSpiral => ("Галактика", "Galaxy"),
            DualBeacon => ("Маяк", "Lighthouse"),
            RainbowBeacon => ("Призма", "Prism"),
            RainbowPinwheels => ("Шестерни", "Gears"),
            Flower => ("Бутон", "Bloom"),
            Raindrops => ("Капли", "Raindrops"),
            Jellybean => ("Мозаика", "Mosaic"),
            HueBreathing => ("Мираж", "Mirage"),
            HuePendulum => ("Маятник", "Pendulum"),
            HueWave => ("Зыбь", "Swell"),
            PixelFlow => ("Поток данных", "Data stream"),
            DigitalRain => ("Матрица", "Digital rain"),
            Heatmap => ("Тепловизор", "Thermal camera"),
            ReactiveSimple => ("Вспышка", "Flash"),
            Reactive => ("Искра", "Spark"),
            ReactiveWide => ("Импульс", "Impulse"),
            ReactiveMultiWide => ("Канонада", "Barrage"),
            ReactiveCross => ("Прицел", "Crosshair"),
            ReactiveMultiCross => ("Перекрёстный огонь", "Crossfire"),
            ReactiveNexus => ("Разряд", "Discharge"),
            ReactiveMultiNexus => ("Цепная молния", "Chain lightning"),
            Splash => ("Радужное кольцо", "Prism ring"),
            MultiSplash => ("Карнавал", "Carnival"),
            SolidSplash => ("Круг на воде", "Ripple"),
            SolidMultiSplash => ("Ливень", "Downpour"),
            Starlight => ("Звёздное небо", "Night sky"),
            StarlightDualHue => ("Двойная звезда", "Binary star"),
            StarlightDualSat => ("Млечный Путь", "Milky Way"),
            Riverflow => ("Течение", "Current"),
        }
    }

    pub fn group(self) -> FxGroup {
        use Fx::*;
        match self {
            Off | Solid | AlphasMods | GradientUpDown | GradientLeftRight | Breathing | HueBreathing | HuePendulum
            | HueWave => FxGroup::Calm,
            CycleAll | CycleLeftRight | CycleUpDown | CycleOutIn | CycleOutInDual | Chevron | CyclePinwheel
            | CycleSpiral | RainbowBeacon | RainbowPinwheels | Flower | Jellybean => FxGroup::Rainbow,
            BandSat | BandVal | PinwheelSat | PinwheelVal | SpiralSat | SpiralVal | DualBeacon | Riverflow
            | PixelFlow => FxGroup::Motion,
            Raindrops => FxGroup::Nature,
            Starlight | StarlightDualHue | StarlightDualSat => FxGroup::Space,
            DigitalRain => FxGroup::Scenes,
            Heatmap | ReactiveSimple | Reactive | ReactiveWide | ReactiveMultiWide | ReactiveCross
            | ReactiveMultiCross | ReactiveNexus | ReactiveMultiNexus | Splash | MultiSplash | SolidSplash
            | SolidMultiSplash => FxGroup::Typing,
        }
    }

    /// Whether the chosen colour changes anything in this effect.
    pub fn uses_colour(self) -> bool {
        use Fx::*;
        !matches!(
            self,
            Off | CycleAll
                | CycleLeftRight
                | CycleUpDown
                | CycleOutIn
                | CycleOutInDual
                | Chevron
                | CyclePinwheel
                | CycleSpiral
                | RainbowBeacon
                | RainbowPinwheels
                | Flower
                | Jellybean
                | PixelFlow
                | DigitalRain
                | Heatmap
                | Splash
                | MultiSplash
        )
    }

    pub fn is_animated(self) -> bool {
        !matches!(self, Fx::Off | Fx::Solid | Fx::AlphasMods | Fx::GradientUpDown | Fx::GradientLeftRight)
    }
}

/// Effect numbers used by the 36B0 firmware family (QK61 V2 and QK75). Checked against the machine code of the
/// factory's V0102: CIDOO's file for VIA swaps the names of 15 to 17 and of 43 and 44.
const FX_36B0: &[Fx] = {
    use Fx::*;
    &[
        Off, Solid, AlphasMods, GradientUpDown, GradientLeftRight, Breathing, BandSat, BandVal, PinwheelSat,
        PinwheelVal, SpiralSat, SpiralVal, CycleAll, CycleLeftRight, CycleUpDown, Chevron, CycleOutIn, CycleOutInDual,
        CyclePinwheel, CycleSpiral, DualBeacon, RainbowBeacon, RainbowPinwheels, Flower, Raindrops, Jellybean,
        HueBreathing, HuePendulum, HueWave, PixelFlow, DigitalRain, Reactive, ReactiveWide, ReactiveMultiWide,
        ReactiveCross, ReactiveMultiCross, ReactiveNexus, ReactiveMultiNexus, Splash, MultiSplash, SolidSplash,
        SolidMultiSplash, Starlight, StarlightDualSat, StarlightDualHue, Riverflow,
    ]
};

/// Effect numbers used by the first QK61 (28E9:3008), in the order of QMK, from which all of them come.
const FX_V1: &[Fx] = {
    use Fx::*;
    &[
        Off, Solid, GradientUpDown, GradientLeftRight, Breathing, BandSat, BandVal, PinwheelSat, PinwheelVal,
        SpiralSat, SpiralVal, CycleAll, CycleLeftRight, CycleUpDown, Chevron, CycleOutIn, CycleOutInDual,
        CyclePinwheel, CycleSpiral, DualBeacon, RainbowBeacon, RainbowPinwheels, HueBreathing, HuePendulum, HueWave,
        Heatmap, DigitalRain, ReactiveSimple, Reactive, ReactiveWide, ReactiveMultiWide, ReactiveCross,
        ReactiveMultiCross, ReactiveNexus, ReactiveMultiNexus, Splash, MultiSplash, SolidSplash, SolidMultiSplash,
    ]
};

const LAMP_V2: &[(&str, &str)] = &[
    ("Выключено", "Off"),
    ("Спектр", "Spectrum"),
    ("Волна", "Wave"),
    ("Хамелеон", "Chameleon"),
    ("Дыхание", "Breath"),
    ("Чистый цвет", "Pure colour"),
];

/// The first QK61 has the same few modes at several speeds, the spectrum also in both directions.
const LAMP_V1: &[(&str, &str)] = &[
    ("Выключено", "Off"),
    ("Чистый цвет", "Pure colour"),
    ("Дыхание, глубокое", "Breath, deep"),
    ("Дыхание, ровное", "Breath, even"),
    ("Дыхание, частое", "Breath, quick"),
    ("Дыхание, на бегу", "Breath, racing"),
    ("Хамелеон, ленивый", "Chameleon, lazy"),
    ("Хамелеон, бодрый", "Chameleon, lively"),
    ("Хамелеон, шустрый", "Chameleon, swift"),
    ("Спектр, плавный", "Spectrum, slow"),
    ("Спектр, плавный назад", "Spectrum, slow back"),
    ("Спектр, бодрый", "Spectrum, lively"),
    ("Спектр, бодрый назад", "Spectrum, lively back"),
    ("Спектр, вихрь", "Spectrum, whirl"),
    ("Спектр, вихрь назад", "Spectrum, whirl back"),
];

/// Actions CIDOO added to its firmware. Their numbers differ between firmware generations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Vendor {
    Dongle,
    Ble1,
    Ble2,
    Ble3,
    Usb,
    Battery,
    WinLock,
    SixKey,
    ColourTest,
    Sleep1,
    Sleep2,
    LightToggle,
    FactoryReset,
    Debounce,
    LampToggle,
    LampNext,
    LampPrev,
    LampHueUp,
    LampHueDown,
    LampSatUp,
    LampSatDown,
    LampUp,
    LampDown,
    LampFaster,
    LampSlower,
}

impl Vendor {
    /// Short text for the keycap and a full description.
    pub fn text(self) -> (&'static str, &'static str) {
        use Vendor::*;
        match self {
            Dongle => ("2.4G", tr("Перейти на донгл 2.4 ГГц", "Switch to the 2.4 GHz dongle")),
            Ble1 => ("BT 1", tr("Перейти на Bluetooth, устройство 1", "Switch to Bluetooth device 1")),
            Ble2 => ("BT 2", tr("Перейти на Bluetooth, устройство 2", "Switch to Bluetooth device 2")),
            Ble3 => ("BT 3", tr("Перейти на Bluetooth, устройство 3", "Switch to Bluetooth device 3")),
            Usb => ("USB", tr("Перейти на кабель", "Switch to the cable")),
            Battery => (tr("Заряд", "Battery"), tr("Показать заряд лампами клавиш", "Show the charge on the key lights")),
            WinLock => ("Win ×", tr("Запретить клавишу Win", "Lock the Win key")),
            SixKey => ("NKRO", tr("Все клавиши сразу или только шесть", "All keys at once or six only")),
            ColourTest => (tr("Тест", "Test"), tr("Проверка цветов подсветки", "Backlight colour test")),
            Sleep1 => (
                tr("Сон 1", "Sleep 1"),
                tr("Сон, первая ступень (по описанию CIDOO)", "Primary sleep (as CIDOO describes it)"),
            ),
            Sleep2 => (
                tr("Сон 2", "Sleep 2"),
                tr("Сон, вторая ступень (по описанию CIDOO)", "Secondary sleep (as CIDOO describes it)"),
            ),
            LightToggle => (tr("Свет", "Light"), tr("Включить или выключить подсветку", "Backlight on or off")),
            FactoryReset => (
                tr("Сброс", "Reset"),
                tr("Сброс настроек клавиатуры, сотрёт и раскладку", "Reset the keyboard, erases the keymap too"),
            ),
            Debounce => (tr("Дребезг", "Debounce"), tr("Защита от двойных срабатываний", "Double-press protection level")),
            LampToggle => (tr("Инд.", "Ind."), tr("Включить или выключить индикатор", "Indicator light on or off")),
            LampNext => (tr("Инд. +", "Ind. +"), tr("Следующий режим индикатора", "Next indicator mode")),
            LampPrev => (tr("Инд. −", "Ind. −"), tr("Предыдущий режим индикатора", "Previous indicator mode")),
            LampHueUp => (tr("И. цвет +", "I. hue +"), tr("Индикатор: оттенок вперёд", "Indicator: next hue")),
            LampHueDown => (tr("И. цвет −", "I. hue −"), tr("Индикатор: оттенок назад", "Indicator: previous hue")),
            LampSatUp => (tr("И. нас. +", "I. sat +"), tr("Индикатор: насыщеннее", "Indicator: more saturated")),
            LampSatDown => (tr("И. нас. −", "I. sat −"), tr("Индикатор: бледнее", "Indicator: paler")),
            LampUp => (tr("И. ярче", "I. up"), tr("Индикатор: ярче", "Indicator: brighter")),
            LampDown => (tr("И. темнее", "I. down"), tr("Индикатор: темнее", "Indicator: dimmer")),
            LampFaster => (tr("И. быстрее", "I. fast"), tr("Индикатор: быстрее", "Indicator: faster")),
            LampSlower => (tr("И. медл.", "I. slow"), tr("Индикатор: медленнее", "Indicator: slower")),
        }
    }
}

const VENDOR_V2_2024: &[Vendor] = {
    use Vendor::*;
    &[
        Dongle, Ble1, Ble2, Ble3, Usb, Battery, WinLock, SixKey, LightToggle, FactoryReset, LampToggle, LampNext,
        LampPrev, LampHueUp, LampHueDown, LampSatUp, LampSatDown, LampUp, LampDown, LampFaster, LampSlower,
    ]
};

/// The Fidoo firmware keeps the order of the factory's older one and adds a key at the end.
pub const VENDOR_FIDOO: &[Vendor] = {
    use Vendor::*;
    &[
        Dongle, Ble1, Ble2, Ble3, Usb, Battery, WinLock, SixKey, LightToggle, FactoryReset, LampToggle, LampNext,
        LampPrev, LampHueUp, LampHueDown, LampSatUp, LampSatDown, LampUp, LampDown, LampFaster, LampSlower, Debounce,
    ]
};

const VENDOR_V2_2026: &[Vendor] = {
    use Vendor::*;
    &[
        Dongle, Ble1, Ble2, Ble3, Usb, Battery, WinLock, SixKey, Sleep1, Sleep2, LightToggle, Debounce, LampToggle,
        LampNext, LampPrev, LampHueUp, LampHueDown, LampSatUp, LampSatDown, LampUp, LampDown, LampFaster, LampSlower,
    ]
};

const VENDOR_QK75: &[Vendor] = {
    use Vendor::*;
    &[
        Dongle, Ble1, Ble2, Ble3, Usb, Battery, WinLock, SixKey, ColourTest, Sleep1, Sleep2, Debounce, LightToggle,
    ]
};

const VENDOR_V1: &[Vendor] = &[Vendor::Usb];

/// Builds a row of keys laid side by side. Each entry is (matrix row, matrix column, width).
fn lay(keys: &mut Vec<Key>, y: f32, mut x: f32, entries: impl IntoIterator<Item = (u8, u8, f32)>) {
    for (row, col, w) in entries {
        keys.push(Key { row, col, x, y, w });
        x += w;
    }
}

/// `count` keys of width 1 in matrix row `row`, starting at column `from`.
fn units(row: u8, from: u8, count: u8) -> impl Iterator<Item = (u8, u8, f32)> {
    (from..from + count).map(move |c| (row, c, 1.0))
}

fn qk61_v1() -> Vec<Key> {
    let mut k = Vec::with_capacity(61);
    lay(&mut k, 0.0, 0.0, units(0, 0, 13).chain([(0, 13, 2.0)]));
    lay(&mut k, 1.0, 0.0, [(1, 0, 1.5)].into_iter().chain(units(1, 1, 12)).chain([(1, 13, 1.5)]));
    lay(&mut k, 2.0, 0.0, [(2, 0, 1.75)].into_iter().chain(units(2, 1, 11)).chain([(2, 12, 2.25)]));
    lay(&mut k, 3.0, 0.0, [(3, 0, 2.25)].into_iter().chain(units(3, 1, 10)).chain([(3, 11, 2.75)]));
    lay(
        &mut k,
        4.0,
        0.0,
        [
            (4, 0, 1.25),
            (4, 1, 1.25),
            (4, 2, 1.25),
            (4, 3, 6.25),
            (4, 4, 1.25),
            (4, 5, 1.25),
            (4, 6, 1.25),
            (4, 7, 1.25),
        ],
    );
    k
}

fn qk61_v2() -> Vec<Key> {
    let mut k = Vec::with_capacity(61);
    lay(&mut k, 0.0, 0.0, [(0, 0, 1.0)].into_iter().chain(units(1, 1, 12)).chain([(1, 13, 2.0)]));
    lay(&mut k, 1.0, 0.0, [(2, 0, 1.5)].into_iter().chain(units(2, 1, 12)).chain([(2, 13, 1.5)]));
    lay(&mut k, 2.0, 0.0, [(3, 0, 1.75)].into_iter().chain(units(3, 1, 11)).chain([(3, 13, 2.25)]));
    lay(&mut k, 3.0, 0.0, [(4, 0, 2.25)].into_iter().chain(units(4, 2, 10)).chain([(4, 13, 2.75)]));
    lay(
        &mut k,
        4.0,
        0.0,
        [
            (5, 0, 1.25),
            (5, 1, 1.25),
            (5, 2, 1.25),
            (5, 5, 6.25),
            (5, 9, 1.25),
            (5, 10, 1.25),
            (5, 11, 1.25),
            (5, 12, 1.25),
        ],
    );
    k
}

fn qk75() -> Vec<Key> {
    let mut k = Vec::with_capacity(82);
    lay(&mut k, 0.0, 0.0, units(0, 0, 1));
    lay(&mut k, 0.0, 1.25, units(0, 1, 4));
    lay(&mut k, 0.0, 5.5, units(0, 5, 4));
    lay(&mut k, 0.0, 9.75, units(0, 9, 4));
    lay(&mut k, 0.0, 14.0, [(2, 14, 1.0), (0, 15, 1.0)]);
    lay(&mut k, 1.25, 0.0, units(1, 0, 13).chain([(1, 13, 2.0), (2, 15, 1.0)]));
    lay(&mut k, 2.25, 0.0, [(2, 0, 1.5)].into_iter().chain(units(2, 1, 12)).chain([(2, 13, 1.5), (3, 14, 1.0)]));
    lay(&mut k, 3.25, 0.0, [(3, 0, 1.75)].into_iter().chain(units(3, 1, 11)).chain([(3, 13, 2.25), (3, 15, 1.0)]));
    lay(
        &mut k,
        4.25,
        0.0,
        [(4, 0, 2.25)].into_iter().chain(units(4, 2, 10)).chain([(4, 13, 1.75), (4, 14, 1.0), (4, 15, 1.0)]),
    );
    lay(&mut k, 5.25, 0.0, [(5, 0, 1.25), (5, 1, 1.25), (5, 2, 1.25), (5, 5, 6.25), (5, 9, 1.25), (5, 10, 1.25)]);
    lay(&mut k, 5.25, 13.0, units(5, 13, 3));
    k
}

impl Board {
    pub fn new(model: Model) -> Self {
        match model {
            Model::Qk61V1 => Board {
                model,
                id: "qk61-v1",
                name: "CIDOO QK61 V1",
                vid: 0x28E9,
                pid: 0x3008,
                rows: 5,
                cols: 14,
                keys: qk61_v1(),
                knob: None,
                effects: FX_V1,
                lamp: Some(Lamp { effects: LAMP_V1, max_brightness: 255, max_speed: 255 }),
                vendor_keys: &[VENDOR_V1],
                fidoo: None,
            },
            Model::Qk61V2 => Board {
                model,
                id: "qk61-v2",
                name: "CIDOO QK61 V2",
                vid: 0x36B0,
                pid: 0x3035,
                rows: 6,
                cols: 16,
                keys: qk61_v2(),
                knob: None,
                effects: FX_36B0,
                lamp: Some(Lamp { effects: LAMP_V2, max_brightness: 200, max_speed: 4 }),
                vendor_keys: &[VENDOR_V2_2024, VENDOR_V2_2026],
                fidoo: Some(1),
            },
            Model::Qk75 => Board {
                model,
                id: "qk75",
                name: "CIDOO QK75",
                vid: 0x36B0,
                pid: 0x30CC,
                rows: 6,
                cols: 16,
                keys: qk75(),
                knob: Some((0, 15)),
                effects: FX_36B0,
                lamp: None,
                vendor_keys: &[VENDOR_QK75],
                fidoo: Some(2),
            },
        }
    }

    pub fn all() -> [Model; 3] {
        [Model::Qk61V2, Model::Qk61V1, Model::Qk75]
    }

    pub fn by_usb_id(vid: u16, pid: u16) -> Option<Model> {
        Self::all().into_iter().find(|m| {
            let b = Board::new(*m);
            (b.vid, b.pid) == (vid, pid)
        })
    }

    pub fn by_id(id: &str) -> Option<Model> {
        Self::all().into_iter().find(|m| Board::new(*m).id == id)
    }

    pub fn by_fidoo(number: u8) -> Option<Model> {
        Self::all().into_iter().find(|m| Board::new(*m).fidoo == Some(number))
    }

    pub fn cells(&self) -> usize {
        self.rows as usize * self.cols as usize
    }

    pub fn cell(&self, key: &Key) -> usize {
        key.row as usize * self.cols as usize + key.col as usize
    }

    /// Size of the whole keyboard in key units.
    pub fn size(&self) -> (f32, f32) {
        self.keys.iter().fold((0.0, 0.0), |(w, h), k| (f32::max(w, k.x + k.w), f32::max(h, k.y + 1.0)))
    }

    pub fn effect(&self, number: u8) -> Fx {
        self.effects.get(number as usize).copied().unwrap_or(Fx::Off)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_board_has_the_right_keys_and_no_shared_matrix_cells() {
        for (model, count) in [(Model::Qk61V1, 61), (Model::Qk61V2, 61), (Model::Qk75, 82)] {
            let b = Board::new(model);
            assert_eq!(b.keys.len(), count, "{}", b.name);
            let cells: HashSet<_> = b.keys.iter().map(|k| (k.row, k.col)).collect();
            assert_eq!(cells.len(), count, "{} reuses a matrix cell", b.name);
            assert!(b.keys.iter().all(|k| k.row < b.rows && k.col < b.cols), "{} leaves the matrix", b.name);
        }
    }

    #[test]
    fn rows_do_not_overlap() {
        for model in Board::all() {
            let b = Board::new(model);
            for (i, a) in b.keys.iter().enumerate() {
                for c in &b.keys[i + 1..] {
                    let apart = a.y != c.y || a.x + a.w <= c.x + 0.001 || c.x + c.w <= a.x + 0.001;
                    assert!(apart, "{}: {a:?} overlaps {c:?}", b.name);
                }
            }
        }
    }

    #[test]
    fn effect_numbers_match_the_vendor_lists() {
        let v2 = Board::new(Model::Qk61V2);
        assert_eq!(v2.effects.len(), 46);
        assert_eq!(v2.effect(1), Fx::Solid);
        assert_eq!(v2.effect(31), Fx::Reactive);
        assert_eq!(v2.effect(45), Fx::Riverflow);
        let v1 = Board::new(Model::Qk61V1);
        assert_eq!(v1.effects.len(), 39);
        assert_eq!(v1.effect(25), Fx::Heatmap);
        assert_eq!(v1.effect(38), Fx::SolidMultiSplash);
    }

    #[test]
    fn usb_ids_find_the_model() {
        assert_eq!(Board::by_usb_id(0x36B0, 0x3035), Some(Model::Qk61V2));
        assert_eq!(Board::by_usb_id(0x28E9, 0x3008), Some(Model::Qk61V1));
        assert_eq!(Board::by_usb_id(0x36B0, 0x30CC), Some(Model::Qk75));
        assert_eq!(Board::by_usb_id(DONGLE.0, DONGLE.1), None);
    }
}
