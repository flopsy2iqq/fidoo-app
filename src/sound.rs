//! The equaliser that plays to the sound of the computer. It hears what the computer plays, not the microphone. The
//! sound becomes bars at once and is kept nowhere.

use crate::effects::hsv;
use crate::engine::{Grid, Look, Rgb, Spot};
use crate::worker::Screen;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const RATE: u32 = 48_000;
/// Samples in one look at the spectrum, 43 ms.
const WINDOW: usize = 2048;
/// How often there are new bars.
const TICK: Duration = Duration::from_millis(20);
/// How long to wait before another try to hear something.
const RETRY: Duration = Duration::from_secs(2);

struct Heard {
    look: Look,
    colours: Vec<Rgb>,
    deaf: bool,
}

/// Listens on a thread of its own, so the keyboard keeps playing while the window is minimised.
pub struct Listener {
    heard: Arc<Mutex<Heard>>,
    end: Arc<AtomicBool>,
}

impl Listener {
    pub fn start(grid: &Grid, look: Look, screen: Screen) -> Listener {
        let heard = Arc::new(Mutex::new(Heard { look, colours: vec![[0; 3]; grid.spots.len()], deaf: false }));
        let end = Arc::new(AtomicBool::new(false));
        let (spots, cols, rows) = (grid.spots.clone(), grid.cols as usize, grid.rows as i32);
        let (shared, over) = (heard.clone(), end.clone());
        std::thread::spawn(move || {
            let mut ear: Option<ear::Ear> = None;
            let mut tried: Option<Instant> = None;
            let mut bars = Bars::new(cols);
            let mut samples = vec![];
            let mut last = Instant::now();
            while !over.load(Ordering::Relaxed) {
                if ear.is_none() && tried.is_none_or(|t| t.elapsed() > RETRY) {
                    ear = ear::Ear::open();
                    tried = Some(Instant::now());
                    shared.lock().unwrap().deaf = ear.is_none();
                }
                samples.clear();
                if ear.as_mut().is_some_and(|e| e.listen(&mut samples).is_none()) {
                    // Another output has been chosen, or the old one is gone.
                    (ear, tried) = (None, None);
                }
                let passed = last.elapsed().as_secs_f32().min(0.25);
                last = Instant::now();
                let look = shared.lock().unwrap().look;
                bars.step(&samples, passed, look.speed);
                let colours: Vec<Rgb> = spots.iter().map(|s| bars.colour(s, rows, look)).collect();
                screen.show(colours.clone());
                shared.lock().unwrap().colours = colours;
                std::thread::sleep(TICK);
            }
        });
        Listener { heard, end }
    }

    pub fn dress(&self, look: Look) {
        self.heard.lock().unwrap().look = look;
    }

    pub fn colours(&self) -> Vec<Rgb> {
        self.heard.lock().unwrap().colours.clone()
    }

    /// The system does not let the app hear anything.
    pub fn is_deaf(&self) -> bool {
        self.heard.lock().unwrap().deaf
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.end.store(true, Ordering::Relaxed);
    }
}

/// The bars, one for every column of keys, from the bass on the left to the treble on the right.
struct Bars {
    /// The last samples, the newest at the end.
    past: Vec<f32>,
    levels: Vec<f32>,
    /// Points that stay above the bars for a moment.
    peaks: Vec<f32>,
    /// The loudest bar of the last seconds in decibels. Quiet music fills the keyboard as well as loud music does.
    top: f32,
}

/// Quieter than this is silence, however long it lasts.
const SILENCE: f32 = -42.0;
/// Decibels between an empty bar and a full one.
const RANGE: f32 = 32.0;

impl Bars {
    fn new(cols: usize) -> Bars {
        Bars { past: vec![0.0; WINDOW], levels: vec![0.0; cols], peaks: vec![0.0; cols], top: SILENCE }
    }

    fn step(&mut self, samples: &[f32], passed: f32, speed: u8) {
        if samples.is_empty() {
            // Nobody plays anything, and then Windows sends nothing at all.
            let quiet = ((passed * RATE as f32) as usize).min(WINDOW);
            self.past.drain(..quiet);
            self.past.resize(WINDOW, 0.0);
        } else {
            self.past.extend_from_slice(samples);
            self.past.drain(..self.past.len() - WINDOW);
        }
        let loud = loudness(&self.past, self.levels.len());
        let loudest = loud.iter().copied().fold(SILENCE, f32::max);
        self.top = (self.top - 5.0 * passed).max(loudest);
        let fall = (0.8 + speed as f32 / 255.0 * 4.0) * passed;
        for ((level, peak), db) in self.levels.iter_mut().zip(&mut self.peaks).zip(loud) {
            let now = ((db - self.top + RANGE) / RANGE).clamp(0.0, 1.0);
            *level = now.max(*level - fall);
            *peak = level.max(*peak - fall * 0.3);
        }
    }

    /// The same look as that of the equaliser in `light/scenes.c`.
    fn colour(&self, s: &Spot, rows: i32, look: Look) -> Rgb {
        let high = rows - 1 - s.row as i32;
        let turn = |hue: u8| (hue as i32 - high * 20).rem_euclid(256) as f32;
        let bar = |all: &[f32]| {
            let mine = &all[s.from as usize..=s.to as usize];
            mine.iter().sum::<f32>() / mine.len() as f32 * rows as f32
        };
        if high > 0 && bar(&self.peaks) as i32 == high {
            return hsv(turn(look.hue), look.sat as f32 / 2.0, 1.0);
        }
        hsv(turn(look.hue), look.sat as f32, (bar(&self.levels) - high as f32).clamp(0.025, 1.0))
    }
}

/// How loud each of `bands` is in decibels, 0 for the loudest possible tone.
fn loudness(samples: &[f32], bands: usize) -> Vec<f32> {
    let n = samples.len();
    let soft = |i: usize| 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos();
    let mut wave: Vec<[f32; 2]> = samples.iter().enumerate().map(|(i, s)| [s * soft(i), 0.0]).collect();
    transform(&mut wave);
    let full = (n as f32 / 4.0).powi(2);
    let power = |bin: usize| (wave[bin][0].powi(2) + wave[bin][1].powi(2)) / full;
    let edge = |band: usize| 45.0 * (13_000.0f32 / 45.0).powf(band as f32 / bands as f32) * n as f32 / RATE as f32;
    (0..bands)
        .map(|band| {
            let (from, to) = (edge(band), edge(band + 1));
            // A narrow band takes its share of the bins that it touches.
            let share = |bin: usize| (to.min(bin as f32 + 0.5) - from.max(bin as f32 - 0.5)).max(0.0);
            let sum: f32 = (from.round() as usize..=to.round() as usize).map(|bin| power(bin) * share(bin)).sum();
            // The treble is quieter in all music.
            10.0 * (sum + 1e-12).log10() + 14.0 * band as f32 / bands as f32
        })
        .collect()
}

/// The fast Fourier transform for lengths that are powers of two.
fn transform(wave: &mut [[f32; 2]]) {
    let n = wave.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            wave.swap(i, j);
        }
    }
    let mut half = 1;
    while half < n {
        let turns: Vec<(f32, f32)> = (0..half).map(|k| (-PI * k as f32 / half as f32).sin_cos()).collect();
        for part in wave.chunks_mut(half * 2) {
            let (low, high) = part.split_at_mut(half);
            for ((a, b), (sin, cos)) in low.iter_mut().zip(high).zip(&turns) {
                let c = [b[0] * cos - b[1] * sin, b[0] * sin + b[1] * cos];
                *b = [a[0] - c[0], a[1] - c[1]];
                *a = [a[0] + c[0], a[1] + c[1]];
            }
        }
        half *= 2;
    }
}

/// Tests hear a tone that goes up and down, not what the computer plays.
#[cfg(test)]
mod ear {
    use super::*;

    pub struct Ear(f32);

    impl Ear {
        pub fn open() -> Option<Ear> {
            Some(Ear(0.0))
        }

        pub fn listen(&mut self, out: &mut Vec<f32>) -> Option<()> {
            for _ in 0..RATE / 50 {
                self.0 += TAU * 440.0 / RATE as f32;
                out.push(self.0.sin() * 0.5);
            }
            Some(())
        }
    }
}

#[cfg(all(windows, not(test)))]
use windows as ear;

/// What Windows sends to the speakers or headphones.
#[cfg(windows)]
#[cfg_attr(test, allow(dead_code))]
mod windows {
    use super::*;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);

    const ENUMERATOR: Guid = Guid(0xBCDE0395, 0xE52F, 0x467C, [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E]);
    const AS_ENUMERATOR: Guid = Guid(0xA95664D2, 0x9614, 0x4F35, [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6]);
    const AS_CLIENT: Guid = Guid(0x1CB9AD4C, 0xDBFA, 0x4C32, [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2]);
    const AS_CAPTURE: Guid = Guid(0xC8ADBD64, 0xE71E, 0x48A0, [0xA4, 0xDE, 0x18, 0x5C, 0x39, 0x5C, 0xD3, 0x17]);

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *const c_void, kind: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(class: &Guid, outer: *const c_void, context: u32, id: &Guid, out: *mut *mut c_void) -> i32;
        fn CoTaskMemFree(memory: *const c_void);
    }

    /// `WAVEFORMATEX`
    #[repr(C, packed)]
    struct Format {
        kind: u16,
        channels: u16,
        rate: u32,
        bytes_per_second: u32,
        bytes_per_frame: u16,
        bits: u16,
        extra: u16,
    }

    fn worked(result: i32) -> Option<()> {
        (result >= 0).then_some(())
    }

    /// COM is open on this thread as long as this lives.
    struct Apartment;

    impl Apartment {
        fn open() -> Option<Apartment> {
            // SAFETY: closed exactly once, in `drop`.
            worked(unsafe { CoInitializeEx(null(), 0) }).map(|()| Apartment)
        }
    }

    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: opened in `open`.
            unsafe { CoUninitialize() }
        }
    }

    /// An object of COM, let go when dropped.
    struct Com(*mut c_void);

    impl Com {
        /// Takes the object that `make` writes into the pointer it gets.
        fn new(make: impl FnOnce(*mut *mut c_void) -> i32) -> Option<Com> {
            let mut out = null_mut();
            worked(make(&mut out))?;
            (!out.is_null()).then_some(Com(out))
        }

        /// The method in this place of the object's table.
        ///
        /// # Safety
        /// `F` has to be the type of that method.
        unsafe fn method<F: Copy>(&self, place: usize) -> F {
            const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
            // SAFETY: every object of COM begins with a pointer to its table of methods.
            unsafe { std::mem::transmute_copy(&*(*self.0.cast::<*const *const c_void>()).add(place)) }
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: `Release` is the third method of every object.
            unsafe { self.method::<unsafe extern "system" fn(*mut c_void) -> u32>(2)(self.0) };
        }
    }

    type Start = unsafe extern "system" fn(*mut c_void) -> i32;
    type Initialize = unsafe extern "system" fn(*mut c_void, u32, u32, i64, i64, *const Format, *const Guid) -> i32;
    type GetService = unsafe extern "system" fn(*mut c_void, &Guid, *mut *mut c_void) -> i32;
    type Activate = unsafe extern "system" fn(*mut c_void, &Guid, u32, *const c_void, *mut *mut c_void) -> i32;
    type GetDefault = unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> i32;
    type GetId = unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> i32;
    type GetBuffer = unsafe extern "system" fn(*mut c_void, *mut *const [f32; 2], *mut u32, *mut u32, *mut u64, *mut u64) -> i32;
    type Release = unsafe extern "system" fn(*mut c_void, u32) -> i32;
    type NextSize = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;

    const ALL_CONTEXTS: u32 = 23;
    /// Hear what is played there, in the format asked for.
    const LOOPBACK: u32 = 0x0002_0000;
    const CONVERT: u32 = 0x8000_0000 | 0x0800_0000;
    const SILENT: u32 = 2;

    pub struct Ear {
        capture: Com,
        _client: Com,
        devices: Com,
        /// The output that is being heard, and when it was looked up.
        device: Vec<u16>,
        checked: Instant,
        /// The last one to go.
        _com: Apartment,
    }

    /// The output that sound goes to now, and its name.
    fn output(devices: &Com) -> Option<(Com, Vec<u16>)> {
        // SAFETY: the methods are those of `IMMDeviceEnumerator` and `IMMDevice`, and the name ends with a zero.
        unsafe {
            let device = Com::new(|out| devices.method::<GetDefault>(4)(devices.0, 0, 0, out))?;
            let mut name = null_mut();
            worked(device.method::<GetId>(5)(device.0, &mut name))?;
            let length = (0..).take_while(|i| *name.add(*i) != 0).count();
            let id = std::slice::from_raw_parts(name, length).to_vec();
            CoTaskMemFree(name.cast());
            Some((device, id))
        }
    }

    impl Ear {
        pub fn open() -> Option<Ear> {
            let com = Apartment::open()?;
            let format = Format {
                kind: 3, // floating point
                channels: 2,
                rate: RATE,
                bytes_per_second: RATE * 8,
                bytes_per_frame: 8,
                bits: 32,
                extra: 0,
            };
            // SAFETY: the methods are those of the interfaces asked for, and all pointers live through the calls.
            unsafe {
                let devices = Com::new(|out| CoCreateInstance(&ENUMERATOR, null(), ALL_CONTEXTS, &AS_ENUMERATOR, out))?;
                let (speaker, device) = output(&devices)?;
                let client = Com::new(|out| speaker.method::<Activate>(3)(speaker.0, &AS_CLIENT, ALL_CONTEXTS, null(), out))?;
                // Room for 200 ms, counted in tenths of a microsecond.
                worked(client.method::<Initialize>(3)(client.0, 0, LOOPBACK | CONVERT, 2_000_000, 0, &format, null()))?;
                let capture = Com::new(|out| client.method::<GetService>(14)(client.0, &AS_CAPTURE, out))?;
                worked(client.method::<Start>(10)(client.0))?;
                Some(Ear { capture, _client: client, devices, device, checked: Instant::now(), _com: com })
            }
        }

        /// Adds what has been played since the last time, both sides together. None if the output is another one now.
        pub fn listen(&mut self, out: &mut Vec<f32>) -> Option<()> {
            if self.checked.elapsed() > RETRY {
                self.checked = Instant::now();
                output(&self.devices).filter(|(_, id)| *id == self.device)?;
            }
            let c = &self.capture;
            // SAFETY: the methods are those of `IAudioCaptureClient`, and Windows says how many frames there are.
            unsafe {
                loop {
                    let (mut next, mut count, mut flags, mut bytes) = (0, 0, 0, null());
                    worked(c.method::<NextSize>(5)(c.0, &mut next))?;
                    if next == 0 {
                        return Some(());
                    }
                    worked(c.method::<GetBuffer>(3)(c.0, &mut bytes, &mut count, &mut flags, null_mut(), null_mut()))?;
                    if flags & SILENT != 0 || bytes.is_null() {
                        out.resize(out.len() + count as usize, 0.0);
                    } else {
                        let frames = std::slice::from_raw_parts(bytes, count as usize);
                        out.extend(frames.iter().map(|[left, right]| (left + right) / 2.0));
                    }
                    worked(c.method::<Release>(4)(c.0, count))?;
                }
            }
        }
    }

    /// Needs a computer that plays something at this moment.
    #[test]
    #[ignore]
    fn the_computer_can_be_heard() {
        hear(|| Some(Ear::open()?), Ear::listen);
    }
}

#[cfg(all(target_os = "linux", not(test)))]
use linux as ear;

/// What Linux plays. PulseAudio and PipeWire both come with a small program that writes it down.
#[cfg(target_os = "linux")]
#[cfg_attr(test, allow(dead_code))]
mod linux {
    use super::*;
    use std::io::Read;
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{Receiver, TryRecvError, channel};

    /// The monitor belongs to the output that was chosen at the start. After so much silence it is worth a look
    /// whether another one plays.
    const DULL: Duration = Duration::from_secs(5);

    const PULSE: &[&str] =
        &["parec", "--device=@DEFAULT_MONITOR@", "--format=float32le", "--rate=48000", "--channels=1", "--latency-msec=25", "--client-name=Fidoo App"];
    const PIPEWIRE: &[&str] = &[
        "pw-record", "--raw", "-P", "{ stream.capture.sink = true }", "--format", "f32", "--rate", "48000", "--channels", "1", "--latency",
        "25ms", "-",
    ];

    pub struct Ear {
        program: Child,
        samples: Receiver<Vec<f32>>,
        heard: Instant,
    }

    impl Ear {
        pub fn open() -> Option<Ear> {
            [PULSE, PIPEWIRE].into_iter().find_map(Ear::with)
        }

        fn with(command: &[&str]) -> Option<Ear> {
            let mut start = Command::new(command[0]);
            start.args(&command[1..]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
            let mut program = start.spawn().ok()?;
            let mut pipe = program.stdout.take()?;
            let (sink, samples) = channel();
            std::thread::spawn(move || {
                let (mut bytes, mut filled) = ([0u8; 4096], 0);
                while let Ok(n @ 1..) = pipe.read(&mut bytes[filled..]) {
                    filled += n;
                    let whole = filled / 4 * 4;
                    let part = bytes[..whole].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
                    bytes.copy_within(whole..filled, 0);
                    filled -= whole;
                    if sink.send(part).is_err() {
                        break;
                    }
                }
            });
            // Whoever cannot reach the sound system gives up at once.
            std::thread::sleep(Duration::from_millis(150));
            let mut ear = Ear { program, samples, heard: Instant::now() };
            matches!(ear.program.try_wait(), Ok(None)).then_some(ear)
        }

        /// Adds what has been played since the last time. None if the output may be another one now.
        pub fn listen(&mut self, out: &mut Vec<f32>) -> Option<()> {
            loop {
                match self.samples.try_recv() {
                    Ok(part) => out.extend(part),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return None,
                }
            }
            if out.iter().any(|s| *s != 0.0) {
                self.heard = Instant::now();
            }
            (self.heard.elapsed() < DULL).then_some(())
        }
    }

    impl Drop for Ear {
        fn drop(&mut self) {
            let _ = self.program.kill();
            let _ = self.program.wait();
        }
    }

    /// `.github/linux.sh` plays a tone into an output that leads nowhere.
    #[test]
    #[ignore]
    fn the_computer_can_be_heard() {
        hear(Ear::open, Ear::listen);
    }

    #[test]
    #[ignore]
    fn pipewire_can_be_heard() {
        hear(|| Ear::with(PIPEWIRE), Ear::listen);
    }
}

#[cfg(test)]
fn hear<E>(open: impl Fn() -> Option<E>, listen: impl Fn(&mut E, &mut Vec<f32>) -> Option<()>) {
    let mut ear = open().expect("no way to hear the computer");
    let (mut bars, mut all, mut loudest) = (Bars::new(15), 0, [0.0f32; 15]);
    for _ in 0..100 {
        let mut samples = vec![];
        listen(&mut ear, &mut samples).unwrap();
        all += samples.len();
        bars.step(&samples, 0.02, 112);
        loudest.iter_mut().zip(&bars.levels).for_each(|(a, b)| *a = a.max(*b));
        std::thread::sleep(TICK);
    }
    println!("{all} samples, the loudest of each bar: {loudest:.2?}, now {:.2?}, top {:.1} dB", bars.levels, bars.top);
    assert!(all > RATE as usize, "{all} samples in two seconds");
    assert!(loudest.iter().any(|l| *l > 0.5));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Board, Model};

    const LOOK: Look = Look { hue: 85, sat: 255, val: 255, speed: 112 };

    fn tone(hertz: f32, loud: f32, samples: usize) -> Vec<f32> {
        (0..samples).map(|i| (TAU * hertz * i as f32 / RATE as f32).sin() * loud).collect()
    }

    /// Bars after a second of this sound.
    fn after(sound: &[f32]) -> Bars {
        let mut b = Bars::new(15);
        sound.chunks(960).for_each(|part| b.step(part, 0.02, 112));
        b
    }

    fn highest(b: &Bars) -> usize {
        (0..b.levels.len()).max_by(|a, c| b.levels[*a].total_cmp(&b.levels[*c])).unwrap()
    }

    #[test]
    fn a_full_tone_is_at_zero_decibels() {
        let all = loudness(&tone(1500.0, 1.0, WINDOW), 1);
        // The soft edges of the window spread a tone over three bins, which adds 1.8 dB.
        assert!((all[0] - 1.8).abs() < 0.3, "{all:?}");
    }

    #[test]
    fn the_bass_is_on_the_left_and_the_treble_on_the_right() {
        let places: Vec<usize> = [55.0, 200.0, 800.0, 3000.0, 11_000.0].map(|f| highest(&after(&tone(f, 0.3, 48_000)))).to_vec();
        assert!(places.is_sorted_by(|a, b| a < b), "{places:?}");
        assert!(places[0] <= 1 && places[4] >= 13, "{places:?}");
        for f in [55.0, 800.0, 11_000.0] {
            let b = after(&tone(f, 0.3, 48_000));
            assert!(b.levels.iter().filter(|l| **l > 0.9).count() <= 2, "{f} Hz: {:?}", b.levels);
        }
    }

    #[test]
    fn quiet_music_fills_the_keyboard_too_but_silence_does_not() {
        let quiet = after(&tone(440.0, 0.01, 48_000));
        assert!(quiet.levels[highest(&quiet)] > 0.95);
        let nothing = after(&vec![0.0; 48_000]);
        assert!(nothing.levels.iter().all(|l| *l == 0.0), "{:?}", nothing.levels);
        let hiss = after(&tone(440.0, 0.0001, 48_000));
        assert!(hiss.levels.iter().all(|l| *l < 0.1), "{:?}", hiss.levels);
    }

    #[test]
    fn the_bars_fall_when_the_music_stops() {
        let mut b = after(&tone(440.0, 0.5, 48_000));
        let at = highest(&b);
        (0..5).for_each(|_| b.step(&[], 0.02, 112));
        assert!(b.levels[at] < 1.0 && b.peaks[at] > b.levels[at], "the point stays above the bar");
        (0..200).for_each(|_| b.step(&[], 0.02, 112));
        assert!(b.levels.iter().chain(&b.peaks).all(|l| *l == 0.0));
    }

    #[test]
    fn a_full_bar_lights_the_whole_column() {
        for model in Board::all() {
            let grid = Grid::new(&Board::new(model));
            let mut b = Bars::new(grid.cols as usize);
            let bright = |c: Rgb| *c.iter().max().unwrap() as i32;
            let colours = |b: &Bars| grid.spots.iter().map(|s| bright(b.colour(s, grid.rows as i32, LOOK))).collect::<Vec<_>>();
            assert!(colours(&b).iter().all(|v| (1..12).contains(v)), "a dim ground is left in silence");
            b.levels.fill(1.0);
            assert!(colours(&b).iter().all(|v| *v > 240), "{:?}", colours(&b));
            // Half of the bar is half of the rows.
            b.levels.fill(0.5);
            let lit = |row: u8| grid.spots.iter().zip(colours(&b)).filter(|(s, _)| s.row == row).all(|(_, v)| v > 100);
            assert!(lit(grid.rows - 1) && !lit(0));
        }
    }

    #[test]
    fn a_listener_shows_what_it_hears() {
        let grid = Grid::new(&Board::new(Model::Qk61V2));
        let l = Listener::start(&grid, LOOK, Screen::default());
        let limit = Instant::now() + Duration::from_secs(5);
        while !l.colours().iter().flatten().any(|v| *v > 200) {
            assert!(Instant::now() < limit);
            std::thread::sleep(TICK);
        }
        assert!(!l.is_deaf());
    }
}
