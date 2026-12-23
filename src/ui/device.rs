//! Everything about the keyboard itself: connection, copies, charge and sleep, factory firmware.

use super::theme::*;
use crate::app::{App, Link, Work, open_outside};
use crate::board::{Board, Model, Vendor};
use crate::draft::Snapshot;
use crate::i18n::{is_russian, tr};
use crate::worker::Order;
use crate::{factory, store};
use eframe::egui::{self, Label, RichText, Ui, vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

#[derive(Default)]
pub struct DevicePage {
    download: Option<Receiver<Result<PathBuf, String>>>,
    firmware: Option<PathBuf>,
    failed: Option<String>,
    understood: bool,
}

/// Date without seconds.
fn short(date: &str) -> &str {
    date.get(..16).unwrap_or(date)
}

/// Name on the left, content on the right, a thin line below.
fn section(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    const NAMES: f32 = 230.0;
    ui.add_space(20.0);
    ui.horizontal_top(|ui| {
        ui.allocate_ui(vec2(NAMES, 20.0), |ui| {
            ui.set_width(NAMES);
            ui.add(Label::new(RichText::new(name).font(strong(16.0))).wrap());
        });
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - 20.0).min(700.0));
            add(ui);
        });
    });
    ui.add_space(20.0);
    rule(ui);
}

impl App {
    pub fn device_page(&mut self, ui: &mut Ui, work: &mut Work) {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            section(ui, work.board.name, |ui| self.connection(ui, work));
            section(ui, tr("Копии раскладки", "Keymap copies"), |ui| self.copies(ui, work));
            section(ui, tr("Заряд", "Battery"), |ui| charge(ui, work));
            section(ui, tr("Сон", "Sleep"), |ui| self.sleep(ui, work));
            if work.board.fidoo.is_some() {
                section(ui, tr("Прошивка Fidoo", "Fidoo firmware"), |ui| own_firmware(ui, work));
            }
            section(ui, tr("Заводская прошивка", "Factory firmware"), |ui| self.rollback(ui, work));
        });
    }

    fn connection(&mut self, ui: &mut Ui, work: &Work) {
        ui.label(match self.link {
            Link::Cable => tr("Подключена кабелем. Настройки можно менять.", "Connected by cable. Settings can be changed."),
            Link::Radio => tr(
                "Отвечает через донгл. Настройки можно менять без кабеля.",
                "Answers over the dongle. Settings can be changed without a cable.",
            ),
            Link::Dongle if work.draft.base().fidoo.is_some() => tr(
                "Клавиатура спит. Нажмите на ней любую клавишу, и связь вернётся.",
                "The keyboard is asleep. Press any key on it to bring it back.",
            ),
            Link::Dongle => tr(
                "Работает через донгл. Он передаёт только нажатия, поэтому правки ждут в черновике до кабеля.",
                "Works over the dongle. It carries key presses only, so edits wait in the draft for the cable.",
            ),
            Link::Nothing => tr(
                "Сейчас не подключена. Показано то, что было прочитано в прошлый раз.",
                "Not connected. This is what was read last time.",
            ),
        });
        muted(ui, format!("{} {}", tr("Прочитана", "Read on"), short(&work.draft.base().date)));
        if work.board.vendor_keys.len() > 1 && work.draft.base().fidoo.is_none() {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(tr("Прошивка", "Firmware"));
                ui.add_space(8.0);
                for (name, new) in [(tr("2024 года", "From 2024"), false), (tr("2026 года", "From 2026"), true)] {
                    if toggle(ui, name, self.settings.new_firmware == new).clicked() {
                        self.settings.new_firmware = new;
                        self.keep_settings();
                    }
                }
            });
            muted(ui, tr(
                "Влияет только на клавиши связи, сна и индикатора. Если не уверены, оставьте 2024: там на месте клавиши «Сон 2» стоит сброс памяти.",
                "Only affects the connection, sleep and indicator keys. If unsure, keep 2024: there a memory reset sits in place of “Sleep 2”.",
            ));
        }
    }

    fn copies(&mut self, ui: &mut Ui, work: &mut Work) {
        ui.label(tr(
            "Программа сохраняет копию при первом подключении и перед каждой записью. Копия открывается в черновик и сама в клавиатуру не попадает.",
            "The app saves a copy on the first connection and before every write. A copy opens in the draft and never goes to the keyboard by itself.",
        ));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let wired = self.link.works();
            let save = |ui: &mut Ui| quiet(ui, tr("Сохранить копию", "Save a copy"));
            if ui.add_enabled_ui(wired, save).inner.clicked() {
                self.order(Order::Backup);
            }
            if quiet(ui, tr("Сохранить в файл", "Export to a file")).clicked() {
                self.export(work);
            }
            if quiet(ui, tr("Открыть файл", "Import a file")).clicked()
                && let Some(path) = rfd::FileDialog::new().add_filter("Fidoo", &["json"]).pick_file()
            {
                self.load(work, &path);
            }
        });
        let list = self.store.backups(work.board.id);
        if list.is_empty() {
            return;
        }
        ui.add_space(4.0);
        for b in list.iter().take(6) {
            ui.horizontal(|ui| {
                ui.label(short(&b.date));
                ui.add_space(12.0);
                if link(ui, tr("Открыть в черновике", "Open in the draft")).clicked() {
                    self.load(work, &b.path);
                }
            });
        }
        if link(ui, tr("Показать папку с копиями", "Show the folder")).clicked() {
            open_outside(self.store.backup_dir().as_os_str());
        }
    }

    fn load(&mut self, work: &mut Work, path: &Path) {
        match store::read::<Snapshot>(path) {
            Ok(file) if file.fits(&work.board) => {
                work.draft.load(&file);
                self.say(tr("Копия открыта в черновике", "The copy is open in the draft"), false);
            }
            Ok(file) if Board::by_id(&file.keyboard).is_some_and(|m| m != work.board.model) => {
                self.say(tr("Этот файл от другой клавиатуры", "This file is for another keyboard"), true);
            }
            _ => self.say(tr("Файл не похож на копию Fidoo", "This is not a Fidoo copy"), true),
        }
    }

    fn export(&mut self, work: &Work) {
        let name = format!("{}.json", work.board.id);
        let Some(path) = rfd::FileDialog::new().add_filter("Fidoo", &["json"]).set_file_name(name).save_file() else {
            return;
        };
        let mut file = work.draft.base().clone();
        for (p, code) in work.draft.key_edits() {
            file.put(p, code);
        }
        file.macros = work.draft.macros().to_vec();
        match store::write(&path, &file) {
            Ok(()) => self.say(tr("Файл сохранён", "File saved"), false),
            Err(e) => self.say(&e.to_string(), true),
        }
    }

    fn sleep(&mut self, ui: &mut Ui, work: &mut Work) {
        let Some(mut now) = work.draft.base().fidoo else {
            ui.label(tr(
                "Без кабеля клавиатура засыпает через несколько минут, будит её любая клавиша. Менять это время с компьютера заводская прошивка не даёт.",
                "Without a cable the keyboard falls asleep after a few minutes and any key wakes it. The factory firmware does not let a computer change that time.",
            ));
            for key in [Vendor::Sleep1, Vendor::Sleep2].into_iter().filter(|k| work.has(*k)) {
                whereabouts(ui, work, key);
            }
            return;
        };
        let before = now;
        ui.label(tr("Гасить подсветку", "Turn the lights off"));
        minutes(ui, &mut now.dark);
        ui.add_space(6.0);
        ui.label(tr("Засыпать", "Fall asleep"));
        minutes(ui, &mut now.sleep);
        ui.add_space(2.0);
        muted(ui, tr(
            "Минуты без нажатий, пока клавиатура работает от батареи. По кабелю она не спит. Чем дольше горит подсветка, тем быстрее садится батарея.",
            "Minutes without a key press while the keyboard runs on its battery. On the cable it does not sleep. The longer the lights stay on, the sooner the battery is empty.",
        ));
        if now != before {
            work.draft.refresh(now);
            self.send_extra(work, Order::Sleep { dark: now.dark, sleep: now.sleep });
        }
    }

    fn rollback(&mut self, ui: &mut Ui, work: &Work) {
        if work.board.model != Model::Qk61V2 {
            ui.label(tr(
                "CIDOO не выложила заводскую прошивку для этой модели, поэтому откатить её нечем. Прошивку от другой клавиатуры ставить нельзя.",
                "CIDOO has not published factory firmware for this model, so there is nothing to roll back to. Never flash firmware made for another keyboard.",
            ));
            return;
        }
        if let Some(rx) = &self.device.download {
            match rx.try_recv() {
                Ok(Ok(path)) => (self.device.firmware, self.device.download) = (Some(path), None),
                Ok(Err(e)) => (self.device.failed, self.device.download) = (Some(e), None),
                Err(TryRecvError::Disconnected) => self.device.download = None,
                Err(TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr("Скачиваю с сайта CIDOO и сверяю…", "Downloading from CIDOO and checking…"));
                    });
                    return;
                }
            }
        }
        if let Some(path) = self.device.firmware.clone() {
            flash_steps(ui, &path);
            return;
        }
        ui.label(tr(
            "Fidoo скачает прошивку с сайта CIDOO, сверит контрольную сумму и покажет, как её поставить. Это файл V0102 от 7 ноября 2024 года, другого для QK61 V2 CIDOO не выложила.",
            "Fidoo downloads the firmware from CIDOO, checks its checksum and shows how to install it. This is V0102 of 7 November 2024, the only one CIDOO published for the QK61 V2.",
        ));
        muted(ui, tr(
            "После прошивки раскладка и подсветка сбросятся. Сначала сохраните копию.",
            "Flashing resets the keymap and the lighting. Save a copy first.",
        ));
        ui.add_space(4.0);
        if toggle(ui, tr("У меня именно QK61 V2", "My keyboard is a QK61 V2"), self.device.understood).clicked() {
            self.device.understood = !self.device.understood;
        }
        let get = |ui: &mut Ui| quiet(ui, tr("Скачать заводскую прошивку", "Download the factory firmware"));
        if ui.add_enabled_ui(self.device.understood, get).inner.clicked() {
            let (tx, rx) = channel();
            let (dir, ctx) = (self.store.dir().to_owned(), ui.ctx().clone());
            std::thread::spawn(move || {
                // The receiver is gone only when the window is closed.
                let _ = tx.send(factory::fetch(&dir));
                ctx.request_repaint();
            });
            (self.device.download, self.device.failed) = (Some(rx), None);
        }
        if let Some(e) = &self.device.failed {
            ui.label(RichText::new(format!("{} {e}", tr("Не вышло:", "Failed:"))).color(RED));
        }
    }
}

fn flash_steps(ui: &mut Ui, path: &Path) {
    ui.label(tr("Файл скачан, контрольная сумма совпала.", "The file is here and its checksum matches."));
    let steps = [
        tr("Отключите кабель и переведите переключатель клавиатуры в режим кабеля.", "Unplug the cable and set the keyboard's switch to cable mode."),
        tr("Удерживая Esc, подключите кабель. В системе появится новый диск.", "Hold Esc and plug the cable in. A new drive appears."),
        tr("Скопируйте файл прошивки на этот диск. Клавиатура перезапустится сама.", "Copy the firmware file to that drive. The keyboard restarts by itself."),
    ];
    for (n, step) in (1..).zip(steps) {
        ui.horizontal_top(|ui| {
            ui.label(RichText::new(n.to_string()).font(strong(14.0)));
            ui.add(Label::new(step).wrap());
        });
    }
    muted(ui, tr(
        "Порядок взят из описания открытой прошивки для QK61 V2. Пока диск виден, кабель не вынимайте.",
        "The steps come from the open QK61 V2 firmware project. Do not unplug the cable while the drive is visible.",
    ));
    ui.add_space(4.0);
    if quiet(ui, tr("Показать файл", "Show the file")).clicked()
        && let Some(dir) = path.parent()
    {
        open_outside(dir.as_os_str());
    }
}

/// Says where a vendor key sits now, or that it can be assigned.
fn whereabouts(ui: &mut Ui, work: &Work, key: Vendor) {
    let name = key.text().0;
    let text = match (work.find(key), is_russian()) {
        (Some((layer, cap)), true) => format!("Клавиша «{name}» сейчас стоит на слое {layer}, место {cap}."),
        (Some((layer, cap)), false) => format!("The “{name}” key is on the {layer} layer, in place of {cap}."),
        (None, true) => format!("Клавиша «{name}» пока не назначена. Она есть на странице «Клавиши», раздел «Связь»."),
        (None, false) => format!("The “{name}” key is not assigned yet. Find it on the Keys page, in the Connection group."),
    };
    muted(ui, text);
}

/// How long to wait. Zero means for ever.
fn minutes(ui: &mut Ui, time: &mut u8) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
        for m in [1, 2, 3, 5, 10, 15, 30, 60, 0] {
            let name = match m {
                0 => tr("Никогда", "Never").into(),
                _ => format!("{m} {}", tr("мин", "min")),
            };
            if toggle(ui, &name, *time == m).clicked() {
                *time = m;
            }
        }
    });
}

/// What the light engine and the firmware of this project add to the keyboard.
fn own_firmware(ui: &mut Ui, work: &Work) {
    if let Some(f) = work.draft.base().fidoo {
        let [year, month, day] = f.build;
        ui.label(format!("{} 20{year:02}-{month:02}-{day:02}", tr("Стоит сборка от", "Installed, built on")));
        return;
    }
    ui.label(tr(
        "Замена заводской прошивки: десятки новых режимов, рисунки по клавишам, свой индикатор, заряд в процентах, время сна и настройка через донгл без кабеля.",
        "A replacement for the factory firmware: dozens of new modes, drawings key by key, an indicator of your own, the charge in percent, sleep times and settings over the dongle without a cable.",
    ));
    muted(ui, tr(
        "Она ещё в работе. На настоящей клавиатуре её никто не запускал, поэтому программа пока не предлагает её ставить.",
        "It is still being made. Nobody has run it on a real keyboard yet, so the app does not offer to install it.",
    ));
}

fn charge(ui: &mut Ui, work: &Work) {
    if let Some(f) = work.draft.base().fidoo {
        let state = if f.charging { tr("заряжается", "charging") } else { tr("от батареи", "on battery") };
        ui.label(RichText::new(format!("{}%", f.battery)).font(strong(20.0)));
        muted(ui, state);
    } else if work.has(Vendor::Battery) {
        ui.label(tr(
            "Компьютеру заводская прошивка заряд не сообщает. Его показывает сама клавиатура, подсвечивая клавиши.",
            "The factory firmware does not tell the computer the charge. The keyboard shows it itself on the key lights.",
        ));
        whereabouts(ui, work, Vendor::Battery);
    } else {
        ui.label(tr("Прошивка этой клавиатуры не сообщает заряд.", "This firmware does not report the charge."));
    }
}
