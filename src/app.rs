//! The window: top bar, pages, the bar with unwritten edits.

use crate::board::{Board, Model, Vendor};
use crate::draft::{Draft, Edits, Light, Place, Snapshot, Spot};
use crate::effects;
use crate::i18n::{is_russian, plural, tr};
use crate::keycodes::{Action, Codec, Legend, Names, layer_name};
use crate::store::{Settings, Store};
use crate::ui::theme::{self, *};
use crate::ui::{device::DevicePage, keyboard, keys::KeysPage, light::LightPage, macros::MacroPage};
use crate::via::channel;
use crate::worker::{self, Event, Order, Trouble, Worker};
use eframe::egui::{self, Color32, Frame, Label, Panel, RichText, Stroke, StrokeKind, Ui, vec2};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    Nothing,
    Dongle,
    Cable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Light,
    Keys,
    Macros,
    Device,
    About,
}

/// One keyboard being edited.
pub struct Work {
    pub board: Board,
    pub draft: Draft,
    pub spots: Vec<effects::Spot>,
    vendor: &'static [Vendor],
    /// Lighting at the moment the keyboard was connected.
    pub light_before: (Option<Light>, Option<Light>),
}

impl Work {
    fn new(board: Board, base: Snapshot, edits: Edits) -> Self {
        let light_before = (base.light, base.lamp);
        Work { spots: effects::spots(&board), vendor: board.vendor_keys[0], draft: Draft::new(base, edits), light_before, board }
    }

    pub fn codec(&self) -> Codec {
        Codec { version: self.draft.base().protocol }
    }

    pub fn names(&self) -> Names {
        let base = self.draft.base();
        Names { codec: self.codec(), vendor: self.vendor, layers: base.layers.len(), macros: base.macro_count }
    }

    /// Where pressing the knob is stored in the keymap.
    pub fn knob_press(&self) -> Option<Spot> {
        self.board.knob.map(|(r, c)| Spot::Cell(r as u16 * self.board.cols as u16 + c as u16))
    }

    /// Whether this firmware has the vendor key at all.
    pub fn has(&self, key: Vendor) -> bool {
        self.vendor.contains(&key)
    }

    /// The key as people know it: by what it types on the first layer.
    pub fn key_name(&self, spot: Spot) -> Legend {
        match spot {
            Spot::Cell(_) => self.names().legend(self.draft.base().get(Place { layer: 0, spot }).unwrap_or_default()),
            Spot::KnobLeft => Legend { main: tr("Влево", "Left").into(), ..Default::default() },
            Spot::KnobRight => Legend { main: tr("Вправо", "Right").into(), ..Default::default() },
        }
    }

    /// Layer name and keycap where the vendor key sits now.
    pub fn find(&self, key: Vendor) -> Option<(String, String)> {
        let code = self.codec().encode(Action::Vendor(self.vendor.iter().position(|v| *v == key)? as u8));
        let layers = self.draft.base().layers.len();
        let cells = self.board.keys.iter().map(|k| Spot::Cell(self.board.cell(k) as u16));
        let mut places = cells.flat_map(|spot| (0..layers).map(move |l| Place { layer: l as u8, spot }));
        let at = places.find(|p| self.draft.code(*p) == code)?;
        Some((layer_name(at.layer as usize, layers), self.key_name(at.spot).main))
    }
}

struct Toast {
    text: String,
    bad: bool,
    until: Instant,
}

/// Draws a page once and saves a picture of it. Used for the README and for checking the design.
pub struct Shot {
    pub file: PathBuf,
    pub page: Page,
    /// Matrix cell to select. Also puts a few example edits into the draft.
    pub select: Option<u16>,
    pub ask: bool,
}

pub struct App {
    pub store: Store,
    pub settings: Settings,
    pub link: Link,
    pub light: LightPage,
    pub keys: KeysPage,
    pub macros: MacroPage,
    pub device: DevicePage,
    /// Undo was asked for while the draft was borrowed.
    pub undo: bool,
    page: Page,
    demo: Option<Model>,
    worker: Worker,
    work: Option<Work>,
    trouble: Option<Trouble>,
    toast: Option<Toast>,
    asking: bool,
    writing: bool,
    /// Light channels to store permanently once the user stops moving sliders.
    save_light: [Option<Instant>; 2],
    kept_edits: Edits,
    shot: Option<(Shot, u32)>,
}

impl App {
    pub fn new(ctx: &egui::Context, store: Store, demo: Option<Model>, shot: Option<Shot>) -> Self {
        theme::install(ctx);
        let settings = store.settings();
        let work = match demo {
            Some(_) => None,
            None => settings.keyboard.as_deref().and_then(|id| {
                let board = Board::new(Board::by_id(id)?);
                let base = store.last_seen(id).filter(|s| s.fits(&board))?;
                Some(Work::new(board, base, store.edits(id)))
            }),
        };
        App {
            worker: start(ctx, demo, &store),
            kept_edits: work.as_ref().map(|w| w.draft.edits()).unwrap_or_default(),
            page: shot.as_ref().map_or(Page::Light, |s| s.page),
            shot: shot.map(|s| (s, 0)),
            link: Link::Nothing,
            light: Default::default(),
            keys: Default::default(),
            macros: Default::default(),
            device: Default::default(),
            undo: false,
            trouble: None,
            toast: None,
            asking: false,
            writing: false,
            save_light: [None; 2],
            store,
            settings,
            demo,
            work,
        }
    }

    pub fn say(&mut self, text: &str, bad: bool) {
        self.toast = Some(Toast { text: text.into(), bad, until: Instant::now() + Duration::from_secs(if bad { 7 } else { 4 }) });
    }

    pub fn order(&mut self, order: Order) {
        // The worker thread lives as long as the window, so a failed send means it has crashed.
        if self.worker.orders.send(order).is_err() {
            self.say(tr("Связь с клавиатурой прервалась, перезапустите программу", "Lost the keyboard link, restart the app"), true);
        }
    }

    pub fn keep_settings(&mut self) {
        if let Err(e) = self.store.save_settings(&self.settings) {
            self.say(&format!("{} {e}", tr("Настройки не сохранились:", "Settings were not saved:")), true);
        }
    }

    /// Shows a light change on the keyboard at once. Without a cable it stays in the draft.
    pub fn send_light(&mut self, work: &mut Work, ch: u8, light: Light) {
        if self.link != Link::Cable {
            return;
        }
        self.order(Order::Light { channel: ch, light });
        work.draft.light_written();
        self.save_light[(ch == channel::LAMP) as usize] = Some(Instant::now() + Duration::from_millis(1200));
    }

    fn listen_to_worker(&mut self) {
        while let Ok(event) = self.worker.events.try_recv() {
            self.trouble = None;
            match event {
                Event::Nothing => self.link = Link::Nothing,
                Event::Dongle => self.link = Link::Dongle,
                Event::Connected(s) => {
                    let light = (s.light, s.lamp);
                    self.connected(*s);
                    if let Some(w) = &mut self.work {
                        w.light_before = light;
                    }
                }
                Event::Written(s) => {
                    self.writing = false;
                    self.connected(*s);
                    self.say(tr("Записано. Прежняя раскладка сохранена в копиях", "Written. The previous keymap is in the copies"), false);
                }
                Event::BackedUp => self.say(tr("Копия сохранена", "Copy saved"), false),
                Event::Trouble(t) => {
                    self.writing = false;
                    match &t {
                        Trouble::NoAccess(_) | Trouble::TooOld(_) => {
                            self.link = Link::Nothing;
                            self.trouble = Some(t);
                        }
                        Trouble::Link(e) => {
                            let text = tr("Клавиатура не ответила. Проверьте кабель и режим", "The keyboard did not answer. Check the cable and mode");
                            self.say(&format!("{text} ({e})"), true);
                        }
                        Trouble::BackupFailed(e) => {
                            let text = tr("Копия не сохранилась, поэтому запись отменена:", "The copy failed, so nothing was written:");
                            self.say(&format!("{text} {e}"), true);
                        }
                        Trouble::NotKept(n) => {
                            let text = tr("Клавиатура приняла не всё. Не совпало:", "The keyboard did not keep everything. Differences:");
                            self.say(&format!("{text} {n}"), true);
                        }
                    }
                }
            }
        }
    }

    fn connected(&mut self, s: Snapshot) {
        let Some(board) = Board::by_id(&s.keyboard).map(Board::new).filter(|b| s.fits(b)) else {
            self.say(tr("Клавиатура прислала незнакомую раскладку", "The keyboard sent an unknown layout"), true);
            return;
        };
        self.link = Link::Cable;
        if let Err(e) = self.store.remember(&s) {
            self.say(&format!("{} {e}", tr("Не удалось сохранить:", "Could not save:")), true);
        }
        if self.settings.keyboard.as_deref() != Some(board.id) {
            self.settings.keyboard = Some(board.id.into());
            self.keep_settings();
        }
        match self.work.as_mut().filter(|w| w.board.model == board.model) {
            Some(w) => w.draft.rebase(s),
            None => {
                let edits = if self.demo.is_some() { Edits::default() } else { self.store.edits(board.id) };
                self.work = Some(Work::new(board, s, edits));
            }
        }
    }

    fn after_frame(&mut self, ctx: &egui::Context) {
        for (i, ch) in [channel::BACKLIGHT, channel::LAMP].into_iter().enumerate() {
            match self.save_light[i] {
                Some(at) if at <= Instant::now() => {
                    self.save_light[i] = None;
                    self.order(Order::SaveLight(ch));
                }
                Some(at) => ctx.request_repaint_after(at - Instant::now()),
                None => {}
            }
        }
        if let Some(w) = &self.work {
            let edits = w.draft.edits();
            if edits != self.kept_edits && self.demo.is_none() {
                if let Err(e) = self.store.save_edits(w.board.id, &edits) {
                    self.say(&format!("{} {e}", tr("Черновик не сохранился:", "The draft was not saved:")), true);
                }
                self.kept_edits = edits;
            }
        }
        if let Some((shot, frames)) = &mut self.shot {
            *frames += 1;
            if *frames == 6 && let Some(cell) = shot.select {
                self.keys.select(Spot::Cell(cell));
                if let Some(w) = &mut self.work {
                    let at = |layer, c| Place { layer, spot: Spot::Cell(c) };
                    w.draft.set(&[(at(0, cell), 0x2129), (at(2, 39), 0xA9), (at(2, 38), 0xAA)]);
                }
                self.asking = shot.ask;
            }
            if *frames == 45 {
                let file = shot.file.clone();
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |image| {
                    let [w, h] = image.resolution();
                    let bytes: Vec<u8> = image.pixels().iter().flat_map(|p| p.to_array()).collect();
                    let saved = image::save_buffer(&file, &bytes, w as u32, h as u32, image::ColorType::Rgba8);
                    std::process::exit(saved.is_err() as i32);
                })));
            }
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            sign(ui, 28.0);
            ui.add_space(2.0);
            ui.label(RichText::new("Fidoo App").font(strong(16.0)));
            ui.add_space(30.0);
            ui.spacing_mut().item_spacing.x = 26.0;
            let pages = [
                (Page::Light, tr("Подсветка", "Lighting")),
                (Page::Keys, tr("Клавиши", "Keys")),
                (Page::Macros, tr("Макросы", "Macros")),
                (Page::Device, tr("Клавиатура", "Keyboard")),
                (Page::About, tr("О программе", "About")),
            ];
            // Without a keyboard there is only the start screen and the last page.
            let skip = if self.work.is_some() { 0 } else { 4 };
            for (page, name) in pages.into_iter().skip(skip) {
                if tab(ui, name, self.page == page, 14.5).clicked() {
                    let back = self.work.is_none() && self.page == page;
                    self.page = if back { Page::Light } else { page };
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.status(ui));
        });
    }

    fn status(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = 10.0;
        let name = self.work.as_ref().map_or("", |w| w.board.name);
        let text = match self.link {
            Link::Cable => name,
            Link::Dongle => tr("Через донгл", "Over the dongle"),
            Link::Nothing => tr("Не подключена", "Not connected"),
        };
        ui.label(RichText::new(text).color(MUTED));
        // A small lamp: lit on the cable, an outline over the dongle, dark without a keyboard.
        let (rect, _) = ui.allocate_exact_size(square(8.0), egui::Sense::hover());
        match self.link {
            Link::Cable => ui.painter().rect_filled(rect, 2, TEXT),
            Link::Dongle => ui.painter().rect_stroke(rect, 2, Stroke::new(1.5, TEXT), StrokeKind::Inside),
            Link::Nothing => ui.painter().rect_filled(rect, 2, LINE),
        };
        if self.demo.is_some() && self.shot.is_none() {
            ui.add_space(10.0);
            if link(ui, tr("Выйти из примера", "Leave the example")).clicked() {
                self.switch(ui.ctx(), None);
            }
        }
    }

    /// Starts over with the real keyboard or with an example.
    fn switch(&mut self, ctx: &egui::Context, demo: Option<Model>) {
        let store = if demo.is_some() { demo_store() } else { Store::open() };
        *self = App::new(ctx, store, demo, None);
    }

    fn welcome(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() / 2.0 - 220.0).max(20.0));
            sign(ui, 116.0);
            ui.add_space(22.0);
            if let Some(t) = self.trouble.clone() {
                self.explain(ui, &t);
                return;
            }
            headline(ui, tr("Подключите клавиатуру кабелем", "Connect the keyboard by cable"));
            let text = match self.link {
                Link::Dongle => tr(
                    "Донгл виден, но он передаёт только нажатия. Один раз подключите кабель и переведите переключатель в режим кабеля. Fidoo прочитает раскладку, и дальше её можно будет править и без него.",
                    "The dongle is here, but it carries key presses only. Plug the cable in once and set the switch to cable mode. Fidoo reads the keymap, and then you can edit it without the cable too.",
                ),
                _ => tr(
                    "Переключатель на клавиатуре поставьте в режим кабеля. Fidoo сама найдёт её и прочитает раскладку. При подключении в клавиатуру ничего не записывается.",
                    "Set the switch on the keyboard to cable mode. Fidoo finds it and reads the keymap. Nothing is written to the keyboard when it connects.",
                ),
            };
            paragraph(ui, text);
            ui.add_space(30.0);
            muted(ui, tr("Или посмотрите на примере", "Or look at an example"));
            let boards = Board::all().map(Board::new);
            ui.allocate_ui_with_layout(vec2(396.0, 40.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                for b in boards {
                    if quiet(ui, b.name).clicked() {
                        self.switch(ui.ctx(), Some(b.model));
                    }
                }
            });
        });
    }

    fn explain(&mut self, ui: &mut Ui, t: &Trouble) {
        match t {
            Trouble::TooOld(v) => {
                headline(ui, tr("Прошивка слишком старая", "The firmware is too old"));
                let text = tr("Fidoo понимает протокол VIA с версии 11. Здесь версия", "Fidoo needs VIA protocol 11 or newer. This one has");
                paragraph(ui, &format!("{text} {v}."));
            }
            Trouble::NoAccess(e) if cfg!(target_os = "linux") => {
                headline(ui, tr("Система не пускает к клавиатуре", "The system blocks access to the keyboard"));
                paragraph(ui, tr(
                    "Один раз выполните эту команду в терминале и подключите клавиатуру заново.",
                    "Run this command in a terminal once, then plug the keyboard in again.",
                ));
                ui.add(Label::new(RichText::new(UDEV_COMMAND).monospace()).wrap().selectable(true));
                ui.add_space(8.0);
                if primary(ui, tr("Скопировать команду", "Copy the command")).clicked() {
                    ui.ctx().copy_text(UDEV_COMMAND.into());
                }
                muted(ui, e);
            }
            _ => {
                headline(ui, tr("Клавиатура занята", "The keyboard is busy"));
                paragraph(ui, tr(
                    "Закройте VIA и вкладки с ней, затем подключите кабель заново.",
                    "Close VIA and its browser tabs, then plug the cable in again.",
                ));
            }
        }
    }

    fn edits_bar(&mut self, ui: &mut Ui, work: &mut Work) {
        let waiting = work.draft.waiting();
        let light = work.draft.light_edits();
        let wired = self.link == Link::Cable;
        ui.horizontal_centered(|ui| {
            let text = if waiting == 0 {
                tr("Подсветка, выбранная без кабеля, ещё не в клавиатуре", "Lighting picked without the cable is not in the keyboard yet").into()
            } else if is_russian() {
                let word = plural(waiting, "изменение", "изменения", "изменений");
                format!("{waiting} {word} в черновике, клавиатура пока прежняя")
            } else {
                format!("{waiting} unwritten {}, the keyboard is unchanged", if waiting == 1 { "edit" } else { "edits" })
            };
            ui.label(RichText::new(text).font(strong(14.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.writing {
                    ui.spinner();
                    ui.label(tr("Пишу и проверяю…", "Writing and checking…"));
                    return;
                }
                if !wired {
                    ui.label(RichText::new(tr("Подключите кабель, чтобы записать", "Plug in the cable to write")).color(MUTED));
                } else if primary(ui, tr("Записать в клавиатуру", "Write to the keyboard")).clicked() {
                    if let Some(l) = light.0 {
                        self.send_light(work, channel::BACKLIGHT, l);
                    }
                    if let Some(l) = light.1 {
                        self.send_light(work, channel::LAMP, l);
                    }
                    self.asking = waiting > 0;
                }
                if quiet(ui, tr("Сбросить", "Discard")).clicked() {
                    work.draft.discard();
                    if let Some(l) = work.draft.base().light {
                        work.draft.set_light(l);
                    }
                    if let Some(l) = work.draft.base().lamp {
                        work.draft.set_lamp(l);
                    }
                }
            });
        });
    }

    /// Shows what is about to change and asks once more.
    fn ask(&mut self, ctx: &egui::Context, work: &Work) {
        let keys = work.draft.key_edits();
        let names = work.names();
        let layers = work.draft.base().layers.len();
        let dialog = Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(10).inner_margin(24);
        let answer = egui::Modal::new(egui::Id::unique("write")).frame(dialog).show(ctx, |ui| {
            ui.set_width(520.0);
            title(ui, tr("Записать в клавиатуру?", "Write to the keyboard?"));
            muted(ui, tr(
                "Изменится только то, что в списке. Нынешняя раскладка сначала сохранится в копию.",
                "Only what is listed changes. The current keymap is saved as a copy first.",
            ));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(270.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                for (p, code) in &keys {
                    let was = work.draft.base().get(*p).unwrap_or_default();
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(54.0, 36.0), egui::Sense::hover());
                        let legend = work.key_name(p.spot);
                        Cap { legend: &legend, tone: Tone::Grey, hovered: false, down: false }.paint(ui.painter(), rect);
                        let (rect, _) = ui.allocate_exact_size(vec2(92.0, 36.0), egui::Sense::hover());
                        let layer = layer_name(p.layer as usize, layers);
                        ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, layer, normal(13.0), MUTED);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(names.describe(*code));
                            ui.label(RichText::new(names.describe(was)).color(MUTED).size(12.5).strikethrough());
                        });
                    });
                }
                if work.draft.macro_edit().is_some() {
                    ui.label(tr("Макросы тоже изменятся.", "The macros change too."));
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let yes = primary(ui, tr("Записать", "Write")).clicked();
                let no = quiet(ui, tr("Не сейчас", "Not now")).clicked();
                (yes, no)
            })
            .inner
        });
        let (yes, no) = answer.inner;
        if yes {
            self.writing = true;
            self.order(Order::Write { keys, macros: work.draft.macro_edit() });
        }
        if yes || no || answer.should_close() || self.link != Link::Cable {
            self.asking = false;
        }
    }

    fn body(&mut self, ui: &mut Ui, work: &mut Work) {
        match self.page {
            Page::Macros => self.macro_page(ui, work),
            Page::Device => self.device_page(ui, work),
            Page::About => self.about_page(ui),
            Page::Light | Page::Keys => {
                let room = ui.available_size();
                let width = keyboard::width_for_height(&work.board, room.y * 0.5).min(room.x);
                let side = (room.x - width) / 2.0;
                let tabs = self.page == Page::Keys;
                ui.horizontal_top(|ui| {
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        if tabs {
                            self.layer_tabs(ui, work);
                            self.key_editor(ui, work, width);
                        } else {
                            ui.add_space(8.0);
                            self.glowing_keyboard(ui, work, width);
                        }
                    });
                });
                ui.add_space(14.0);
                if tabs { self.keys_panel(ui, work) } else { self.light_panel(ui, work) }
            }
        }
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let Some(t) = &self.toast else { return };
        let left = t.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(left);
        let place = egui::Area::new(egui::Id::unique("toast")).anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -80.0));
        place.order(egui::Order::Foreground).show(ctx, |ui| {
            let (fill, ink) = if t.bad { (RED, INK) } else { (TEXT, INK) };
            Frame::new().fill(fill).corner_radius(6).inner_margin(vec2(16.0, 10.0)).show(ui, |ui| {
                ui.label(RichText::new(&t.text).font(strong(14.0)).color(ink));
            });
        });
    }
}

fn headline(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(strong(28.0)));
    ui.add_space(4.0);
}

fn paragraph(ui: &mut Ui, text: &str) {
    ui.scope(|ui| {
        ui.set_max_width(560.0);
        let job = egui::text::LayoutJob::simple(text.into(), normal(15.0), MUTED, 560.0);
        ui.add(Label::new(egui::text::LayoutJob { halign: egui::Align::Center, ..job }));
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl App {
    #[cfg(test)]
    pub fn work(&self) -> Option<&Work> {
        self.work.as_ref()
    }

    pub fn go(&mut self, page: Page) {
        self.page = page;
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        self.listen_to_worker();
        let ctx = ui.ctx().clone();
        let bar = |fill: Color32| Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(24, 0));
        Panel::top("top").exact_size(64.0).show_separator_line(false).frame(bar(BACK)).show(ui, |ui| self.top_bar(ui));

        let Some(mut work) = self.work.take() else {
            egui::CentralPanel::default().frame(bar(BACK)).show(ui, |ui| match self.page {
                Page::About => self.about_page(ui),
                _ => self.welcome(ui),
            });
            self.show_toast(&ctx);
            self.after_frame(&ctx);
            return;
        };
        let newest = self.settings.new_firmware && self.demo.is_none();
        work.vendor = if newest { work.board.vendor_keys[work.board.vendor_keys.len() - 1] } else { work.board.vendor_keys[0] };
        if work.draft.waiting() > 0 || work.draft.light_edits() != (None, None) {
            let panel = Panel::bottom("edits").exact_size(60.0).show_separator_line(false).frame(bar(PANEL));
            panel.show(ui, |ui| self.edits_bar(ui, &mut work));
        }
        let frame = Frame::new().fill(BACK).inner_margin(egui::Margin { left: 24, right: 24, top: 4, bottom: 18 });
        egui::CentralPanel::default().frame(frame).show(ui, |ui| self.body(ui, &mut work));
        if self.asking {
            self.ask(&ctx, &work);
        }
        let typing = ctx.memory(|m| m.focused().is_some());
        let shortcut = !typing && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
        if std::mem::take(&mut self.undo) || shortcut {
            work.draft.undo();
        }
        self.work = Some(work);
        self.show_toast(&ctx);
        self.after_frame(&ctx);
    }
}

fn start(ctx: &egui::Context, demo: Option<Model>, store: &Store) -> Worker {
    let ctx = ctx.clone();
    worker::start(demo, store.clone(), move || ctx.request_repaint())
}

/// The example never touches the files of the real keyboard.
pub fn demo_store() -> Store {
    Store::at(std::env::temp_dir().join("fidoo-example"))
}

pub const UDEV_COMMAND: &str = r#"printf 'KERNEL=="hidraw*", ATTRS{idVendor}=="36b0", TAG+="uaccess"\nKERNEL=="hidraw*", ATTRS{idVendor}=="28e9", ATTRS{idProduct}=="3008", TAG+="uaccess"\n' | sudo tee /etc/udev/rules.d/60-fidoo.rules && sudo udevadm control --reload"#;

/// Opens a folder or a web page with the system's own program.
pub fn open_outside(what: &OsStr) {
    let program = if cfg!(windows) { "explorer" } else { "xdg-open" };
    // Nothing sensible can be done when the system has no file manager.
    let _ = std::process::Command::new(program).arg(what).spawn();
}
