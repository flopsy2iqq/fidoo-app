use super::*;
use crate::board::Model;
use std::collections::HashSet;

const HEADER: &str = include_str!("../../light/light.h");

/// The names inside `#define list(M) M(a) M(b)...`.
fn listed(list: &str) -> Vec<&'static str> {
    let start = HEADER.find(&format!("#define {list}(M)")).expect("the list is in the header");
    let body = HEADER[start..].split("\n\n").next().unwrap();
    body.split(" M(").skip(1).map(|part| part.split(')').next().unwrap()).collect()
}

fn facts() -> Facts {
    Facts::new(64, "Fidoo ♥ Привет")
}

fn look(mode: &Mode) -> Look {
    let [hue, sat, speed] = mode.best();
    Look { hue, sat, val: 255, speed }
}

fn lit(colours: &[Rgb]) -> bool {
    colours.iter().flatten().any(|v| *v > 60)
}

#[test]
fn the_lists_match_the_header() {
    assert_eq!(listed("LIGHT_MODES"), MODES.each_ref().map(|m| m.id));
    assert_eq!(listed("LIGHT_LAMP_MODES"), LAMP_MODES.each_ref().map(|m| m.id));
    assert_eq!(listed("LIGHT_MOTIONS"), MOTIONS.map(|m| m.0));
    assert!(HEADER.contains(&format!("#define LIGHT_GLYPHS {} ", GLYPHS.chars().count())));
    assert!(HEADER.contains(&format!("#define LIGHT_KEYS {KEYS} ")));
    assert!(HEADER.contains(&format!("#define LIGHT_TEXT {TEXT}\n")));
}

#[test]
fn no_two_modes_share_a_name() {
    for model in Board::all() {
        let board = Board::new(model);
        for russian in [true, false] {
            let own = MODES.iter().map(|m| if russian { m.ru } else { m.en });
            let factory = board.effects.iter().map(|f| f.names()).map(|(ru, en)| if russian { ru } else { en });
            let mut seen = HashSet::new();
            for name in own.chain(factory) {
                assert!(seen.insert(name), "{name} is there twice");
            }
        }
    }
}

#[test]
fn every_key_has_its_place_on_the_grid() {
    for model in Board::all() {
        let board = Board::new(model);
        let grid = Grid::new(&board);
        assert!(grid.spots.len() <= KEYS && grid.cols <= 16 && grid.rows <= 6);
        let mut taken = HashSet::new();
        for s in &grid.spots {
            assert!(s.from <= s.to && s.to < grid.cols && s.row < grid.rows && s.x <= 224 && s.y <= 64, "{s:?}");
            for c in s.from..=s.to {
                assert!(taken.insert((s.row, c)), "two keys of {} at row {} column {c}", board.name, s.row);
            }
        }
    }
}

#[test]
fn every_mode_lights_up_and_never_stops() {
    for model in Board::all() {
        let grid = Grid::new(&Board::new(model));
        for (n, mode) in (0..).zip(&MODES) {
            let mut player = Player::new(n, 12345 + n as u32);
            let (mut bright, mut frames) = (0, HashSet::new());
            for step in 0..4000u32 {
                // Steps of every size, some of them as after a long sleep.
                let passed = if step % 700 == 699 { 60000 } else { (step * 7 % 41) as u16 };
                if step % 13 == 0 {
                    player.type_something(&grid);
                }
                if step % 97 == 0 {
                    player.press(&grid, (step % grid.spots.len() as u32) as u8);
                }
                let colours = player.frame(&grid, &facts(), look(mode), passed, None);
                bright += lit(&colours) as u32;
                frames.insert(colours);
            }
            assert!(bright > 1000, "{} is dark: {bright}", mode.id);
            assert!(frames.len() > 20, "{} stands still: {}", mode.id, frames.len());
        }
    }
}

/// A game on a keyboard, and the keys of the letters W, A, S and D.
struct Round {
    board: Board,
    grid: Grid,
    player: Player,
}

const STEP: u16 = 10;

impl Round {
    fn new(model: Model, id: &str, seed: u32) -> Round {
        let board = Board::new(model);
        let mode = MODES.iter().position(|m| m.id == id).unwrap() as u8;
        Round { grid: Grid::new(&board), board, player: Player::new(mode, seed) }
    }

    fn key(&self, letter: char) -> usize {
        let layer = &crate::keycodes::default_layers(&self.board)[0];
        let code = 0x04 + letter as u16 - 'a' as u16;
        self.board.keys.iter().position(|k| layer[self.board.cell(k)] == code).unwrap()
    }

    fn press(&mut self, letter: char) {
        let key = self.key(letter);
        self.player.press(&self.grid, key as u8);
    }

    fn frame(&mut self) -> Vec<Rgb> {
        // At this speed the time of the modes is the time on the clock.
        self.player.frame(&self.grid, &facts(), Look { hue: 0, sat: 0, val: 255, speed: 112 }, STEP, None)
    }

    fn frames(&mut self, seconds: f32) -> Vec<Vec<Rgb>> {
        (0..(seconds * 1000.0) as u32 / STEP as u32).map(|_| self.frame()).collect()
    }

    /// The rows in which a key is as bright as can be: a head, a racket, a car.
    fn rows(&self, colours: &[Rgb], from: u8, to: u8) -> Vec<u8> {
        let spots = self.grid.spots.iter().zip(colours);
        spots.filter(|(s, c)| **c == [255; 3] && s.from >= from && s.to <= to).map(|(s, _)| s.row).collect()
    }
}

#[test]
fn games_listen_to_w_a_s_d_and_to_nothing_else() {
    for model in Board::all() {
        for id in ["snake", "pong", "blocks", "chase", "highway"] {
            let play = |key: Option<usize>| {
                let mut round = Round::new(model, id, 7);
                round.frames(1.0);
                if let Some(key) = key {
                    round.player.press(&round.grid, key as u8);
                }
                round.frames(6.0)
            };
            let alone = play(None);
            let round = Round::new(model, id, 7);
            let steering = ['w', 'a', 's', 'd'].map(|l| round.key(l));
            let changes = |key: &usize| play(Some(*key)) != alone;
            assert!(steering.iter().any(changes), "{id} does not listen");
            let others = (0..round.grid.spots.len()).filter(|k| !steering.contains(k));
            assert_eq!(others.filter(changes).count(), 0, "{id} listens to other keys");
        }
    }
}

#[test]
fn the_snake_goes_where_it_is_told() {
    for (n, model) in Board::all().into_iter().enumerate() {
        for seed in 0..20 {
            let mut round = Round::new(model, "snake", 100 * n as u32 + seed);
            round.frames(0.5);
            // It cannot turn round on the spot, so first it goes up or down.
            round.press('w');
            round.frames(0.4);
            round.press('d');
            round.frames(0.4);
            let along = round.frames(3.0);
            let rows: HashSet<_> = along.iter().flat_map(|c| round.rows(c, 0, 15)).collect();
            assert_eq!(rows.len(), 1, "to the right it stays in its row: {rows:?}");
            round.press('s');
            // In a column of five rows a longer way would end in its own tail.
            let down: Vec<_> = round.frames(0.6).iter().flat_map(|c| round.rows(c, 0, 15)).collect();
            let all = round.grid.rows;
            // The top row of the QK75 has gaps, where nothing can be seen.
            let most = if model == Model::Qk75 { 2 } else { 1 };
            let runs = |mut path: Vec<u8>, step: fn(u8, u8, u8) -> u8| {
                path.dedup();
                path.len() > 2 && path.windows(2).all(|w| (1..=most).contains(&step(w[0], w[1], all)))
            };
            assert!(runs(down.clone(), |a, b, all| (b + all - a) % all), "down and round: {down:?}");

            // Two quick turns lead back.
            for letter in ['a', 'w'] {
                round.press(letter);
                round.frames(0.03);
            }
            let up: Vec<_> = round.frames(0.5).iter().flat_map(|c| round.rows(c, 0, 15)).collect();
            assert!(runs(up.clone(), |a, b, all| (a + all - b) % all), "up and round: {up:?}");
        }
    }
}

#[test]
fn a_game_goes_on_by_itself_when_nobody_steers() {
    for seed in 1..20 {
        let mut round = Round::new(Model::Qk61V2, "snake", seed);
        round.frames(0.5);
        round.press('w');
        round.frames(0.4);
        round.press('d');
        round.frames(0.4);
        let rows = |r: &mut Round, seconds| -> HashSet<u8> {
            let frames = r.frames(seconds);
            frames.iter().flat_map(|c| r.rows(c, 0, 15)).collect()
        };
        assert_eq!(rows(&mut round, 8.0).len(), 1);
        assert!(rows(&mut round, 20.0).len() > 2, "it looks for food again");
    }
}

#[test]
fn w_and_s_move_the_racket_on_the_left() {
    for model in Board::all() {
        let mut round = Round::new(model, "pong", 3);
        round.frames(0.2);
        for (letter, row) in [('w', 0), ('s', round.grid.rows - 1), ('w', 0)] {
            for _ in 0..5 {
                round.press(letter);
                round.frames(0.05);
            }
            // The other one may be anywhere.
            let colours = round.frame();
            assert!(round.rows(&colours, 0, 2).contains(&row), "{letter}: {:?}", round.rows(&colours, 0, 2));
        }
    }
}

#[test]
fn only_somebody_who_steers_can_crash() {
    for model in Board::all() {
        let red = |c: &Vec<Rgb>| c.iter().all(|c| *c == c_of(c) && c[0] > 100);
        let mut round = Round::new(model, "highway", 5);
        assert!(!round.frames(60.0).iter().any(red));
        let crashes = (0..30).any(|n| {
            round.press(if n % 2 == 0 { 'w' } else { 's' });
            round.frames(4.0).iter().any(red)
        });
        assert!(crashes);
    }
}

/// The same colour with nothing but red.
fn c_of(c: &Rgb) -> Rgb {
    [c[0], 0, 0]
}

#[test]
fn every_mode_of_the_indicator_lights_up() {
    for (n, mode) in (0..).zip(&LAMP_MODES) {
        let mut player = LampPlayer::new(n, 99);
        let mut bright = 0;
        for step in 0..3000u32 {
            if step % 11 == 0 {
                player.press();
            }
            let passed = if step % 900 == 899 { 50000 } else { 16 };
            bright += lit(&player.frame(&facts(), look(mode), passed, None, None)) as u32;
        }
        assert!(bright > 300, "{} is dark: {bright}", mode.id);
    }
}

#[test]
fn a_picture_lies_over_the_mode() {
    let grid = Grid::new(&Board::new(Model::Qk61V2));
    let look = Look { hue: 0, sat: 255, val: 255, speed: 112 };
    let mut picture = Picture::default();
    picture.set(3, Some([10, 200, 30]));
    picture.set(4, Some([0, 0, 0]));
    picture.set(5, Some([1, 2, 3]));
    picture.set(5, None);
    let plasma = MODES.iter().position(|m| m.id == "plasma").unwrap() as u8;
    let below = Player::new(plasma, 1).frame(&grid, &facts(), look, 40, None);
    let both = Player::new(plasma, 1).frame(&grid, &facts(), look, 40, Some(&picture));
    let alone = Player::new(NONE, 1).frame(&grid, &facts(), look, 40, Some(&picture));
    assert_eq!((both[3], both[4], both[5]), ([10, 200, 30], [0; 3], below[5]));
    assert_eq!((alone[3], alone[4], alone[5]), ([10, 200, 30], [0; 3], [0; 3]));
    for motion in 0..MOTIONS.len() as u8 {
        picture.motion = motion;
        let mut player = Player::new(NONE, 1);
        let mut seen = false;
        for _ in 0..600 {
            player.press(&grid, 3);
            seen |= lit(&player.frame(&grid, &facts(), look, 16, Some(&picture)));
        }
        assert!(seen, "{} is dark", MOTIONS[motion as usize].0);
    }
}

#[test]
fn text_becomes_glyphs() {
    assert_eq!(glyphs("aя€ 9"), [1, GLYPHS.chars().position(|c| c == 'Я').unwrap() as u8, 0, 36]);
    assert_eq!(glyphs(&"ж".repeat(50)).len(), TEXT);
}

/// Pictures of all modes for the eye: a row for every mode, one frame every 1.1 seconds.
/// `FIDOO_SHEETS=<folder> cargo test sheets -- --ignored`
#[test]
#[ignore = "draws pictures for a human"]
fn sheets() {
    let folder = std::path::PathBuf::from(std::env::var("FIDOO_SHEETS").expect("FIDOO_SHEETS names a folder"));
    let board = Board::new(Model::Qk61V2);
    let grid = Grid::new(&board);
    const UNIT: u32 = 14;
    const FRAMES: u32 = 7;
    let (width, height) = (15 * UNIT + 12, 5 * UNIT + 12);
    for (page, modes) in MODES.chunks(8).enumerate() {
        let mut sheet = image::RgbImage::new(width * FRAMES, height * 8);
        for (line, mode) in (0..).zip(modes) {
            let mut player = Player::new((page * 8) as u8 + line as u8, 7);
            for n in 0..FRAMES * 66 {
                if mode.group == FxGroup::Typing && n % 20 == 0 {
                    player.type_something(&grid);
                }
                let colours = player.frame(&grid, &facts(), look(mode), 17, None);
                if n % 66 != 65 {
                    continue;
                }
                for (k, c) in board.keys.iter().zip(colours) {
                    // Screens show dark colours darker than lights do.
                    let c = c.map(|v| ((v as f32 / 255.0).powf(0.6) * 255.0) as u8);
                    let (left, top) = ((k.x * UNIT as f32) as u32, (k.y * UNIT as f32) as u32);
                    for y in top + 1..top + UNIT - 1 {
                        for x in left + 1..left + (k.w * UNIT as f32) as u32 - 1 {
                            sheet.put_pixel(n / 66 * width + x, line * height + y, image::Rgb(c));
                        }
                    }
                }
            }
        }
        sheet.save(folder.join(format!("modes-{page}.png"))).unwrap();
    }
    // The indicator: a row for every mode, a column of three lights every 150 milliseconds.
    let mut sheet = image::RgbImage::new(80 * 12, LAMP_MODES.len() as u32 * 40);
    for (line, mode) in (0..).zip(&LAMP_MODES) {
        let mut player = LampPlayer::new(line as u8, 7);
        for n in 0..80 * 9 {
            if n % 20 == 0 {
                player.press();
            }
            let colours = player.frame(&facts(), look(mode), 17, None, None);
            for (lamp, c) in (0..).zip(colours) {
                for (x, y) in (0..10).flat_map(|x| (0..10).map(move |y| (x, y))) {
                    sheet.put_pixel(n / 9 * 12 + x, line * 40 + lamp * 11 + y, image::Rgb(c));
                }
            }
        }
    }
    sheet.save(folder.join("lamps.png")).unwrap();
}

/// The firmware knows the places of the keys from a table. It has to say the same as `Grid`, so it is made here:
/// `FIDOO_WRITE=1 cargo test the_firmware_table` writes it anew.
#[test]
fn the_firmware_table_has_the_same_places() {
    let grid = Grid::new(&Board::new(Model::Qk61V2));
    let mut text = format!(
        "/* The places of the keys in the order of the LEDs. Made by a test of Fidoo App, see src/engine/tests.rs.\n \
         *\n * SPDX-License-Identifier: GPL-2.0-or-later\n */\n#pragma once\n\n\
         #define SPOT_COUNT {}\n#define SPOT_COLS {}\n#define SPOT_ROWS {}\n\n\
         static const light_spot spots[SPOT_COUNT] = {{\n",
        grid.spots.len(),
        grid.cols,
        grid.rows
    );
    for row in grid.spots.chunk_by(|a, b| a.row == b.row) {
        for part in row.chunks(5) {
            let cells: Vec<String> = part
                .iter()
                .map(|s| format!("{{{}, {}, {}, {}, {}, {}}},", s.x, s.y, s.half, s.row, s.from, s.to))
                .collect();
            text += &format!("    {}\n", cells.join(" "));
        }
    }
    text += "};\n";
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/firmware/qk61/spots.h");
    if std::env::var_os("FIDOO_WRITE").is_some() {
        std::fs::write(path, &text).unwrap();
    }
    assert_eq!(std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n"), text);
}

/// The keyboard on the website shows modes of the firmware. This writes their frames into a picture: a pixel is a key,
/// a row a frame, and the modes stand one below the other in the order of `site/lights.js`.
/// `cargo test the_site_gets_its_lights -- --ignored`
#[test]
#[ignore = "writes site/lights.png"]
fn the_site_gets_its_lights() {
    const SHOWN: [&str; 8] = ["aurora", "city", "snake", "lava", "ticker", "fireworks", "radar", "equaliser"];
    const FRAMES: usize = 160;
    /// So many frames at the end turn into the ones before the beginning, so that nobody sees the seam.
    const SEAM: usize = 16;
    const STEP: u16 = 62;
    let board = Board::new(Model::Qk61V2);
    let grid = Grid::new(&board);
    let facts = Facts::new(64, "FIDOO APP ♥ ");
    let mut picture = Vec::new();
    for id in SHOWN {
        let number = MODES.iter().position(|m| m.id == id).unwrap();
        let mode = &MODES[number];
        let mut player = Player::new(number as u8, 7);
        for _ in 0..mode.telling() / STEP as u32 - SEAM as u32 {
            player.skip(&grid, &facts, look(mode), STEP);
        }
        let frames: Vec<Vec<Rgb>> =
            (0..SEAM + FRAMES).map(|_| player.frame(&grid, &facts, look(mode), STEP, None)).collect();
        for n in 0..FRAMES {
            let (now, turn) = (&frames[SEAM + n], (n + SEAM + 1).saturating_sub(FRAMES));
            for (key, colour) in now.iter().enumerate() {
                for (c, v) in colour.iter().enumerate() {
                    let before = frames[turn.saturating_sub(1)][key][c] as usize;
                    picture.push(((*v as usize * (SEAM - turn) + before * turn) / SEAM) as u8);
                }
            }
        }
    }
    let (w, h) = (board.keys.len() as u32, (FRAMES * SHOWN.len()) as u32);
    image::save_buffer("site/lights.png", &picture, w, h, image::ColorType::Rgb8).unwrap();
}
