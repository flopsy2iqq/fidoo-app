//! Games that a person plays on the keys. They know nothing of windows and keyboards: ways go in, colours come out.
//! The modes of the same names in `light/games.c` play themselves inside the keyboard.

use crate::effects::hsv;
use crate::engine::{Grid, Look, Rgb, Spot};
use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

impl Way {
    const ALL: [Way; 4] = [Way::Up, Way::Left, Way::Down, Way::Right];

    fn back(self) -> Way {
        match self {
            Way::Up => Way::Down,
            Way::Down => Way::Up,
            Way::Left => Way::Right,
            Way::Right => Way::Left,
        }
    }
}

/// What the player does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Go {
    Way(Way),
    /// Space or Enter: drops a block, starts anew after the end.
    Act,
}

pub trait Game: Send {
    fn go(&mut self, go: Go);
    /// Moves on by so many milliseconds.
    fn step(&mut self, ms: f32);
    fn colours(&self, look: Look) -> Vec<Rgb>;
    fn score(&self) -> u32;
    fn is_over(&self) -> bool;
}

struct Dice(u32);

impl Dice {
    /// A number below `n`.
    fn pick(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize % n.max(1)
    }
}

/// The hue turned by `turn`, with a value from 0 to 255.
fn chosen(look: Look, turn: i32, v: f32) -> Rgb {
    hsv((look.hue as i32 + turn).rem_euclid(256) as f32, look.sat as f32, v.clamp(0.0, 255.0) / 255.0)
}

fn paint(hue: u8, sat: u8, v: f32) -> Rgb {
    hsv(hue as f32, sat as f32, v.clamp(0.0, 255.0) / 255.0)
}

/// Goes up and down between 0 and 1, once in `length` milliseconds.
fn pulse(clock: f32, length: f32) -> f32 {
    0.5 - 0.5 * (clock / length * std::f32::consts::TAU).cos()
}

/// The keys as a field. Columns go the way fingers do: 1, Q, A and Z stand one below the other. The bottom row has
/// too few keys for that, so there the nearest one counts.
pub struct Field {
    rows: Vec<Vec<usize>>,
    spots: Vec<Spot>,
}

/// A place on the field. The column is remembered on wide keys, so that the way back up is the same.
#[derive(Clone, Copy, PartialEq, Debug)]
struct At {
    key: usize,
    col: usize,
}

impl Field {
    pub fn new(grid: &Grid) -> Field {
        let row = |r| {
            let mut keys: Vec<usize> = (0..grid.spots.len()).filter(|i| grid.spots[*i].row == r).collect();
            keys.sort_by_key(|i| grid.spots[*i].x);
            keys
        };
        Field { rows: (0..grid.rows).map(row).collect(), spots: grid.spots.clone() }
    }

    fn keys(&self) -> usize {
        self.spots.len()
    }

    fn bottom(&self) -> usize {
        self.rows.len() - 1
    }

    /// Place in its row of the key that lies closest to this place across.
    fn nearest(&self, row: usize, x: u8) -> usize {
        let away = |k: &usize| (self.spots[*k].x.abs_diff(x)).saturating_sub(self.spots[*k].half);
        (0..self.rows[row].len()).min_by_key(|n| away(&self.rows[row][*n])).unwrap_or(0)
    }

    fn at(&self, row: usize, col: usize) -> At {
        At { key: self.rows[row][col.min(self.rows[row].len() - 1)], col }
    }

    /// The next key that way. Whoever leaves the field comes back on the other side.
    fn go(&self, from: At, way: Way) -> At {
        let (row, count) = (self.spots[from.key].row as usize, self.rows.len());
        match way {
            Way::Up | Way::Down => {
                let to = if way == Way::Up { row + count - 1 } else { row + 1 } % count;
                if to == self.bottom() {
                    let n = self.nearest(to, self.spots[self.at(row, from.col).key].x);
                    return At { key: self.rows[to][n], col: from.col };
                }
                self.at(to, from.col)
            }
            Way::Left | Way::Right => {
                let keys = &self.rows[row];
                let now = keys.iter().position(|k| *k == from.key).unwrap_or(0);
                let n = if way == Way::Left { now + keys.len() - 1 } else { now + 1 } % keys.len();
                let col = if row == self.bottom() { self.nearest(row - 1, self.spots[keys[n]].x) } else { n };
                At { key: keys[n], col }
            }
        }
    }

    fn far(&self, a: usize, b: usize) -> f32 {
        let (a, b) = (&self.spots[a], &self.spots[b]);
        (a.x as f32 - b.x as f32).hypot(a.y as f32 - b.y as f32)
    }
}

/// How the end of a game looks: the keys flash red and go out slowly.
fn end(colour: Rgb, since: f32) -> Rgb {
    let red = if since < 900.0 { 200.0 * pulse(since, 300.0) } else { 0.0 };
    let left = (1.0 - since / 1500.0).max(0.25);
    let [r, g, b] = colour.map(|v| (v as f32 * left) as u8);
    [r.max(red as u8), g, b]
}

// ------------------------------------------------------------------------------------------------------ the snake

pub struct Snake {
    field: Field,
    dice: Dice,
    /// From the head to the tail.
    body: VecDeque<usize>,
    at: At,
    way: Way,
    /// Turns that have not been taken yet. A quick hand presses two keys within one step.
    turns: VecDeque<Way>,
    food: usize,
    moves: bool,
    wait: f32,
    clock: f32,
    eaten: u32,
    over: Option<f32>,
}

impl Snake {
    pub fn new(field: Field, seed: u32) -> Snake {
        let row = field.rows.len() / 2;
        let at = field.at(row, 5);
        let body = (3..=5).rev().map(|c| field.at(row, c).key).collect();
        let mut s = Snake {
            field,
            dice: Dice(seed | 1),
            body,
            at,
            way: Way::Right,
            turns: VecDeque::new(),
            food: 0,
            moves: false,
            wait: 0.0,
            clock: 0.0,
            eaten: 0,
            over: None,
        };
        s.feed();
        s
    }

    fn feed(&mut self) {
        let free: Vec<usize> = (0..self.field.keys()).filter(|k| !self.body.contains(k)).collect();
        match free.get(self.dice.pick(free.len())) {
            Some(k) => self.food = *k,
            // The snake is as long as the keyboard.
            None => self.over = Some(0.0),
        }
    }

    fn crawl(&mut self) {
        if let Some(way) = self.turns.pop_front().filter(|w| *w != self.way.back()) {
            self.way = way;
        }
        self.at = self.field.go(self.at, self.way);
        let grows = self.at.key == self.food;
        if !grows {
            self.body.pop_back();
        }
        if self.body.contains(&self.at.key) {
            self.over = Some(0.0);
            return;
        }
        self.body.push_front(self.at.key);
        if grows {
            self.eaten += 1;
            self.feed();
        }
    }
}

impl Game for Snake {
    fn go(&mut self, go: Go) {
        let Go::Way(way) = go else { return };
        let last = self.turns.back().copied().unwrap_or(self.way);
        self.moves = true;
        if way != last && self.turns.len() < 3 {
            self.turns.push_back(way);
        }
    }

    fn step(&mut self, ms: f32) {
        self.clock += ms;
        if let Some(since) = &mut self.over {
            *since += ms;
            return;
        }
        if !self.moves {
            return;
        }
        self.wait -= ms;
        while self.wait <= 0.0 && self.over.is_none() {
            self.wait += (270.0 - 6.0 * self.eaten as f32).max(120.0);
            self.crawl();
        }
    }

    fn colours(&self, look: Look) -> Vec<Rgb> {
        let length = self.body.len() as f32;
        let colour = |k: usize| {
            let c = match self.body.iter().position(|b| *b == k) {
                Some(0) => paint(look.hue, look.sat / 4, 255.0),
                Some(n) => chosen(look, n as i32 * 4, 210.0 - 140.0 * n as f32 / length),
                None if k == self.food => paint(0, 255, 130.0 + 125.0 * pulse(self.clock, 700.0)),
                None => chosen(look, 0, 5.0),
            };
            self.over.map_or(c, |since| end(c, since))
        };
        (0..self.field.keys()).map(colour).collect()
    }

    fn score(&self) -> u32 {
        self.eaten
    }

    fn is_over(&self) -> bool {
        self.over.is_some()
    }
}

// -------------------------------------------------------------------------------------------------------- ping-pong

/// The person holds the racket on the left. It covers two rows and jumps from row to row.
pub struct Pong {
    field: Field,
    dice: Dice,
    mine: usize,
    other: f32,
    /// Place and speed of the ball, on the scale of the spots and in a second.
    ball: [f32; 2],
    speed: [f32; 2],
    moves: bool,
    returned: u32,
    over: Option<f32>,
}

const WIDE: f32 = 224.0;
const HIGH: f32 = 64.0;

impl Pong {
    pub fn new(field: Field, seed: u32) -> Pong {
        let mut dice = Dice(seed | 1);
        let slope = dice.pick(50) as f32 - 25.0;
        Pong {
            mine: field.rows.len() / 2 - 1,
            field,
            dice,
            other: HIGH / 2.0,
            ball: [WIDE / 2.0, HIGH / 2.0],
            speed: [-75.0, slope],
            moves: false,
            returned: 0,
            over: None,
        }
    }

    /// The middle of the person's racket, between two rows.
    fn racket(&self) -> f32 {
        (self.mine as f32 + 0.5) * HIGH / self.field.bottom() as f32
    }
}

impl Game for Pong {
    fn go(&mut self, go: Go) {
        self.moves = true;
        match go {
            Go::Way(Way::Up) => self.mine = self.mine.saturating_sub(1),
            Go::Way(Way::Down) => self.mine = (self.mine + 1).min(self.field.bottom() - 1),
            _ => {}
        }
    }

    fn step(&mut self, ms: f32) {
        if let Some(since) = &mut self.over {
            *since += ms;
            return;
        }
        if !self.moves {
            return;
        }
        let part = ms / 1000.0;
        for n in 0..2 {
            self.ball[n] += self.speed[n] * part;
        }
        if self.ball[1] < 0.0 || self.ball[1] > HIGH {
            self.ball[1] = if self.ball[1] < 0.0 { -self.ball[1] } else { 2.0 * HIGH - self.ball[1] };
            self.speed[1] = -self.speed[1];
        }
        // The other side never misses: the game is about how long the person holds out.
        self.other += (self.ball[1] - self.other).clamp(-90.0 * part, 90.0 * part);
        if self.ball[0] > WIDE - 14.0 && self.speed[0] > 0.0 {
            self.speed[0] = -self.speed[0];
            self.speed[1] = (self.speed[1] + self.dice.pick(60) as f32 - 30.0).clamp(-85.0, 85.0);
        }
        if self.ball[0] < 14.0 && self.speed[0] < 0.0 {
            let off = self.ball[1] - self.racket();
            // Half a key of kindness.
            if off.abs() > HIGH / self.field.bottom() as f32 + 6.0 {
                self.over = Some(0.0);
                return;
            }
            self.returned += 1;
            self.speed[0] = (-self.speed[0] * 1.06).min(230.0);
            self.speed[1] = (self.speed[1] + off * 3.0).clamp(-85.0, 85.0);
        }
    }

    fn colours(&self, look: Look) -> Vec<Rgb> {
        let step = HIGH / self.field.bottom() as f32;
        let colour = |k: usize| {
            let s = &self.field.spots[k];
            let row = &self.field.rows[s.row as usize];
            let y = s.y as f32;
            let c = if k == row[0] && (y - self.racket()).abs() < step * 0.6 {
                chosen(look, 0, 255.0)
            } else if row.last() == Some(&k) && (y - self.other).abs() < step * 0.9 {
                chosen(look, 128, 200.0)
            } else {
                let x = ((s.x as f32 - self.ball[0]).abs() - s.half as f32).max(0.0);
                let near = 1.0 - x.hypot(y - self.ball[1]) / 17.0;
                if near > 0.0 { paint(40, 30, 255.0 * near.sqrt()) } else { chosen(look, 0, 5.0) }
            };
            self.over.map_or(c, |since| end(c, since))
        };
        (0..self.field.keys()).map(colour).collect()
    }

    fn score(&self) -> u32 {
        self.returned
    }

    fn is_over(&self) -> bool {
        self.over.is_some()
    }
}

// --------------------------------------------------------------------------------------------------- falling blocks

/// Blocks fall to the left, onto Esc, Tab, Caps Lock and Shift. The bottom row does not take part.
pub struct Blocks {
    field: Field,
    dice: Dice,
    /// The colour of what has fallen, column by column.
    fallen: Vec<Vec<Option<u8>>>,
    /// Parts of the falling block as rows and columns, its place and its colour.
    block: Vec<[i32; 2]>,
    at: [i32; 2],
    hue: u8,
    /// Full columns flash for a moment before they go.
    full: Option<f32>,
    moves: bool,
    wait: f32,
    cleared: u32,
    over: Option<f32>,
}

const SHAPES: [(&[[i32; 2]], u8); 7] = [
    (&[[0, 0], [0, 1], [0, 2], [0, 3]], 128),
    (&[[0, 0], [0, 1], [1, 0], [1, 1]], 40),
    (&[[0, 0], [0, 1], [0, 2], [1, 1]], 205),
    (&[[0, 0], [0, 1], [1, 1], [1, 2]], 0),
    (&[[0, 1], [0, 2], [1, 0], [1, 1]], 85),
    (&[[0, 0], [0, 1], [0, 2], [1, 0]], 18),
    (&[[0, 0], [0, 1], [0, 2], [1, 2]], 165),
];

/// Turned by a quarter and pushed back to the corner.
fn turned(block: &[[i32; 2]]) -> Vec<[i32; 2]> {
    let wide = block.iter().map(|p| p[1]).max().unwrap_or(0);
    block.iter().map(|[r, c]| [wide - c, *r]).collect()
}

impl Blocks {
    pub fn new(field: Field, seed: u32) -> Blocks {
        let rows = field.bottom();
        let cols = field.rows[..rows].iter().map(Vec::len).min().unwrap_or(0);
        let mut b = Blocks {
            field,
            dice: Dice(seed | 1),
            fallen: vec![vec![None; rows]; cols],
            block: vec![],
            at: [0, 0],
            hue: 0,
            full: None,
            moves: false,
            wait: 0.0,
            cleared: 0,
            over: None,
        };
        b.next();
        b
    }

    fn rows(&self) -> i32 {
        self.field.bottom() as i32
    }

    fn fits(&self, block: &[[i32; 2]], at: [i32; 2]) -> bool {
        block.iter().all(|[r, c]| {
            let (r, c) = (r + at[0], c + at[1]);
            let free = |column: &Vec<Option<u8>>| column[r as usize].is_none();
            (0..self.rows()).contains(&r) && c >= 0 && self.fallen.get(c as usize).is_some_and(free)
        })
    }

    fn next(&mut self) {
        let (shape, hue) = SHAPES[self.dice.pick(SHAPES.len())];
        let size = |n: usize| shape.iter().map(|p| p[n]).max().unwrap_or(0) + 1;
        (self.block, self.hue) = (shape.to_vec(), hue);
        self.at = [(self.rows() - size(0)) / 2, self.fallen.len() as i32 - size(1)];
        self.wait = self.pace();
        if !self.fits(&self.block, self.at) {
            self.over = Some(0.0);
        }
    }

    fn pace(&self) -> f32 {
        (650.0 - 18.0 * self.cleared as f32).max(180.0)
    }

    fn try_to(&mut self, block: Vec<[i32; 2]>, at: [i32; 2]) -> bool {
        let fits = self.fits(&block, at);
        if fits {
            (self.block, self.at) = (block, at);
        }
        fits
    }

    /// One column further, or the block stays where it is.
    fn fall(&mut self) -> bool {
        let falls = self.try_to(self.block.clone(), [self.at[0], self.at[1] - 1]);
        if !falls {
            for [r, c] in std::mem::take(&mut self.block) {
                self.fallen[(c + self.at[1]) as usize][(r + self.at[0]) as usize] = Some(self.hue);
            }
            if self.fallen.iter().any(|c| c.iter().all(Option::is_some)) {
                self.full = Some(0.0);
            } else {
                self.next();
            }
        }
        falls
    }
}

impl Game for Blocks {
    fn go(&mut self, go: Go) {
        self.moves = true;
        if self.full.is_some() || self.over.is_some() {
            return;
        }
        let [row, col] = self.at;
        match go {
            Go::Way(Way::Up) => _ = self.try_to(self.block.clone(), [row - 1, col]),
            Go::Way(Way::Down) => _ = self.try_to(self.block.clone(), [row + 1, col]),
            Go::Way(Way::Right) => {
                // At an edge a turned block steps aside.
                let block = turned(&self.block);
                let _ = [[0, 0], [-1, 0], [-2, 0], [-3, 0], [0, -1], [0, 1]]
                    .into_iter()
                    .any(|[r, c]| self.try_to(block.clone(), [row + r, col + c]));
            }
            Go::Way(Way::Left) => {
                self.wait = self.pace();
                self.fall();
            }
            Go::Act => while self.fall() {},
        }
    }

    fn step(&mut self, ms: f32) {
        if let Some(since) = &mut self.over {
            *since += ms;
            return;
        }
        if let Some(since) = &mut self.full {
            *since += ms;
            if *since < 260.0 {
                return;
            }
            self.full = None;
            let (all, rows) = (self.fallen.len(), self.field.bottom());
            self.fallen.retain(|c| c.iter().any(Option::is_none));
            self.cleared += (all - self.fallen.len()) as u32;
            self.fallen.resize(all, vec![None; rows]);
            self.next();
            return;
        }
        if !self.moves {
            return;
        }
        self.wait -= ms;
        while self.wait <= 0.0 && self.over.is_none() && self.full.is_none() {
            self.wait += self.pace();
            self.fall();
        }
    }

    fn colours(&self, _look: Look) -> Vec<Rgb> {
        let mut all = vec![[0; 3]; self.field.keys()];
        for (c, column) in self.fallen.iter().enumerate() {
            let flash = self.full.filter(|_| column.iter().all(Option::is_some));
            for (r, part) in column.iter().enumerate() {
                all[self.field.rows[r][c]] = match (part, flash) {
                    (Some(_), Some(since)) => paint(0, 0, 255.0 * (1.0 - since / 300.0)),
                    (Some(hue), None) => paint(*hue, 235, 130.0),
                    (None, _) => paint(160, 160, 7.0),
                };
            }
        }
        for [r, c] in &self.block {
            all[self.field.rows[(r + self.at[0]) as usize][(c + self.at[1]) as usize]] = paint(self.hue, 220, 255.0);
        }
        for c in &mut all {
            *c = self.over.map_or(*c, |since| end(*c, since));
        }
        all
    }

    fn score(&self) -> u32 {
        self.cleared
    }

    fn is_over(&self) -> bool {
        self.over.is_some()
    }
}

// ---------------------------------------------------------------------------------------------------------- the chase

/// Every key has a dot. Whoever collects them all gets new ones and faster hunters.
pub struct Chase {
    field: Field,
    dice: Dice,
    dots: Vec<bool>,
    me: At,
    way: Way,
    want: Way,
    hunters: Vec<(At, Way)>,
    round: u32,
    moves: bool,
    /// Until the next step of the person and of the hunters.
    waits: [f32; 2],
    clock: f32,
    eaten: u32,
    over: Option<f32>,
}

impl Chase {
    pub fn new(field: Field, seed: u32) -> Chase {
        let me = field.at(field.rows.len() / 2, 1);
        let mut c = Chase {
            dots: vec![],
            field,
            dice: Dice(seed | 1),
            me,
            way: Way::Right,
            want: Way::Right,
            hunters: vec![],
            round: 0,
            moves: false,
            waits: [0.0; 2],
            clock: 0.0,
            eaten: 0,
            over: None,
        };
        c.deal();
        c
    }

    fn deal(&mut self) {
        self.dots = vec![true; self.field.keys()];
        self.dots[self.me.key] = false;
        // As far away as the field allows, each one in another row.
        self.hunters = (0..(1 + self.round as usize).min(3))
            .map(|n| {
                let row = (n * 2) % self.field.bottom();
                let far = (0..self.field.rows[row].len()).max_by(|a, b| {
                    let away = |c: &usize| self.field.far(self.field.rows[row][*c], self.me.key);
                    away(a).total_cmp(&away(b))
                });
                (self.field.at(row, far.unwrap_or(0)), Way::Left)
            })
            .collect();
    }

    fn is_caught(&mut self) -> bool {
        if self.hunters.iter().any(|h| h.0.key == self.me.key) {
            self.over = Some(0.0);
        }
        self.over.is_some()
    }

    fn hunt(&mut self) {
        for n in 0..self.hunters.len() {
            let (at, way) = self.hunters[n];
            let ways: Vec<Way> = Way::ALL.into_iter().filter(|w| *w != way.back()).collect();
            // They do not always know the way, or nobody would get away from them.
            let lost = self.dice.pick(100) < 25;
            let best = if lost {
                ways[self.dice.pick(ways.len())]
            } else {
                let away = |w: &Way| self.field.far(self.field.go(at, *w).key, self.me.key);
                ways.into_iter().min_by(|a, b| away(a).total_cmp(&away(b))).unwrap_or(way)
            };
            self.hunters[n] = (self.field.go(at, best), best);
        }
    }
}

impl Game for Chase {
    fn go(&mut self, go: Go) {
        if let Go::Way(way) = go {
            (self.want, self.moves) = (way, true);
        }
    }

    fn step(&mut self, ms: f32) {
        self.clock += ms;
        if let Some(since) = &mut self.over {
            *since += ms;
            return;
        }
        if !self.moves {
            return;
        }
        self.waits = self.waits.map(|w| w - ms);
        while self.waits[0] <= 0.0 {
            self.waits[0] += 210.0;
            self.way = self.want;
            self.me = self.field.go(self.me, self.way);
            if self.is_caught() {
                return;
            }
            self.eaten += std::mem::take(&mut self.dots[self.me.key]) as u32;
            if !self.dots.contains(&true) {
                self.round += 1;
                self.waits[1] = 1200.0;
                self.deal();
            }
        }
        while self.waits[1] <= 0.0 {
            self.waits[1] += (390.0 - 35.0 * self.round as f32).max(230.0);
            self.hunt();
            if self.is_caught() {
                return;
            }
        }
    }

    fn colours(&self, _look: Look) -> Vec<Rgb> {
        let colour = |k: usize| {
            let hunter = self.hunters.iter().position(|h| h.0.key == k);
            let c = if self.me.key == k {
                paint(42, 255, 255.0)
            } else if let Some(n) = hunter {
                paint([0, 215, 128][n % 3], 255, 190.0 + 65.0 * pulse(self.clock, 500.0))
            } else if self.dots[k] {
                paint(150, 120, 42.0)
            } else {
                [0; 3]
            };
            self.over.map_or(c, |since| end(c, since))
        };
        (0..self.field.keys()).map(colour).collect()
    }

    fn score(&self) -> u32 {
        self.eaten
    }

    fn is_over(&self) -> bool {
        self.over.is_some()
    }
}

// ------------------------------------------------------------------------------------------------------- the highway

/// Rows are lanes. Cars come from the right, and the person changes lanes.
pub struct Highway {
    field: Field,
    dice: Dice,
    lane: usize,
    /// Lane, place across and colour.
    cars: Vec<(usize, f32, u8)>,
    /// Columns until the next cars.
    gap: f32,
    driven: f32,
    moves: bool,
    passed: u32,
    over: Option<f32>,
}

/// The column of the person's car.
const DRIVER: usize = 1;

impl Highway {
    pub fn new(field: Field, seed: u32) -> Highway {
        let lane = field.bottom() / 2;
        Highway {
            field,
            dice: Dice(seed | 1),
            lane,
            cars: vec![],
            gap: 0.0,
            driven: 0.0,
            moves: false,
            passed: 0,
            over: None,
        }
    }

    fn lanes(&self) -> usize {
        self.field.bottom()
    }

    /// Columns in a second.
    fn speed(&self) -> f32 {
        (4.5 + 0.09 * self.passed as f32).min(11.0)
    }
}

impl Game for Highway {
    fn go(&mut self, go: Go) {
        self.moves = true;
        match go {
            Go::Way(Way::Up) => self.lane = self.lane.saturating_sub(1),
            Go::Way(Way::Down) => self.lane = (self.lane + 1).min(self.lanes() - 1),
            _ => {}
        }
    }

    fn step(&mut self, ms: f32) {
        if let Some(since) = &mut self.over {
            *since += ms;
            return;
        }
        if !self.moves {
            return;
        }
        let way = self.speed() * ms / 1000.0;
        self.driven += way;
        self.gap -= way;
        if self.gap <= 0.0 {
            // One lane always stays free, and there is time to get there.
            let free = self.dice.pick(self.lanes());
            let hue = self.dice.pick(256) as u8;
            let far = self.field.rows[0].len() as f32;
            for lane in (0..self.lanes()).filter(|l| *l != free) {
                if self.dice.pick(100) < 62 {
                    self.cars.push((lane, far, hue.wrapping_add(lane as u8 * 50)));
                }
            }
            self.gap = 4.0 + self.dice.pick(3) as f32 + self.speed() * 0.12;
        }
        for car in &mut self.cars {
            car.1 -= way;
        }
        let before = self.cars.len();
        self.cars.retain(|c| c.1 > -1.0);
        self.passed += (before - self.cars.len()) as u32;
        if self.cars.iter().any(|(lane, x, _)| *lane == self.lane && (x - DRIVER as f32).abs() < 0.55) {
            self.over = Some(0.0);
        }
    }

    fn colours(&self, look: Look) -> Vec<Rgb> {
        let mut all = vec![[0; 3]; self.field.keys()];
        for (r, row) in self.field.rows.iter().enumerate() {
            for (c, k) in row.iter().enumerate() {
                all[*k] = if r == self.field.bottom() {
                    // The edge of the road runs past.
                    let mark = (self.field.spots[*k].x as f32 / 16.0 + self.driven).rem_euclid(3.0) < 1.2;
                    paint(0, 0, if mark { 60.0 } else { 8.0 })
                } else {
                    let near = |car: &&(usize, f32, u8)| car.0 == r && (car.1 - c as f32).abs() < 1.0;
                    match self.cars.iter().find(near) {
                        Some((_, x, hue)) => paint(*hue, 255, 255.0 * (1.0 - (x - c as f32).abs()).sqrt()),
                        None => chosen(look, 0, 6.0),
                    }
                };
            }
        }
        all[self.field.rows[self.lane][DRIVER]] = chosen(look, 0, 255.0);
        for c in &mut all {
            *c = self.over.map_or(*c, |since| end(*c, since));
        }
        all
    }

    fn score(&self) -> u32 {
        self.passed
    }

    fn is_over(&self) -> bool {
        self.over.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Board, Model};

    const LOOK: Look = Look { hue: 88, sat: 245, val: 255, speed: 112 };

    fn field(model: Model) -> Field {
        Field::new(&Grid::new(&Board::new(model)))
    }

    fn all(model: Model, seed: u32) -> Vec<Box<dyn Game>> {
        vec![
            Box::new(Snake::new(field(model), seed)),
            Box::new(Pong::new(field(model), seed)),
            Box::new(Blocks::new(field(model), seed)),
            Box::new(Chase::new(field(model), seed)),
            Box::new(Highway::new(field(model), seed)),
        ]
    }

    #[test]
    fn the_way_back_is_the_same_and_every_key_can_be_reached() {
        for model in Board::all() {
            let f = field(model);
            let start = f.at(1, 3);
            for ways in [[Way::Down, Way::Up], [Way::Up, Way::Down], [Way::Left, Way::Right], [Way::Right, Way::Left]] {
                assert_eq!(f.go(f.go(start, ways[0]), ways[1]), start, "{ways:?}");
            }
            // Down to the space bar and up again.
            let mut at = start;
            (0..f.rows.len()).for_each(|_| at = f.go(at, Way::Down));
            assert_eq!(at, start);

            let (mut seen, mut line) = (vec![false; f.keys()], vec![start]);
            while let Some(at) = line.pop() {
                if !std::mem::replace(&mut seen[at.key], true) {
                    line.extend(Way::ALL.map(|w| f.go(at, w)));
                }
            }
            assert!(!seen.contains(&false), "{:?}", seen.iter().position(|s| !s));
        }
    }

    #[test]
    fn nothing_moves_before_the_first_key() {
        for mut g in all(Model::Qk61V2, 3) {
            for _ in 0..100 {
                g.step(100.0);
            }
            assert!(!g.is_over() && g.score() == 0);
        }
    }

    #[test]
    fn a_child_at_the_keys_breaks_nothing() {
        for model in Board::all() {
            for seed in 1..20 {
                let mut dice = Dice(seed * 77 + 1);
                let keys = Board::new(model).keys.len();
                for (n, mut g) in all(model, seed).into_iter().enumerate() {
                    let mut ends = false;
                    for step in 0..6000 {
                        if dice.pick(3) == 0 {
                            g.go([Go::Way(Way::ALL[dice.pick(4)]), Go::Act][(dice.pick(9) == 0) as usize]);
                        }
                        g.step(33.0);
                        // To paint takes much longer than to play.
                        if step % 8 == 0 {
                            assert_eq!(g.colours(LOOK).len(), keys);
                        }
                        ends |= g.is_over();
                    }
                    assert!(ends, "game {n} has no end");
                }
            }
        }
    }

    #[test]
    fn the_snake_eats_grows_and_bites_itself() {
        let mut s = Snake::new(field(Model::Qk61V2), 5);
        s.food = s.field.go(s.at, Way::Right).key;
        s.go(Go::Way(Way::Right));
        s.step(1.0);
        assert_eq!((s.score(), s.body.len()), (1, 4));
        // It cannot turn round on the spot.
        s.food = s.body[0];
        s.go(Go::Way(Way::Left));
        s.step(300.0);
        assert!(!s.is_over() && s.way == Way::Right);
        // Five long, a tight circle ends in its own tail.
        let next = s.field.go(s.at, Way::Right).key;
        s.food = next;
        s.step(300.0);
        assert_eq!(s.body.len(), 5);
        s.food = usize::MAX;
        for way in [Way::Down, Way::Left, Way::Up] {
            s.go(Go::Way(way));
        }
        s.step(900.0);
        assert!(s.is_over());
    }

    #[test]
    fn a_full_column_goes_away() {
        let mut b = Blocks::new(field(Model::Qk61V2), 5);
        assert_eq!((b.fallen.len(), b.rows()), (12, 4));
        b.fallen[0] = vec![Some(1), Some(1), Some(1), None];
        b.fallen[1][2] = Some(9);
        (b.block, b.at, b.moves) = (vec![[0, 0]], [3, 5], true);
        b.go(Go::Act);
        b.step(300.0);
        assert_eq!(b.score(), 1);
        assert_eq!(b.fallen[0], [None, None, Some(9), None], "what lay on it moves up");
        assert_eq!(b.fallen.len(), 12);
    }

    #[test]
    fn a_turned_block_is_the_same_after_four_turns() {
        for (shape, _) in SHAPES {
            let mut block = shape.to_vec();
            for _ in 0..4 {
                block = turned(&block);
                assert!(block.iter().all(|p| p[0] >= 0 && p[1] >= 0));
            }
            let mut same = shape.to_vec();
            (block.sort(), same.sort());
            assert_eq!(block, same);
        }
    }

    #[test]
    fn a_good_player_holds_out_for_a_while() {
        // The racket follows the ball.
        let mut p = Pong::new(field(Model::Qk61V2), 9);
        p.go(Go::Act);
        for _ in 0..4000 {
            let off = p.ball[1] - p.racket();
            if off.abs() > 9.0 {
                p.go(Go::Way(if off < 0.0 { Way::Up } else { Way::Down }));
            }
            p.step(16.0);
        }
        assert!(p.score() > 15, "{}", p.score());

        // A driver who looks a few columns ahead finds the free lane.
        let mut h = Highway::new(field(Model::Qk61V2), 9);
        h.go(Go::Act);
        for _ in 0..2500 {
            let danger = |lane: usize| h.cars.iter().any(|c| c.0 == lane && c.1 > 0.0 && c.1 < 4.5);
            if danger(h.lane) {
                let free = (0..h.lanes()).filter(|l| !danger(*l)).min_by_key(|l| l.abs_diff(h.lane));
                if let Some(to) = free {
                    h.go(Go::Way(if to < h.lane { Way::Up } else { Way::Down }));
                }
            }
            h.step(16.0);
        }
        assert!(h.score() > 25, "{}", h.score());
    }

    #[test]
    fn the_hunters_come_closer_and_the_dots_come_back() {
        let mut c = Chase::new(field(Model::Qk61V2), 4);
        c.go(Go::Way(Way::Right));
        c.dots = vec![false; c.field.keys()];
        let next = c.field.go(c.me, Way::Right).key;
        c.dots[next] = true;
        c.step(1.0);
        assert_eq!((c.score(), c.round, c.hunters.len()), (1, 1, 2));
        assert_eq!(c.dots.iter().filter(|d| !**d).count(), 1);
        // Somebody who runs in a line gets caught sooner or later.
        for _ in 0..3000 {
            c.step(33.0);
        }
        assert!(c.is_over());
    }
}
