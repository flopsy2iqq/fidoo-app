//! Presets as small keyboards side by side. A click puts one on: lights at once, keys and macros as one write.

use super::keyboard;
use super::light::{DARK, FULL, OWN, STILL, beside, factory_lights, lamp_kind, seen, wardrobe};
use super::motion::switch;
use super::theme::*;
use crate::app::{App, Work, on};
use crate::board::Model;
use crate::draft::{Light, Snapshot, Spot};
use crate::drawing::{Drawing, Start};
use crate::effects;
use crate::engine::{Facts, LAMPS, MODES, Picture, Rgb};
use crate::i18n::tr;
use crate::keycodes::layer_name;
use crate::preset::{LONGEST_NAME, Parts, Preset, Which};
use crate::stage::{Act, LampAct, Source};
use crate::store;
use crate::worker::Order;
use eframe::egui::{
    self, Align, Color32, CursorIcon, Id, Layout, Rect, Response, Role, Sense, Stroke, StrokeKind, TextEdit, Ui,
    UiBuilder, WidgetInfo, pos2, vec2,
};
use std::collections::HashMap;

/// The light on the card of a preset.
struct Small {
    /// What it was made for. A card that gets another light starts over.
    of: (Option<Light>, Option<Light>, Option<Picture>),
    keys: Option<Act>,
    lamp: Option<LampAct>,
}

/// The name of a preset while the user types it.
struct Naming {
    n: usize,
    text: String,
    /// The field has just come up: it still has to get the cursor.
    fresh: bool,
}

#[derive(Default)]
pub struct PresetPage {
    small: HashMap<Which, Small>,
    naming: Option<Naming>,
    /// A name that has just been typed, for the preset with this number.
    renamed: Option<(usize, String)>,
    /// The one that goes away with the next click.
    sure: Option<Which>,
    clock: f64,
    /// Seconds since the last picture.
    passed: f32,
}

/// What the user wants from the page.
enum Wish {
    PutOn(Which),
    /// A new preset from what the keyboard is like now.
    Save,
    /// The present state replaces what is in the preset.
    Update(usize),
    /// What there was before becomes a preset of its own.
    Keep,
    Rename(usize),
    Share(Option<usize>),
    Import,
    Delete(Which),
}

/// How a card stands to the keyboard.
#[derive(Clone, Copy, PartialEq)]
struct State {
    /// The keyboard is just like this.
    on: bool,
    /// It was put on last, but something has been changed since.
    changed: bool,
    /// Its keys are being written right now.
    busy: bool,
}

const GAP: f32 = 22.0;
/// Room for the name and the line below it.
const WORDS: f32 = 54.0;

fn picture(d: Option<&Drawing>) -> Option<Picture> {
    d.map(|d| d.picture)
}

/// The drawing that this light shows, if it shows one.
fn drawing(work: &Work, light: Option<Light>) -> Option<&Drawing> {
    match Source::of(light?.effect) {
        Source::Drawing(n) => work.drawing(n),
        _ => None,
    }
}

/// The same light, although the firmware may have rounded the brightness. Drawings may lie in different places.
fn alike(a: Option<Light>, b: Option<Light>) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return true };
    let effect = |l: Light| match Source::of(l.effect) {
        Source::Drawing(_) => Source::Drawing(0),
        other => other,
    };
    a.brightness.abs_diff(b.brightness) < 2
        && effect(a) == effect(b)
        && (a.speed, a.hue, a.sat) == (b.speed, b.hue, b.sat)
}

impl App {
    /// All that the keyboard does and shows now, unwritten edits included.
    pub fn now(&self, work: &Work, name: String) -> Preset {
        self.with_light(work, name, work.draft.light(), work.draft.lamp())
    }

    /// The same with other lights, such as those that only the screen shows.
    pub fn with_light(&self, work: &Work, name: String, light: Option<Light>, lamp: Option<Light>) -> Preset {
        let all = Snapshot { date: store::now(), pictures: vec![], light, lamp, ..work.draft.whole() };
        let is = |light: Option<Light>, lamp, id: &str| light.is_some_and(|l| wardrobe(Source::of(l.effect), lamp) == id);
        let writes = is(all.light, false, "ticker") || is(all.lamp, true, "lamp-morse");
        Preset {
            name,
            new_firmware: self.settings.new_firmware,
            drawing: drawing(work, all.light).cloned(),
            text: writes.then(|| self.text().into()),
            own: is(all.lamp, true, "lamp-own").then(|| self.settings.own.unwrap_or(OWN)),
            all,
            shared: false,
            no_times: false,
        }
    }

    /// Whether the keyboard is just like this preset.
    fn is_on(&self, work: &Work, p: &Preset) -> bool {
        // What the firmware cannot play is on when it plays on the screen.
        let plays = |l: Light| work.plays(Source::of(l.effect));
        let keys = if p.all.light.is_none_or(plays) { work.draft.light() } else { Some(self.light.keys(work)) };
        let plays = |l: Light| work.plays_lamp(Source::of(l.effect));
        let lamp = if p.all.lamp.is_none_or(plays) { work.draft.lamp() } else { self.light.lamp(work) };
        let times = match (p.all.fidoo, work.draft.base().fidoo) {
            (Some(a), Some(b)) => {
                let same_mode = a.mac.is_none() || b.mac.is_none() || a.mac == b.mac;
                p.times().is_none_or(|t| t == (b.dark, b.sleep)) && same_mode
            }
            _ => true,
        };
        alike(p.all.light, keys)
            && alike(p.all.lamp, lamp)
            && (p.all.light.is_none() || picture(p.drawing.as_ref()) == picture(drawing(work, keys)))
            && p.text.as_deref().is_none_or(|t| t == self.text())
            && p.own.is_none_or(|o| o == self.settings.own.unwrap_or(OWN))
            && times
            && work.shows(p)
    }

    /// Puts a preset on. What was there before stays at hand if no preset has it.
    pub fn put_on(&mut self, work: &mut Work, which: Which) {
        let Some(p) = work.presets.get(which).filter(|_| !self.is_writing()).cloned() else { return };
        if !work.presets.list.iter().any(|q| !q.shared && self.is_on(work, q)) {
            work.presets.before = Some(self.now(work, tr("Как было", "As it was").into()));
        }
        work.presets.last = match which {
            Which::Mine(n) => Some(n),
            Which::Before => None,
        };
        self.keep_presets(work);
        let (lit, edited) = (self.wear(work, &p), work.draft.waiting() > 0);
        let (new, is_new) = (work.coming(&p), !work.shows(&p));
        if is_new {
            work.draft.bring(new);
        }
        // A part leaves the edits that the user has not written yet, so it does not write them either.
        if !p.shared || !edited {
            self.write_preset(work, p.name);
        } else if is_new {
            self.say(tr("Клавиши ждут в черновике вместе с вашими правками", "The keys wait in the draft together with your own edits"), false);
        } else {
            self.say(&on(&p.name), false);
        }
        if !lit {
            self.say(
                tr(
                    "Все восемь мест для рисунков заняты. Освободите одно, чтобы включить рисунок из пресета",
                    "All eight places for drawings are taken. Free one to get the drawing of this preset",
                ),
                true,
            );
        }
    }

    /// Takes from a preset all that is not in the keymap: lights, texts, times and the mode for Windows or the Mac.
    /// Returns false if there is no place for its drawing.
    pub fn wear(&mut self, work: &mut Work, p: &Preset) -> bool {
        let mut lit = true;
        self.light.easel = None;
        if let Some(text) = &p.text {
            self.settings.text = Some(text.clone());
            self.send_text(work);
        }
        if let Some(own) = p.own {
            self.settings.own = Some(own);
            self.send_extra(work, Order::Own(own));
        }
        if let Some(mut light) = p.all.light.filter(|_| work.draft.light().is_some()) {
            if let (Source::Drawing(was), Some(d)) = (Source::of(light.effect), &p.drawing) {
                match work.make_room(d, was) {
                    Some(n) => {
                        light.effect = Source::Drawing(n).number();
                        self.light.forget(Source::Drawing(n));
                        self.send_picture(work, n);
                    }
                    None => lit = false,
                }
            }
            if lit {
                self.light_keys(work, light);
            }
        }
        if let Some(lamp) = p.all.lamp.filter(|_| work.draft.lamp().is_some()) {
            self.light_lamp(work, lamp);
        }
        if let (Some(new), Some(mut now)) = (p.all.fidoo, work.draft.base().fidoo) {
            if let Some(times) = p.times().filter(|t| *t != (now.dark, now.sleep)) {
                (now.dark, now.sleep) = times;
                self.send_extra(work, Order::Sleep { dark: now.dark, sleep: now.sleep });
            }
            if let (Some(mac), true) = (new.mac, now.mac.is_some_and(|m| Some(m) != new.mac)) {
                now.mac = new.mac;
                self.send_extra(work, Order::Layer { mac });
            }
            work.draft.refresh(now);
        }
        self.keep_soon();
        lit
    }

    pub fn keep_presets(&mut self, work: &Work) {
        if let Err(e) = self.store.save_presets(work.board.id, &work.presets) {
            self.say(&format!("{} {e}", tr("Пресеты не сохранились:", "The presets were not saved:")), true);
        }
    }

    pub fn preset_page(&mut self, ui: &mut Ui, work: &mut Work) {
        let time = ui.input(|i| i.time);
        let page = &mut self.presets;
        page.passed = (time - std::mem::replace(&mut page.clock, time)).clamp(0.0, 0.25) as f32;
        let on: Vec<bool> = work.presets.list.iter().map(|p| self.is_on(work, p)).collect();
        let before = work.presets.before.as_ref().filter(|p| !self.is_on(work, p));
        let mut wish = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(8.0);
            ui.horizontal_top(|ui| {
                let width = ui.available_width() - 290.0;
                ui.vertical(|ui| {
                    ui.set_width(width);
                    muted(ui, tr(
                        "Пресет хранит всё сразу: подсветку, клавиши, макросы и время сна. Щелчок включает его целиком. То же делают Ctrl и цифра на любой странице. Файл от друга можно просто бросить на окно.",
                        "A preset keeps everything at once: lighting, keys, macros and sleep times. A click puts it on, and so do Ctrl and its digit on every page. A file from a friend can simply be dropped on the window.",
                    ));
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if link(ui, tr("Открыть из файла", "Open from a file")).clicked() {
                        wish = Some(Wish::Import);
                    }
                    ui.add_space(12.0);
                    let hint = tr("То, что сейчас в клавиатуре и на экране, в файл для других", "What the keyboard and the screen have now, in a file for others");
                    if link(ui, tr("Поделиться", "Share")).on_hover_text(hint).clicked() {
                        wish = Some(Wish::Share(None));
                    }
                });
            });
            ui.add_space(16.0);
            let room = ui.available_width() - 4.0;
            let columns = ((room + GAP) / 340.0).floor().max(1.0);
            let width = ((room - (columns - 1.0) * GAP) / columns).floor();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(GAP, 18.0);
                for (n, p) in work.presets.list.iter().enumerate() {
                    let last = work.presets.last == Some(n);
                    let busy = last && self.putting().is_some();
                    let state = State { on: on[n], changed: last && !on[n] && !busy, busy };
                    wish = self.card(ui, work, Which::Mine(n), p, state, width).or(wish.take());
                }
                if let Some(p) = before {
                    let state = State { on: false, changed: false, busy: false };
                    wish = self.card(ui, work, Which::Before, p, state, width).or(wish.take());
                }
                if blank_card(ui, work, width).clicked() {
                    wish = Some(Wish::Save);
                }
            });
            ui.add_space(20.0);
        });
        if let Some((n, name)) = self.presets.renamed.take() {
            work.presets.list[n].name = name;
            self.keep_presets(work);
        }
        if let Some(wish) = wish {
            self.grant(work, wish);
        }
    }

    fn grant(&mut self, work: &mut Work, wish: Wish) {
        let word = tr("Пресет", "Preset");
        if !matches!(wish, Wish::Delete(_)) {
            self.presets.sure = None;
        }
        match wish {
            Wish::PutOn(which) => {
                self.put_on(work, which);
                return;
            }
            Wish::Save | Wish::Keep => {
                let name = work.presets.free_name(word);
                let p = match (&wish, work.presets.before.take()) {
                    (Wish::Keep, Some(p)) => Preset { name: name.clone(), ..p },
                    (_, before) => {
                        work.presets.before = before;
                        work.presets.last = Some(work.presets.list.len());
                        self.now(work, name.clone())
                    }
                };
                self.presets.naming = Some(Naming { n: work.presets.list.len(), text: name, fresh: true });
                work.presets.list.push(p);
            }
            Wish::Update(n) => {
                let old = &work.presets.list[n];
                let now = self.now(work, old.name.clone());
                // A part takes in the same parts again.
                work.presets.list[n] = if old.shared { now.only(&Parts { macros: true, ..old.parts() }) } else { now };
                self.say(tr("Пресет сохранён", "The preset is saved"), false);
            }
            Wish::Rename(n) => {
                self.presets.naming = Some(Naming { n, text: work.presets.list[n].name.clone(), fresh: true });
                return;
            }
            Wish::Share(n) => {
                let now = || self.now(work, tr("Мои настройки", "My settings").into());
                let p = n.map_or_else(now, |n| work.presets.list[n].clone());
                let parts = Parts { macros: false, ..p.parts() };
                self.share(p, parts);
                return;
            }
            Wish::Import => {
                if let Some(path) = rfd::FileDialog::new().add_filter("Fidoo", &["json"]).pick_file() {
                    self.open_file(work, &path);
                }
                return;
            }
            Wish::Delete(which) if self.presets.sure != Some(which) => {
                self.presets.sure = Some(which);
                return;
            }
            Wish::Delete(which) => {
                self.presets.sure = None;
                match which {
                    Which::Mine(n) => work.presets.remove(n),
                    Which::Before => work.presets.before = None,
                }
            }
        }
        self.keep_presets(work);
    }

    /// One preset: a keyboard that plays its light while somebody looks, the name and what can be done with it.
    fn card(&mut self, ui: &mut Ui, work: &Work, which: Which, p: &Preset, state: State, width: f32) -> Option<Wish> {
        let high = keyboard::sketch_height(&work.board, width);
        let (whole, _) = ui.allocate_exact_size(vec2(width, high + WORDS), Sense::hover());
        // Only the picture and the name put the preset on. A click between the words below must not write keys.
        let button = Rect::from_min_size(whole.min, vec2(width, high + 32.0));
        let id = Id::unique(("preset", which));
        let r = ui.interact(button, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, state.on, &p.name));
        if !ui.is_rect_visible(whole) {
            return None;
        }
        let mut wish = (r.clicked() && !state.on).then_some(Wish::PutOn(which));
        let area = Rect::from_min_size(whole.min, vec2(width, high));
        self.play_card(ui, work, which, p, area, state.on || state.changed || r.hovered() || r.has_focus());
        let lit = switch(ui.ctx(), id.with("on"), state.on || state.busy, 0.2);
        let hot = switch(ui.ctx(), id.with("hot"), r.hovered() || r.has_focus(), 0.12);
        let edge = LINE.lerp_to_gamma(MUTED, hot).lerp_to_gamma(TEXT, lit);
        ui.painter().rect_stroke(area, 8, Stroke::new(1.0 + 0.6 * lit, edge), StrokeKind::Inside);

        let top = area.bottom() + 8.0;
        let naming = self.presets.naming.as_ref().is_some_and(|x| which == Which::Mine(x.n));
        if naming {
            self.name_field(ui, work, Rect::from_min_size(pos2(whole.left(), top - 3.0), vec2(width, 26.0)));
        } else {
            let ink = MUTED.lerp_to_gamma(TEXT, lit.max(hot).max(0.75));
            let g = fitted(ui.painter(), &p.name, strong(15.0), ink, width - 50.0);
            let end = whole.left() + g.size().x;
            ui.painter().galley(pos2(whole.left(), top), g, ink);
            if state.changed {
                ui.painter().rect_filled(Rect::from_center_size(pos2(end + 9.0, top + 6.0), square(5.0)), 1, TEXT);
            }
            if let Which::Mine(n @ 0..9) = which {
                let cap = Rect::from_min_size(pos2(whole.right() - 20.0, top), square(18.0));
                ui.painter().rect_stroke(cap, 3, Stroke::new(1.0, LINE), StrokeKind::Inside);
                let digit = (n + 1).to_string();
                ui.painter().text(cap.center(), egui::Align2::CENTER_CENTER, digit, normal(11.5), MUTED);
            }
        }

        let line = Rect::from_min_size(pos2(whole.left(), top + 24.0), vec2(width, 20.0));
        let below = UiBuilder::new().max_rect(line).layout(Layout::left_to_right(Align::Center)).id_salt((id, "words"));
        let mut ui = ui.new_child(below);
        let ui = &mut ui;
        ui.spacing_mut().item_spacing.x = 14.0;
        ui.style_mut().text_styles.insert(egui::TextStyle::Body, normal(13.0));
        let near = ui.rect_contains_pointer(whole);
        if !near && self.presets.sure == Some(which) {
            self.presets.sure = None;
        }
        if state.busy {
            muted(ui, tr("Записываю клавиши…", "Writing the keys…"));
            return wish;
        }
        if !(near || state.on || state.changed || naming || r.has_focus()) {
            muted(ui, what(work, p));
            return wish;
        }
        let mut offer = |ui: &mut Ui, text: &str, hint: &str, new: Wish| {
            let r = link(ui, text);
            if r.clicked() {
                wish = Some(new);
            }
            if !hint.is_empty() {
                r.on_hover_text(hint);
            }
        };
        match which {
            Which::Mine(n) => {
                if state.changed {
                    let hint = tr("Нынешние настройки заменят то, что в пресете", "The present settings replace those in the preset");
                    offer(ui, tr("Обновить", "Update"), hint, Wish::Update(n));
                }
                offer(ui, tr("Переименовать", "Rename"), "", Wish::Rename(n));
                offer(ui, tr("В файл", "To a file"), tr("Чтобы перенести или отдать другу", "To move it or give it to a friend"), Wish::Share(Some(n)));
            }
            Which::Before => offer(ui, tr("Сохранить как пресет", "Save as a preset"), "", Wish::Keep),
        }
        let sure = self.presets.sure == Some(which);
        let ask = if sure { tr("Точно удалить", "Really delete") } else { tr("Удалить", "Delete") };
        offer(ui, ask, "", Wish::Delete(which));
        wish
    }

    fn name_field(&mut self, ui: &mut Ui, work: &Work, place: Rect) {
        let Some(naming) = &mut self.presets.naming else { return };
        let mut inside = ui.new_child(UiBuilder::new().max_rect(place).id_salt("preset-name"));
        let id = Id::unique("preset-name");
        let field = TextEdit::singleline(&mut naming.text).id(id).font(strong(15.0)).char_limit(LONGEST_NAME);
        let mut out = field.desired_width(place.width() - 60.0).margin(vec2(5.0, 3.0)).show(&mut inside);
        if std::mem::take(&mut naming.fresh) {
            out.response.request_focus();
            // All of it is chosen, so the first letter replaces the name that was only suggested.
            let end = naming.text.chars().count();
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(end));
            out.state.cursor.set_char_range(Some(all));
            out.state.store(ui.ctx(), id);
        } else if out.response.lost_focus() {
            let (n, name) = (naming.n, naming.text.trim().to_owned());
            let keep = !name.is_empty() && !ui.input(|i| i.key_pressed(egui::Key::Escape));
            self.presets.naming = None;
            if keep && work.presets.list.get(n).is_some_and(|p| p.name != name) {
                self.presets.renamed = Some((n, name));
            }
        }
    }

    /// The small keyboard of a card.
    fn play_card(&mut self, ui: &Ui, work: &Work, which: Which, p: &Preset, area: Rect, live: bool) {
        let facts = self.facts(work, p.text.as_deref().unwrap_or(self.text()));
        let own = p.own.unwrap_or(OWN);
        let seconds = if live { ui.input(|i| i.time) as f32 } else { STILL };
        let page = &mut self.presets;
        let of = (p.all.light, p.all.lamp, picture(p.drawing.as_ref()));
        let small = match page.small.entry(which) {
            std::collections::hash_map::Entry::Occupied(e) if e.get().of == of => e.into_mut(),
            e => e.insert_entry(Small::new(work, of, &facts, own)).into_mut(),
        };
        let passed = if live { page.passed } else { 0.0 };
        let mut colours: Vec<Rgb> = vec![];
        if let (Some(act), Some(light)) = (&mut small.keys, p.all.light) {
            if live || act.source.is_factory() {
                act.play(work, &facts, light, 1.0, seconds, passed, true);
            }
            // The light engine gets full brightness, so that a card at rest shows the same as a moving one.
            let value = seen(light.brightness, FULL);
            colours = act.colours.iter().map(|c| c.map(|v| (v as f32 * value) as u8)).collect();
        }
        let mut lights = DARK;
        let mut under = None;
        if let (Some(lamp), Some(l)) = (p.all.lamp, &work.board.lamp) {
            let value = seen(lamp.brightness, l.max_brightness);
            match &mut small.lamp {
                Some(act) => {
                    if live {
                        act.play(&facts, lamp, 1.0, passed, true, beside(work, &colours), own);
                    }
                    lights = act.colours.map(|c| c.map(|v| (v as f32 * value) as u8));
                }
                None if work.board.model == Model::Qk61V1 => {
                    let kind = lamp_kind(work.board.model, lamp.effect);
                    let look = effects::Lamp { kind, speed: lamp.speed as f32 / l.max_speed as f32 };
                    under = Some(move |x: f32| rgb(effects::lamp(lamp.effect as usize, look, lamp, value, x, seconds)));
                }
                None => lights = factory_lights(work, lamp, value, seconds),
            }
        }
        let shown = |c: Rgb| if c.iter().any(|v| *v > 10) { rgb(c) } else { CAP };
        // Without a light the card shows which keys it would change.
        let new = p.all.light.is_none().then(|| work.coming(p));
        let changes: Vec<Spot> = new.iter().flat_map(|n| work.draft.changes(n)).map(|p| p.spot).collect();
        let changed = |i: usize| changes.contains(&Spot::Cell(work.board.cell(&work.board.keys[i]) as u16));
        let key = |i: usize| match colours.get(i) {
            Some(c) => shown(*c),
            None if changed(i) => MUTED,
            None => CAP,
        };
        let strip = under.as_ref().map(|f| f as &dyn Fn(f32) -> Color32);
        keyboard::sketch(ui.painter(), area, &work.board, key, lights.map(shown), strip);
        if live {
            animate(ui.ctx());
        }
    }

    /// A few presets to look at, for pictures of the app.
    pub fn example_presets(&mut self, work: &mut Work) {
        let id = |name: &str| Source::Mode(MODES.iter().position(|m| m.id == name).unwrap_or(0) as u8).number();
        let base = work.draft.light().unwrap_or_default();
        let light = |effect, hue, sat, brightness| Some(Light { effect, hue, sat, brightness, speed: 128 });
        let picture = Start::Sunset.picture(&work.board);
        let drawing = Drawing { name: Start::Sunset.name().into(), picture, keys: work.board.keys.len() };
        let list = [
            (tr("Работа", "Work"), Some(base), None),
            (tr("Игры", "Games"), light(id("aurora"), 120, 255, 255), None),
            (tr("Вечер", "Evening"), light(Source::Drawing(0).number(), 0, 0, 200), Some(drawing)),
            (tr("Ночь", "Night"), light(id("plasma"), 10, 255, 60), None),
        ];
        for (name, light, drawing) in list {
            let mut p = Preset { drawing, ..self.now(work, name.into()) };
            p.all.light = light;
            work.presets.list.push(p);
        }
        work.presets.last = Some(0);
    }
}

impl Small {
    fn new(work: &Work, of: (Option<Light>, Option<Light>, Option<Picture>), facts: &Facts, own: [Rgb; LAMPS]) -> Small {
        let keys = of.0.map(|light| {
            let mut act = Act::with(Source::of(light.effect), work, of.2);
            act.rehearse(work, facts, light);
            act
        });
        let lamp = of.1.and_then(|light| {
            let Source::Mode(n) = Source::of(light.effect) else { return None };
            let mut act = LampAct::new(n);
            act.rehearse(facts, light, keys.as_ref().map_or(DARK, |a| beside(work, &a.colours)), own);
            Some(act)
        });
        Small { of, keys, lamp }
    }
}

/// What a card is about: its light, or the layers if there is none.
fn what(work: &Work, p: &Preset) -> String {
    let layers = p.all.layers.len();
    let names = (0..layers).filter(|l| !p.all.layers[*l].is_empty()).map(|l| layer_name(l, layers));
    match light_name(work, p) {
        "" => names.collect::<Vec<_>>().join(", "),
        name => name.into(),
    }
}

/// The light under the keys by its name.
pub fn light_name<'a>(work: &Work, p: &'a Preset) -> &'a str {
    match p.all.light.map(|l| Source::of(l.effect)) {
        Some(Source::Factory(n)) => work.board.effect(n).name(),
        Some(Source::Mode(n)) => MODES.get(n as usize).map_or("", |m| m.name()),
        Some(Source::Drawing(_)) => p.drawing.as_ref().map_or("", |d| &d.name),
        None => "",
    }
}

/// The empty card at the end: it takes in what the keyboard is like now.
fn blank_card(ui: &mut Ui, work: &Work, width: f32) -> Response {
    let text = tr("Сохранить как пресет", "Save as a preset");
    let high = keyboard::sketch_height(&work.board, width);
    let (whole, r) = ui.allocate_exact_size(vec2(width, high + WORDS), Sense::click());
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    let hot = switch(ui.ctx(), r.id.with("hot"), r.hovered() || r.has_focus(), 0.12);
    let area = Rect::from_min_size(whole.min, vec2(width, high));
    let ink = MUTED.lerp_to_gamma(TEXT, hot);
    let p = ui.painter();
    p.rect_stroke(area, 8, Stroke::new(1.0, LINE.lerp_to_gamma(MUTED, hot)), StrokeKind::Inside);
    let centre = area.center();
    let plus = Stroke::new(1.5, ink);
    p.line_segment([centre - vec2(9.0, 0.0), centre + vec2(9.0, 0.0)], plus);
    p.line_segment([centre - vec2(0.0, 9.0), centre + vec2(0.0, 9.0)], plus);
    let g = fitted(p, text, strong(15.0), ink, width);
    p.galley(pos2(whole.left(), area.bottom() + 8.0), g, ink);
    let line = pos2(whole.left(), area.bottom() + 34.0);
    let what = tr("Всё, что сейчас на экране и в клавиатуре", "All that is on the screen and in the keyboard now");
    let g = fitted(p, what, normal(13.0), MUTED, width);
    p.galley(line, g, MUTED);
    r
}
