//! Macro editor: a list of plain steps instead of VIA's `{KC_LCTL,KC_C}` strings.

use super::keys::{MODS, catch};
use super::theme::*;
use crate::app::{App, Page, Work};
use crate::i18n::tr;
use crate::keycodes::{self as kc, Action, Group};
use crate::macros::{self, Step};
use eframe::egui::{self, RichText, Sense, Ui, vec2};

#[derive(Default)]
pub struct MacroPage {
    chosen: usize,
    list: Vec<Vec<Step>>,
    /// The bytes `list` was made from. When they change elsewhere, the list is made again.
    raw: Vec<u8>,
    /// Step that waits for a key press.
    listening: Option<usize>,
    held: u8,
}

enum Edit {
    Up(usize),
    Remove(usize),
}

impl MacroPage {
    /// The next key that is pressed goes into a macro.
    pub fn is_listening(&self) -> bool {
        self.listening.is_some()
    }

    /// False when the memory holds something this editor would lose.
    fn refresh(&mut self, raw: &[u8], count: usize) -> bool {
        if self.raw != raw || self.list.is_empty() {
            self.list = macros::decode(raw, count);
            self.raw = raw.to_vec();
            self.listening = None;
        }
        macros::encode(&self.list, raw.len()).as_deref() == Some(raw)
    }
}

/// The steps in one line.
pub fn summary(work: &Work, steps: &[Step]) -> String {
    let names = work.names();
    let parts = steps.iter().map(|s| match s {
        Step::Text(t) => t.replace('\n', " "),
        Step::Tap { mods: 0, key } | Step::Down(key) | Step::Up(key) => names.legend(*key as u16).main,
        Step::Tap { mods, key } => format!("{}+{}", kc::mods_label(*mods), names.legend(*key as u16).main),
        Step::Wait(ms) => format!("{ms} {}", tr("мс", "ms")),
    });
    parts.collect::<Vec<_>>().join(" ")
}

impl App {
    pub fn macro_page(&mut self, ui: &mut Ui, work: &mut Work) {
        let size = work.draft.macros().len();
        let count = work.draft.base().macro_count as usize;
        let editable = size > 0 && count > 0 && self.macros.refresh(work.draft.macros(), count);
        if !editable {
            title(ui, tr("Макросы недоступны", "Macros are unavailable"));
            ui.label(if size == 0 || count == 0 {
                tr("Прошивка этой клавиатуры не даёт места под макросы.", "This firmware has no macro memory.")
            } else {
                tr(
                    "В памяти лежит запись, которую Fidoo понимает не целиком. Чтобы её не испортить, правка выключена.",
                    "The memory holds a macro Fidoo does not fully understand. Editing is off so nothing gets lost.",
                )
            });
            return;
        }
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui(vec2(300.0, height), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    egui::ScrollArea::vertical().id_salt("macro-list").auto_shrink(false).show(ui, |ui| {
                        for i in 0..self.macros.list.len() {
                            self.macro_row(ui, work, i);
                        }
                    });
                });
            });
            ui.add_space(36.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                self.macro_editor(ui, work, size, height);
            });
        });
    }

    fn macro_row(&mut self, ui: &mut Ui, work: &Work, i: usize) {
        let on = self.macros.chosen == i;
        let (rect, r) = ui.allocate_exact_size(vec2(286.0, 40.0), Sense::click());
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        let legend = kc::Legend { main: format!("M{}", i + 1), ..Default::default() };
        let key = egui::Rect::from_min_size(rect.min + vec2(1.0, 1.0), vec2(50.0, 38.0));
        let text = summary(work, &self.macros.list[i]);
        let tone = match (on, text.is_empty()) {
            (true, _) => Tone::White,
            (false, true) => Tone::Dim,
            (false, false) => Tone::Grey,
        };
        let down = r.is_pointer_button_down_on();
        let mood = Mood::follow(ui.ctx(), r.id, tone, r.hovered(), down);
        Cap { legend: &legend, mood }.paint(ui.painter(), key);
        let (text, ink) = match (text.is_empty(), on || r.hovered()) {
            (true, _) => (tr("Пусто", "Empty").to_string(), MUTED.gamma_multiply(0.6)),
            (false, true) => (text, TEXT),
            (false, false) => (text, MUTED),
        };
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, format!("M{} {text}", i + 1)));
        let p = ui.painter().with_clip_rect(rect);
        p.text(rect.left_center() + vec2(64.0, 0.0), egui::Align2::LEFT_CENTER, text, normal(13.5), ink);
        if r.clicked() {
            self.macros.chosen = i;
            self.macros.listening = None;
        }
    }

    fn macro_editor(&mut self, ui: &mut Ui, work: &mut Work, size: usize, height: f32) {
        let n = self.macros.chosen.min(self.macros.list.len() - 1);
        let mut steps = self.macros.list[n].clone();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} {}", tr("Макрос", "Macro"), n + 1)).font(strong(20.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let used = macros::encoded_len(&self.macros.list);
                let text = if crate::i18n::is_russian() {
                    format!("Память макросов: {used} из {size} байт")
                } else {
                    format!("Macro memory: {used} of {size} bytes")
                };
                muted(ui, text);
            });
        });
        let code = work.codec().encode(Action::Macro(n as u8));
        let used = work.draft.base().places().filter(|p| work.draft.code(*p) == code).count();
        if used == 0 {
            ui.horizontal(|ui| {
                muted(ui, tr("Макрос пока не стоит ни на одной клавише.", "No key plays this macro yet."));
                if link(ui, tr("Назначить", "Assign it")).clicked() {
                    self.keys.offer(Group::Macros);
                    self.go(Page::Keys);
                }
            });
        }
        ui.add_space(6.0);
        if let Some(i) = self.macros.listening {
            catch_key(ui, &mut steps, i, &mut self.macros.held, &mut self.macros.listening);
        } else {
            self.macros.held = 0;
        }
        let mut edit = None;
        egui::ScrollArea::vertical().id_salt("steps").max_height(height - 170.0).show(ui, |ui| {
            for i in 0..steps.len() {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(84.0, 30.0), Sense::hover());
                    let name = kind(&steps[i]);
                    ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, name, normal(14.0), MUTED);
                    self.step_editor(ui, work, &mut steps[i], i);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if link(ui, tr("Убрать", "Remove")).clicked() {
                            edit = Some(Edit::Remove(i));
                        }
                        if i > 0 && link(ui, tr("Выше", "Up")).clicked() {
                            edit = Some(Edit::Up(i));
                        }
                    });
                });
            }
        });
        match edit {
            Some(Edit::Remove(i)) => drop(steps.remove(i)),
            Some(Edit::Up(i)) => steps.swap(i, i - 1),
            None => {}
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            muted(ui, tr("Добавить:", "Add:"));
            let mut add = |ui: &mut Ui, name: &str, step: Step| {
                if toggle(ui, name, false).clicked() {
                    steps.push(step);
                }
            };
            ui.spacing_mut().item_spacing.x = 5.0;
            add(ui, tr("Текст", "Text"), Step::Text(String::new()));
            add(ui, tr("Клавишу", "Key"), Step::Tap { mods: 0, key: 0x28 });
            add(ui, tr("Паузу", "Pause"), Step::Wait(100));
            add(ui, tr("Зажать", "Hold down"), Step::Down(0xE1));
            add(ui, tr("Отпустить", "Release"), Step::Up(0xE1));
        });
        if steps.iter().any(|s| matches!(s, Step::Text(_))) {
            muted(ui, tr(
                "Текст набирается как на английской раскладке, поэтому здесь только латиница, цифры и знаки. Язык в системе тоже должен быть английский.",
                "Text is typed as on a US layout, so only Latin letters, digits and signs work.",
            ));
        }
        if steps != self.macros.list[n] {
            let mut list = self.macros.list.clone();
            list[n] = steps;
            match macros::encode(&list, size) {
                Some(raw) => {
                    self.macros.list = list;
                    self.macros.raw = raw.clone();
                    work.draft.set_macros(raw);
                }
                None => self.say(tr("Не хватает памяти для макросов", "Not enough macro memory"), true),
            }
        }
    }

    fn step_editor(&mut self, ui: &mut Ui, work: &Work, step: &mut Step, i: usize) {
        match step {
            Step::Text(t) => {
                ui.add(egui::TextEdit::singleline(t).desired_width(380.0).margin(vec2(10.0, 6.0)));
                t.retain(macros::typeable);
            }
            Step::Tap { mods, key } => {
                ui.spacing_mut().item_spacing.x = 5.0;
                for (bit, name) in MODS {
                    if toggle(ui, name, *mods & bit != 0).clicked() {
                        *mods ^= bit;
                    }
                }
                self.key_choice(ui, work, key, i);
            }
            Step::Down(key) | Step::Up(key) => self.key_choice(ui, work, key, i),
            Step::Wait(ms) => {
                ui.add(egui::DragValue::new(ms).range(1..=60_000).speed(5.0).suffix(tr(" мс", " ms")));
            }
        }
    }

    fn key_choice(&mut self, ui: &mut Ui, work: &Work, key: &mut u8, i: usize) {
        let names = work.names();
        let text = |k: u8| names.describe(k as u16);
        egui::ComboBox::from_id_salt(("key", i)).width(210.0).selected_text(text(*key)).show_ui(ui, |ui| {
            let keys = (0x04..=0x31u8).chain(0x33..=0x65).chain(0x68..=0x73).chain(0xA5..=0xBE).chain(0xE0..=0xE7);
            for k in keys {
                ui.selectable_value(key, k, text(k));
            }
        });
        let waiting = self.macros.listening == Some(i);
        if toggle(ui, if waiting { tr("Жду нажатия…", "Press a key…") } else { tr("Задать нажатием", "Set by pressing") }, waiting).clicked() {
            self.macros.listening = (!waiting).then_some(i);
        }
    }
}

fn kind(step: &Step) -> &'static str {
    match step {
        Step::Text(_) => tr("Набрать", "Type"),
        Step::Tap { .. } => tr("Нажать", "Press"),
        Step::Down(_) => tr("Зажать", "Hold down"),
        Step::Up(_) => tr("Отпустить", "Release"),
        Step::Wait(_) => tr("Подождать", "Wait"),
    }
}

fn catch_key(ui: &Ui, steps: &mut [Step], i: usize, held: &mut u8, listening: &mut Option<usize>) {
    if let Some((with, code)) = catch(ui, held) {
        match steps.get_mut(i) {
            Some(Step::Tap { mods, key }) => (*mods, *key) = (with, code),
            Some(Step::Down(key) | Step::Up(key)) => *key = code,
            _ => {}
        }
        *listening = None;
    }
}
