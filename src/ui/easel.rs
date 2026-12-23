//! Painting: the big keyboard is the canvas, this panel holds the paints and the tools.

use super::keyboard::Touched;
use super::light::{colour_box, colour_strips, swatches};
use super::theme::*;
use crate::app::{App, Work};
use crate::board::{Board, FxGroup};
use crate::drawing::{Area, Drawing, patch, ramp};
use crate::effects::{hsv, to_hsv};
use crate::engine::{MODES, MOTIONS, NONE, Picture, Rgb};
use crate::i18n::tr;
use crate::stage::Source;
use eframe::egui::{self, Key, Modifiers, Ui, vec2};

/// How many steps can be taken back.
const PAST: usize = 200;
const SIDE: f32 = 280.0;
const GAP: f32 = 40.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Brush,
    Bucket,
    Eraser,
}

/// What a whole area is covered with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Coat {
    Plain,
    Blend,
    Rainbow,
}

pub struct Easel {
    pub slot: u8,
    /// The mouse is over the keyboard, so the picture stands still.
    pub over: bool,
    tool: Tool,
    coat: Coat,
    /// Hue, saturation and value of the two paints. The second one is only for blends.
    paints: [[u8; 3]; 2],
    /// The paint that is being mixed. The brush takes this one.
    mixed: usize,
    past: Vec<Picture>,
    /// The mouse button is down. All that it paints is one step back.
    stroke: bool,
    /// The next click on "delete" does it.
    sure: bool,
}

impl Easel {
    pub fn new(slot: u8) -> Easel {
        Easel {
            slot,
            over: false,
            tool: Tool::Brush,
            coat: Coat::Plain,
            paints: [[0, 255, 255], [178, 230, 255]],
            mixed: 0,
            past: vec![],
            stroke: false,
            sure: false,
        }
    }

    fn colour(&self, paint: usize) -> Rgb {
        let [h, s, v] = self.paints[paint];
        hsv(h as f32, s as f32, v as f32 / 255.0)
    }

    fn remember(&mut self, picture: Picture) {
        if self.past.len() == PAST {
            self.past.remove(0);
        }
        self.past.push(picture);
    }

    /// Paints a whole area at once, or wipes it when the eraser is in the hand.
    fn cover(&self, board: &Board, picture: &mut Picture, area: Area) {
        let keys = area.keys(board);
        let middle = |i: &usize| board.keys[*i].x + board.keys[*i].w / 2.0;
        let left = keys.iter().map(middle).fold(f32::MAX, f32::min);
        let right = keys.iter().map(middle).fold(f32::MIN, f32::max);
        for i in keys {
            let t = (middle(&i) - left) / (right - left).max(1.0);
            picture.set(i, match (self.tool, self.coat) {
                (Tool::Eraser, _) => None,
                (_, Coat::Plain) => Some(self.colour(self.mixed)),
                (_, Coat::Blend) => Some(ramp(&[self.colour(0), self.colour(1)], t)),
                (_, Coat::Rainbow) => Some(hsv(t * 224.0, 255.0, 1.0)),
            });
        }
    }

    /// What the mouse has done on the keys. Returns true if the picture is another one now.
    fn stroke(&mut self, board: &Board, picture: &mut Picture, touched: &Touched, down: bool) -> bool {
        let before = *picture;
        self.over = touched.over;
        if let Some(c) = touched.sampled.and_then(|i| before.get(i)) {
            self.paints[self.mixed] = to_hsv(c);
            if self.tool == Tool::Eraser {
                self.tool = Tool::Brush;
            }
        }
        let colour = (self.tool != Tool::Eraser).then(|| self.colour(self.mixed));
        let keys = match self.tool {
            Tool::Bucket => touched.clicked.map_or(vec![], |i| patch(board, &before, i)),
            _ => touched.painted.clone(),
        };
        keys.into_iter().for_each(|i| picture.set(i, colour));
        let changed = *picture != before;
        if changed && !self.stroke {
            self.remember(before);
        }
        self.stroke = down && (self.stroke || changed);
        changed
    }

    fn mix(&mut self, ui: &mut Ui) {
        ui.label(tr("Краска", "Paint"));
        let count = if self.coat == Coat::Blend { 2 } else { 1 };
        self.mixed = self.mixed.min(count - 1);
        ui.horizontal(|ui| {
            let size = vec2((SIDE - 8.0 * (count - 1) as f32) / count as f32, 28.0);
            for n in 0..count {
                let on = count > 1 && self.mixed == n;
                if colour_box(ui, self.colour(n), on, &format!("{}", n + 1), size).clicked() {
                    self.mixed = n;
                }
            }
        });
        ui.add_space(4.0);
        let paint = &mut self.paints[self.mixed];
        let strips = colour_strips(ui, paint);
        ui.add_space(4.0);
        if (strips | swatches(ui, paint)) && self.tool == Tool::Eraser {
            self.tool = Tool::Brush;
        }
    }

    fn tools(&mut self, ui: &mut Ui, board: &Board, picture: &mut Picture) {
        ui.horizontal(|ui| {
            let tools = [
                (Tool::Brush, tr("Кисть", "Brush")),
                (Tool::Bucket, tr("Заливка", "Fill")),
                (Tool::Eraser, tr("Ластик", "Eraser")),
            ];
            for (tool, name) in tools {
                if toggle(ui, name, self.tool == tool).clicked() {
                    self.tool = tool;
                }
            }
        });
        muted(ui, tr(
            "Ведите мышью по клавишам. Правая кнопка берёт цвет с клавиши.",
            "Drag the mouse over the keys. The right button picks up the colour of a key.",
        ));
        ui.add_space(8.0);
        let wipes = self.tool == Tool::Eraser;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.label(if wipes { tr("Стереть сразу", "Wipe at once") } else { tr("Закрасить сразу", "Paint at once") });
            if wipes {
                return;
            }
            let row = Tabs::new(ui, "coat", 13.5);
            let coats = [
                (Coat::Plain, tr("Цветом", "One colour")),
                (Coat::Blend, tr("Переливом", "Gradient")),
                (Coat::Rainbow, tr("Радугой", "Rainbow")),
            ];
            for (coat, name) in coats {
                if row.tab(ui, name, self.coat == coat).clicked() {
                    self.coat = coat;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for area in Area::ALL {
                // The small keyboards have no arrows of their own.
                if !area.keys(board).is_empty() && toggle(ui, area.name(), false).clicked() {
                    self.cover(board, picture, area);
                }
            }
        });
        ui.add_space(8.0);
        ui.label(tr("Движение", "Motion"));
        ui.horizontal_wrapped(|ui| {
            for (n, (_, ru, en)) in (0..).zip(MOTIONS) {
                if toggle(ui, tr(ru, en), picture.motion == n).clicked() {
                    picture.motion = n;
                }
            }
        });
    }
}

/// Lets the user choose the mode that plays where nothing is painted.
fn choose_under(ui: &mut Ui, under: &mut u8) {
    let name = MODES.get(*under as usize).map_or(tr("Ничего", "Nothing"), |m| m.name());
    egui::ComboBox::from_id_salt("under").width(ui.available_width()).height(320.0).selected_text(name).show_ui(ui, |ui| {
        ui.selectable_value(under, NONE, tr("Ничего", "Nothing"));
        for g in FxGroup::ALL {
            let mut modes = (0..).zip(&MODES).filter(|(_, m)| m.group == g).peekable();
            if modes.peek().is_some() {
                ui.add_space(4.0);
                muted(ui, g.name());
            }
            for (n, m) in modes {
                ui.selectable_value(under, n, m.name());
            }
        }
    });
}

fn column(ui: &mut Ui, width: f32, height: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui(vec2(width, height), |ui| {
        ui.set_width(width);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            add(ui);
        });
    });
}

impl App {
    /// The mouse on the big keyboard. It paints while a drawing is open.
    pub fn paint(&mut self, ui: &Ui, work: &mut Work, touched: &Touched) {
        let Some(easel) = &mut self.light.easel else { return };
        let slot = easel.slot;
        let Some(Some(drawing)) = work.drawings.get_mut(slot as usize) else { return };
        let down = ui.input(|i| i.pointer.primary_down());
        if easel.stroke(&work.board, &mut drawing.picture, touched, down) {
            self.send_picture(work, slot);
            self.keep_soon();
        }
    }

    pub fn easel_panel(&mut self, ui: &mut Ui, work: &mut Work) {
        let Some(mut easel) = self.light.easel.take() else { return };
        let Some(before) = work.drawing(easel.slot).cloned() else { return };
        let source = Source::Drawing(easel.slot);
        let mut drawing = before.clone();
        let mut undo = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z));
        let (mut done, mut save, mut tear) = (false, false, false);
        let size = ui.available_size();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            column(ui, SIDE, size.y, |ui| {
                easel.mix(ui);
                if !work.plays(source) {
                    ui.add_space(4.0);
                    muted(ui, tr(
                        "Рисунок играет только на экране, пока в клавиатуре заводская прошивка.",
                        "The drawing plays only on the screen while the keyboard has the factory firmware.",
                    ));
                }
            });
            ui.add_space(GAP);
            let middle = size.x - 2.0 * (SIDE + GAP);
            column(ui, middle, size.y, |ui| easel.tools(ui, &work.board, &mut drawing.picture));
            ui.add_space(GAP);
            column(ui, SIDE, size.y, |ui| {
                ui.label(tr("Название", "Name"));
                let name = egui::TextEdit::singleline(&mut drawing.name).char_limit(40).margin(vec2(10.0, 7.0));
                ui.add(name.desired_width(f32::INFINITY));
                ui.add_space(4.0);
                ui.label(tr("Где не закрашено", "Where nothing is painted"));
                choose_under(ui, &mut drawing.picture.under);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    done = primary(ui, tr("Готово", "Done")).clicked();
                    ui.add_enabled_ui(!easel.past.is_empty(), |ui| {
                        undo |= quiet(ui, tr("Отменить", "Undo")).clicked();
                    });
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    save = link(ui, tr("Сохранить в файл", "Save to a file")).clicked();
                    let ask = if easel.sure { tr("Точно удалить", "Really delete") } else { tr("Удалить", "Delete") };
                    if link(ui, ask).clicked() {
                        tear = std::mem::replace(&mut easel.sure, true);
                    }
                });
            });
        });
        if drawing.picture != before.picture {
            easel.remember(before.picture);
        }
        if undo && let Some(picture) = easel.past.pop() {
            drawing.picture = picture;
        }
        if save {
            self.save_drawing(&drawing);
        }
        if tear {
            self.tear_up(work, source);
            return;
        }
        if drawing != before {
            let slot = easel.slot;
            let repainted = drawing.picture != before.picture;
            work.drawings[slot as usize] = Some(drawing);
            if repainted {
                self.send_picture(work, slot);
            }
            self.keep_soon();
        }
        if done {
            self.light.forget(source);
        } else {
            self.light.easel = Some(easel);
        }
    }

    fn save_drawing(&mut self, drawing: &Drawing) {
        let name = format!("{}.json", drawing.name.replace(|c: char| !c.is_alphanumeric() && c != ' ' && c != '-', ""));
        let Some(path) = rfd::FileDialog::new().add_filter("Fidoo", &["json"]).set_file_name(name).save_file() else {
            return;
        };
        match crate::store::write(&path, drawing) {
            Ok(()) => self.say(tr("Рисунок сохранён", "The drawing is saved"), false),
            Err(e) => self.say(&format!("{} {e}", tr("Файл не сохранился:", "The file was not saved:")), true),
        }
    }

    fn tear_up(&mut self, work: &mut Work, source: Source) {
        let slot = source.number() - Source::Drawing(0).number();
        self.leave(work, source);
        work.drawings[slot as usize] = None;
        self.send_picture(work, slot);
        self.light.forget(source);
        self.keep_soon();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Model;

    fn touch(painted: &[usize]) -> Touched {
        Touched { over: true, painted: painted.to_vec(), clicked: painted.first().copied(), ..Default::default() }
    }

    #[test]
    fn one_stroke_is_one_step_back() {
        let board = Board::new(Model::Qk61V2);
        let (mut easel, mut picture) = (Easel::new(0), Picture::default());
        assert!(easel.stroke(&board, &mut picture, &touch(&[3]), true));
        assert!(easel.stroke(&board, &mut picture, &touch(&[4, 5]), true));
        assert!(!easel.stroke(&board, &mut picture, &touch(&[5]), false), "the same colour changes nothing");
        assert_eq!((picture.get(4), easel.past.len()), (Some([255, 0, 0]), 1));
        assert!(easel.stroke(&board, &mut picture, &touch(&[9]), true));
        assert_eq!(easel.past.len(), 2);
        assert_eq!(easel.past.pop().and_then(|p| p.get(9)), None);
        assert_eq!(easel.past.pop(), Some(Picture::default()));
    }

    #[test]
    fn the_bucket_fills_and_the_right_button_picks_up_a_colour() {
        let board = Board::new(Model::Qk61V2);
        let (mut easel, mut picture) = (Easel::new(0), Picture::default());
        easel.cover(&board, &mut picture, Area::Letters);
        easel.tool = Tool::Bucket;
        easel.paints[0] = [85, 255, 255];
        easel.stroke(&board, &mut picture, &touch(&[20]), false);
        let green = (0..61).filter(|i| picture.get(*i) == Some(hsv(85.0, 255.0, 1.0))).count();
        assert_eq!(green, 26, "all letters hang together");
        easel.tool = Tool::Eraser;
        easel.paints[0] = [0, 0, 255];
        let ask = Touched { sampled: Some(20), ..Default::default() };
        assert!(!easel.stroke(&board, &mut picture, &ask, false));
        assert!(easel.tool == Tool::Brush && easel.colour(0) == hsv(85.0, 255.0, 1.0));
    }

    #[test]
    fn a_blend_runs_from_one_paint_to_the_other() {
        let board = Board::new(Model::Qk61V2);
        let (mut easel, mut picture) = (Easel::new(0), Picture::default());
        easel.coat = Coat::Blend;
        easel.cover(&board, &mut picture, Area::Digits);
        let digits = Area::Digits.keys(&board);
        assert_eq!(picture.get(digits[0]), Some(easel.colour(0)));
        assert_eq!(picture.get(digits[9]), Some(easel.colour(1)));
        easel.tool = Tool::Eraser;
        easel.cover(&board, &mut picture, Area::All);
        assert_eq!(picture, Picture::default());
    }
}
