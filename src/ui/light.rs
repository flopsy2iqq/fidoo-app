//! Lighting: pick a light from miniatures, set brightness, speed and colour, look after the drawings.

use super::easel::Easel;
use super::keyboard::{self, Hand, Look, Scene};
use super::motion::{ease, progress};
use super::theme::*;
use crate::app::{App, Page, Work};
use crate::board::{FxGroup, Model};
use crate::draft::Light;
use crate::drawing::{Drawing, SLOTS, Start};
use crate::effects::{self, LampKind};
use crate::engine::{Facts, LAMP_MODES, LAMPS, MODES, NONE, Rgb, glyphs};
use crate::i18n::tr;
use crate::sound::Listener;
use crate::stage::{Act, LampAct, Source};
use crate::via::channel;
use crate::worker::Order;
use eframe::egui::{
    self, Align, Color32, CursorIcon, Painter, Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::collections::HashMap;

/// What the list of lights shows.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Shelf {
    #[default]
    All,
    Group(FxGroup),
    Drawings,
}

#[derive(Default)]
pub struct LightPage {
    shelf: Shelf,
    /// The separate light is being set up, not the keys.
    lamp: bool,
    /// The list has already been scrolled to the current light.
    found: bool,
    /// Lights that play only on the screen, because the firmware in the keyboard does not know them.
    trial: Option<Light>,
    lamp_trial: Option<Light>,
    /// What plays on the big keyboard.
    act: Option<Act>,
    lamp_act: Option<LampAct>,
    /// The last colours of the light before it, and when they changed places.
    before: Option<(Vec<Rgb>, f64)>,
    /// Miniatures by the number of the light. They remember their last picture.
    small: HashMap<u8, Act>,
    lamp_small: HashMap<u8, LampAct>,
    clock: f64,
    /// Seconds since the last picture.
    passed: f32,
    held: Vec<usize>,
    /// When the user pressed a key last.
    typed: Option<f64>,
    /// Which of the indicator's own colours the strips change.
    own: usize,
    pub easel: Option<Easel>,
    /// The equaliser that hears the computer instead of the mode, and whether the keyboard shows it too.
    pub live: Option<Listener>,
    pub on_air: bool,
}

const SIDE: f32 = 280.0;
/// A moment at which every factory effect has something to show. Resting miniatures are frozen here.
pub(super) const STILL: f32 = 5.3;
pub(super) const DARK: [Rgb; LAMPS] = [[0; 3]; LAMPS];
/// The keys at full brightness. Every firmware brings this down to its own limit, so there is nothing to protect.
/// CIDOO's files for VIA stop at 160 or 200, and with them VIA never gets that bright.
pub(super) const FULL: u8 = 255;
pub(super) const OWN: [Rgb; LAMPS] = [[255, 0, 60], [255, 120, 0], [0, 110, 255]];

/// Ready colours: hue and saturation as the keyboard stores them.
const SWATCHES: [(u8, u8); 10] =
    [(0, 0), (0, 255), (14, 255), (28, 230), (60, 255), (85, 255), (118, 230), (145, 255), (178, 230), (222, 200)];

pub(super) fn lamp_kind(model: Model, effect: u8) -> LampKind {
    use LampKind::*;
    match (model, effect) {
        (Model::Qk61V1, 1) => Solid,
        (Model::Qk61V1, 2..=5) => Breathe,
        (Model::Qk61V1, 6..=8) => Cycle,
        (Model::Qk61V1, _) => Rainbow,
        (_, 1) => Rainbow,
        (_, 2) => Wave,
        (_, 3) => Cycle,
        (_, 4) => Breathe,
        _ => Solid,
    }
}

/// Screens show dark colours much darker than LEDs do, so the preview is lifted.
pub(super) fn seen(brightness: u8, max: u8) -> f32 {
    (brightness as f32 / max as f32).clamp(0.0, 1.0).powf(0.5)
}

/// The same colour, calmer: for miniatures that nobody is looking at.
fn resting(c: Color32) -> Color32 {
    let grey = c.r() as f32 * 0.3 + c.g() as f32 * 0.55 + c.b() as f32 * 0.15;
    let mix = |v: u8| ((v as f32 * 0.45 + grey * 0.55) * 0.62) as u8;
    Color32::from_rgb(mix(c.r()), mix(c.g()), mix(c.b()))
}

/// The three lights that a factory effect of the indicator shows.
pub(super) fn factory_lights(work: &Work, light: Light, value: f32, seconds: f32) -> [Rgb; LAMPS] {
    let fast = work.board.lamp.as_ref().map_or(1, |l| l.max_speed) as f32;
    let look = effects::Lamp { kind: lamp_kind(work.board.model, light.effect), speed: light.speed as f32 / fast };
    [1.0, 3.0, 5.0].map(|n| effects::lamp(light.effect as usize, look, light, value, n / 6.0, seconds))
}

/// Colours of the keys that the indicator stands next to, from top to bottom.
pub(super) fn beside(work: &Work, colours: &[Rgb]) -> [Rgb; LAMPS] {
    let rows = work.grid.rows.max(1) - 1;
    [0, rows / 2, rows].map(|row| {
        let last = (0..work.grid.spots.len()).rev().find(|i| work.grid.spots[*i].row == row);
        last.and_then(|i| colours.get(i)).copied().unwrap_or_default()
    })
}

impl LightPage {
    /// The light of the keys that is on the screen. One from a later firmware than this app counts as switched off.
    pub fn keys(&self, work: &Work) -> Light {
        let known = |l: &Light| Source::of(l.effect).is_known(&work.board, false);
        let light = self.trial.or(work.draft.light()).unwrap_or_default();
        if known(&light) { light } else { Light { effect: 0, ..light } }
    }

    pub fn lamp(&self, work: &Work) -> Option<Light> {
        let known = |l: &Light| Source::of(l.effect).is_known(&work.board, true);
        let light = self.lamp_trial.or(work.draft.lamp());
        light.map(|l| if known(&l) { l } else { Light { effect: 0, ..l } })
    }

    /// Whether the light on the screen is the one in the keyboard and not only tried out.
    pub fn is_in_keyboard(&self) -> bool {
        self.trial.is_none()
    }

    /// The miniature of this light will be drawn anew.
    pub fn forget(&mut self, source: Source) {
        self.small.remove(&source.number());
    }

}

impl App {
    /// The keyboard as it glows right now. While a drawing is being painted, it is the canvas.
    pub fn glowing_keyboard(&mut self, ui: &mut Ui, work: &mut Work, width: f32) {
        let time = ui.input(|i| i.time);
        let seconds = time as f32;
        let facts = self.facts(work, self.text());
        let held = self.held(work);
        let light = self.light.keys(work);
        let lamp = work.board.lamp.as_ref().and(self.light.lamp(work));
        let own = self.settings.own.unwrap_or(OWN);
        let page = &mut self.light;
        page.passed = (time - std::mem::replace(&mut page.clock, time)).clamp(0.0, 0.25) as f32;
        let fresh: Vec<usize> = held.iter().filter(|k| !page.held.contains(k)).copied().collect();
        page.held.clone_from(&held);
        if !fresh.is_empty() {
            page.typed = Some(time);
        }
        // Lights that answer to typing get a typist until somebody really types.
        let typist = page.typed.is_none_or(|t| time - t > 4.0);

        let source = Source::of(light.effect);
        let act = match &mut page.act {
            Some(a) if a.source == source => a,
            other => {
                page.before = other.take().map(|a| (a.colours, time));
                other.insert(Act::new(source, work))
            }
        };
        fresh.iter().for_each(|k| act.press(work, *k));
        let value = seen(light.brightness, FULL);
        act.play(work, &facts, light, value, seconds, page.passed, typist);
        let mut colours = act.colours.clone();
        if let Some(live) = self.live_colours() {
            colours = live.into_iter().map(|c| c.map(|v| (v as f32 * value) as u8)).collect();
        }
        let page = &mut self.light;
        // One light melts into the next.
        if let Some((before, since)) = &page.before
            && let Some(part) = progress(ui.ctx(), *since, 0.35)
        {
            for (c, was) in colours.iter_mut().flatten().zip(before.iter().flatten()) {
                *c = (*was as f32 + (*c as f32 - *was as f32) * ease(part)) as u8;
            }
        }
        let near = beside(work, &colours);
        let canvas = page.easel.as_ref().and_then(|e| Some((e.over, work.drawing(e.slot)?)));
        if let Some((true, drawing)) = canvas {
            // Under the brush the drawing stands still, and what lies below it steps back.
            for (i, c) in colours.iter_mut().enumerate() {
                *c = drawing.picture.get(i).unwrap_or(c.map(|v| v / 5));
            }
        }

        let mut lights = None;
        let mut under = None;
        if let (Some(now), Some(l)) = (lamp, &work.board.lamp) {
            let value = seen(now.brightness, l.max_brightness);
            match Source::of(now.effect) {
                Source::Mode(n) => {
                    if page.lamp_act.as_ref().is_none_or(|a| a.mode != n) {
                        page.lamp_act = Some(LampAct::new(n));
                    }
                    if let Some(act) = &mut page.lamp_act {
                        fresh.iter().for_each(|_| act.press());
                        act.play(&facts, now, value, page.passed, typist, near, own);
                        lights = Some(act.colours.map(rgb));
                    }
                }
                _ if work.board.model == Model::Qk61V1 => {
                    let kind = lamp_kind(work.board.model, now.effect);
                    let look = effects::Lamp { kind, speed: now.speed as f32 / l.max_speed as f32 };
                    under = Some(move |x: f32| rgb(effects::lamp(now.effect as usize, look, now, value, x, seconds)));
                }
                _ => lights = Some(factory_lights(work, now, value, seconds).map(rgb)),
            }
        }
        let strip = under.as_ref().map(|f| f as &dyn Fn(f32) -> Color32);
        let names = work.names();
        let hand = if page.easel.is_some() { Hand::Paints } else { Hand::Nothing };
        let scene = Scene { hand, strip, lights, held: &held, wave: self.wave(ui.ctx()) };
        let touched = keyboard::show(ui, &work.board, width, scene, |i| {
            let code = work.draft.base().layers[0][work.board.cell(&work.board.keys[i])];
            let c = rgb(colours[i]);
            let lit = c.r().max(c.g()).max(c.b()) > 12;
            Look { legend: names.legend(code), tone: if lit { Tone::Lit(c) } else { Tone::Dim }, changed: false }
        });
        let moves = match source {
            Source::Factory(n) => work.board.effect(n).is_animated(),
            Source::Mode(_) => true,
            Source::Drawing(n) => work.drawing(n).is_some_and(|d| d.picture.motion > 0 || d.picture.under != NONE),
        };
        if moves || lamp.is_some_and(|l| l.effect > 0) {
            animate(ui.ctx());
        }
        self.paint(ui, work, &touched);
    }

    /// The light as the user left it the last time, or as it looks best.
    fn dressed(&self, light: Light, source: Source, lamp: bool) -> Light {
        let known = self.settings.looks.get(&wardrobe(source, lamp)).copied();
        let best = match source {
            Source::Mode(n) if lamp => LAMP_MODES.get(n as usize).map(|m| m.best()),
            Source::Mode(n) => MODES.get(n as usize).map(|m| m.best()),
            Source::Drawing(_) => Some([light.hue, light.sat, 112]),
            Source::Factory(_) => None,
        };
        let [hue, sat, speed] = known.or(best).unwrap_or([light.hue, light.sat, light.speed]);
        Light { effect: source.number(), hue, sat, speed, ..light }
    }

    /// Puts another light on. The factory effects share one colour and speed, all others have their own.
    pub fn change(&mut self, light: &mut Light, source: Source, lamp: bool) {
        let old = Source::of(light.effect);
        if old.is_factory() && !source.is_factory() {
            self.settings.looks.insert(wardrobe(old, lamp), [light.hue, light.sat, light.speed]);
        }
        if !(old.is_factory() && source.is_factory()) {
            *light = self.dressed(*light, source, lamp);
        }
        light.effect = source.number();
        self.keep_soon();
    }

    /// Shows a light on the keys: in the keyboard if it knows such a light, otherwise only on the screen.
    pub fn light_keys(&mut self, work: &mut Work, light: Light) {
        let source = Source::of(light.effect);
        if !work.plays(source) {
            self.light.trial = Some(light);
            return;
        }
        let new = self.light.keys(work).effect != light.effect;
        self.light.trial = None;
        match source {
            Source::Drawing(slot) if new => self.send_picture(work, slot),
            Source::Mode(n) if new && MODES[n as usize].id == "ticker" => self.send_text(work),
            _ => {}
        }
        work.draft.set_light(light);
        self.send_light(work, channel::BACKLIGHT, light);
    }

    /// Chooses lights without a mouse, for pictures of the app.
    pub fn show_off(&mut self, work: &mut Work, effect: Option<u8>, lamp: Option<u8>, paint: bool) {
        let natural = |light: Option<Light>, n: u8, best: Option<[u8; 3]>| {
            let light = light.unwrap_or_default();
            let [hue, sat, speed] = best.unwrap_or([light.hue, light.sat, light.speed]);
            Light { effect: n, hue, sat, speed, ..light }
        };
        let mode = |n: u8| n.checked_sub(100).map(usize::from);
        self.light.found = false;
        if let Some(n) = effect {
            let best = mode(n).and_then(|m| MODES.get(m)).map(|m| m.best());
            self.light_keys(work, natural(work.draft.light(), n, best));
        }
        if let Some(n) = lamp {
            let best = mode(n).and_then(|m| LAMP_MODES.get(m)).map(|m| m.best());
            self.light.lamp = true;
            self.light_lamp(work, natural(work.draft.lamp(), n, best));
        }
        if paint {
            let picture = Start::Sunset.picture(&work.board);
            work.drawings[0] = Some(Drawing { name: Start::Sunset.name().into(), picture, keys: work.board.keys.len() });
            self.light_keys(work, natural(work.draft.light(), Source::Drawing(0).number(), None));
            self.light.easel = Some(Easel::new(0));
        }
    }

    /// Takes a light off the keys, because it is about to go away.
    pub fn leave(&mut self, work: &mut Work, source: Source) {
        self.light.trial = self.light.trial.filter(|l| l.effect != source.number());
        let mut light = self.light.keys(work);
        if light.effect == source.number() {
            self.change(&mut light, Source::Factory(1), false);
            self.light_keys(work, light);
        }
    }

    pub fn light_lamp(&mut self, work: &mut Work, light: Light) {
        let source = Source::of(light.effect);
        if !work.plays_lamp(source) {
            self.light.lamp_trial = Some(light);
            return;
        }
        let new = self.light.lamp(work).is_none_or(|l| l.effect != light.effect);
        self.light.lamp_trial = None;
        if let (Source::Mode(n), true) = (source, new) {
            match LAMP_MODES[n as usize].id {
                "morse" => self.send_text(work),
                "own" => self.send_extra(work, Order::Own(self.settings.own.unwrap_or(OWN))),
                _ => {}
            }
        }
        work.draft.set_lamp(light);
        self.send_light(work, channel::LAMP, light);
    }

    pub fn send_text(&mut self, work: &Work) {
        let facts = self.facts(work, self.text());
        self.send_extra(work, Order::Text(facts.text().to_vec()));
    }

    pub fn light_panel(&mut self, ui: &mut Ui, work: &mut Work) {
        if work.draft.light().is_none() {
            title(ui, tr("Подсветка недоступна", "No lighting control"));
            muted(
                ui,
                tr(
                    "Прошивка этой клавиатуры не отдаёт настройки подсветки.",
                    "This firmware does not share its light settings.",
                ),
            );
            return;
        }
        if self.light.easel.is_some() {
            self.easel_panel(ui, work);
            return;
        }
        self.light.lamp &= work.draft.lamp().is_some();
        let size = ui.available_size();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let left = size.x - SIDE - 40.0;
            ui.allocate_ui(vec2(left, size.y), |ui| {
                ui.set_width(left);
                ui.vertical(|ui| if self.light.lamp { self.lamp_effects(ui, work) } else { self.effects(ui, work) });
            });
            ui.add_space(40.0);
            // The bar for scrolling, if there is one, lies in the margin of the window.
            ui.allocate_ui(vec2(SIDE + 14.0, size.y), |ui| {
                let controls = egui::ScrollArea::vertical().id_salt("controls").auto_shrink(false);
                ui.vertical(|ui| {
                    controls.max_height(size.y - 42.0).show(ui, |ui| {
                        ui.set_width(SIDE);
                        ui.vertical(|ui| self.light_controls(ui, work));
                    });
                    // Always in sight, however much there is to set above.
                    ui.set_max_width(SIDE);
                    rule(ui);
                    ui.add_space(2.0);
                    let hint = tr("Сохранить подсветку в файл для других", "Save the lighting to a file for others");
                    if link(ui, tr("Поделиться подсветкой", "Share the lighting")).on_hover_text(hint).clicked() {
                        self.share_light(work);
                    }
                });
            });
        });
    }

    fn effects(&mut self, ui: &mut Ui, work: &mut Work) {
        let own = work.board.fidoo.is_some();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            let row = Tabs::new(ui, "effects", 13.5);
            let some = |g: &FxGroup| {
                (own && MODES.iter().any(|m| m.group == *g)) || work.board.effects.iter().any(|f| f.group() == *g)
            };
            let mut shelves = vec![(Shelf::All, tr("Все", "All"))];
            shelves.extend(FxGroup::ALL.into_iter().filter(some).map(|g| (Shelf::Group(g), g.name())));
            if own {
                shelves.push((Shelf::Drawings, tr("Рисунки", "Drawings")));
            }
            for (shelf, name) in shelves {
                if row.tab(ui, name, self.light.shelf == shelf).clicked() {
                    self.light.shelf = shelf;
                }
            }
        });
        ui.add_space(6.0);
        let shelf = self.light.shelf;
        egui::ScrollArea::vertical().id_salt(shelf == Shelf::Drawings).auto_shrink(false).show(ui, |ui| {
            if shelf == Shelf::Drawings {
                self.gallery(ui, work);
                return;
            }
            let mut list = vec![];
            for g in FxGroup::ALL.into_iter().filter(|g| shelf == Shelf::All || shelf == Shelf::Group(*g)) {
                let factory = (0..).zip(work.board.effects).filter(|(_, f)| f.group() == g);
                list.extend(factory.map(|(n, _)| Source::Factory(n)));
                if own {
                    list.extend((0..).zip(&MODES).filter(|(_, m)| m.group == g).map(|(n, _)| Source::Mode(n)));
                }
            }
            self.shelf_of(ui, work, &list);
        });
    }

    /// Miniatures of these lights side by side.
    fn shelf_of(&mut self, ui: &mut Ui, work: &mut Work, list: &[Source]) {
        let width = small_width(ui);
        let mut light = self.light.keys(work);
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            for source in list.iter().copied() {
                let on = light.effect == source.number();
                let look = if on { light } else { self.dressed(light, source, false) };
                let r = self.miniature(ui, work, source, look, on, width);
                if on && !std::mem::replace(&mut self.light.found, true) {
                    r.scroll_to_me(Some(Align::Center));
                }
                if r.clicked() && !on {
                    picked = Some(source);
                }
            }
        });
        if let Some(source) = picked {
            self.change(&mut light, source, false);
            self.light_keys(work, light);
        }
    }

    /// A tiny keyboard that plays the light with the user's own colour and speed.
    fn miniature(&mut self, ui: &mut Ui, work: &Work, source: Source, light: Light, on: bool, width: f32) -> Response {
        let seconds = ui.input(|i| i.time) as f32;
        let facts = self.facts(work, self.text());
        let name = match source {
            Source::Factory(n) => work.board.effect(n).name(),
            Source::Mode(n) => MODES[n as usize].name(),
            Source::Drawing(n) => work.drawing(n).map_or("", |d| &d.name),
        };
        let passed = self.light.passed;
        let small = &mut self.light.small;
        let r = small_keyboard(ui, work, name, on, width, |live| match source {
            Source::Factory(n) => {
                let light = Light { speed: light.speed.max(50), ..light };
                effects::frame(work.board.effect(n), light, 1.0, &work.spots, if live { seconds } else { STILL })
            }
            _ => {
                let act = small.entry(source.number()).or_insert_with(|| {
                    let mut act = Act::new(source, work);
                    act.rehearse(work, &facts, light);
                    act
                });
                if live {
                    act.play(work, &facts, light, 1.0, seconds, passed, true);
                }
                act.colours.clone()
            }
        });
        if !work.plays(source) && ui.is_rect_visible(r.rect) {
            mark(ui, r.rect, width);
        }
        r
    }

    /// The user's drawings and pictures to start a new one from.
    fn gallery(&mut self, ui: &mut Ui, work: &mut Work) {
        let mine: Vec<Source> = (0..SLOTS as u8).filter(|n| work.drawing(*n).is_some()).map(Source::Drawing).collect();
        if !mine.is_empty() {
            self.shelf_of(ui, work, &mine);
            ui.add_space(14.0);
        }
        let Some(free) = (0..SLOTS as u8).find(|n| work.drawing(*n).is_none()) else {
            muted(ui, tr(
                "В памяти клавиатуры помещается восемь рисунков, и все места заняты. Чтобы начать новый, удалите ненужный.",
                "The keyboard can hold eight drawings, and all places are taken. Delete one to start another.",
            ));
            return;
        };
        ui.label(RichText::new(tr("Начать новый", "Start a new one")).font(strong(14.0)));
        ui.add_space(2.0);
        let width = small_width(ui);
        let mut start = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            for s in Start::ALL {
                let colours = |_| {
                    let p = s.picture(&work.board);
                    (0..work.board.keys.len()).map(|i| p.get(i).unwrap_or_default()).collect()
                };
                if small_keyboard(ui, work, s.name(), false, width, colours).clicked() {
                    let name = match s {
                        Start::Blank => format!("{} {}", tr("Рисунок", "Drawing"), free + 1),
                        _ => s.name().into(),
                    };
                    start = Some(Drawing { name, picture: s.picture(&work.board), keys: work.board.keys.len() });
                }
            }
        });
        if link(ui, tr("Открыть рисунок из файла", "Open a drawing from a file")).clicked()
            && let Some(path) = rfd::FileDialog::new().add_filter("Fidoo", &["json"]).pick_file()
        {
            match crate::store::read::<Drawing>(&path) {
                Ok(d) if d.keys == work.board.keys.len() => start = Some(d),
                Ok(_) => self.say(tr("Этот рисунок для другой клавиатуры", "This drawing is for another keyboard"), true),
                Err(_) => self.say(tr("Файл не похож на рисунок Fidoo", "This is not a Fidoo drawing"), true),
            }
        }
        if let Some(drawing) = start {
            work.drawings[free as usize] = Some(drawing);
            let source = Source::Drawing(free);
            self.light.forget(source);
            let mut light = self.light.keys(work);
            self.change(&mut light, source, false);
            self.light_keys(work, light);
            self.light.easel = Some(Easel::new(free));
        }
    }

    fn lamp_effects(&mut self, ui: &mut Ui, work: &mut Work) {
        let (Some(mut now), Some(lamp)) = (self.light.lamp(work), work.board.lamp.as_ref()) else { return };
        let factory = (0..).zip(lamp.effects).map(|(n, (ru, en))| (Source::Factory(n), tr(ru, en)));
        let mut list: Vec<(Source, &str)> = factory.collect();
        if work.board.fidoo.is_some() {
            list.extend((0..).zip(&LAMP_MODES).map(|(n, m)| (Source::Mode(n), m.name())));
        }
        let lights = work.board.model == Model::Qk61V2;
        let window = if lights { vec2(104.0, 66.0) } else { vec2(150.0, 40.0) };
        let mut picked = None;
        egui::ScrollArea::vertical().id_salt("lamp").auto_shrink(false).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                for (source, name) in list {
                    let r = if lights {
                        self.lamp_tile(ui, work, source, name, now, window)
                    } else {
                        strip_tile(ui, work, source, name, now, window)
                    };
                    if r.clicked() && now.effect != source.number() {
                        picked = Some(source);
                    }
                }
            });
        });
        if let Some(source) = picked {
            self.change(&mut now, source, true);
            self.light_lamp(work, now);
        }
    }

    /// The three lights of the indicator.
    fn lamp_tile(
        &mut self,
        ui: &mut Ui,
        work: &Work,
        source: Source,
        name: &str,
        now: Light,
        window: egui::Vec2,
    ) -> Response {
        let on = now.effect == source.number();
        let seconds = ui.input(|i| i.time) as f32;
        let light = if on { now } else { self.dressed(now, source, true) };
        let facts: Facts = self.facts(work, self.text());
        let own = self.settings.own.unwrap_or(OWN);
        let passed = self.light.passed;
        let near = self.light.act.as_ref().map_or(DARK, |a| beside(work, &a.colours));
        let small = &mut self.light.lamp_small;
        let r = tile(ui, name, on, window, |p, area, live| {
            let colours = match source {
                Source::Mode(n) => {
                    let act = small.entry(n).or_insert_with(|| {
                        let mut act = LampAct::new(n);
                        act.rehearse(&facts, light, near, own);
                        act
                    });
                    if live {
                        act.play(&facts, light, 1.0, passed, true, near, own);
                    }
                    act.colours
                }
                _ => factory_lights(work, light, 1.0, if live { seconds } else { STILL }),
            };
            for (n, c) in colours.into_iter().enumerate() {
                let centre = area.center() + vec2(0.0, (n as f32 - 1.0) * 17.0);
                let c = match (c.iter().any(|v| *v > 10), live) {
                    (false, _) => CAP,
                    (true, true) => rgb(c),
                    (true, false) => resting(rgb(c)),
                };
                p.rect_filled(Rect::from_center_size(centre, vec2(26.0, 14.0)), 3, c);
            }
        });
        if !work.plays_lamp(source) && ui.is_rect_visible(r.rect) {
            mark(ui, r.rect, window.x);
        }
        r
    }

    fn light_controls(&mut self, ui: &mut Ui, work: &mut Work) {
        if work.draft.lamp().is_some() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 20.0;
                let row = Tabs::new(ui, "lights", 13.5);
                if row.tab(ui, tr("Под клавишами", "Under the keys"), !self.light.lamp).clicked() {
                    self.light.lamp = false;
                }
                let under = work.board.model == Model::Qk61V1;
                let strip = if under { tr("Нижний свет", "Underglow") } else { tr("Индикатор", "Indicator") };
                if row.tab(ui, strip, self.light.lamp).clicked() {
                    self.light.lamp = true;
                }
            });
            ui.add_space(6.0);
        }
        let limits = work.board.lamp.as_ref().map(|l| (l.max_brightness, l.max_speed));
        if let (true, Some(before), Some((bright, fast))) = (self.light.lamp, self.light.lamp(work), limits) {
            let mut lamp = before;
            let (colour, fast) = match Source::of(lamp.effect) {
                Source::Mode(n) => (LAMP_MODES[n as usize].colour.is_some(), 255),
                _ => {
                    let kind = lamp_kind(work.board.model, lamp.effect);
                    (lamp.effect > 0 && !matches!(kind, LampKind::Rainbow | LampKind::Cycle), fast)
                }
            };
            let id = LAMP_MODES.get(lamp.effect.wrapping_sub(100) as usize).map_or("", |m| m.id);
            if id == "own" {
                self.own_colours(ui, work, &mut lamp, bright);
            } else {
                sliders(ui, &mut lamp, bright, fast, colour);
            }
            if id == "morse" {
                self.text_field(ui, work);
            }
            if lamp != before {
                self.remember(lamp, true);
                self.light_lamp(work, lamp);
            }
        } else {
            let before = self.light.keys(work);
            let mut light = before;
            match Source::of(light.effect) {
                Source::Factory(n) => sliders(ui, &mut light, FULL, 255, work.board.effect(n).uses_colour()),
                Source::Mode(n) => {
                    self.live_controls(ui, work, light);
                    sliders(ui, &mut light, FULL, 255, MODES[n as usize].colour.is_some());
                    if MODES[n as usize].id == "ticker" {
                        self.text_field(ui, work);
                    }
                }
                Source::Drawing(n) => {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    slider(ui, tr("Яркость", "Brightness"), &mut light.brightness, FULL);
                    ui.add_space(8.0);
                    slider(ui, tr("Скорость", "Speed"), &mut light.speed, 255);
                    ui.add_space(12.0);
                    if primary(ui, tr("Рисовать", "Paint")).clicked() {
                        self.light.easel = Some(Easel::new(n));
                    }
                }
            }
            if light != before {
                self.remember(light, false);
                self.light_keys(work, light);
            }
        }
        ui.add_space(8.0);
        self.light_note(ui, work);
    }

    /// Keeps colour and speed for the next time this light is chosen.
    fn remember(&mut self, light: Light, lamp: bool) {
        let source = Source::of(light.effect);
        if !source.is_factory() {
            self.settings.looks.insert(wardrobe(source, lamp), [light.hue, light.sat, light.speed]);
            self.keep_soon();
        }
    }

    /// Says where the light on the screen is and how to get the old one back.
    fn light_note(&mut self, ui: &mut Ui, work: &mut Work) {
        let trial = if self.light.lamp { self.light.lamp_trial } else { self.light.trial };
        if let Some(light) = trial {
            muted(ui, match Source::of(light.effect) {
                Source::Drawing(_) => tr(
                    "Играет только на экране: заводская прошивка не красит клавиши по одной.",
                    "Plays only on the screen: the factory firmware cannot colour single keys.",
                ),
                _ => tr(
                    "Играет только на экране: в заводской прошивке этого режима нет.",
                    "Plays only on the screen: the factory firmware does not have this mode.",
                ),
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                if link(ui, tr("О прошивке Fidoo", "About the Fidoo firmware")).clicked() {
                    self.go(Page::Device);
                }
                if link(ui, tr("Вернуть прежнюю", "Go back")).clicked() {
                    (self.light.trial, self.light.lamp_trial) = (None, None);
                }
            });
        } else if !self.link.works() {
            muted(ui, if work.draft.base().fidoo.is_some() {
                tr(
                    "Это предпросмотр. Клавиатура получит эту подсветку, как только отзовётся.",
                    "This is a preview. The keyboard gets this light as soon as it answers.",
                )
            } else {
                tr(
                    "Это предпросмотр. Через донгл заводская прошивка настройки не принимает: подключите кабель, и их можно будет записать.",
                    "This is a preview. The factory firmware takes no settings over the dongle: plug in the cable to write them.",
                )
            });
        } else if work.light_before != (work.draft.light(), work.draft.lamp())
            && link(ui, tr("Вернуть подсветку, какой была", "Put the lighting back as it was")).clicked()
        {
            let (keys, lamp) = work.light_before;
            if let Some(l) = keys {
                self.light_keys(work, l);
            }
            if let Some(l) = lamp {
                self.light_lamp(work, l);
            }
        }
    }

    /// The text for the ticker and for Morse code.
    fn text_field(&mut self, ui: &mut Ui, work: &Work) {
        ui.add_space(8.0);
        ui.label(tr("Текст", "Text"));
        let mut text = self.settings.text.clone().unwrap_or_default();
        let hint = tr("Привет, Fidoo ♥", "Hello, Fidoo ♥");
        let field = egui::TextEdit::singleline(&mut text).hint_text(hint).desired_width(f32::INFINITY).char_limit(64);
        if ui.add(field).changed() {
            self.settings.text = Some(text).filter(|t| !t.trim().is_empty());
            self.keep_soon();
            self.send_text(work);
        }
        let long = self.settings.text.as_deref().is_some_and(|t| glyphs(t).len() < t.trim().chars().count());
        if long {
            muted(ui, tr(
                "Видны будут первые 32 знака: буквы, цифры и простые знаки препинания.",
                "The first 32 characters show: letters, digits and simple punctuation.",
            ));
        }
    }

    /// Three colours one above the other, as in the indicator itself.
    fn own_colours(&mut self, ui: &mut Ui, work: &Work, lamp: &mut Light, bright: u8) {
        ui.spacing_mut().item_spacing.y = 4.0;
        slider(ui, tr("Яркость", "Brightness"), &mut lamp.brightness, bright);
        ui.add_space(8.0);
        ui.label(tr("Цвета сверху вниз", "Colours from top to bottom"));
        let mut own = self.settings.own.unwrap_or(OWN);
        for (n, c) in own.iter().enumerate() {
            let size = vec2(ui.available_width(), 18.0);
            if colour_box(ui, *c, self.light.own == n, &format!("{}", n + 1), size).clicked() {
                self.light.own = n;
            }
            ui.add_space(2.0);
        }
        let place = &mut own[self.light.own % LAMPS];
        let mut hsv = effects::to_hsv(*place);
        if colour_strips(ui, &mut hsv) | swatches(ui, &mut hsv) {
            *place = effects::hsv(hsv[0] as f32, hsv[1] as f32, hsv[2] as f32 / 255.0);
            self.settings.own = Some(own);
            self.keep_soon();
            self.send_extra(work, Order::Own(own));
        }
    }
}

/// The name under which colour and speed of a light are kept.
pub(super) fn wardrobe(source: Source, lamp: bool) -> String {
    let name = match source {
        Source::Factory(_) => "factory",
        Source::Mode(n) if lamp => LAMP_MODES.get(n as usize).map_or("?", |m| m.id),
        Source::Mode(n) => MODES.get(n as usize).map_or("?", |m| m.id),
        Source::Drawing(_) => "drawing",
    };
    if lamp { format!("lamp-{name}") } else { name.into() }
}

fn sliders(ui: &mut Ui, l: &mut Light, max_brightness: u8, max_speed: u8, colour: bool) {
    ui.spacing_mut().item_spacing.y = 4.0;
    slider(ui, tr("Яркость", "Brightness"), &mut l.brightness, max_brightness);
    ui.add_space(8.0);
    slider(ui, tr("Скорость", "Speed"), &mut l.speed, max_speed);
    ui.add_space(8.0);
    ui.label(tr("Цвет", "Colour"));
    if !colour {
        muted(ui, tr("Этот режим сам выбирает цвета.", "This mode picks its own colours."));
        return;
    }
    let mut hsv = [l.hue, l.sat, 255];
    hue_and_saturation(ui, &mut hsv);
    ui.add_space(6.0);
    swatches(ui, &mut hsv);
    [l.hue, l.sat, _] = hsv;
}

fn hue_and_saturation(ui: &mut Ui, [hue, sat, _]: &mut [u8; 3]) -> bool {
    let a = strip(ui, hue, 255, tr("Оттенок", "Hue"), 10.0, |p, r, _| {
        gradient(p, r, |t| effects::hsv(t * 255.0, 255.0, 1.0));
    });
    let h = *hue as f32;
    let b = strip(ui, sat, 255, tr("Насыщенность", "Saturation"), 10.0, |p, r, _| {
        gradient(p, r, |t| effects::hsv(h, t * 255.0, 1.0));
    });
    a | b
}

/// Hue, saturation and value one below the other. Returns true while one of them is being changed.
pub fn colour_strips(ui: &mut Ui, hsv: &mut [u8; 3]) -> bool {
    let changed = hue_and_saturation(ui, hsv);
    let [h, s, v] = hsv;
    let (h, s) = (*h as f32, *s as f32);
    changed | strip(ui, v, 255, tr("Светлота", "Lightness"), 10.0, |p, r, _| gradient(p, r, |t| effects::hsv(h, s, t)))
}

/// A row of ready colours. Returns true when one was picked.
pub fn swatches(ui: &mut Ui, hsv: &mut [u8; 3]) -> bool {
    let mut picked = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (hue, sat) in SWATCHES {
            let colour = effects::hsv(hue as f32, sat as f32, 1.0);
            if swatch(ui, colour, (hsv[0], hsv[1]) == (hue, sat)).clicked() {
                *hsv = [hue, sat, 255];
                picked = true;
            }
        }
    });
    picked
}

/// A box filled with a colour that is being changed.
pub fn colour_box(ui: &mut Ui, colour: Rgb, on: bool, name: &str, size: egui::Vec2) -> Response {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(Role::RadioButton, true, on, name));
    ui.painter().rect(rect, 4, rgb(colour), Stroke::new(1.0, LINE), StrokeKind::Inside);
    if on || r.hovered() || r.has_focus() {
        let ink = if on { TEXT } else { MUTED };
        ui.painter().rect_stroke(rect.expand(2.0), 6, Stroke::new(1.5, ink), StrokeKind::Middle);
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
}

fn swatch(ui: &mut Ui, colour: Rgb, on: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(square(20.0), Sense::click());
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    ui.painter().rect_filled(rect, 4, rgb(colour));
    if on || r.hovered() || r.has_focus() {
        ui.painter().rect_stroke(rect.expand(3.0), 6, Stroke::new(1.5, TEXT), StrokeKind::Middle);
    }
    r
}

fn gradient(p: &Painter, r: Rect, colour: impl Fn(f32) -> [u8; 3]) {
    let mut mesh = egui::Mesh::default();
    for i in 0..=32u32 {
        let t = i as f32 / 32.0;
        let (x, c) = (r.left() + r.width() * t, rgb(colour(t)));
        mesh.colored_vertex(pos2(x, r.top()), c);
        mesh.colored_vertex(pos2(x, r.bottom()), c);
        if i > 0 {
            let n = i * 2;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    p.add(mesh);
}

/// Space between miniatures.
const GAP: f32 = 14.0;

/// Width of a miniature that fills the row without a rest.
fn small_width(ui: &Ui) -> f32 {
    let room = ui.available_width() - GAP;
    let columns = ((room + GAP) / 160.0).floor().max(1.0);
    ((room - (columns - 1.0) * GAP) / columns).floor()
}

/// A dark window with a picture and a name under it. The picture moves only when chosen or pointed at.
fn tile(ui: &mut Ui, name: &str, on: bool, window: egui::Vec2, picture: impl FnOnce(&Painter, Rect, bool)) -> Response {
    let (rect, r) = ui.allocate_exact_size(window + vec2(0.0, 24.0), Sense::click());
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::selected(Role::RadioButton, true, on, name));
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let live = on || r.hovered() || r.has_focus();
    let area = Rect::from_min_size(rect.min, window);
    let p = ui.painter();
    p.rect_filled(area, 6, CASE);
    picture(p, area, live);
    let outline = if on { Stroke::new(1.5, TEXT) } else { Stroke::new(1.0, if live { MUTED } else { LINE }) };
    p.rect_stroke(area, 6, outline, StrokeKind::Inside);
    let (font, ink) = if on { (strong(12.5), TEXT) } else { (normal(12.5), if live { TEXT } else { MUTED }) };
    let g = fitted(p, name, font, ink, window.x - 18.0);
    p.galley(pos2(rect.left() + 1.0, rect.bottom() - g.size().y), g, ink);
    if live {
        animate(ui.ctx());
    }
    r
}

/// The sign of the app at the end of the name: this light needs the Fidoo firmware.
fn mark(ui: &Ui, tile: Rect, width: f32) {
    let corner = pos2(tile.left() + width, tile.bottom() - 1.0);
    paint_sign(ui.painter(), Rect::from_min_max(corner - vec2(14.0, 15.0), corner), 0.0);
}

/// A tiny keyboard in a tile. `colours` gets to know whether somebody is looking.
fn small_keyboard(
    ui: &mut Ui,
    work: &Work,
    name: &str,
    on: bool,
    width: f32,
    colours: impl FnOnce(bool) -> Vec<Rgb>,
) -> Response {
    let (bw, bh) = work.board.size();
    let unit = (width - 16.0) / bw;
    tile(ui, name, on, vec2(width, unit * bh + 16.0), |p, area, live| {
        for (k, c) in work.board.keys.iter().zip(colours(live)) {
            let min = area.min + vec2(8.0 + k.x * unit, 8.0 + k.y * unit);
            let cap = Rect::from_min_size(min, vec2(k.w * unit, unit)).shrink(0.6);
            let lit = c.iter().any(|v| *v > 10);
            let c = match (lit, live) {
                (false, _) => PANEL,
                (true, true) => rgb(c),
                (true, false) => resting(rgb(c)),
            };
            p.rect_filled(cap, 1.0, c);
        }
    })
}

/// The underglow of the first QK61 as a thin bar.
fn strip_tile(ui: &mut Ui, work: &Work, source: Source, name: &str, now: Light, window: egui::Vec2) -> Response {
    let n = source.number();
    let seconds = ui.input(|i| i.time) as f32;
    let look = effects::Lamp { kind: lamp_kind(work.board.model, n), speed: 0.4 };
    tile(ui, name, now.effect == n, window, |p, area, live| {
        let bar = Rect::from_center_size(area.center(), vec2(area.width() - 24.0, 8.0));
        let part = bar.width() / 24.0;
        for i in 0..24 {
            let x = (i as f32 + 0.5) / 24.0;
            let c = rgb(effects::lamp(n as usize, look, now, 1.0, x, if live { seconds } else { STILL }));
            let c = match (n, live) {
                (0, _) => CAP,
                (_, true) => c,
                _ => resting(c),
            };
            let min = pos2(bar.left() + i as f32 * part, bar.top());
            p.rect_filled(Rect::from_min_size(min, vec2(part + 0.5, bar.height())), 0, c);
        }
    })
}
