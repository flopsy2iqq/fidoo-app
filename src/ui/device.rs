//! Everything about the keyboard itself: connection, copies, charge, sleep and firmware.

use super::theme::*;
use crate::app::{App, Link, Work, open_outside};
use crate::board::{Board, Model, Vendor};
use crate::draft::Snapshot;
use crate::firmware::{FACTORY, Image, dotted, own_date, way_back};
use crate::i18n::{is_russian, tr};
use crate::store::{self, Flashing};
use crate::worker::Order;
use eframe::egui::{self, Label, RichText, Ui, vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Whose firmware is to go into the keyboard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Fidoo,
    Factory,
}

/// The way of one firmware from the internet to the keyboard.
#[derive(Default)]
struct Flash {
    /// The user has said which keyboard it is.
    understood: bool,
    download: Option<Receiver<Result<PathBuf, String>>>,
    failed: Option<String>,
    file: Option<PathBuf>,
    /// There is a fresh copy of the keymap, so the steps may be shown.
    copied: bool,
    /// The keyboard has been sent into its loader from here. It stops answering then, but the steps stay the same.
    opened: bool,
}

#[derive(Default)]
pub struct DevicePage {
    fidoo: Flash,
    factory: Flash,
    /// The older version of the factory's firmware is to go back in.
    older: bool,
    /// The firmware that waits for the copy.
    pub waits: Option<Kind>,
}

impl DevicePage {
    fn flash(&mut self, kind: Kind) -> &mut Flash {
        match kind {
            Kind::Fidoo => &mut self.fidoo,
            Kind::Factory => &mut self.factory,
        }
    }

    #[cfg(test)]
    pub fn has(&mut self, kind: Kind, file: &str) {
        self.flash(kind).file = Some(file.into());
    }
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
                section(ui, tr("Прошивка Fidoo", "Fidoo firmware"), |ui| self.own_firmware(ui, work));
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
            _ if self.shut() => tr(
                "Подключена, но система не пускает к ней программу.",
                "It is plugged in, but the system keeps the app away from it.",
            ),
            Link::Dongle if self.asleep(work) => tr(
                "Не отвечает через донгл: спит, выключена или работает от кабеля. Нажмите на ней любую клавишу, и связь вернётся.",
                "No answer over the dongle: it is asleep, off or on the cable. Press any key on it to bring it back.",
            ),
            Link::Dongle if work.draft.base().fidoo.is_some() => tr(
                "Эта версия прошивки Fidoo не умеет менять настройки через донгл. Подключите кабель и обновите её ниже на этой странице.",
                "This version of the Fidoo firmware takes no settings over the dongle. Plug in the cable and update it further down on this page.",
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
        let base = work.draft.base();
        if base.fidoo.is_some() {
            return;
        }
        if let Some(v) = base.version {
            muted(ui, format!("{} {}", tr("Заводская прошивка", "Factory firmware"), dotted(v)));
        }
        if work.board.vendor_keys.len() < 2 {
            return;
        }
        if let Some(newest) = base.is_newest(&work.board) {
            if base.version.is_some() {
                return;
            }
            muted(ui, if newest {
                tr("Заводская прошивка 2026 года, это видно по раскладке", "Factory firmware from 2026, as the keymap shows")
            } else {
                tr("Заводская прошивка 2024 года, это видно по раскладке", "Factory firmware from 2024, as the keymap shows")
            });
        } else {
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
                work.load(&file, self.settings.new_firmware);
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
        match store::write(&path, &work.draft.whole()) {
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

    /// What the light engine and the firmware of this project add to the keyboard.
    fn own_firmware(&mut self, ui: &mut Ui, work: &Work) {
        let date = |[y, m, d]: [u8; 3]| format!("20{y:02}-{m:02}-{d:02}");
        let inside = work.draft.base().fidoo;
        if let Some(f) = inside {
            ui.label(format!("{} {}", tr("Стоит сборка от", "Installed, built on"), date(f.build)));
            if !f.storable {
                muted(ui, tr(
                    "Эта сборка забывает режимы и рисунки, когда клавиатура остаётся без питания. Поставьте более новую.",
                    "This build forgets its modes and drawings when the keyboard loses power. Install a newer one.",
                ));
            }
            if f.build >= own_date() && f.answers_by_radio() {
                return;
            }
            ui.add_space(4.0);
            ui.label(if f.answers_by_radio() {
                format!("{} {}", tr("К программе прилагается сборка новее, от", "The app comes with a newer one, built on"), date(own_date()))
            } else {
                tr(
                    "К программе прилагается сборка новее: с ней настройки меняются и через донгл, без кабеля.",
                    "The app comes with a newer one: with it settings change over the dongle too, without a cable.",
                )
                .to_owned()
            });
        } else {
            ui.label(tr(
                "Замена заводской прошивки: десятки новых режимов, рисунки по клавишам, свой индикатор, заряд в процентах, время сна и настройка через донгл без кабеля.",
                "A replacement for the factory firmware: dozens of new modes, drawings key by key, an indicator of your own, the charge in percent, sleep times and settings over the dongle without a cable.",
            ));
        }
        if work.board.model != Model::Qk61V2 {
            muted(ui, tr("Для этой модели её пока нет.", "There is none for this model yet."));
            return;
        }
        if inside.is_none() {
            muted(ui, tr(
                "Сборка пробная: из настоящих клавиатур она проверена пока на одной. Если что-то пойдёт не так, заводская прошивка ставится так же: загрузчик клавиатуры остаётся на месте и с зажатой Esc открывается, даже если сама прошивка не запускается.",
                "This is a trial build: so far it has run on one real keyboard. If something goes wrong, the factory firmware goes in the same way: the keyboard's loader stays in place, and with Esc held down it opens even if the firmware does not start.",
            ));
            if let Some(v) = work.draft.base().version.filter(|v| *v > FACTORY[0]) {
                let (now, old) = (dotted(v), dotted(FACTORY[0]));
                ui.label(if is_russian() {
                    format!("Сейчас в клавиатуре заводская прошивка {now}, а у программы есть только {old}. Вернуться после Fidoo можно будет лишь к ней.")
                } else {
                    format!("The keyboard has the factory firmware {now} now, but the app has only {old}. After Fidoo, that older one is all you can go back to.")
                });
            }
        }
        match Image::own() {
            Some(image) => self.flash(ui, work, Kind::Fidoo, image),
            None => {
                muted(ui, tr(
                    "Прошивка прилагается к готовым файлам программы. Эта собрана из исходников, поэтому ставить ей нечего.",
                    "The firmware comes with the published files of the app. This one was built from source, so it has nothing to install.",
                ));
            }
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
        ui.label(tr(
            "Fidoo скачает прошивку, сверит контрольную сумму и покажет, как её поставить.",
            "Fidoo downloads the firmware, checks its checksum and shows how to install it.",
        ));
        let page = &mut self.device;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for (version, older) in FACTORY.into_iter().zip([false, true]) {
                if toggle(ui, &dotted(version), page.older == older).clicked() && page.older != older {
                    page.older = older;
                    page.factory = Flash { understood: page.factory.understood, ..Default::default() };
                }
            }
        });
        muted(ui, if page.older {
            tr(
                "От 7 ноября 2024 года. Единственная, которую CIDOO выложила сама, скачивается с её сайта. Пригодится, если с новой что-то не так.",
                "Of 7 November 2024. The only one CIDOO has published itself, it comes from its site. Take it if something is wrong with the newer one.",
            )
        } else {
            tr(
                "Самая новая из известных. CIDOO её не выкладывала: файл прочитан из клавиатуры, которая с ней продавалась, и лежит на странице программы.",
                "The newest one known. CIDOO has not published it: the file was read out of a keyboard that was sold with it, and it lies on the page of the app.",
            )
        });
        let image = Image::factory(FACTORY[page.older as usize]);
        self.flash(ui, work, Kind::Factory, image);
    }

    /// Download, copy of the keymap, steps: one after the other.
    fn flash(&mut self, ui: &mut Ui, work: &Work, kind: Kind, image: Image) {
        let waits = self.device.waits.is_some();
        let link = self.link;
        let place = self.device.flash(kind);
        if let Some(rx) = &place.download {
            match rx.try_recv() {
                Ok(Ok(path)) => (place.file, place.download) = (Some(path), None),
                Ok(Err(e)) => (place.failed, place.download) = (Some(e), None),
                Err(TryRecvError::Disconnected) => place.download = None,
                Err(TryRecvError::Empty) => {
                    busy(ui, tr("Скачиваю и сверяю…", "Downloading and checking…"));
                    return;
                }
            }
        }
        ui.add_space(4.0);
        let Some(path) = place.file.clone() else {
            if toggle(ui, tr("У меня именно QK61 V2", "My keyboard is a QK61 V2"), place.understood).clicked() {
                place.understood = !place.understood;
            }
            let text = match kind {
                Kind::Fidoo => tr("Скачать прошивку Fidoo", "Download the Fidoo firmware"),
                Kind::Factory => tr("Скачать заводскую прошивку", "Download the factory firmware"),
            };
            if ui.add_enabled_ui(place.understood, |ui| quiet(ui, text)).inner.clicked() {
                let (tx, rx) = channel();
                let (dir, ctx) = (self.store.dir().to_owned(), ui.ctx().clone());
                std::thread::spawn(move || {
                    let ready = if kind == Kind::Fidoo { way_back(&dir).map(drop) } else { Ok(()) };
                    // The receiver is gone when the window is closed or another version is chosen.
                    let _ = tx.send(ready.and_then(|()| image.fetch(&dir)));
                    ctx.request_repaint();
                });
                (place.download, place.failed) = (Some(rx), None);
            }
            if let Some(e) = &place.failed {
                ui.label(RichText::new(format!("{} {e}", tr("Не вышло:", "Failed:"))).color(RED));
            }
            return;
        };
        if place.copied {
            // The Fidoo firmware can restart by itself, all others need the cable pulled. Esc has to be down either way.
            let can_open = link == Link::Cable && work.draft.base().fidoo.is_some();
            if flash_steps(ui, &path, can_open || place.opened, can_open) {
                place.opened = true;
                self.order(Order::Loader);
            }
            return;
        }
        ui.label(tr("Файл скачан, контрольная сумма совпала.", "The file is here and its checksum matches."));
        muted(ui, tr(
            "Прошивка может стереть раскладку. Сначала программа сохранит её свежую копию, а когда клавиатура вернётся, предложит всё восстановить.",
            "Flashing may erase the keymap. The app first saves a fresh copy of it and offers to restore everything when the keyboard is back.",
        ));
        if !link.works() {
            muted(ui, format!(
                "{} {}.",
                tr("Клавиатура сейчас не отвечает, поэтому в копию попадёт раскладка, прочитанная", "The keyboard does not answer now, so the copy gets the keymap read on"),
                short(&work.draft.base().date),
            ));
        }
        ui.add_space(4.0);
        if waits {
            busy(ui, tr("Сохраняю копию…", "Saving the copy…"));
        } else if primary(ui, tr("Сохранить копию и показать шаги", "Save the copy and show the steps")).clicked() {
            if link.works() {
                self.device.waits = Some(kind);
                self.order(Order::Backup);
            } else {
                match self.store.backup(work.draft.base()) {
                    Ok(copy) => self.copied(work, kind, copy),
                    Err(e) => self.say(&format!("{} {e}", tr("Копия не сохранилась:", "The copy was not saved:")), true),
                }
            }
        }
    }

    /// The copy is safe, so the steps may be shown.
    pub fn copied(&mut self, work: &Work, kind: Kind, copy: PathBuf) {
        let (since, new_firmware) = (store::now(), self.settings.new_firmware);
        let all = Some(Box::new(self.now(work, String::new())));
        self.settings.flashing = Some(Flashing { copy, since, new_firmware, all });
        self.keep_settings();
        self.device.flash(kind).copied = true;
    }
}

fn busy(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(text);
    });
}

/// Explains how to put the file into the keyboard. Returns true when the user asks for the loader.
fn flash_steps(ui: &mut Ui, path: &Path, by_order: bool, can_open: bool) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let copy = format!("{} {name}. {}", tr("Скопируйте на этот диск файл", "Copy this file to that drive:"), tr("Клавиатура перезапустится сама.", "The keyboard restarts by itself."));
    let mut steps: Vec<&str> = if by_order {
        vec![tr(
            "Удерживайте Esc на клавиатуре и нажмите мышью «Перезапустить клавиатуру». В системе появится новый диск. Если его нет, отключите кабель и подключите снова, удерживая Esc.",
            "Hold Esc on the keyboard and click “Restart the keyboard” with the mouse. A new drive appears. If it does not, unplug the cable and plug it in again with Esc held.",
        )]
    } else {
        vec![
            tr("Отключите кабель и переведите переключатель клавиатуры в режим кабеля.", "Unplug the cable and set the keyboard's switch to cable mode."),
            tr("Удерживая Esc, подключите кабель. В системе появится новый диск.", "Hold Esc and plug the cable in. A new drive appears."),
        ]
    };
    steps.extend([
        &copy,
        tr("Программа увидит клавиатуру и, если раскладка пропала, предложит вернуть её из копии.", "The app sees the keyboard and, if the keymap is gone, offers to bring it back from the copy."),
    ]);
    for (n, step) in (1..).zip(steps) {
        ui.horizontal_top(|ui| {
            ui.label(RichText::new(n.to_string()).font(strong(14.0)));
            ui.add(Label::new(step).wrap());
        });
    }
    muted(ui, tr(
        "Запись занимает около семи секунд. Пока диск виден, кабель не вынимайте. Если потом не отвечает донгл, удерживайте Fn и R около трёх секунд, и клавиатура свяжется с ним заново.",
        "Writing takes about seven seconds. Do not unplug the cable while the drive is visible. If the dongle does not answer afterwards, hold Fn and R for about three seconds to pair again.",
    ));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let open = can_open && primary(ui, tr("Перезапустить клавиатуру", "Restart the keyboard")).clicked();
        if quiet(ui, tr("Показать файл", "Show the file")).clicked()
            && let Some(dir) = path.parent()
        {
            open_outside(dir.as_os_str());
        }
        open
    })
    .inner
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
