//! Who made this, where it lives and how to support it.

use super::motion;
use super::theme::*;
use crate::app::{App, open_outside};
use crate::i18n::{is_russian, set_russian, tr};
use crate::log;
use crate::update::{State, Version};
use eframe::egui::{self, RichText, Ui, vec2};

const AUTHOR: &str = "flopsy2iqq";
const AUTHOR_PAGE: &str = "https://github.com/flopsy2iqq";
const SOURCE: &str = env!("CARGO_PKG_REPOSITORY");
const DONATE: &str = "https://ko-fi.com/flopsy2iq";

/// What the app is built on: name, licence, address.
const BUILT_ON: [(&str, &str, &str); 4] = [
    ("egui", "MIT, Apache 2.0", "https://github.com/emilk/egui"),
    ("hidapi", "MIT", "https://github.com/ruabmbua/hidapi-rs"),
    ("Onest", "OFL 1.1", "https://github.com/googlefonts/onest"),
    ("VIA", "raw HID protocol", "https://www.caniusevia.com/docs/specification"),
];

fn plain(address: &str) -> &str {
    address.trim_start_matches("https://")
}

impl App {
    /// Whether the app looks for newer versions of itself.
    fn versions(&mut self, ui: &mut Ui) {
        ui.label(tr("Новые версии", "New versions"));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for (name, alone) in [(tr("Искать", "Look for them"), false), (tr("Не искать", "Do not look"), true)] {
                if toggle(ui, name, self.settings.alone == alone).clicked() {
                    self.settings.alone = alone;
                    self.keep_settings();
                }
            }
            ui.add_space(8.0);
            if self.update.is_looking() {
                ui.spinner();
            } else if self.update.state == State::Quiet && link(ui, tr("Проверить сейчас", "Look now")).clicked() {
                self.update.look(ui.ctx(), true);
            }
        });
    }

    pub fn about_page(&mut self, ui: &mut Ui) {
        const WIDTH: f32 = 760.0;
        let room = ui.available_size();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(((room.y - 560.0) / 2.0).max(12.0));
            ui.horizontal_top(|ui| {
                ui.add_space((room.x - WIDTH) / 2.0);
                ui.vertical(|ui| {
                    ui.set_width(WIDTH);
                    self.about(ui, WIDTH);
                });
            });
        });
    }

    fn about(&mut self, ui: &mut Ui, width: f32) {
        ui.horizontal_top(|ui| {
            sign(ui, 150.0, self.pressed(ui.ctx()));
            ui.add_space(26.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.add_space(10.0);
                ui.label(RichText::new("Fidoo App").font(strong(44.0)));
                ui.label(RichText::new(format!("{} {}", tr("Версия", "Version"), Version::own())).color(MUTED).size(15.0));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(RichText::new(tr("Автор", "Made by")).color(MUTED).size(15.0));
                    let name = RichText::new(AUTHOR).font(strong(15.0));
                    let r = ui.add(egui::Label::new(name).sense(egui::Sense::click()));
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        open_outside(AUTHOR_PAGE.as_ref());
                    }
                });
            });
        });
        ui.add_space(34.0);

        let half = (width - 16.0) / 2.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            for (name, address, white, text) in [
                (
                    "GitHub",
                    SOURCE,
                    false,
                    tr("Исходный код, новые версии, сообщения об ошибках.", "Source code, new versions, bug reports."),
                ),
                ("Ko-fi", DONATE, true, tr("Программа бесплатная. Здесь можно поддержать автора.", "The app is free. Support its author here.")),
            ] {
                ui.vertical(|ui| {
                    ui.set_width(half);
                    if way_out(ui, name, plain(address), white, half).clicked() {
                        open_outside(address.as_ref());
                    }
                    muted(ui, text);
                });
            }
        });
        ui.add_space(26.0);
        rule(ui);
        ui.add_space(14.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.spacing_mut().interact_size.y = 20.0;
            ui.vertical(|ui| {
                ui.set_width(half);
                ui.label(tr("Язык", "Language"));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    for (name, ru) in [("Русский", true), ("English", false)] {
                        if toggle(ui, name, is_russian() == ru).clicked() {
                            set_russian(ru);
                            self.settings.russian = Some(ru);
                            self.keep_settings();
                        }
                    }
                });
                ui.add_space(8.0);
                ui.label(tr("Движение в окне", "Movement in the window"));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    for (name, calm) in [(tr("Плавное", "Smooth"), false), (tr("Без движения", "None"), true)] {
                        if toggle(ui, name, motion::is_calm() == calm).clicked() {
                            motion::set_calm(calm);
                            self.settings.calm = calm;
                            self.keep_settings();
                        }
                    }
                });
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.set_width(half);
                if self.update.is_able() {
                    self.versions(ui);
                    ui.add_space(8.0);
                }
                ui.label(tr("Построена на открытых проектах", "Built on open projects"));
                egui::Grid::new("built-on").spacing(vec2(18.0, 4.0)).show(ui, |ui| {
                    for (name, licence, address) in BUILT_ON {
                        if link(ui, name).clicked() {
                            open_outside(address.as_ref());
                        }
                        muted(ui, licence);
                        ui.end_row();
                    }
                });
            });
        });
        ui.add_space(14.0);
        muted(ui, tr(
            "Независимый проект под лицензией MIT. С CIDOO не связан.",
            "An independent project under the MIT licence. Not affiliated with CIDOO.",
        ));
        let diary = log::path(self.store.dir());
        if diary.is_file() {
            ui.horizontal(|ui| {
                if link(ui, tr("Открыть журнал", "Open the diary")).clicked() {
                    open_outside(diary.as_os_str());
                }
                muted(ui, tr(
                    "Если что-то не работает, пришлите его автору. Клавиш и макросов в нём нет.",
                    "If something does not work, send it to the author. There are no keys or macros in it.",
                ));
            });
        }
    }
}
