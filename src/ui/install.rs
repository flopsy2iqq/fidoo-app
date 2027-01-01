//! Puts a firmware into the keyboard, from one click to the last key: download, copy, loader, file, keymap.
//! Hands are needed only for the Esc key, because the loader itself looks at it.

use super::motion::switch;
use super::theme::*;
use crate::app::{App, Keymap, Link, Work, open_outside, start};
use crate::draft::Snapshot;
use crate::firmware::{FACTORY, Image, dotted, way_back};
use crate::i18n::tr;
use crate::keycodes::Legend;
use crate::loader::{self, Step};
use crate::log;
use crate::store::{self, Flashing};
use crate::worker::{Example, Order};
use eframe::egui::{Context, Id, Label, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// Whose firmware is to go into the keyboard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Fidoo,
    /// The place in `FACTORY`.
    Factory(usize),
}

impl Kind {
    /// Builds from source do not know where the Fidoo firmware is.
    fn image(self) -> Option<Image> {
        match self {
            Kind::Fidoo => Image::own(),
            Kind::Factory(n) => Some(Image::factory(FACTORY[n])),
        }
    }

    /// Whether the keyboard has it now.
    pub fn is_in(self, keyboard: &Snapshot) -> bool {
        match self {
            Kind::Fidoo => keyboard.fidoo.is_some_and(|f| !f.is_outdated()),
            Kind::Factory(_) => keyboard.fidoo.is_none(),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Stage {
    Fetching,
    /// The keyboard is being read for a fresh copy.
    Copying,
    /// The keyboard has to start with Esc held down. `asked` is when the app has restarted it.
    Opening { asked: Option<Instant> },
    Writing,
    /// The keyboard starts with its new firmware.
    Returning,
    /// The keymap goes back.
    Restoring,
    Done,
    Failed(String),
}

pub struct Install {
    pub kind: Kind,
    pub stage: Stage,
    /// When this stage began, and which step of the list it belongs to.
    since: Instant,
    step: usize,
    /// Since when a key has been down. A key that has already been used for a restart does not count.
    held: Option<Instant>,
    spent: bool,
    /// The keyboard has started without the loader.
    missed: bool,
    /// It does not restart when the app tells it to.
    deaf: bool,
    /// It has not answered when it was to be read for the copy.
    pub mute: bool,
    /// The loader has opened once more instead of the keyboard, because Esc is still down.
    again: bool,
    /// The keys and macros that go back, and since when they have to be sent once more.
    pub back: Option<Keymap>,
    pub resend: Option<Instant>,
    file: Option<PathBuf>,
    download: Receiver<Result<PathBuf, String>>,
    steps: Option<Receiver<Step>>,
    /// Ends the thread that waits for the loader.
    stop: Arc<AtomicBool>,
    leaving: bool,
}

/// How long Esc has to be down before the keyboard restarts.
const HOLD: Duration = Duration::from_millis(600);
/// The loader opens within a second or not at all.
const PATIENCE: Duration = Duration::from_secs(5);
/// Seconds after which the keyboard should be back.
const LONG: f32 = 20.0;
/// How long the keyboard may take to tell what it holds, on the cable and through the dongle.
const READING: [Duration; 2] = if cfg!(test) { [Duration::from_secs(1); 2] } else { [Duration::from_secs(10), Duration::from_secs(90)] };
/// The same for taking its keymap back, with all that may go wrong on the way.
const RESTORING: Duration = Duration::from_secs(60);

impl Install {
    pub fn turn(&mut self, stage: Stage) {
        self.step = match stage {
            Stage::Fetching => 0,
            Stage::Copying => 1,
            Stage::Opening { .. } => 2,
            Stage::Writing => 3,
            Stage::Returning | Stage::Restoring => 4,
            Stage::Done => 5,
            Stage::Failed(_) => self.step,
        };
        log::note(format_args!("installing {:?}: {stage:?}", self.kind));
        (self.stage, self.since) = (stage, Instant::now());
    }

    /// The copy that the keyboard has been asked for is for the installation.
    pub fn wants_copy(&self) -> bool {
        self.stage == Stage::Copying && !self.leaving
    }

    /// The copy is there, and nothing has changed in the keyboard yet.
    pub fn is_waiting(&self) -> bool {
        matches!(self.stage, Stage::Opening { .. })
    }

    /// The file is on its way or already in the keyboard.
    pub fn is_past_the_loader(&self) -> bool {
        matches!(self.stage, Stage::Writing | Stage::Returning)
    }

    /// The keyboard has started, but as usual.
    pub fn missed(&mut self) {
        if let Stage::Opening { asked } = &mut self.stage {
            *asked = None;
            (self.missed, self.held, self.spent) = (true, None, false);
        }
    }

    /// The loader has closed, but the keyboard is as it was.
    pub fn refused(&mut self) {
        self.turn(Stage::Failed(tr("клавиатура вернулась с прежней прошивкой", "the keyboard came back with the firmware it had").into()));
        self.step = 3;
    }
}

impl Drop for Install {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

impl App {
    pub fn has_firmware(&self) -> bool {
        self.demo.is_some() || Kind::Fidoo.image().is_some()
    }

    /// The click that starts it all.
    pub fn install(&mut self, ctx: &Context, kind: Kind) {
        let (tx, download) = channel();
        let (dir, repaint, example) = (self.store.dir().to_owned(), ctx.clone(), self.demo.is_some());
        std::thread::spawn(move || {
            let fetch = || {
                if example {
                    return Ok("fidoo-firmware.bin".into());
                }
                if kind == Kind::Fidoo {
                    way_back(&dir)?;
                }
                kind.image().ok_or_else(|| tr("у этой сборки программы нет прошивки", "this build of the app has no firmware"))?.fetch(&dir)
            };
            // The receiver is gone when the window or the dialog is closed.
            let _ = tx.send(fetch());
            repaint.request_repaint();
        });
        self.device.install = Some(Install {
            kind,
            stage: Stage::Fetching,
            since: Instant::now(),
            step: 0,
            held: None,
            spent: false,
            missed: false,
            deaf: false,
            mute: false,
            again: false,
            back: None,
            resend: None,
            file: None,
            download,
            steps: None,
            stop: Arc::new(AtomicBool::new(false)),
            leaving: false,
        });
    }

    /// The copy is safe, so the loader may open.
    pub fn copied(&mut self, ctx: &Context, work: &Work, copy: PathBuf) {
        self.keep_for_later(work, copy);
        self.await_loader(ctx);
    }

    /// What has to come back after the flashing, even if the app is closed in between.
    fn keep_for_later(&mut self, work: &Work, copy: PathBuf) {
        let all = Some(Box::new(self.now(work, String::new())));
        self.settings.flashing = Some(Flashing { copy, since: store::now(), new_firmware: self.settings.new_firmware, all });
        self.keep_settings();
    }

    /// The keyboard was plugged in without its loader and has been read. That is newer than the copy.
    pub fn copy_again(&mut self) {
        let Some(work) = self.work.take() else { return };
        match self.store.backup(work.draft.base()) {
            Ok(copy) => self.keep_for_later(&work, copy),
            Err(e) => {
                if let Some(job) = &mut self.device.install {
                    job.turn(Stage::Failed(e.to_string()));
                }
            }
        }
        self.work = Some(work);
    }

    /// What the thread that waits for the loader tells. It has to be heard before the keyboard, because the loader
    /// closes before the keyboard comes back.
    pub fn listen_to_loader(&mut self, ctx: &Context) {
        while let Some(job) = &mut self.device.install
            && let Some(step) = job.steps.as_ref().and_then(|s| s.try_recv().ok())
        {
            match (step, &job.stage) {
                (Step::Open, Stage::Opening { .. }) => {
                    job.turn(Stage::Writing);
                    if self.demo.is_some() {
                        self.link = Link::Nothing;
                    }
                }
                (Step::Closed, Stage::Writing) => {
                    job.turn(Stage::Returning);
                    if let Some(Example { model, .. }) = self.demo {
                        // The example comes back with the firmware that it has got, and with everything as new.
                        self.demo = Some(Example { model, fidoo: job.kind == Kind::Fidoo });
                        self.worker = start(ctx, self.demo, &self.store);
                    }
                }
                (Step::Failed(e), Stage::Writing) => job.turn(Stage::Failed(e)),
                (Step::Open, Stage::Returning) => job.again = true,
                (Step::Closed, Stage::Returning) => (job.again, job.since) = (false, Instant::now()),
                _ => {}
            }
        }
    }

    fn await_loader(&mut self, ctx: &Context) {
        let example = self.demo.is_some();
        let Some(job) = &mut self.device.install else { return };
        let (tx, rx) = channel();
        let (repaint, file) = (ctx.clone(), job.file.clone().unwrap_or_default());
        job.stop.store(true, Relaxed);
        job.stop = Arc::new(AtomicBool::new(false));
        let stop = job.stop.clone();
        std::thread::spawn(move || {
            let tell = |step| {
                let _ = tx.send(step);
                repaint.request_repaint();
            };
            if example { loader::pretend(&stop, tell) } else { loader::install(&file, &stop, tell) }
        });
        job.steps = Some(rx);
        (job.held, job.spent, job.missed, job.again) = (None, false, false, false);
        job.turn(Stage::Opening { asked: None });
    }

    /// Goes on as soon as there is something to go on with.
    fn advance(&mut self, ctx: &Context, work: &mut Work, job: &mut Install) -> Option<PathBuf> {
        let lost = !self.link.works();
        match &mut job.stage {
            Stage::Fetching => match job.download.try_recv() {
                Ok(Ok(path)) => {
                    job.file = Some(path);
                    job.turn(Stage::Copying);
                    if lost {
                        return self.known_copy(work, job);
                    }
                    self.order(Order::Backup);
                }
                Ok(Err(e)) => job.turn(Stage::Failed(e)),
                Err(TryRecvError::Disconnected) => job.turn(Stage::Failed(tr("загрузка прервалась", "the download has stopped").into())),
                Err(TryRecvError::Empty) => {}
            },
            // It was read when it was connected, and if it goes away now, it is read again as soon as it is back.
            Stage::Copying if lost || job.mute || job.since.elapsed() > READING[(self.link == Link::Radio) as usize] => {
                return self.known_copy(work, job);
            }
            Stage::Restoring if job.since.elapsed() > RESTORING => {
                job.turn(Stage::Failed(tr("связь с клавиатурой пропала", "the link to the keyboard is gone").into()));
            }
            Stage::Restoring if !lost && job.resend.is_some_and(|since| since.elapsed() > Duration::from_secs(1)) => {
                job.resend = None;
                if let Some((keys, macros)) = job.back.clone() {
                    // There is a copy of what it holds now from the first time.
                    self.order(Order::Write { keys, macros, switches: true });
                }
            }
            Stage::Copying | Stage::Restoring => ctx.request_repaint_after(Duration::from_millis(300)),
            Stage::Opening { asked } => {
                let down = self.is_key_down();
                job.spent &= down;
                job.held = if down && !job.spent { job.held.or(Some(Instant::now())) } else { None };
                if asked.is_some_and(|a| a.elapsed() > PATIENCE) && self.link == Link::Cable {
                    (*asked, job.deaf) = (None, true);
                }
                if asked.is_none() && self.takes_orders(work, job) && job.held.is_some_and(|h| h.elapsed() >= HOLD) {
                    self.open_loader(job);
                }
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            // After some time there is something else to say.
            Stage::Returning => ctx.request_repaint_after(Duration::from_millis(500)),
            _ => {}
        }
        None
    }

    /// Saves what the app knows about the keyboard, when nothing newer can be had.
    fn known_copy(&self, work: &Work, job: &mut Install) -> Option<PathBuf> {
        log::note("the copy is what was read last");
        self.store.backup(work.draft.base()).map_err(|e| job.turn(Stage::Failed(e.to_string()))).ok()
    }

    /// Whether the keyboard restarts when the app says so. Otherwise somebody has to pull the cable.
    fn takes_orders(&self, work: &Work, job: &Install) -> bool {
        self.link == Link::Cable && work.draft.base().fidoo.is_some() && !job.deaf
    }

    fn open_loader(&mut self, job: &mut Install) {
        self.order(Order::Loader);
        job.stage = Stage::Opening { asked: Some(Instant::now()) };
        (job.held, job.spent, job.missed) = (None, true, false);
    }

    /// The window over the window that shows how far it has got.
    pub fn install_dialog(&mut self, ctx: &Context, work: &mut Work) {
        let id = Id::unique("install");
        let on = self.device.install.as_ref().is_some_and(|j| !j.leaving);
        let shown = switch(ctx, id.with("shown"), on, if on { 0.2 } else { 0.12 });
        if shown == 0.0 && !on {
            self.device.install = None;
            return;
        }
        let Some(mut job) = self.device.install.take() else { return };
        let copy = if job.leaving { None } else { self.advance(ctx, work, &mut job) };
        let pressed = dialog(ctx, id, shown, 520.0, |ui| {
            title(ui, &heading(job.kind));
            ui.add_space(8.0);
            steps(ui, &job);
            ui.add_space(10.0);
            rule(ui);
            ui.add_space(10.0);
            // The buttons stay where they are whatever stands above them.
            ui.allocate_ui(vec2(ui.available_width(), 104.0), |ui| {
                ui.set_min_height(104.0);
                self.now_do(ui, work, &job);
            });
            ui.horizontal(|ui| {
                ui.set_min_height(36.0);
                buttons(ui, &job, self.takes_orders(work, &job))
            })
            .inner
        });
        match pressed.inner.filter(|_| !job.leaving) {
            Some(Press::Restart) => self.open_loader(&mut job),
            Some(Press::Again) if job.step < 2 => {
                self.install(ctx, job.kind);
                return;
            }
            Some(Press::Again) => {
                self.device.install = Some(job);
                self.await_loader(ctx);
                return;
            }
            Some(Press::Close) => {
                // Until the file is on its way nothing has happened to the keyboard.
                if job.step < 3 {
                    self.settings.flashing = None;
                    self.keep_settings();
                }
                job.leaving = true;
                job.stop.store(true, Relaxed);
            }
            None => {}
        }
        self.device.install = Some(job);
        if let Some(copy) = copy {
            self.copied(ctx, work, copy);
        }
    }

    /// What happens now, or what the user has to do.
    fn now_do(&self, ui: &mut Ui, work: &Work, job: &Install) {
        let time = job.since.elapsed().as_secs_f32();
        match &job.stage {
            Stage::Fetching => busy(ui, tr("Скачиваю и сверяю контрольную сумму…", "Downloading and comparing the checksum…")),
            Stage::Copying => busy(ui, tr("Читаю клавиатуру и сохраняю копию…", "Reading the keyboard and saving the copy…")),
            Stage::Opening { asked } => {
                let by_order = self.takes_orders(work, job);
                let (what, why) = if asked.is_some() {
                    (tr("Не отпускайте Esc", "Keep holding Esc"), tr("Клавиатура перезапускается.", "The keyboard is restarting."))
                } else if by_order && job.missed {
                    (
                        tr("Ещё раз: зажмите Esc и держите", "Once more: press Esc and hold it"),
                        tr("Клавиатура включилась как обычно, Esc отпустили рано.", "The keyboard started as usual, Esc was let go too early."),
                    )
                } else if by_order {
                    (
                        tr("Зажмите Esc на клавиатуре и держите", "Press Esc on the keyboard and hold it"),
                        tr("Программа сама перезапустит клавиатуру и скажет, когда отпустить.", "The app restarts the keyboard itself and says when to let go."),
                    )
                } else if self.link != Link::Cable {
                    (
                        tr("Зажмите Esc и вставьте кабель", "Hold Esc and plug the cable in"),
                        tr(
                            "Переключатель клавиатуры должен стоять на кабеле. Esc держите, пока не начнётся запись.",
                            "The switch of the keyboard has to be on the cable. Keep Esc down until the writing begins.",
                        ),
                    )
                } else if job.missed {
                    (
                        tr("Ещё раз: выньте кабель", "Once more: unplug the cable"),
                        tr("Клавиатура включилась как обычно. Esc нужно зажать до того, как вставите кабель.", "The keyboard started as usual. Esc has to be down before the cable goes in."),
                    )
                } else {
                    (
                        tr("Выньте кабель из клавиатуры", "Unplug the cable from the keyboard"),
                        tr("Дальше программа подскажет. Кабель понадобится сразу же снова.", "The app tells what comes next. The cable is needed again right away."),
                    )
                };
                let down = switch(ui.ctx(), Id::unique("install-esc"), asked.is_some() || job.held.is_some(), 0.08);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(84.0, 84.0), Sense::hover());
                    let legend = Legend { main: "Esc".into(), ..Default::default() };
                    let mut mood = Mood::of(Tone::White);
                    mood.down = down;
                    Cap { legend: &legend, mood }.paint(ui.painter(), rect);
                    ui.add_space(12.0);
                    ui.vertical(|ui| advice(ui, what, why));
                });
            }
            Stage::Writing => {
                advice(ui, tr("Отпустите Esc", "Let go of Esc"), tr("Прошивка записывается, это около семи секунд. Кабель не вынимайте.", "The firmware is being written, about seven seconds. Do not unplug the cable."));
                ui.add_space(8.0);
                // The loader does not tell how far it is, so the bar slows down towards its end.
                progress_bar(ui, 1.0 - (-time / 3.2).exp());
            }
            Stage::Returning if job.again => advice(
                ui,
                tr("Отпустите Esc, выньте кабель и вставьте снова", "Let go of Esc, unplug the cable and plug it in again"),
                tr("Esc была нажата, и вместо клавиатуры снова открылся загрузчик.", "Esc was down, so the loader has opened once more instead of the keyboard."),
            ),
            Stage::Returning if self.shut() => advice(
                ui,
                tr("Клавиатура вернулась, но система не пускает к ней", "The keyboard is back, but the system keeps the app away from it"),
                if cfg!(windows) {
                    tr("Закройте VIA и вкладки с ней, затем выньте кабель и вставьте снова.", "Close VIA and its browser tabs, then unplug the cable and plug it in again.")
                } else {
                    tr("Закройте это окошко и нажмите «Разрешить доступ».", "Close this dialog and click “Allow access”.")
                },
            ),
            Stage::Returning if time < LONG => busy(ui, tr("Клавиатура запускается с новой прошивкой…", "The keyboard starts with its new firmware…")),
            Stage::Returning => advice(
                ui,
                tr("Выньте кабель и вставьте снова", "Unplug the cable and plug it in again"),
                tr(
                    "Клавиатура не появилась сама. Esc не нажимайте. Потом подождите до минуты: компьютер может ставить драйвер.",
                    "The keyboard has not come back by itself. Do not press Esc. Then wait for up to a minute: the computer may be installing a driver.",
                ),
            ),
            Stage::Restoring => busy(ui, tr("Пишу раскладку и сверяю каждую клавишу…", "Writing the keymap and comparing every key…")),
            Stage::Done => {
                let why = if job.kind == Kind::Fidoo {
                    tr(
                        "Раскладка, макросы и подсветка на месте. Кабель больше не нужен: настройки работают и через донгл. Если донгл не отвечает, удерживайте Fn и R около трёх секунд.",
                        "Keymap, macros and lighting are in place. The cable is not needed any more: settings work over the dongle too. If the dongle does not answer, hold Fn and R for about three seconds.",
                    )
                } else {
                    tr("Раскладка и макросы на месте.", "Keymap and macros are in place.")
                };
                advice(ui, tr("Готово, прошивка работает", "Done, the firmware works"), why);
            }
            Stage::Failed(why) => {
                ui.label(RichText::new(format!("{} {why}", tr("Не вышло:", "Failed:"))).color(RED).font(strong(15.0)));
                muted(ui, match job.step {
                    0 | 1 => tr("В клавиатуре ничего не изменилось.", "Nothing has changed in the keyboard."),
                    2 | 3 => tr(
                        "Клавиатуру так не испортить: с зажатой Esc загрузчик откроется всегда. Попробуйте ещё раз или скопируйте файл на его диск сами.",
                        "The keyboard cannot break this way: with Esc held down the loader always opens. Try again, or copy the file to its drive yourself.",
                    ),
                    _ => tr(
                        "Прошивка стоит, но вернулось не всё. Нажмите «Записать в клавиатуру» внизу окна: там осталось то, чего не хватает.",
                        "The firmware is in, but not everything came back. Click “Write to the keyboard” at the bottom of the window: what is missing waits there.",
                    ),
                });
            }
        }
    }
}

/// What the user has clicked in the dialog.
enum Press {
    Restart,
    Again,
    Close,
}

fn buttons(ui: &mut Ui, job: &Install, takes_orders: bool) -> Option<Press> {
    let mut pressed = None;
    let mut key = |ui: &mut Ui, white: bool, text: &str, what: Press| {
        if (if white { primary(ui, text) } else { quiet(ui, text) }).clicked() {
            pressed = Some(what);
        }
    };
    match &job.stage {
        Stage::Fetching | Stage::Copying => key(ui, false, tr("Отмена", "Cancel"), Press::Close),
        Stage::Opening { asked } => {
            key(ui, false, tr("Отмена", "Cancel"), Press::Close);
            // The Esc key may type something else here, and then the window does not hear it.
            if takes_orders && asked.is_none() {
                key(ui, false, tr("Esc зажата, перезапустить", "Esc is down, restart"), Press::Restart);
            }
        }
        // The copy still comes back when the keyboard does.
        Stage::Returning if job.since.elapsed().as_secs_f32() > LONG => key(ui, false, tr("Закрыть", "Close"), Press::Close),
        // Whoever closes the dialog now changes nothing any more, so there is nothing to click.
        Stage::Writing | Stage::Returning | Stage::Restoring => {}
        Stage::Done => key(ui, true, tr("Готово", "Done"), Press::Close),
        Stage::Failed(_) => {
            if job.step < 4 {
                key(ui, true, tr("Ещё раз", "Try again"), Press::Again);
            }
            key(ui, false, tr("Закрыть", "Close"), Press::Close);
            if let Some(dir) = job.file.as_ref().and_then(|f| f.parent()).filter(|_| (2..4).contains(&job.step))
                && quiet(ui, tr("Показать файл", "Show the file")).clicked()
            {
                open_outside(dir.as_os_str());
            }
        }
    }
    pressed
}

fn heading(kind: Kind) -> String {
    match kind {
        Kind::Fidoo => tr("Прошивка Fidoo", "Fidoo firmware").into(),
        Kind::Factory(n) => format!("{} {}", tr("Заводская прошивка", "Factory firmware"), dotted(FACTORY[n])),
    }
}

/// The whole way as a list. What is behind has a tick, what happens now is white.
fn steps(ui: &mut Ui, job: &Install) {
    let names = [
        tr("Скачать и сверить", "Download and check"),
        tr("Сохранить раскладку, макросы и подсветку", "Save the keymap, macros and lighting"),
        tr("Открыть загрузчик", "Open the loader"),
        tr("Записать прошивку", "Write the firmware"),
        tr("Вернуть всё на место", "Put everything back"),
    ];
    ui.spacing_mut().item_spacing.y = 5.0;
    for (n, name) in names.into_iter().enumerate() {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(18.0, 20.0), Sense::hover());
            let (mark, p) = (Rect::from_center_size(rect.center(), square(8.0)), ui.painter());
            let failed = matches!(job.stage, Stage::Failed(_));
            if n < job.step {
                let at = |x: f32, y: f32| pos2(mark.left() + x, mark.top() + y);
                p.line(vec![at(-1.0, 4.5), at(2.5, 8.0), at(9.0, 0.5)], Stroke::new(1.8, MUTED));
            } else if n == job.step {
                p.rect_filled(mark, 2, if failed { RED } else { TEXT });
            } else {
                p.rect_stroke(mark, 2, Stroke::new(1.5, LINE), StrokeKind::Inside);
            }
            let text = RichText::new(name);
            ui.label(match n.cmp(&job.step) {
                std::cmp::Ordering::Equal => text.font(strong(14.0)),
                std::cmp::Ordering::Less => text.color(MUTED),
                std::cmp::Ordering::Greater => text.color(MUTED.gamma_multiply(0.7)),
            });
        });
    }
}

fn advice(ui: &mut Ui, what: &str, why: &str) {
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.add(Label::new(RichText::new(what).font(strong(19.0))).wrap());
    ui.add(Label::new(RichText::new(why).color(MUTED)).wrap());
}

fn busy(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(text);
    });
}

fn progress_bar(ui: &mut Ui, part: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 2, CASE);
    let done = Rect::from_min_size(rect.min, vec2(rect.width() * part.clamp(0.0, 1.0), rect.height()));
    ui.painter().rect_filled(done, 2, TEXT);
    animate(ui.ctx());
}

