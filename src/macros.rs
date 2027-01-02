//! Macros: a list of simple steps on screen, QMK's byte format in the keyboard.

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    /// Typed as on a US keyboard, so only ASCII characters are possible.
    Text(String),
    /// Presses the modifiers, taps the key, releases the modifiers.
    Tap { mods: u8, key: u8 },
    Down(u8),
    Up(u8),
    /// Milliseconds.
    Wait(u32),
}

const PREFIX: u8 = 1;
const TAP: u8 = 1;
const DOWN: u8 = 2;
const UP: u8 = 3;
const DELAY: u8 = 4;

pub fn typeable(c: char) -> bool {
    matches!(c, ' '..='~' | '\n' | '\t')
}

/// Keycodes of the modifiers in `mods`, in pressing order.
fn modifier_keys(mods: u8) -> impl DoubleEndedIterator<Item = u8> {
    let side = if mods & crate::keycodes::RIGHT != 0 { 4 } else { 0 };
    (0..4u8).filter(move |bit| mods & (1 << bit) != 0).map(move |bit| 0xE0 + side + bit)
}

fn encode_one(steps: &[Step], out: &mut Vec<u8>) {
    for step in steps {
        match step {
            Step::Text(t) => out.extend(t.chars().filter(|c| typeable(*c)).map(|c| c as u8)),
            Step::Tap { mods, key } => {
                modifier_keys(*mods).for_each(|m| out.extend([PREFIX, DOWN, m]));
                if *key != 0 {
                    out.extend([PREFIX, TAP, *key]);
                }
                modifier_keys(*mods).rev().for_each(|m| out.extend([PREFIX, UP, m]));
            }
            Step::Down(k) => out.extend([PREFIX, DOWN, *k]),
            Step::Up(k) => out.extend([PREFIX, UP, *k]),
            Step::Wait(ms) => {
                out.extend([PREFIX, DELAY]);
                out.extend(ms.to_string().bytes());
                out.push(b'|');
            }
        }
    }
}

fn join(macros: &[Vec<Step>]) -> Vec<u8> {
    let mut out = Vec::new();
    for m in macros {
        encode_one(m, &mut out);
        out.push(0);
    }
    out
}

pub fn encoded_len(macros: &[Vec<Step>]) -> usize {
    join(macros).len()
}

/// Fills a buffer of exactly `size` bytes, or returns `None` when the macros do not fit.
pub fn encode(macros: &[Vec<Step>], size: usize) -> Option<Vec<u8>> {
    let mut out = join(macros);
    (out.len() <= size).then(|| {
        out.resize(size, 0);
        out
    })
}

fn decode_one(bytes: &[u8]) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != PREFIX {
            let c = bytes[i] as char;
            match steps.last_mut() {
                Some(Step::Text(t)) => t.push(c),
                _ => steps.push(Step::Text(c.to_string())),
            }
            i += 1;
            continue;
        }
        let Some(&kind) = bytes.get(i + 1) else { break };
        if kind == DELAY {
            let digits: Vec<u8> = bytes[i + 2..].iter().copied().take_while(u8::is_ascii_digit).collect();
            i += 2 + digits.len() + 1;
            steps.push(Step::Wait(String::from_utf8_lossy(&digits).parse().unwrap_or(0)));
            continue;
        }
        let Some(&key) = bytes.get(i + 2) else { break };
        match kind {
            TAP => steps.push(Step::Tap { mods: 0, key }),
            DOWN => steps.push(Step::Down(key)),
            UP => steps.push(Step::Up(key)),
            _ => {}
        }
        i += 3;
    }
    fold_combos(steps)
}

/// Turns "Ctrl down, tap C, Ctrl up" back into one step.
fn fold_combos(steps: Vec<Step>) -> Vec<Step> {
    let mut out = Vec::with_capacity(steps.len());
    let mut i = 0;
    'next: while i < steps.len() {
        for mods in (1..32u8).filter(|m| m & 0x0F != 0) {
            let count = modifier_keys(mods).count();
            let Some(Step::Tap { mods: 0, key }) = steps.get(i + count) else { continue };
            let mut wanted: Vec<Step> = modifier_keys(mods).map(Step::Down).collect();
            wanted.push(Step::Tap { mods: 0, key: *key });
            wanted.extend(modifier_keys(mods).rev().map(Step::Up));
            if steps[i..].starts_with(&wanted) {
                out.push(Step::Tap { mods, key: *key });
                i += wanted.len();
                continue 'next;
            }
        }
        out.push(steps[i].clone());
        i += 1;
    }
    out
}

pub fn decode(buffer: &[u8], count: usize) -> Vec<Vec<Step>> {
    let mut macros: Vec<_> = buffer.split(|b| *b == 0).take(count).map(decode_one).collect();
    macros.resize(count, Vec::new());
    macros
}

/// The bytes of each macro as they lie in the memory.
pub fn split(buffer: &[u8], count: usize) -> Vec<Vec<u8>> {
    let mut macros: Vec<_> = buffer.split(|b| *b == 0).take(count).map(<[u8]>::to_vec).collect();
    macros.resize(count, vec![]);
    macros
}

/// The opposite of `split`, without the rest of the memory.
pub fn chain(macros: &[Vec<u8>]) -> Vec<u8> {
    macros.iter().flat_map(|m| m.iter().copied().chain([0])).collect()
}

/// Finds places for the macros of somebody else next to the `count` ones in the memory `mine`, and none of those is
/// touched. Returns the number that each has got, and the new memory if it has changed. Empty macros and those for
/// which there is no room have no number.
pub fn beside(mine: &[u8], count: usize, theirs: &[Vec<u8>]) -> (Vec<Option<u8>>, Option<Vec<u8>>) {
    let (mut list, mut places, mut changed) = (split(mine, count), vec![None; theirs.len()], false);
    // At first each one tries to keep its number, then come those whose number is taken.
    for keeps in [true, false] {
        for (n, new) in theirs.iter().enumerate().filter(|(_, m)| !m.is_empty()) {
            if places[n].is_some() {
                continue;
            }
            places[n] = list.iter().position(|m| m == new).map(|at| at as u8);
            let free = |at: &usize| list.get(*at).is_some_and(Vec::is_empty);
            let place = if keeps { Some(n).filter(free) } else { (0..list.len()).find(free) };
            let (None, Some(at)) = (places[n], place) else { continue };
            list[at] = new.clone();
            if chain(&list).len() > mine.len() {
                list[at].clear();
                continue;
            }
            (places[n], changed) = (Some(at as u8), true);
        }
    }
    let memory = changed.then(|| {
        let mut raw = chain(&list);
        raw.resize(mine.len(), 0);
        raw
    });
    (places, memory)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keycodes::{CTRL, RIGHT, SHIFT};

    #[test]
    fn macros_of_somebody_else_find_places_next_to_the_own_ones() {
        let theirs = |list: &[&str]| list.iter().map(|m| m.as_bytes().to_vec()).collect::<Vec<_>>();
        let memory = |list: &[&str], size| {
            let mut raw = chain(&theirs(list));
            raw.resize(size, 0);
            raw
        };
        let mine = memory(&["mine", "", "both", ""], 20);
        let (places, new) = beside(&mine, 4, &theirs(&["a", "b", "", "both"]));
        assert_eq!(places, [Some(3), Some(1), None, Some(2)], "b keeps its number, and nothing is stored twice");
        assert_eq!(new, Some(memory(&["mine", "b", "both", "a"], 20)));
        // Once they are there, nothing changes any more.
        let (again, same) = beside(&new.unwrap(), 4, &theirs(&["a", "b", "", "both"]));
        assert_eq!((again, same), (places, None));
        // No free place, and no free bytes: the short one still goes in.
        assert_eq!(beside(&memory(&["1", "2"], 9), 2, &theirs(&["x"])), (vec![None], None));
        let (places, new) = beside(&memory(&["1234", "", ""], 9), 3, &theirs(&["", "too long", "ok"]));
        assert_eq!((places, new), (vec![None, None, Some(2)], Some(memory(&["1234", "", "ok"], 9))));
    }

    #[test]
    fn steps_survive_the_keyboard_format() {
        let macros = vec![
            vec![Step::Text("Hello, world!".into()), Step::Tap { mods: 0, key: 0x28 }],
            vec![],
            vec![Step::Tap { mods: CTRL | SHIFT, key: 0x29 }, Step::Wait(250), Step::Tap { mods: CTRL | RIGHT, key: 6 }],
            vec![Step::Down(0xE1), Step::Text("abc".into()), Step::Up(0xE1)],
        ];
        let raw = encode(&macros, 256).unwrap();
        assert_eq!(raw.len(), 256);
        assert_eq!(decode(&raw, 4), macros);
    }

    #[test]
    fn oversized_macros_are_refused() {
        assert!(encode(&[vec![Step::Text("x".repeat(100))]], 64).is_none());
    }

    #[test]
    fn broken_memory_does_not_panic() {
        for raw in [&[1u8][..], &[1, 2], &[1, 4, 49], &[1, 9, 9, 65], &[]] {
            decode(raw, 2);
        }
    }

    #[test]
    fn unsupported_letters_are_left_out() {
        let raw = encode(&[vec![Step::Text("да ok".into())]], 16).unwrap();
        assert_eq!(&raw[..4], b" ok\0");
    }
}
