//! Lights that the app plays itself: the games, and the equaliser that hears the computer. Over the cable the keyboard
//! with the Fidoo firmware shows them too.

use super::theme::*;
use crate::app::{App, Link, Page, Work};
use crate::draft::Light;
use crate::engine::{Grid, Look, MODES, Rgb};
use crate::games::{Blocks, Chase, Field, Game, Go, Highway, Pong, Snake, Way};
use crate::i18n::tr;
use crate::sound::Listener;
use crate::stage::Source;
use crate::worker::Order;
use eframe::egui::{self, Event, Key, RichText, Ui};
use std::time::Instant;

pub enum Live {
    Game(Match),
    Sound(Listener),
}

pub struct Match {
    /// The mode that this game belongs to.
    id: &'static str,
    game: Box<dyn Game>,
    /// The window has lost the keys to another one.
    paused: bool,
    /// When it came to its end.
    over: Option<Instant>,
}

/// A hand that is still busy with the last turn must not start the next round.
const PAUSE: f32 = 0.7;

fn look(light: Light) -> Look {
    Look { hue: light.hue, sat: light.sat, val: 255, speed: light.speed }
}

/// The mode that this light plays.
fn id_of(light: Light) -> Option<&'static str> {
    match Source::of(light.effect) {
        Source::Mode(n) => MODES.get(n as usize).map(|m| m.id),
        _ => None,
    }
}

fn game(id: &str, grid: &Grid) -> Option<Box<dyn Game>> {
    let field = Field::new(grid);
    // Two rounds in a row are never the same.
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.subsec_nanos() ^ t.as_secs() as u32);
    Some(match id {
        "snake" => Box::new(Snake::new(field, seed)),
        "pong" => Box::new(Pong::new(field, seed)),
        "blocks" => Box::new(Blocks::new(field, seed)),
        "chase" => Box::new(Chase::new(field, seed)),
        "highway" => Box::new(Highway::new(field, seed)),
        _ => return None,
    })
}

fn rules(id: &str) -> &'static str {
    match id {
        "snake" => tr(
            "Поворачивайте клавишами W, A, S, D или стрелками. Через край змейка выходит с другой стороны.",
            "Turn with W, A, S, D or the arrows. Over the edge the snake comes back on the other side.",
        ),
        "pong" => tr(
            "Ваша ракетка слева. Двигайте её клавишами W и S или стрелками.",
            "Your racket is on the left. Move it with W and S or the arrows.",
        ),
        "blocks" => tr(
            "Фигуры летят влево. W и S двигают, D поворачивает, A торопит, пробел роняет. Полный столбец исчезает.",
            "Blocks fly to the left. W and S move them, D turns, A hurries, Space drops. A full column goes away.",
        ),
        "chase" => tr(
            "Соберите все точки и не попадитесь. Поворачивайте клавишами W, A, S, D или стрелками.",
            "Collect all dots and do not get caught. Turn with W, A, S, D or the arrows.",
        ),
        _ => tr(
            "Объезжайте встречных. Полосу меняют W и S или стрелки.",
            "Keep clear of the other cars. W and S or the arrows change the lane.",
        ),
    }
}

fn go(key: Key) -> Option<Go> {
    Some(match key {
        Key::W | Key::ArrowUp => Go::Way(Way::Up),
        Key::S | Key::ArrowDown => Go::Way(Way::Down),
        Key::A | Key::ArrowLeft => Go::Way(Way::Left),
        Key::D | Key::ArrowRight => Go::Way(Way::Right),
        Key::Space | Key::Enter => Go::Act,
        _ => return None,
    })
}

impl App {
    pub fn play(&mut self, work: &Work) {
        let Some(id) = id_of(self.light.keys(work)) else { return };
        if let Some(game) = game(id, &work.grid) {
            self.light.live = Some(Live::Game(Match { id, game, paused: false, over: None }));
        }
    }

    /// A game that somebody has already played for a while.
    pub fn play_for_a_picture(&mut self, work: &Work) {
        self.play(work);
        let Some(Live::Game(m)) = &mut self.light.live else { return };
        let started = |_: &u32| {
            let mut game = game(m.id, &work.grid)?;
            // Somebody who turns now and then, and never twice the same way.
            for step in 0..260 {
                if step % 9 == 0 {
                    game.go(Go::Way([Way::Right, Way::Down, Way::Right, Way::Up][step / 9 % 4]));
                }
                game.step(50.0);
            }
            (!game.is_over()).then_some(game)
        };
        if let Some(best) = (0..400).filter_map(|n| started(&n)).max_by_key(|g| g.score()) {
            m.game = best;
        }
    }

    /// The keys belong to the game while there is one, and nothing else in the window hears them.
    pub fn steer(&mut self, ctx: &egui::Context) {
        let posing = self.is_posing();
        let Some(Live::Game(m)) = &mut self.light.live else { return };
        ctx.memory_mut(|memory| {
            if let Some(id) = memory.focused() {
                memory.surrender_focus(id);
            }
        });
        let (mut leave, mut again) = (false, false);
        let ready = m.over.is_none_or(|t| t.elapsed().as_secs_f32() > PAUSE);
        ctx.input_mut(|i| {
            m.paused = !i.focused && !posing;
            for e in &i.events {
                let Event::Key { key, physical_key, pressed: true, repeat, modifiers } = e else { continue };
                if modifiers.command || modifiers.alt {
                    continue;
                }
                let key = physical_key.unwrap_or(*key);
                match go(key) {
                    Some(Go::Act) if *repeat => {}
                    Some(Go::Act) if m.over.is_some() => again |= ready,
                    Some(go) => m.game.go(go),
                    None => leave |= key == Key::Escape,
                }
            }
            i.events.retain(|e| !matches!(e, Event::Key { .. } | Event::Text(_)));
        });
        if leave {
            self.light.live = None;
        } else if again && let Some(work) = self.work.take() {
            self.play(&work);
            self.work = Some(work);
        }
    }

    /// Starts and stops what the app plays itself, and lets the keyboard know. This also happens while the window is
    /// minimised.
    pub fn attend(&mut self, work: &Work) {
        let light = self.light.keys(work);
        let id = id_of(light);
        let cable = self.link == Link::Cable
            && self.light.is_in_keyboard()
            && work.draft.base().fidoo.is_some_and(|f| f.slots > 0);
        let here = self.shows_page(Page::Light) && self.light.easel.is_none();
        let free = self.device.install.is_none();
        let hears = id == Some("equaliser") && !self.settings.deaf && (here || cable) && !self.is_posing();
        let stays = match &self.light.live {
            Some(Live::Game(m)) => here && free && id == Some(m.id),
            Some(Live::Sound(_)) => hears && free,
            None => false,
        };
        if !stays {
            self.light.live = None;
            if hears && free {
                self.light.live = Some(Live::Sound(Listener::start(&work.grid, look(light), self.worker.screen.clone())));
            }
        }
        if let Some(Live::Sound(l)) = &self.light.live {
            l.dress(look(light));
        }
        // A computer that hears nothing leaves the equaliser to the keyboard.
        let is_deaf = matches!(&self.light.live, Some(Live::Sound(l)) if l.is_deaf());
        let wanted = cable && self.light.live.is_some() && !is_deaf;
        if wanted != std::mem::replace(&mut self.light.on_air, wanted) {
            self.order(if wanted { Order::Play(light) } else { Order::Rest });
        }
    }

    /// The colours of what the app plays, if it plays something. `passed` are the seconds since the last picture.
    pub fn live_colours(&mut self, light: Light, passed: f32) -> Option<Vec<Rgb>> {
        match self.light.live.as_mut()? {
            Live::Sound(l) if l.is_deaf() => None,
            Live::Sound(l) => Some(l.colours()),
            Live::Game(m) => {
                if !m.paused {
                    // The slider for the speed is in the middle at 112, where every mode looks its best.
                    m.game.step(passed * 1000.0 * (0.5 + light.speed as f32 / 224.0));
                }
                let (id, score) = (m.id, m.game.score());
                let ended = m.game.is_over() && m.over.is_none();
                if ended {
                    m.over = Some(Instant::now());
                }
                let colours = m.game.colours(look(light));
                self.worker.screen.show(colours.clone());
                if ended && score > self.settings.records.get(id).copied().unwrap_or(0) {
                    self.settings.records.insert(id.into(), score);
                    self.keep_soon();
                }
                Some(colours)
            }
        }
    }

    /// The panel of a running game. Returns false if there is none.
    pub fn game_panel(&mut self, ui: &mut Ui, work: &Work) -> bool {
        let Some(Live::Game(m)) = &self.light.live else { return false };
        let (id, score, over, paused) = (m.id, m.game.score(), m.over.is_some(), m.paused);
        let name = MODES.iter().find(|m| m.id == id).map_or("", |m| m.name());
        title(ui, name);
        ui.label(RichText::new(score.to_string()).font(strong(44.0)));
        let record = self.settings.records.get(id).copied().unwrap_or(0).max(score);
        let state = match (over, paused) {
            (true, _) if score > 0 && score == record => tr("Конец игры, это рекорд", "The game is over, a new record"),
            (true, _) => tr("Конец игры", "The game is over"),
            (_, true) => tr("Пауза: щёлкните по окну", "Paused: click the window"),
            _ => "",
        };
        let best = format!("{} {record}", tr("Рекорд", "Best"));
        muted(ui, if state.is_empty() { best } else { format!("{state}. {best}") });
        ui.add_space(8.0);
        muted(ui, rules(id));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if over && primary(ui, tr("Ещё раз", "Again")).clicked() {
                self.play(work);
            }
            if quiet(ui, tr("Закончить", "Finish")).clicked() {
                self.light.live = None;
            }
        });
        ui.add_space(8.0);
        if over {
            muted(ui, tr("Пробел: ещё раз. Esc: закончить.", "Space: again. Esc: finish."));
        } else {
            muted(ui, tr("Esc: закончить.", "Esc: finish."));
        }
        self.slow_dongle(ui);
        true
    }

    /// What the app can do with this mode. It stands above the sliders, where nobody has to scroll to it.
    pub fn live_controls(&mut self, ui: &mut Ui, work: &Work, light: Light) {
        let Some(id) = id_of(light) else { return };
        if id == "equaliser" {
            ui.label(tr("Звук компьютера", "Sound of the computer"));
            ui.horizontal(|ui| {
                for (name, deaf) in [(tr("Слушать", "Listen"), false), (tr("Не слушать", "Do not listen"), true)] {
                    if toggle(ui, name, self.settings.deaf == deaf).clicked() {
                        self.settings.deaf = deaf;
                        self.keep_soon();
                    }
                }
            });
            ui.add_space(4.0);
            match &self.light.live {
                Some(Live::Sound(l)) if l.is_deaf() => {
                    muted(ui, if cfg!(windows) {
                        tr(
                            "Звука не слышно: в Windows нет устройства вывода.",
                            "Nothing to hear: Windows has no output device.",
                        )
                    } else {
                        tr(
                            "Звука не слышно. Нужна программа parec из пакета pulseaudio-utils или pw-record из PipeWire.",
                            "Nothing to hear. This needs parec from the package pulseaudio-utils or pw-record from PipeWire.",
                        )
                    });
                }
                Some(_) => {
                    muted(ui, tr(
                        "Полосы идут под то, что играет компьютер, пока программа открыта. Звук никуда не записывается и не отправляется.",
                        "The bars follow what the computer plays while the app is open. The sound is neither recorded nor sent anywhere.",
                    ));
                    self.slow_dongle(ui);
                }
                None => {}
            }
            ui.add_space(12.0);
        } else if game(id, &work.grid).is_some() {
            if primary(ui, tr("Играть", "Play")).clicked() {
                self.play(work);
            }
            ui.add_space(12.0);
        }
    }

    fn slow_dongle(&self, ui: &mut Ui) {
        if self.link == Link::Radio {
            ui.add_space(4.0);
            muted(ui, tr(
                "Сейчас это видно только на экране. Клавиатура показывает это по кабелю: донгл для кадров слишком медленный.",
                "Right now this shows only on the screen. The keyboard shows it over the cable: the dongle is too slow for it.",
            ));
        }
    }
}
