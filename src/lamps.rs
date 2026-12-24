//! Talking through the 2.4 GHz dongle, which passes no data of a program. What it does pass are the lamps of the three
//! locks on the way to the keyboard and media codes on the way back, so these carry the packets. The keyboard repeats
//! every change of the lamps, and only then the next one follows. See `docs/PROTOCOL.md`.

use crate::via::{Error, PACKET, Result, Transport};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

/// Num, Caps and Scroll Lock are the bits 0, 1 and 2. All three at once begin a message.
const ALL: u8 = 7;
/// The first of the 64 media codes. They have no meaning in the tables of USB.
pub const CODES: u16 = 0x0110;
/// In the code for a change of the lamps: it belongs to a message.
const TAKEN: u8 = 0x08;
/// Changes with every code of an answer, so that a lost one is noticed.
const TURN: u8 = 0x20;

/// A keyboard repeats a change after 24 ms, now and then after 36 ms. At rest it looks every 120 ms only.
const ECHO: Duration = Duration::from_millis(60);
/// The dongle loses about one change of the lamps in two hundred. Told again, it goes through.
const REPEATS: usize = 5;
const ANSWER: Duration = Duration::from_millis(700);
const NEXT: Duration = Duration::from_millis(300);
/// If the keyboard says nothing for so long, it has seen the lamps and has forgotten a message without an end.
const FORGET: Duration = Duration::from_millis(260);
const TRIES: usize = 6;

/// What the dongle does for the two sides.
pub trait Wire: Send {
    /// Lights the lamps of the keyboard behind the dongle. The locks themselves stay as they are.
    fn show(&mut self, lamps: u8) -> Result<()>;
    /// The lamps as the locks want them.
    fn locks(&mut self) -> u8;
    /// Waits for the next media code of Fidoo, counted from the first one.
    fn code(&mut self, timeout: Duration) -> Result<Option<u8>>;
    fn pause(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

pub struct Lamps<W: Wire> {
    wire: W,
    /// The lamps that were shown last, until the locks have them back.
    lit: Option<u8>,
    /// Whether the keyboard has certainly seen the lamps that are on now, and how the locks were then.
    seen: Option<u8>,
    answer: Option<[u8; PACKET]>,
    /// The app is about to end, and nothing new may begin.
    closing: Arc<AtomicBool>,
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0x5A, |sum: u8, b| sum.rotate_left(1) ^ b)
}

/// The changes of the lamps that make up a message, without the one that begins it. Two bytes at a time are a number
/// with the base seven, because three lamps can change in seven ways.
fn changes(packet: &[u8; PACKET]) -> Vec<u8> {
    let length = packet.iter().rposition(|b| *b != 0).map_or(1, |n| n + 1);
    let mut message = vec![length as u8];
    message.extend_from_slice(&packet[..length]);
    message.push(checksum(&message));
    message.resize(message.len().next_multiple_of(2), 0);
    let words = message.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]]) as u32);
    words.flat_map(|word| (0..6).rev().map(move |n| (word / 7u32.pow(n) % 7) as u8 + 1)).collect()
}

impl<W: Wire> Lamps<W> {
    pub fn new(wire: W, closing: Arc<AtomicBool>) -> Self {
        Lamps { wire, lit: None, seen: None, answer: None, closing }
    }

    fn show(&mut self, lamps: u8) -> Result<()> {
        self.lit = Some(lamps);
        self.wire.show(lamps)
    }

    /// Lights the lamps and waits until the keyboard says that it has seen them.
    fn tell(&mut self, lamps: u8) -> Result<Option<u8>> {
        for _ in 0..REPEATS {
            self.show(lamps)?;
            let echo = self.wire.code(ECHO)?;
            if echo.is_some() {
                return Ok(echo);
            }
        }
        Ok(None)
    }

    /// Sends the packet and waits for the answer. Nothing comes back if something went wrong on the way, or `false`
    /// if there was nobody at all.
    fn attempt(&mut self, packet: &[u8; PACKET]) -> Result<std::result::Result<[u8; PACKET], bool>> {
        let locks = self.wire.locks();
        let mut lamps = match (self.lit, self.seen.take()) {
            (Some(lamps), Some(then)) if then == locks => lamps,
            _ => {
                self.show(locks)?;
                // The time to forget begins with the last change.
                let mut left = 100;
                while self.wire.code(FORGET)?.is_some() && left > 0 {
                    left -= 1;
                }
                locks
            }
        };
        while self.wire.code(Duration::ZERO)?.is_some() {}
        for (n, change) in std::iter::once(ALL).chain(changes(packet)).enumerate() {
            lamps ^= change;
            let echo = self.tell(lamps)?;
            if echo != Some(lamps | TAKEN) {
                // It has seen the lamps but has forgotten the beginning: a new one can follow at once. Any other code
                // means that somebody has pressed Caps Lock meanwhile.
                self.seen = (echo == Some(lamps)).then_some(locks);
                return Ok(Err(n > 0 || echo.is_some()));
            }
        }
        let Some(answer) = self.listen(packet)? else { return Ok(Err(true)) };
        self.seen = Some(locks);
        Ok(Ok(answer))
    }

    /// The answer tells only what is not the same as in the question.
    fn listen(&mut self, packet: &[u8; PACKET]) -> Result<Option<[u8; PACKET]>> {
        let (mut bits, mut held, mut turn, mut patience) = (0u32, 0, TURN, ANSWER);
        let mut bytes = vec![];
        while bytes.len() < 2 || bytes.len() < bytes[0] as usize + 3 {
            let Some(code) = self.wire.code(patience)?.filter(|c| c & TURN == turn) else { return Ok(None) };
            (turn, patience) = (turn ^ TURN, NEXT);
            bits = bits << 5 | (code & 0x1F) as u32;
            held += 5;
            if held >= 8 {
                held -= 8;
                bytes.push((bits >> held) as u8);
            }
        }
        let sum = bytes.pop();
        let place = bytes[1] as usize..bytes[1] as usize + bytes[0] as usize;
        let mut answer = *packet;
        match answer.get_mut(place) {
            Some(part) if sum == Some(checksum(&bytes)) => part.copy_from_slice(&bytes[2..]),
            _ => return Ok(None),
        }
        Ok(Some(answer))
    }

    /// Gives the lamps back to the locks. If one of the locks is pressed right now, it takes another turn.
    fn give_back(&mut self) -> Result<()> {
        for _ in 0..3 {
            let locks = self.wire.locks();
            let Some(lamps) = self.lit.filter(|l| *l != locks) else { break };
            let certain = self.seen.take().is_some();
            // All three at once would begin a message.
            if lamps ^ locks == ALL {
                self.tell(lamps ^ 1)?;
            }
            let echo = self.tell(locks)?;
            self.seen = (certain && echo == Some(locks)).then_some(locks);
        }
        Ok(())
    }
}

impl<W: Wire> Transport for Lamps<W> {
    fn send(&mut self, packet: &[u8; PACKET]) -> Result<()> {
        self.answer = None;
        let mut silent = 0;
        for _ in 0..TRIES {
            if self.closing.load(Relaxed) {
                break;
            }
            match self.attempt(packet)? {
                Ok(answer) => {
                    self.answer = Some(answer);
                    return Ok(());
                }
                Err(somebody) => silent += !somebody as u32,
            }
            if silent == 2 {
                break;
            }
        }
        // Let the lamps be right whatever comes next.
        self.give_back()?;
        Err(Error::Silent)
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<[u8; PACKET]>> {
        let answer = self.answer.take();
        if answer.is_none() {
            self.wire.pause(timeout);
        }
        Ok(answer)
    }

    fn rest(&mut self) {
        // The next question will find out what is wrong.
        let _ = self.give_back();
    }

    fn calls(&mut self) -> bool {
        let mut any = false;
        while let Ok(Some(_)) = self.wire.code(Duration::ZERO) {
            any = true;
        }
        any
    }
}

impl<W: Wire> Drop for Lamps<W> {
    fn drop(&mut self) {
        self.rest();
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::board::Model;
    use crate::demo::DemoKeyboard;
    use crate::via::Via;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// The keyboard behind the dongle, as `firmware/qk61/fidoo.c` does it, but without a clock.
    pub struct Far {
        pub keyboard: DemoKeyboard,
        pub asleep: bool,
        pub locks: u8,
        lamps: u8,
        open: bool,
        digits: Vec<u8>,
        pub codes: VecDeque<u8>,
        /// How many changes of the lamps the keyboard has noticed.
        pub seen: u32,
        pub shown: Vec<u8>,
        /// Trouble on the way: what happens at which change of the lamps.
        pub trouble: Vec<(usize, Trouble)>,
        pub waited: Duration,
        /// Since the last change that the keyboard has noticed.
        silent: Duration,
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    pub enum Trouble {
        /// The code for the change does not arrive.
        LostCode,
        /// The dongle loses the change.
        Lost,
        /// It has forgotten the message when it notices the change.
        Forgotten,
        /// The user presses a lock, and the system lights its lamp on all the keyboards.
        Lock(u8),
        /// One of the codes of the next answer does not arrive.
        TornAnswer,
    }

    #[derive(Clone)]
    pub struct Air(pub Arc<Mutex<Far>>);

    impl Air {
        /// A test that has failed still has to give the lamps back.
        pub fn far(&self) -> std::sync::MutexGuard<'_, Far> {
            self.0.lock().unwrap_or_else(|e| e.into_inner())
        }

        pub fn new(keyboard: DemoKeyboard) -> Self {
            Air(Arc::new(Mutex::new(Far {
                keyboard,
                asleep: false,
                locks: 1,
                lamps: 1,
                open: false,
                digits: vec![],
                codes: VecDeque::new(),
                seen: 0,
                shown: vec![],
                trouble: vec![],
                waited: Duration::ZERO,
                silent: Duration::ZERO,
            })))
        }
    }

    impl Far {
        pub fn see(&mut self, lamps: u8) {
            let change = lamps ^ std::mem::replace(&mut self.lamps, lamps);
            if change == 0 || self.asleep {
                return;
            }
            self.seen += 1;
            self.silent = Duration::ZERO;
            if self.open {
                self.digits.push(change - 1);
            } else if change == ALL {
                self.open = true;
                self.digits.clear();
            }
            self.codes.push_back(lamps | if self.open { TAKEN } else { 0 });
            let number = |d: &[u8]| d.iter().fold(0u32, |n, d| n * 7 + *d as u32);
            let bytes: Vec<u8> = self.digits.chunks_exact(6).flat_map(|d| (number(d) as u16).to_be_bytes()).collect();
            if !self.open || bytes.len() < 2 || bytes.len() < bytes[0] as usize + 2 || self.digits.len() % 6 != 0 {
                return;
            }
            self.open = false;
            let n = bytes[0] as usize;
            if bytes[n + 1] != checksum(&bytes[..n + 1]) {
                return;
            }
            let mut question = [0; PACKET];
            question[..n].copy_from_slice(&bytes[1..n + 1]);
            self.keyboard.send(&question).unwrap();
            let answer = self.keyboard.receive(Duration::ZERO).unwrap().unwrap();
            self.codes.extend(codes(&question, &answer));
        }
    }

    fn codes(question: &[u8; PACKET], answer: &[u8; PACKET]) -> Vec<u8> {
        let other: Vec<usize> = (0..PACKET).filter(|i| question[*i] != answer[*i]).collect();
        let (first, end) = (other.first().copied().unwrap_or(0), other.last().map_or(0, |n| n + 1));
        let mut message = vec![(end - first) as u8, first as u8];
        message.extend_from_slice(&answer[first..end]);
        message.push(checksum(&message));
        let bit = |n: usize| message.get(n / 8).map_or(0, |b| b >> (7 - n % 8) & 1);
        let count = (message.len() * 8).div_ceil(5);
        (0..count).map(|c| (0..5).fold(0, |v, i| v << 1 | bit(c * 5 + i)) | if c % 2 == 0 { TURN } else { 0 }).collect()
    }

    impl Wire for Air {
        fn show(&mut self, lamps: u8) -> Result<()> {
            let mut far = self.far();
            far.shown.push(lamps);
            let place = far.shown.len();
            let trouble = far.trouble.iter().find(|t| t.0 == place).map(|t| t.1);
            if let Some(Trouble::Lock(lock)) = trouble {
                far.locks ^= lock;
                let locks = far.locks;
                far.see(locks);
            }
            match trouble {
                Some(Trouble::Lost) => return Ok(()),
                Some(Trouble::Forgotten) => far.open = false,
                _ => {}
            }
            far.see(lamps);
            match trouble {
                Some(Trouble::LostCode) => drop(far.codes.pop_back()),
                Some(Trouble::TornAnswer) => drop(far.codes.remove(3)),
                _ => {}
            }
            Ok(())
        }

        fn locks(&mut self) -> u8 {
            self.far().locks
        }

        fn code(&mut self, timeout: Duration) -> Result<Option<u8>> {
            let mut far = self.far();
            let code = far.codes.pop_front();
            if code.is_none() {
                far.waited += timeout;
                far.silent += timeout;
                far.open &= far.silent < Duration::from_millis(200);
            }
            Ok(code)
        }

        fn pause(&mut self, time: Duration) {
            let mut far = self.far();
            far.waited += time;
            if time >= FORGET {
                far.open = false;
            }
        }
    }

    fn far_away() -> (Via, Air) {
        let air = Air::new(DemoKeyboard::new(Model::Qk61V2).with_fidoo());
        (Via::new(Box::new(Lamps::new(air.clone(), Default::default()))), air)
    }

    /// The same example is in `docs/PROTOCOL.md` and in `firmware/test/fidoo_test.c`.
    #[test]
    fn both_sides_speak_the_same_language() {
        let mut packet = [0; PACKET];
        packet[..3].copy_from_slice(&[8, 0x46, 3]);
        let mut lamps = 1;
        let way: Vec<u8> = std::iter::once(ALL)
            .chain(changes(&packet))
            .map(|c| {
                lamps ^= c;
                lamps
            })
            .collect();
        assert_eq!(way, [6, 7, 6, 5, 7, 1, 6, 4, 5, 1, 3, 5, 1, 0, 2, 5, 1, 0, 3]);
        let mut answer = packet;
        answer[3..5].copy_from_slice(&[44, 45]);
        let spoken = [32, 8, 33, 18, 56, 11, 46, 12];
        assert_eq!(codes(&packet, &answer), spoken);
        let air = Air::new(DemoKeyboard::new(Model::Qk61V2));
        air.far().codes.extend(spoken);
        assert_eq!(Lamps::new(air, Default::default()).listen(&packet).unwrap(), Some(answer));
    }

    #[test]
    fn everything_goes_through_the_lamps_and_back() {
        let (mut via, air) = far_away();
        assert_eq!(via.hello().unwrap().battery, 78);
        let layers = air.far().keyboard.memory.lock().unwrap().layers.clone();
        assert_eq!(via.read_keymap(layers.len(), layers[0].len()).unwrap(), layers);
        via.write_key(2, 4, 13, 0xFFFF).unwrap();
        assert_eq!(air.far().keyboard.memory.lock().unwrap().layers[2][4 * 16 + 13], 0xFFFF);
        assert_eq!(via.light(0x10, 1), Err(Error::Unsupported));
        let picture: Vec<u8> = (0..196).map(|n| n as u8 ^ 0xA5).collect();
        via.set_picture(3, 0, &picture).unwrap();
        assert_eq!(via.picture(3, 196).unwrap(), picture);
        via.rest();
        let far = air.far();
        assert_eq!((far.lamps, far.open), (far.locks, false), "the lamps show the locks again");
        assert!(far.waited < Duration::from_millis(300), "nothing had to be said twice: {:?}", far.waited);
    }

    #[test]
    fn whatever_happens_on_the_way_the_packet_arrives_once_it_is_understood() {
        for place in 1..60 {
            for trouble in [Trouble::LostCode, Trouble::Lost, Trouble::Forgotten, Trouble::Lock(2), Trouble::Lock(7), Trouble::TornAnswer] {
                let (mut via, air) = far_away();
                air.far().trouble.push((place, trouble));
                via.set_light(3, 2, [77, 0]).unwrap();
                assert_eq!(via.light(3, 2).unwrap()[0], 77, "{trouble:?} at {place}");
                via.rest();
                // Three locks at once look like the beginning of a message, and the keyboard forgets it by itself.
                let far = air.far();
                assert_eq!((far.lamps, far.open && trouble != Trouble::Lock(7)), (far.locks, false), "{trouble:?} at {place}");
            }
        }
    }

    #[test]
    fn the_end_of_the_app_does_not_wait_for_the_end_of_a_long_talk() {
        let air = Air::new(DemoKeyboard::new(Model::Qk61V2).with_fidoo());
        let closing = Arc::new(AtomicBool::new(false));
        let mut via = Via::new(Box::new(Lamps::new(air.clone(), closing.clone())));
        via.version().unwrap();
        closing.store(true, Relaxed);
        let before = air.far().shown.len();
        assert_eq!(via.version(), Err(Error::Silent));
        let far = air.far();
        assert!(far.shown.len() - before <= 2, "only the lamps go back");
        assert_eq!(far.lamps, far.locks);
    }

    #[test]
    fn a_keyboard_that_sleeps_is_given_up_soon_and_gets_its_lamps_back() {
        let (mut via, air) = far_away();
        air.far().asleep = true;
        assert_eq!(via.version(), Err(Error::Silent));
        assert!(!via.calls());
        let mut far = air.far();
        assert!(far.waited < Duration::from_millis(2000), "{:?}", far.waited);
        assert_eq!(far.shown.last(), Some(&far.locks));
        // It wakes up and says so.
        far.asleep = false;
        far.codes.push_back(0x3F);
        drop(far);
        assert!(via.calls());
        assert_eq!(via.version().unwrap(), 12);
    }
}
