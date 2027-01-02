//! Passing settings on: what goes into a file, and what is taken out of one that somebody else has made.

use super::macros::summary;
use super::motion::switch;
use super::presets::light_name;
use super::theme::*;
use crate::app::{App, Page, Work};
use crate::board::{Board, Model};
use crate::draft::{Light, Place, Spot};
use crate::i18n::tr;
use crate::keycodes::layer_name;
use crate::macros;
use crate::preset::{self, LONGEST_NAME, Parts, Preset, Refusal, Which};
use eframe::egui::{Align2, Context, Id, Label, LayerId, Order, RichText, Sense, TextEdit, Ui, vec2};
use std::path::Path;

/// The window in which the user picks the parts.
pub struct Sharing {
    pub all: Preset,
    pub parts: Parts,
    /// It comes from a file. Otherwise it is on its way into one.
    incoming: bool,
    pub leaving: bool,
}

enum Press {
    Save,
    PutOn,
    Keep,
    Close,
}

/// How many macros are shown with what they do.
const SHOWN: usize = 4;

impl App {
    pub fn share(&mut self, all: Preset, parts: Parts) {
        self.sharing = Some(Sharing { all, parts, incoming: false, leaving: false });
    }

    /// The layers as the page of the keys shows them.
    pub fn share_keys(&mut self, work: &Work) {
        let all = self.now(work, tr("Мои клавиши", "My keys").into());
        let layers = all.parts().layers;
        self.share(all, Parts { layers, ..Default::default() });
    }

    /// The lights on the screen, also those that this keyboard cannot play.
    pub fn share_light(&mut self, work: &Work) {
        let (keys, lamp) = (self.light.keys(work), self.light.lamp(work));
        let mut all = self.with_light(work, String::new(), Some(keys), lamp);
        all.name = light_name(work, &all).into();
        self.share(all, Parts { light: true, ..Default::default() });
    }

    /// Opens a file of somebody else and asks what to take. Nothing changes before the answer.
    pub fn open_file(&mut self, work: &Work, path: &Path) {
        let light = work.draft.light().unwrap_or(Light { brightness: 200, speed: 128, ..Default::default() });
        let why = match preset::open(path, &work.board, self.settings.new_firmware, light) {
            Ok(all) => {
                let parts = all.parts();
                self.sharing = Some(Sharing { all, parts, incoming: true, leaving: false });
                return;
            }
            Err(Refusal::Strange) => tr("Файл не похож на настройки Fidoo", "This is not a file with Fidoo settings").to_owned(),
            Err(Refusal::Newer) => {
                tr("Файл от более новой версии Fidoo App, обновите программу", "The file is from a newer Fidoo App, please update").to_owned()
            }
            Err(Refusal::Other(None)) => tr("Этот рисунок для другой клавиатуры", "This drawing is for another keyboard").to_owned(),
            Err(Refusal::Other(Some(model))) => {
                let (theirs, mine) = (Board::new(model).name, work.board.name);
                format!("{} {theirs}, {} {mine}", tr("Файл от", "The file is for the"), tr("а у вас", "and you have the"))
            }
        };
        self.say(&why, true);
    }

    /// A file can be dropped on every page.
    pub fn take_dropped(&mut self, ctx: &Context, work: &Work) {
        let (over, path) = ctx.input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.first().map(|f| f.path().to_owned())));
        if let Some(path) = path {
            self.open_file(work, &path);
        } else if over {
            let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("drop")));
            let whole = ctx.content_rect();
            p.rect_filled(whole, 0, BACK.gamma_multiply(0.86));
            let text = tr("Отпустите файл, чтобы открыть его", "Let go of the file to open it");
            p.text(whole.center(), Align2::CENTER_CENTER, text, strong(20.0), TEXT);
        }
    }

    /// Writes what has been picked.
    pub fn save_shared(&mut self, path: &Path) {
        let Some(s) = &mut self.sharing else { return };
        match preset::save(path, &s.all.only(&s.parts)) {
            Ok(()) => {
                s.leaving = true;
                self.say(tr("Файл сохранён, его можно отправить", "The file is saved and can be sent"), false);
            }
            Err(e) => self.say(&e.to_string(), true),
        }
    }

    pub fn share_dialog(&mut self, ctx: &Context, work: &mut Work) {
        let id = Id::unique("share");
        let on = self.sharing.as_ref().is_some_and(|s| !s.leaving);
        let shown = switch(ctx, id.with("shown"), on, if on { 0.2 } else { 0.12 });
        if shown == 0.0 && !on {
            self.sharing = None;
            return;
        }
        let Some(mut s) = self.sharing.take() else { return };
        // Another keyboard has come in the meantime.
        s.leaving |= s.all.all.keyboard != work.board.id;
        let busy = self.is_writing();
        let answer = dialog(ctx, id, shown, 540.0, |ui| s.contents(ui, work, busy));
        let press = if answer.should_close() { Some(Press::Close) } else { answer.inner };
        let press = press.filter(|_| !s.leaving);
        match press {
            Some(Press::PutOn | Press::Keep) => {
                s.leaving = true;
                work.presets.list.push(s.all.only(&s.parts));
                self.keep_presets(work);
                self.go(Page::Presets);
                if matches!(press, Some(Press::PutOn)) {
                    self.put_on(work, Which::Mine(work.presets.list.len() - 1));
                } else {
                    self.say(tr("Сохранено в пресеты", "Saved to the presets"), false);
                }
            }
            Some(Press::Close) => s.leaving = true,
            _ => {}
        }
        if matches!(press, Some(Press::Save)) {
            if s.all.name.trim().is_empty() {
                s.all.name = tr("Мои настройки", "My settings").into();
            }
            let name: String = s.all.name.trim().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
            let file = rfd::FileDialog::new().add_filter("Fidoo", &["json"]).set_file_name(format!("{name}.json"));
            self.sharing = Some(s);
            if let Some(path) = file.save_file() {
                self.save_shared(&path);
            }
            return;
        }
        self.sharing = Some(s);
    }

    /// Something to share, for pictures of the app.
    pub fn example_sharing(&mut self, work: &mut Work, incoming: bool) {
        let at = |layer, c| Place { layer, spot: Spot::Cell(c) };
        let changes = [(at(0, 3 * 16), 0x2129), (at(2, 39), 0x7701), (at(2, 38), 0x7700)];
        let mine = work.draft.whole();
        work.draft.set(&changes);
        let all = self.now(work, tr("Ночная работа", "Night work").into());
        if incoming {
            changes.iter().for_each(|(p, _)| work.draft.set(&[(*p, mine.get(*p).unwrap_or_default())]));
        }
        let parts = Parts { macros: incoming, ..all.parts() };
        self.sharing = Some(Sharing { all, parts, incoming, leaving: false });
    }
}

impl Sharing {
    fn contents(&mut self, ui: &mut Ui, work: &Work, busy: bool) -> Option<Press> {
        let has = self.all.parts();
        if self.incoming {
            title(ui, tr("Настройки из файла", "Settings from a file"));
            muted(ui, tr("Возьмите, что нужно. Остальное у вас не изменится.", "Take what you need. The rest of yours stays as it is."));
        } else {
            title(ui, tr("Поделиться настройками", "Share settings"));
            muted(ui, tr(
                "Отметьте, что положить в файл. Открывают его на странице «Пресеты» или бросают на окно программы.",
                "Pick what goes into the file. It is opened on the Presets page or dropped on the window of the app.",
            ));
        }
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.y = 12.0;
        row(ui, tr("Название", "Name"), |ui| {
            if self.incoming {
                ui.add_space(5.0);
                ui.add(Label::new(RichText::new(&self.all.name).font(strong(15.0))).truncate());
            } else {
                let field = TextEdit::singleline(&mut self.all.name).char_limit(LONGEST_NAME);
                ui.add(field.desired_width(280.0).margin(vec2(10.0, 6.0)));
            }
        });
        if has.light {
            row(ui, tr("Подсветка", "Lighting"), |ui| {
                self.parts.light ^= toggle(ui, &lights(work, &self.all), self.parts.light).clicked();
                if let Some(text) = self.all.text.as_ref().filter(|_| self.parts.light) {
                    muted(ui, format!("{} {text}", tr("Вместе со строкой:", "Together with the text:")));
                }
            });
        }
        let count = has.layers.len();
        if has.layers.contains(&true) {
            self.parts.layers.resize(count, false);
            row(ui, tr("Слои", "Layers"), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for l in (0..count).filter(|l| has.layers[*l]) {
                        self.parts.layers[l] ^= toggle(ui, &layer_name(l, count), self.parts.layers[l]).clicked();
                    }
                });
                if self.incoming && self.parts.layers.contains(&true) {
                    let new = work.coming(&self.all.only(&self.parts));
                    muted(ui, match work.draft.changes(&new).count() {
                        0 => tr("Эти клавиши у вас уже такие.", "These keys are like that already.").to_owned(),
                        n => format!("{} {n}", tr("Сменится клавиш:", "Keys that change:")),
                    });
                    if new.erasing > 0 {
                        muted(ui, tr("Клавиши, которые стирают память, не берутся.", "Keys that erase the memory are left out."));
                    }
                }
            });
        }
        let numbers = self.all.macros_on(&self.parts.layers);
        if !numbers.is_empty() {
            row(ui, tr("Макросы", "Macros"), |ui| self.macros(ui, work, &numbers));
        }
        if has.times {
            row(ui, tr("Сон", "Sleep"), |ui| {
                self.parts.times ^= toggle(ui, tr("Время сна", "Sleep times"), self.parts.times).clicked();
            });
        }
        ui.add_space(2.0);
        if self.incoming {
            muted(ui, tr(
                "Прежнее останется карточкой «Как было» на странице «Пресеты».",
                "What you have now stays as the card “As it was” on the Presets page.",
            ));
        }
        ui.horizontal(|ui| {
            let some = !self.parts.is_nothing();
            let mut press = None;
            let mut offer = |ui: &mut Ui, on: bool, white: bool, text: &str, new: Press| {
                let button = |ui: &mut Ui| if white { primary(ui, text) } else { quiet(ui, text) };
                if ui.add_enabled_ui(on, button).inner.clicked() {
                    press = Some(new);
                }
            };
            if self.incoming {
                offer(ui, some && !busy, true, tr("Включить", "Put on"), Press::PutOn);
                offer(ui, some, false, tr("Только сохранить в пресеты", "Only save to the presets"), Press::Keep);
            } else {
                offer(ui, some, true, tr("Сохранить файл", "Save the file"), Press::Save);
            }
            offer(ui, true, false, tr("Отмена", "Cancel"), Press::Close);
            press
        })
        .inner
    }

    /// The macros on the chosen layers with what they do, because there may be something private in them.
    fn macros(&mut self, ui: &mut Ui, work: &Work, numbers: &[u8]) {
        let text = format!("{} {}", tr("Макросы:", "Macros:"), numbers.len());
        self.parts.macros ^= toggle(ui, &text, self.parts.macros).clicked();
        let list = macros::decode(&self.all.all.macros, self.all.all.macro_count as usize);
        for n in numbers.iter().take(SHOWN) {
            let line = format!("M{}: {}", n + 1, summary(work, &list[*n as usize]));
            let ink = if self.parts.macros { TEXT } else { MUTED };
            ui.add(Label::new(RichText::new(line).size(13.0).color(ink)).truncate());
        }
        if numbers.len() > SHOWN {
            muted(ui, format!("{} {}", tr("и ещё", "and more:"), numbers.len() - SHOWN));
        }
        let homeless = if self.incoming { work.coming(&self.all.only(&self.parts)).homeless } else { 0 };
        muted(ui, match (self.incoming, self.parts.macros) {
            (true, true) if homeless > 0 => tr(
                "Не для всех есть свободное место. Клавиши остальных останутся прежними.",
                "There is no room for all of them. The keys of the others stay as they are.",
            ),
            (true, true) => tr("Лягут на свободные места, ваши макросы останутся.", "They go to free places, and your own macros stay."),
            (false, true) => tr(
                "Этот текст увидит каждый, у кого будет файл. Нет ли в нём пароля?",
                "Everyone who has the file can read this text. Is there a password in it?",
            ),
            (true, false) => tr("Не возьмутся. Эти клавиши у вас останутся прежними.", "They are left out, and your keys there stay as they are."),
            (false, false) => tr(
                "Не попадут в файл. У получателя эти клавиши останутся прежними.",
                "They do not go into the file, and the other keyboard keeps its own keys there.",
            ),
        });
    }
}

/// The name of a part with everything about it on the right.
fn row(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (rect, _) = ui.allocate_exact_size(vec2(104.0, 30.0), Sense::hover());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, name, normal(14.0), MUTED);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
            add(ui);
        });
    });
}

/// The lights of a preset by name.
fn lights(work: &Work, p: &Preset) -> String {
    let keys = light_name(work, p);
    let lamp = match work.board.model {
        _ if p.all.lamp.is_none() => "",
        Model::Qk61V1 => tr("нижний свет", "underglow"),
        _ => tr("индикатор", "indicator"),
    };
    [keys, lamp].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
}
