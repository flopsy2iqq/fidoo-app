//! The equaliser that hears the computer: the app plays it, and over the cable the keyboard with the Fidoo firmware shows
//! it. The games need nothing of the app, they get only a word on how to steer them.

use super::theme::*;
use crate::app::{App, Link, Page, Work};
use crate::draft::Light;
use crate::engine::{Look, MODES, Rgb};
use crate::i18n::tr;
use crate::sound::Listener;
use crate::stage::Source;
use crate::worker::Order;
use eframe::egui::Ui;

/// The first firmware whose games can be steered.
const STEERED: [u8; 3] = [26, 12, 28];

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

/// How to steer the game of this mode.
fn rules(id: &str) -> Option<&'static str> {
    Some(match id {
        "snake" => tr(
            "Играйте сами: W, A, S, D поворачивают змейку. Через край она выходит с другой стороны.",
            "Play it yourself: W, A, S and D turn the snake. Over the edge it comes back on the other side.",
        ),
        "pong" => tr(
            "Играйте сами: ваша ракетка слева, W поднимает её, S опускает.",
            "Play it yourself: your racket is on the left, W moves it up and S down.",
        ),
        "blocks" => tr(
            "Играйте сами: W и S двигают фигуру, D поворачивает, A роняет. Полный столбец исчезает.",
            "Play it yourself: W and S move the block, D turns it, A drops it. A full column goes away.",
        ),
        "chase" => tr(
            "Играйте сами: W, A, S, D поворачивают. Соберите все точки и не попадитесь.",
            "Play it yourself: W, A, S and D turn. Collect all dots and do not get caught.",
        ),
        "highway" => tr(
            "Играйте сами: W и S меняют полосу. Не врежьтесь во встречных.",
            "Play it yourself: W and S change the lane. Do not hit the other cars.",
        ),
        _ => return None,
    })
}

impl App {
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
        if !hears || !free {
            self.light.live = None;
        } else if let Some(l) = &self.light.live {
            l.dress(look(light));
        } else {
            self.light.live = Some(Listener::start(&work.grid, look(light), self.worker.screen.clone()));
        }
        // A computer that hears nothing leaves the equaliser to the keyboard.
        let wanted = cable && self.light.live.as_ref().is_some_and(|l| !l.is_deaf());
        if wanted != std::mem::replace(&mut self.light.on_air, wanted) {
            self.order(if wanted { Order::Play(light) } else { Order::Rest });
        }
    }

    /// The colours of what the app plays, if it plays something.
    pub fn live_colours(&self) -> Option<Vec<Rgb>> {
        self.light.live.as_ref().filter(|l| !l.is_deaf()).map(Listener::colours)
    }

    /// What else there is to this mode. It stands above the sliders, where nobody has to scroll to it.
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
                Some(l) if l.is_deaf() => {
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
        } else if let Some(rules) = rules(id) {
            ui.label(rules);
            ui.add_space(4.0);
            let is_old = work.draft.base().fidoo.as_ref().is_some_and(|f| f.build < STEERED);
            muted(ui, if is_old {
                tr(
                    "Пока это работает только на экране: клавиатуре нужна новая прошивка, она на странице «Клавиатура».",
                    "For now this works only on the screen: the keyboard needs the new firmware from the Keyboard page.",
                )
            } else {
                tr(
                    "Программа для этого не нужна. Через девять секунд без этих клавиш игра идёт сама.",
                    "This does not need the app. Nine seconds after the last of these keys the game goes on by itself.",
                )
            });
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
