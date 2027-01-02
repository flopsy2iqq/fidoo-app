//! Clicks through the real window code with the keyboard made of memory.

use crate::app::{App, Link, Page, start};
use crate::board::{Board, Model};
use crate::draft::{Light, Place, Spot};
use crate::keycodes::{ALT, Action, CTRL, Codec, RIGHT, SHIFT};
use crate::stage::Source;
use crate::store::{Flashing, Settings, Store, now, temporary};
use crate::ui::install::Stage;
use crate::worker::{Example, Screen, Worker};
use eframe::egui::{DroppedFile, Event, Key, Modifiers, PointerButton, Pos2, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

type Window = Harness<'static, Option<App>>;

fn open(model: Model, name: &str) -> (Window, Store) {
    open_with(Example { model, fidoo: false }, name)
}

fn open_with(example: Example, name: &str) -> (Window, Store) {
    let store = temporary(name);
    // Most of the tests are about what comes after the first steps.
    store.save_settings(&Settings { open: true, ..Default::default() }).unwrap();
    (open_in(example, &store), store)
}

fn open_in(example: Example, store: &Store) -> Window {
    let for_app = store.clone();
    let mut w = Harness::builder().with_size([1160.0, 820.0]).build_ui_state(
        move |ui, state: &mut Option<App>| match state {
            // Fonts chosen here work from the next frame on.
            None => *state = Some(App::new(ui.ctx(), for_app.clone(), Some(example), None)),
            Some(app) => app.draw(ui),
        },
        None,
    );
    wait(&mut w, |a| a.work().is_some());
    w
}

fn app(w: &Window) -> &App {
    w.state().as_ref().unwrap()
}

/// The keyboard lives on another thread, so its answers take a moment.
fn wait(w: &mut Window, ready: impl Fn(&App) -> bool) {
    let limit = Instant::now() + Duration::from_secs(10);
    loop {
        w.step();
        if w.state().as_ref().is_some_and(&ready) {
            break;
        }
        assert!(Instant::now() < limit, "the window never got there");
        std::thread::sleep(Duration::from_millis(5));
    }
    settle(w);
}

fn settle(w: &mut Window) {
    for _ in 0..4 {
        w.step();
    }
}

fn click(w: &mut Window, label: &str) {
    w.get_by_label(label).click();
    settle(w);
}

fn cell(layer: u8, c: u16) -> Place {
    Place { layer, spot: Spot::Cell(c) }
}

/// Caps Lock sits in matrix row 3, column 0 on the QK61 V2 and the QK75.
const CAPS: u16 = 3 * 16;

#[test]
fn an_edit_stays_in_the_draft_until_it_is_confirmed_and_is_backed_up() {
    let (mut w, store) = open(Model::Qk61V2, "ui-write");
    click(&mut w, "Клавиши");
    click(&mut w, "Caps");
    click(&mut w, "Esc, отмена");
    let work = app(&w).work().unwrap();
    assert_eq!(work.draft.code(cell(0, CAPS)), 0x29);
    assert_eq!(work.draft.base().get(cell(0, CAPS)), Some(0x39), "the keyboard must not change yet");
    assert_eq!(store.backups("qk61-v2").len(), 1, "the original is saved on the first connection");

    click(&mut w, "Записать в клавиатуру");
    assert_eq!(app(&w).work().unwrap().draft.base().get(cell(0, CAPS)), Some(0x39), "it only asked so far");
    click(&mut w, "Записать");
    wait(&mut w, |a| a.work().unwrap().draft.waiting() == 0);
    assert_eq!(app(&w).work().unwrap().draft.base().get(cell(0, CAPS)), Some(0x29));
    let copies = store.backups("qk61-v2");
    assert_eq!(copies.len(), 2);
    let copy: crate::draft::Snapshot = crate::store::read(&copies[0].path).unwrap();
    assert_eq!(copy.get(cell(0, CAPS)), Some(0x39), "the copy holds the keymap from before the write");
}

#[test]
fn saying_no_writes_nothing() {
    let (mut w, store) = open(Model::Qk75, "ui-no");
    click(&mut w, "Клавиши");
    click(&mut w, "Caps");
    click(&mut w, "Esc, отмена");
    click(&mut w, "Записать в клавиатуру");
    click(&mut w, "Не сейчас");
    settle(&mut w);
    let work = app(&w).work().unwrap();
    assert_eq!((work.draft.waiting(), work.draft.base().get(cell(0, CAPS))), (1, Some(0x39)));
    assert_eq!(store.backups("qk75").len(), 1, "only the original");
}

#[test]
fn a_second_role_is_one_click_away() {
    let (mut w, _store) = open(Model::Qk61V2, "ui-hold");
    click(&mut w, "Клавиши");
    click(&mut w, "Caps");
    // The first "Ctrl" button after the keyboard's own keys belongs to "when held".
    let buttons: Vec<_> = w.get_all_by_label("Ctrl").map(|n| n.rect()).collect();
    let toggle = buttons.iter().copied().filter(|r| r.top() > 450.0).min_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
    press_at(&mut w, toggle.center());
    let code = app(&w).work().unwrap().draft.code(cell(0, CAPS));
    assert_eq!(Codec { version: 12 }.decode(code), Action::HoldMod { mods: CTRL, key: 0x39 });
}

fn press_at(w: &mut Window, at: Pos2) {
    w.event(Event::PointerMoved(at));
    button(w, at, true);
    w.step();
    button(w, at, false);
    settle(w);
}

fn button(w: &mut Window, pos: Pos2, pressed: bool) {
    w.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
}

#[test]
fn dragging_a_key_onto_another_swaps_them_and_undo_brings_them_back() {
    let (mut w, _store) = open(Model::Qk61V2, "ui-drag");
    click(&mut w, "Клавиши");
    // The picker below has the same letters, the big keyboard comes first.
    let key = |name| w.get_all_by_label(name).next().unwrap().rect().center();
    let (q, g) = (key("Q"), key("G"));
    w.event(Event::PointerMoved(q));
    w.step();
    button(&mut w, q, true);
    w.step();
    for n in 1..=8 {
        w.event(Event::PointerMoved(q.lerp(g, n as f32 / 8.0)));
        w.step();
    }
    button(&mut w, g, false);
    settle(&mut w);
    let codes = |w: &Window| {
        let d = &app(w).work().unwrap().draft;
        (d.code(cell(0, 2 * 16 + 1)), d.code(cell(0, 3 * 16 + 5)))
    };
    assert_eq!(codes(&w), (0x0A, 0x14));
    click(&mut w, "Отменить последнее");
    assert_eq!(codes(&w), (0x14, 0x0A));
}

#[test]
fn a_key_can_be_set_by_pressing_it() {
    let (mut w, _store) = open(Model::Qk61V2, "ui-press");
    click(&mut w, "Клавиши");
    click(&mut w, "Caps");
    let code = |w: &Window| app(w).work().unwrap().draft.code(cell(0, CAPS));

    click(&mut w, "Задать нажатием");
    w.key_press(eframe::egui::Key::F5);
    settle(&mut w);
    assert_eq!(code(&w), 0x3E);

    click(&mut w, "Задать нажатием");
    w.key_press_modifiers(Modifiers::CTRL | Modifiers::SHIFT, eframe::egui::Key::Escape);
    settle(&mut w);
    assert_eq!(Codec { version: 12 }.decode(code(&w)), Action::Combo { mods: CTRL | SHIFT, key: 0x29 });

    // Right Alt alone, then right Alt together with a letter.
    use eframe::egui::Key;
    click(&mut w, "Задать нажатием");
    w.key_down(Key::AltRight);
    w.step();
    w.key_up(Key::AltRight);
    settle(&mut w);
    assert_eq!(code(&w), 0xE6);
    click(&mut w, "Задать нажатием");
    w.key_down(Key::AltRight);
    w.step();
    w.key_press(Key::E);
    settle(&mut w);
    assert_eq!(Codec { version: 12 }.decode(code(&w)), Action::Combo { mods: ALT | RIGHT, key: 0x08 });
}

#[test]
fn light_changes_reach_the_keyboard_at_once() {
    let (mut w, _store) = open(Model::Qk61V1, "ui-light");
    let before = app(&w).work().unwrap().draft.base().light.unwrap();
    click(&mut w, "Спокойные");
    click(&mut w, "Чистый цвет");
    let work = app(&w).work().unwrap();
    let after = work.draft.base().light.unwrap();
    assert_ne!(before.effect, after.effect);
    assert_eq!(work.board.effect(after.effect), crate::board::Fx::Solid);
    assert_eq!(work.draft.light_edits(), (None, None));
}

#[test]
fn a_mode_the_keyboard_does_not_know_plays_only_on_the_screen() {
    let (mut w, _store) = open(Model::Qk61V2, "ui-trial");
    let before = app(&w).work().unwrap().draft.light();
    click(&mut w, "Игры");
    click(&mut w, "Змейка");
    let effect = |w: &Window| {
        let app = app(w);
        Source::of(app.light.keys(app.work().unwrap()).effect)
    };
    assert!(matches!(effect(&w), Source::Mode(_)));
    let work = app(&w).work().unwrap();
    assert_eq!((work.draft.light(), work.draft.light_edits()), (before, (None, None)), "nothing goes to the keyboard");
    click(&mut w, "Спокойные");
    click(&mut w, "Чистый цвет");
    assert!(effect(&w).is_factory());
    assert_ne!(app(&w).work().unwrap().draft.base().light, before);
}

#[test]
fn a_drawing_is_painted_with_the_mouse_and_kept() {
    let (mut w, store) = open_with(Example { model: Model::Qk61V2, fidoo: true }, "ui-paint");
    click(&mut w, "Рисунки");
    click(&mut w, "Чистый лист");
    let work = app(&w).work().unwrap();
    assert_eq!(work.draft.base().light.unwrap().effect, Source::Drawing(0).number(), "the keyboard shows the drawing");
    let key = |name| w.get_all_by_label(name).next().unwrap().rect().center();
    let (q, r, s) = (key("Q"), key("R"), key("S"));
    w.event(Event::PointerMoved(q));
    w.step();
    button(&mut w, q, true);
    w.step();
    w.event(Event::PointerMoved(r));
    w.step();
    button(&mut w, r, false);
    settle(&mut w);
    let painted = |w: &Window| {
        let picture = app(w).work().unwrap().drawing(0).unwrap().picture;
        (0..61).filter(|i| picture.get(*i) == Some([255, 0, 0])).collect::<Vec<_>>()
    };
    assert_eq!(painted(&w), [15, 16, 17, 18], "Q W E R, although the mouse jumped");
    press_at(&mut w, s);
    assert_eq!(painted(&w).len(), 5);
    click(&mut w, "Отменить");
    click(&mut w, "Отменить");
    assert!(painted(&w).is_empty());
    click(&mut w, "Буквы");
    click(&mut w, "Волна");
    click(&mut w, "Готово");
    assert!(app(&w).light.easel.is_none());
    wait(&mut w, |_| store.drawings("qk61-v2")[0].as_ref().is_some_and(|d| d.picture.motion == 3));
    assert_eq!(painted(&w).len(), 26);
}

#[test]
fn a_deleted_drawing_leaves_the_keys() {
    let (mut w, store) = open(Model::Qk75, "ui-delete");
    let before = app(&w).work().unwrap().draft.light();
    click(&mut w, "Рисунки");
    click(&mut w, "Закат");
    click(&mut w, "Удалить");
    assert!(app(&w).work().unwrap().drawing(0).is_some(), "one click only asks");
    click(&mut w, "Точно удалить");
    let work = app(&w).work().unwrap();
    assert_eq!((work.drawing(0), work.draft.light()), (None, before));
    assert_eq!(Some(app(&w).light.keys(work)), before);
    wait(&mut w, |_| store.drawings("qk75").iter().all(Option::is_none));
}

const FIDOO: Example = Example { model: Model::Qk61V2, fidoo: true };

#[test]
fn closing_the_window_at_once_loses_nothing() {
    let (mut w, store) = open_with(FIDOO, "ui-close");
    click(&mut w, "Рисунки");
    click(&mut w, "Неон");
    assert_eq!(store.drawings("qk61-v2")[0], None, "it waits for the user to stop");
    w.state_mut().as_mut().unwrap().finish();
    assert!(store.drawings("qk61-v2")[0].is_some());
}

#[test]
fn drawings_that_the_keyboard_does_not_have_are_offered_to_it() {
    let (mut w, store) = open_with(FIDOO, "ui-unsent");
    click(&mut w, "Рисунки");
    click(&mut w, "Неон");
    assert!(app(&w).work().unwrap().unsent().is_empty(), "with a link it goes there at once");
    w.state_mut().as_mut().unwrap().finish();

    // The same store with another keyboard.
    let mut w = open_in(FIDOO, &store);
    assert_eq!(app(&w).work().unwrap().unsent(), [0]);
    click(&mut w, "Записать в клавиатуру");
    wait(&mut w, |a| a.work().unwrap().unsent().is_empty());
    assert!(w.query_by_label("Записать").is_none(), "no question, because the keymap stays as it is");
    assert!(app(&w).work().unwrap().drawing(0).is_some());
}

/// A window for a keyboard whose firmware may have been changed since the copy was made.
fn after_flashing(example: Example, name: &str, was: Example, caps: Option<u16>) -> (Window, Store) {
    let (w, store) = open_with(was, name);
    let mut copy = app(&w).work().unwrap().draft.base().clone();
    drop(w);
    if let Some(code) = caps {
        copy.put(cell(0, CAPS), code);
    }
    let path = store.backup(&copy).unwrap();
    let mut settings = store.settings();
    settings.flashing = Some(Flashing { copy: path, since: now(), new_firmware: false, all: None });
    store.save_settings(&settings).unwrap();
    (open_in(example, &store), store)
}

#[test]
fn a_keymap_lost_by_flashing_comes_back_after_a_question() {
    let factory = Example { fidoo: false, ..FIDOO };
    let (mut w, store) = after_flashing(FIDOO, "ui-lost", factory, Some(0x29));
    let caps = |w: &Window| app(w).work().unwrap().draft.base().get(cell(0, CAPS));
    assert_eq!(caps(&w), Some(0x39), "nothing is written before the answer");
    assert_eq!(store.settings().flashing, None);
    click(&mut w, "Вернуть");
    wait(&mut w, |a| a.work().unwrap().draft.waiting() == 0);
    assert_eq!(caps(&w), Some(0x29));
}

#[test]
fn flashing_that_loses_nothing_asks_nothing() {
    let factory = Example { fidoo: false, ..FIDOO };
    let (w, store) = after_flashing(FIDOO, "ui-kept", factory, None);
    assert!(w.query_by_label("Вернуть").is_none());
    assert_eq!((app(&w).work().unwrap().draft.waiting(), store.settings().flashing), (0, None));
    // The cable was only plugged in again, so the app goes on waiting.
    let (w, store) = after_flashing(factory, "ui-waits", factory, None);
    assert!(w.query_by_label("Вернуть").is_none());
    assert!(store.settings().flashing.is_some());
}

#[test]
fn firmware_that_cannot_talk_through_the_dongle_is_offered_the_newer_one() {
    let (mut w, _store) = open_with(FIDOO, "ui-newer");
    w.set_size(eframe::egui::vec2(1160.0, 1500.0));
    let offer = "К программе прилагается сборка новее: с ней настройки меняются и через донгл, без кабеля.";
    let a = w.state_mut().as_mut().unwrap();
    let mut fidoo = a.work_mut().draft.base().fidoo.unwrap();
    fidoo.build = crate::firmware::own_date();
    a.work_mut().draft.refresh(fidoo);
    a.go(Page::Device);
    settle(&mut w);
    assert!(w.query_by_label(offer).is_none());
    // The first builds with another protocol have the same date.
    fidoo.protocol = 1;
    w.state_mut().as_mut().unwrap().work_mut().draft.refresh(fidoo);
    settle(&mut w);
    assert!(w.query_by_label(offer).is_some());
}

#[test]
fn a_newer_firmware_is_offered_on_every_page_until_the_user_says_later() {
    let (mut w, store) = open_with(FIDOO, "ui-news");
    let news = "Для клавиатуры есть новая прошивка Fidoo";
    assert!(w.query_by_label(news).is_none());
    let old = |w: &mut Window| {
        let work = w.state_mut().as_mut().unwrap().work_mut();
        let mut fidoo = work.draft.base().fidoo.unwrap();
        fidoo.build = [26, 12, 20];
        work.draft.refresh(fidoo);
        settle(w);
    };
    old(&mut w);
    assert!(w.query_by_label(news).is_some());
    click(&mut w, "Обновить");
    wait(&mut w, |a| matches!(stage(a), Some(Stage::Opening { .. })));
    click(&mut w, "Отмена");
    wait(&mut w, |a| a.device.install.is_none());
    old(&mut w);
    click(&mut w, "Позже");
    assert!(w.query_by_label(news).is_none());
    assert_eq!(store.settings().later, Some(crate::firmware::own_date()));
}

const INSTALL: &str = "Это QK61 V2, установить";

#[test]
fn nothing_opens_before_the_firmware_is_in() {
    let (store, factory) = (temporary("ui-first"), Example { fidoo: false, ..FIDOO });
    let mut w = open_in(factory, &store);
    let tabs = |w: &Window| ["Подсветка", "Клавиши", "Настройки"].map(|t| w.query_by_label(t).is_some());
    assert_eq!(tabs(&w), [false; 3]);
    assert!(w.query_by_label(INSTALL).is_some());
    // Language and version can be had all the same, and the same click leads back.
    click(&mut w, "О программе");
    assert!(w.query_by_label(INSTALL).is_none() && w.query_by_label("Язык").is_some());
    click(&mut w, "О программе");

    click(&mut w, INSTALL);
    wait(&mut w, |a| matches!(stage(a), Some(Stage::Opening { .. })));
    click(&mut w, "Отмена");
    wait(&mut w, |a| a.device.install.is_none());
    assert_eq!(tabs(&w), [false; 3], "whoever cancels is still at the beginning");

    click(&mut w, INSTALL);
    wait(&mut w, |a| stage(a) == Some(&Stage::Done));
    click(&mut w, "Готово");
    wait(&mut w, |a| a.device.install.is_none());
    assert_eq!(tabs(&w), [true; 3]);
    assert!(store.settings().open);
    drop(w);
    // Whoever goes back to the factory's firmware knows ours and is not locked out.
    assert_eq!(tabs(&open_in(factory, &store)), [true; 3]);
}

#[test]
fn only_a_qk61_v2_has_to_take_the_firmware() {
    for (model, name) in [(Model::Qk61V1, "ui-first-v1"), (Model::Qk75, "ui-first-75")] {
        let w = open_in(Example { model, fidoo: false }, &temporary(name));
        assert!(w.query_by_label(INSTALL).is_none() && w.query_by_label("Настройки").is_some(), "{name}");
    }
    // The first QK61 may have the same USB id.
    let store = temporary("ui-first-same");
    let mut w = open_in(Example { model: Model::Qk61V2, fidoo: false }, &store);
    click(&mut w, "У меня первая QK61");
    assert!(w.query_by_label(INSTALL).is_none() && w.query_by_label("Настройки").is_some());
    assert!(store.settings().open);
}

/// Those who have gone back with an older version of the app.
#[test]
fn a_copy_with_the_firmware_in_it_opens_the_app_too() {
    let (w, store) = open_with(FIDOO, "ui-first-copy");
    store.backup(app(&w).work().unwrap().draft.base()).unwrap();
    drop(w);
    store.save_settings(&Settings::default()).unwrap();
    let w = open_in(Example { fidoo: false, ..FIDOO }, &store);
    assert!(w.query_by_label(INSTALL).is_none());
}

#[test]
fn saving_a_copy_by_hand_closes_nothing() {
    let (mut w, store) = open_with(FIDOO, "ui-copy");
    device_page(&mut w);
    let before = store.backups("qk61-v2").len();
    click(&mut w, "Сохранить копию");
    let limit = Instant::now() + Duration::from_secs(10);
    while w.query_by_label("Копия сохранена").is_none() {
        assert!(Instant::now() < limit, "nobody says that the copy is there");
        w.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(store.backups("qk61-v2").len(), before + 1);
    assert!(app(&w).work().is_some(), "the keyboard is still on the screen");
}

/// The thread has got stuck, or the system keeps the answer of the keyboard to itself.
#[test]
fn a_keyboard_that_does_not_answer_does_not_hold_up_the_installation() {
    let (mut w, store) = open(Model::Qk61V2, "ui-mute");
    let ((orders, _queue), (_sink, events)) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
    w.state_mut().as_mut().unwrap().worker = Worker { orders, events, screen: Screen::default(), closing: Default::default() };
    device_page(&mut w);
    say_it_is_a_v2(&mut w);
    click(&mut w, "Установить прошивку Fidoo");
    wait(&mut w, |a| stage(a) == Some(&Stage::Copying));
    wait(&mut w, |a| matches!(stage(a), Some(Stage::Opening { .. })));
    assert!(store.settings().flashing.unwrap().copy.is_file());
}

fn stage(a: &App) -> Option<&Stage> {
    a.device.install.as_ref().map(|j| &j.stage)
}

/// Opens the page of the keyboard with all its sections on the screen and says which keyboard it is.
fn device_page(w: &mut Window) {
    w.set_size(eframe::egui::vec2(1160.0, 1500.0));
    w.state_mut().as_mut().unwrap().go(Page::Device);
    settle(w);
}

/// The same switch stands above both firmwares.
fn say_it_is_a_v2(w: &mut Window) {
    w.get_all_by_label("У меня именно QK61 V2").next().unwrap().click();
    settle(w);
}

#[test]
fn one_click_installs_the_firmware_and_brings_everything_back() {
    let (mut w, store) = open(Model::Qk61V2, "ui-install");
    let mine = |w: &Window| app(w).work().unwrap().draft.base().get(cell(0, CAPS));
    w.state_mut().as_mut().unwrap().work_mut().draft.set(&[(cell(0, CAPS), 0x29)]);
    settle(&mut w);
    click(&mut w, "Записать в клавиатуру");
    click(&mut w, "Записать");
    wait(&mut w, |a| a.work().unwrap().draft.waiting() == 0);
    assert_eq!(mine(&w), Some(0x29));
    let copies = store.backups("qk61-v2").len();
    let light = app(&w).work().unwrap().draft.base().light;

    device_page(&mut w);
    click(&mut w, "Установить прошивку Fidoo");
    assert_eq!(stage(app(&w)), None, "first the user says which keyboard it is");
    say_it_is_a_v2(&mut w);
    click(&mut w, "Установить прошивку Fidoo");
    wait(&mut w, |a| matches!(stage(a), Some(Stage::Opening { .. })));
    assert_eq!(store.backups("qk61-v2").len(), copies + 1);
    assert!(store.settings().flashing.unwrap().copy.is_file());
    wait(&mut w, |a| stage(a) == Some(&Stage::Writing));
    assert!(w.query_by_label("Отмена").is_none(), "half a firmware is none");
    wait(&mut w, |a| stage(a) == Some(&Stage::Done));
    let base = app(&w).work().unwrap().draft.base();
    assert!(base.fidoo.is_some());
    assert_eq!((mine(&w), base.light.map(|l| l.hue), store.settings().flashing), (Some(0x29), light.map(|l| l.hue), None));
    assert!(w.query_by_label("Вернуть").is_none(), "nobody is asked about their own keymap");
    click(&mut w, "Готово");
    wait(&mut w, |a| a.device.install.is_none());
}

#[test]
fn the_firmware_can_be_left_alone_until_the_loader_opens() {
    let (mut w, store) = open_with(FIDOO, "ui-cancel");
    device_page(&mut w);
    click(&mut w, "0.0.2");
    click(&mut w, "Вернуть заводскую прошивку");
    wait(&mut w, |a| matches!(stage(a), Some(Stage::Opening { .. })));
    assert!(w.query_by_label("Заводская прошивка 0.0.2").is_some());
    click(&mut w, "Отмена");
    wait(&mut w, |a| a.device.install.is_none());
    assert_eq!((store.settings().flashing, app(&w).link), (None, Link::Cable));
    // The loader that has not been waited for any more does nothing.
    std::thread::sleep(Duration::from_millis(2100));
    settle(&mut w);
    assert!(app(&w).device.install.is_none() && app(&w).work().unwrap().draft.base().fidoo.is_some());
}

/// The example is unplugged and plugged in again, with this firmware and everything else as new.
fn replug(w: &mut Window, store: &Store, fidoo: bool) {
    let example = Example { model: Model::Qk61V2, fidoo };
    let worker = start(&w.ctx, Some(example), store);
    w.state_mut().as_mut().unwrap().worker = worker;
}

#[test]
fn a_keyboard_that_is_read_again_before_the_flashing_gets_the_newer_keymap_back() {
    let (mut w, store) = open(Model::Qk61V2, "ui-again");
    let caps = |w: &Window| app(w).work().unwrap().draft.base().get(cell(0, CAPS));
    w.state_mut().as_mut().unwrap().work_mut().draft.set(&[(cell(0, CAPS), 0x29)]);
    settle(&mut w);
    click(&mut w, "Записать в клавиатуру");
    click(&mut w, "Записать");
    wait(&mut w, |a| a.work().unwrap().draft.waiting() == 0);
    device_page(&mut w);
    say_it_is_a_v2(&mut w);
    click(&mut w, "Установить прошивку Fidoo");
    wait(&mut w, |a| matches!(stage(a), Some(Stage::Opening { .. })));
    let copy = store.settings().flashing.unwrap().copy;
    // Somebody plugs the cable in without Esc, and the keymap has been changed in another program.
    replug(&mut w, &store, false);
    wait(&mut w, |a| a.work().unwrap().draft.base().get(cell(0, CAPS)) == Some(0x39));
    assert!(matches!(stage(app(&w)), Some(Stage::Opening { .. })) && w.query_by_label("Вернуть").is_none());
    assert_ne!(store.settings().flashing.unwrap().copy, copy);
    wait(&mut w, |a| stage(a) == Some(&Stage::Done));
    assert_eq!(caps(&w), Some(0x39));
}

#[test]
fn a_keyboard_that_comes_back_with_its_old_firmware_is_not_called_done() {
    let (mut w, store) = open(Model::Qk61V2, "ui-refused");
    device_page(&mut w);
    say_it_is_a_v2(&mut w);
    click(&mut w, "Установить прошивку Fidoo");
    wait(&mut w, |a| stage(a) == Some(&Stage::Writing));
    w.state_mut().as_mut().unwrap().device.install.as_mut().unwrap().turn(Stage::Returning);
    replug(&mut w, &store, false);
    wait(&mut w, |a| matches!(stage(a), Some(Stage::Failed(_))));
    click(&mut w, "Ещё раз");
    assert!(matches!(stage(app(&w)), Some(Stage::Opening { .. })));
    wait(&mut w, |a| stage(a) == Some(&Stage::Done));
}

#[test]
fn every_page_of_every_keyboard_draws() {
    let all = [(Model::Qk61V1, false), (Model::Qk61V2, false), (Model::Qk61V2, true), (Model::Qk75, true)];
    for (model, fidoo) in all {
        let name = &format!("ui-{model:?}-{fidoo}");
        let (mut w, _store) = open_with(Example { model, fidoo }, name);
        for page in [Page::Light, Page::Keys, Page::Macros, Page::Presets, Page::Device, Page::About] {
            w.state_mut().as_mut().unwrap().go(page);
            settle(&mut w);
        }
        w.state_mut().as_mut().unwrap().go(Page::Keys);
        settle(&mut w);
        let keys = Board::new(model).keys.len();
        assert!(w.get_all_by_role(Role::Button).count() > keys, "{name} shows its keys");
        for group in ["Стрелки, F13+", "Звук, система", "Мышь", "Подсветка", "Слои", "Связь", "Макросы"] {
            let tab = w.get_all_by_label(group).last();
            if let Some(tab) = tab {
                tab.click();
            }
            settle(&mut w);
        }
    }
}

/// Everything about the keyboard that a preset is for.
fn state(w: &Window) -> (Vec<Vec<u16>>, Vec<u8>, Option<Light>, Option<Light>) {
    let base = app(w).work().unwrap().draft.base();
    (base.layers.clone(), base.macros.clone(), base.light, base.lamp)
}

/// Puts a preset on by its card and waits until the keyboard has it.
fn put_on(w: &mut Window, name: &str) {
    click(w, name);
    wait(w, |a| !a.is_writing() && a.work().unwrap().draft.waiting() == 0);
}

/// Saves the present state under a name, starting on any page.
fn save_preset(w: &mut Window, name: &str) {
    w.state_mut().as_mut().unwrap().go(Page::Presets);
    settle(w);
    click(w, "Сохранить как пресет");
    w.event(Event::Text(name.into()));
    w.step();
    w.key_press(eframe::egui::Key::Enter);
    settle(w);
}

#[test]
fn a_preset_brings_back_keys_and_lights_and_nothing_gets_lost_on_the_way() {
    let (mut w, store) = open_with(FIDOO, "ui-presets");
    let first = state(&w);
    save_preset(&mut w, "Работа");
    assert_eq!(app(&w).work().unwrap().presets.list[0].name, "Работа");

    // Another light, another key.
    w.state_mut().as_mut().unwrap().go(Page::Light);
    settle(&mut w);
    click(&mut w, "Игры");
    click(&mut w, "Змейка");
    click(&mut w, "Клавиши");
    click(&mut w, "Caps");
    click(&mut w, "Esc, отмена");
    click(&mut w, "Записать в клавиатуру");
    click(&mut w, "Записать");
    wait(&mut w, |a| a.work().unwrap().draft.waiting() == 0);
    let second = state(&w);
    assert_ne!((&first.0, first.2), (&second.0, second.2));

    w.state_mut().as_mut().unwrap().go(Page::Presets);
    settle(&mut w);
    assert!(w.query_by_label("Обновить").is_some(), "the preset is another one than the keyboard now");
    let copies = store.backups("qk61-v2").len();
    put_on(&mut w, "Работа");
    assert!(state(&w) == first, "everything is as it was saved");
    assert_eq!(store.backups("qk61-v2").len(), copies + 1, "the keymap in between has got a copy");
    put_on(&mut w, "Как было");
    assert!(state(&w) == second, "what no preset had is not lost");
    for name in ["Работа", "Как было", "Работа"] {
        put_on(&mut w, name);
    }
    assert!(state(&w) == first);
    assert_eq!(store.backups("qk61-v2").len(), copies + 1, "one copy of each keymap is enough");

    // They are there the next time as well.
    w.state_mut().as_mut().unwrap().finish();
    let w = open_in(FIDOO, &store);
    let presets = &app(&w).work().unwrap().presets;
    assert_eq!((presets.list.len(), presets.last, presets.before.is_some()), (1, Some(0), true));
}

#[test]
fn the_keyboard_with_the_factory_firmware_has_presets_too() {
    for model in [Model::Qk61V1, Model::Qk75] {
        let (mut w, _store) = open(model, &format!("ui-presets-{model:?}"));
        let first = state(&w);
        save_preset(&mut w, "Один");
        w.state_mut().as_mut().unwrap().go(Page::Light);
        settle(&mut w);
        click(&mut w, "Спокойные");
        click(&mut w, "Чистый цвет");
        assert_ne!(state(&w).2, first.2);
        // A light alone needs no write, and the shortcut works on every page.
        w.key_press_modifiers(Modifiers::COMMAND, eframe::egui::Key::Num1);
        settle(&mut w);
        assert!(!app(&w).is_writing());
        assert_eq!(state(&w), first);
        w.key_press_modifiers(Modifiers::COMMAND, eframe::egui::Key::Num2);
        settle(&mut w);
        assert!(state(&w) == first, "there is no second one");
    }
}

#[test]
fn a_preset_brings_its_drawing_and_leaves_the_others_alone() {
    let (mut w, _store) = open_with(FIDOO, "ui-preset-drawing");
    click(&mut w, "Рисунки");
    click(&mut w, "Закат");
    click(&mut w, "Готово");
    save_preset(&mut w, "С рисунком");
    let sunset = app(&w).work().unwrap().drawing(0).unwrap().clone();
    // The drawing changes after that.
    let work = w.state_mut().as_mut().unwrap().work_mut();
    let mut other = sunset.clone();
    other.picture.set(0, Some([1, 2, 3]));
    work.drawings[0] = Some(other.clone());
    settle(&mut w);
    put_on(&mut w, "С рисунком");
    let work = app(&w).work().unwrap();
    assert_eq!(work.drawing(0), Some(&other), "the user's own list keeps the new version");
    assert_eq!(work.drawing(1), Some(&sunset));
    assert_eq!(work.draft.base().light.unwrap().effect, Source::Drawing(1).number());
    assert_eq!(work.draft.base().picture(1), sunset.picture.bytes(61), "the keyboard has it too");
    put_on(&mut w, "Как было");
    assert_eq!(app(&w).work().unwrap().draft.base().light.unwrap().effect, Source::Drawing(0).number());

    // With all places taken a drawing goes only if a preset keeps it.
    let work = w.state_mut().as_mut().unwrap().work_mut();
    for (n, place) in work.drawings.iter_mut().enumerate() {
        let mut d = other.clone();
        d.picture.set(1, Some([n as u8 + 1, 0, 0]));
        *place = Some(d);
    }
    let full = work.drawings.clone();
    settle(&mut w);
    click(&mut w, "С рисунком");
    assert_eq!(app(&w).work().unwrap().drawings, full);
}

#[test]
fn presets_are_renamed_updated_and_deleted_on_their_cards() {
    let (mut w, store) = open(Model::Qk61V2, "ui-preset-cards");
    save_preset(&mut w, "");
    let names = |w: &Window| app(w).work().unwrap().presets.list.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&w), ["Пресет 1"], "without a name of its own it keeps the one it came with");
    click(&mut w, "Переименовать");
    w.event(Event::Text("Дом".into()));
    w.step();
    w.key_press(eframe::egui::Key::Enter);
    settle(&mut w);
    assert_eq!(names(&w), ["Дом"]);
    click(&mut w, "Переименовать");
    w.event(Event::Text("Нет".into()));
    w.step();
    w.key_press(eframe::egui::Key::Escape);
    settle(&mut w);
    assert_eq!(names(&w), ["Дом"], "Esc leaves the name alone");

    w.state_mut().as_mut().unwrap().go(Page::Light);
    settle(&mut w);
    click(&mut w, "Спокойные");
    click(&mut w, "Чистый цвет");
    w.state_mut().as_mut().unwrap().go(Page::Presets);
    settle(&mut w);
    let light = state(&w).2;
    assert_ne!(store.presets("qk61-v2").list[0].all.light, light);
    click(&mut w, "Обновить");
    assert_eq!(store.presets("qk61-v2").list[0].all.light, light);
    assert!(w.query_by_label("Обновить").is_none());

    click(&mut w, "Удалить");
    assert_eq!(names(&w).len(), 1, "one click only asks");
    click(&mut w, "Точно удалить");
    assert!(names(&w).is_empty());
    assert!(store.presets("qk61-v2").list.is_empty());
}

#[test]
fn without_a_link_a_preset_waits_in_the_draft() {
    let (mut w, _store) = open(Model::Qk75, "ui-preset-offline");
    save_preset(&mut w, "Дом");
    let before = state(&w);
    let work = w.state_mut().as_mut().unwrap().work_mut();
    work.presets.list[0].all.layers[0][usize::from(CAPS)] = 0x29;
    w.state_mut().as_mut().unwrap().link = Link::Nothing;
    settle(&mut w);
    click(&mut w, "Дом");
    let work = app(&w).work().unwrap();
    assert!(state(&w) == before && !app(&w).is_writing(), "nothing is written");
    assert_eq!(work.draft.key_edits(), [(cell(0, CAPS), 0x29)]);
}

#[test]
fn flashing_loses_neither_the_light_nor_the_times() {
    // The keyboard comes back with everything as new.
    let (mut w, store) = open_with(FIDOO, "ui-flash-light");
    click(&mut w, "Игры");
    click(&mut w, "Змейка");
    let a = w.state_mut().as_mut().unwrap();
    let mut fidoo = a.work_mut().draft.base().fidoo.unwrap();
    (fidoo.dark, fidoo.sleep, fidoo.mac) = (7, 0, Some(true));
    a.work_mut().draft.refresh(fidoo);
    let light = state(&w).2;
    let all = app(&w).now(app(&w).work().unwrap(), String::new());
    let mut copy = app(&w).work().unwrap().draft.base().clone();
    drop(w);
    copy.fidoo.as_mut().unwrap().build = [26, 1, 1];
    let path = store.backup(&copy).unwrap();
    let mut settings = store.settings();
    settings.flashing = Some(Flashing { copy: path, since: now(), new_firmware: false, all: Some(Box::new(all)) });
    store.save_settings(&settings).unwrap();
    let mut w = open_in(FIDOO, &store);
    wait(&mut w, |a| a.settings.flashing.is_none());
    let base = app(&w).work().unwrap().draft.base();
    let f = base.fidoo.unwrap();
    assert_eq!((base.light, f.dark, f.sleep, f.mac), (light, 7, 0, Some(true)));
}

#[test]
fn the_mode_for_windows_or_the_mac_is_one_click_away() {
    let (mut w, _store) = open_with(FIDOO, "ui-mode");
    click(&mut w, "Клавиши");
    let mode = |w: &Window| app(w).work().unwrap().draft.base().fidoo.unwrap().mac;
    assert_eq!(mode(&w), Some(false));
    click(&mut w, "Включить режим Mac");
    assert_eq!(mode(&w), Some(true));
    click(&mut w, "Включить режим Windows");
    assert_eq!(mode(&w), Some(false));
    // The factory's firmware does not tell its mode.
    let (mut w, _store) = open(Model::Qk61V2, "ui-no-mode");
    click(&mut w, "Клавиши");
    assert!(w.query_by_label("Включить режим Mac").is_none());
}

#[test]
fn a_shortcut_that_goes_into_a_macro_does_not_switch_presets() {
    let (mut w, _store) = open(Model::Qk61V2, "ui-preset-macro");
    save_preset(&mut w, "Дом");
    // This is how Windows and Linux tell that Ctrl is down.
    let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
    click(&mut w, "Макросы");
    click(&mut w, "Клавишу");
    // The macro has a key already, and the new one comes last.
    w.get_all_by_label("Задать нажатием").last().unwrap().click();
    settle(&mut w);
    w.key_press_modifiers(ctrl, eframe::egui::Key::Num1);
    settle(&mut w);
    let work = app(&w).work().unwrap();
    assert!(work.presets.before.is_none(), "the preset has been left alone");
    let steps = crate::macros::decode(work.draft.macros(), 16);
    assert_eq!(steps[0].last(), Some(&crate::macros::Step::Tap { mods: 1, key: 0x1E }));
    // Now that the key is caught, the same shortcut puts the preset on, and the new macro stays at hand.
    w.key_press_modifiers(ctrl, eframe::egui::Key::Num1);
    settle(&mut w);
    let work = app(&w).work().unwrap();
    assert!(work.presets.before.is_some() && work.draft.macro_edit().is_none());
}

#[test]
fn a_newer_version_of_the_app_lights_up_a_button() {
    use crate::update::{State, Updater, stand_in};
    let (mut w, store) = open_with(FIDOO, "ui-update");
    assert!(w.query_by_label("Обновить").is_none());
    // The file has the right checksum, but it is no program, so the old one has to stay.
    let file = b"new".to_vec();
    let exe = stand_in::installed("ui-update");
    let page = stand_in::page("9.9.9", stand_in::sums(&file), file);
    w.state_mut().as_mut().unwrap().update = Updater::of(Some(page), Some(exe.clone()));
    wait(&mut w, |a| a.update.state != State::Quiet);
    let example = app(&w).demo;
    for (width, demo) in [(1080.0, example), (1160.0, example), (1080.0, None), (1160.0, None)] {
        w.state_mut().as_mut().unwrap().demo = demo;
        w.set_size(eframe::egui::vec2(width, 760.0));
        settle(&mut w);
        let button = w.get_by_label("Обновить").rect();
        let last = w.get_by_label("О программе").rect();
        assert!(button.left() > last.right() + 12.0, "{width}: {button:?} lies on {last:?}");
        assert!(button.right() < w.get_by_label("Свернуть").rect().left());
    }
    w.state_mut().as_mut().unwrap().demo = example;
    settle(&mut w);
    click(&mut w, "Обновить");
    wait(&mut w, |a| matches!(a.update.state, State::Newer(_)));
    settle(&mut w);
    assert!(w.query_by_label_contains("Программа не обновилась").is_some());
    assert_eq!(std::fs::read(&exe).unwrap(), b"old");

    // Whoever does not want to hear of new versions is left alone.
    w.state_mut().as_mut().unwrap().go(Page::About);
    settle(&mut w);
    click(&mut w, "Не искать");
    wait(&mut w, |_| store.settings().alone);
}

/// Puts a light on as a click on its miniature does.
fn light_up(w: &mut Window, id: &str) {
    let n = crate::engine::MODES.iter().position(|m| m.id == id).unwrap() as u8;
    let app = w.state_mut().as_mut().unwrap();
    app.show_mode(Source::Mode(n));
    settle(w);
}

fn press(w: &mut Window, key: Key) {
    for pressed in [true, false] {
        w.event(Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: Modifiers::NONE });
        w.step();
    }
}

#[test]
fn a_game_is_steered_with_the_keys_alone() {
    let (mut w, _store) = open_with(FIDOO, "ui-game");
    light_up(&mut w, "snake");
    assert!(w.query_by_label_contains("поворачивают змейку").is_some());
    assert!(w.query_by_label_contains("Программа для этого не нужна").is_some());
    // The letters go to the game and to nothing else in the window.
    for key in [Key::W, Key::A, Key::S, Key::D] {
        press(&mut w, key);
    }
    let work = app(&w).work().unwrap();
    assert!(work.presets.before.is_none() && !app(&w).light.on_air);

    // A firmware from before cannot do that yet.
    let work = w.state_mut().as_mut().unwrap().work_mut();
    let mut fidoo = work.draft.base().fidoo.unwrap();
    fidoo.build = [26, 12, 25];
    work.draft.refresh(fidoo);
    settle(&mut w);
    assert!(w.query_by_label_contains("только на экране").is_some());
    light_up(&mut w, "aurora");
    assert!(w.query_by_label_contains("Играйте сами").is_none());
}

#[test]
fn the_equaliser_listens_until_it_is_told_not_to() {
    let (mut w, store) = open_with(FIDOO, "ui-sound");
    let listens = |w: &Window| app(w).light.live.is_some();
    light_up(&mut w, "equaliser");
    assert!(listens(&w) && app(&w).light.on_air);
    // Music goes on while the user looks at something else.
    w.state_mut().as_mut().unwrap().go(Page::Keys);
    settle(&mut w);
    assert!(listens(&w) && app(&w).light.on_air);
    w.state_mut().as_mut().unwrap().go(Page::Light);
    settle(&mut w);

    click(&mut w, "Не слушать");
    assert!(!listens(&w) && !app(&w).light.on_air);
    wait(&mut w, |_| store.settings().deaf);
    click(&mut w, "Слушать");
    assert!(listens(&w));
    light_up(&mut w, "cardio");
    assert!(!listens(&w) && !app(&w).light.on_air);
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

/// Lets go of a file over the window.
fn drop_file(w: &mut Window, path: &Path) {
    w.input_mut().dropped_files.push(Arc::new(Dropped(path.into())));
    settle(w);
}

/// Clicks in the window that lies over the page, which may have the same words.
fn tick(w: &mut Window, label: &str) {
    w.get_all_by_label(label).last().unwrap().click();
    settle(w);
}

/// Saves what has been picked, without the system's own window for files.
fn saved(w: &mut Window, store: &Store) -> PathBuf {
    assert!(app(w).sharing.is_some(), "the window is there");
    let path = store.dir().join("for a friend.json");
    w.state_mut().as_mut().unwrap().save_shared(&path);
    for _ in 0..30 {
        w.step();
    }
    assert!(app(w).sharing.is_none(), "the window goes away");
    path
}

fn let_it_write(w: &mut Window) {
    wait(w, |a| !a.is_writing() && a.work().unwrap().draft.waiting() == 0);
}

/// Opens a window whose keyboard has Esc instead of Caps Lock.
fn with_esc(name: &str) -> (Window, Store) {
    let (mut w, store) = open_with(FIDOO, name);
    w.state_mut().as_mut().unwrap().work_mut().draft.set(&[(cell(0, CAPS), 0x29)]);
    settle(&mut w);
    click(&mut w, "Записать в клавиатуру");
    click(&mut w, "Записать");
    let_it_write(&mut w);
    (w, store)
}

#[test]
fn layers_go_to_a_friend_in_a_file() {
    let (mut w, store) = with_esc("ui-share-keys");
    click(&mut w, "Клавиши");
    click(&mut w, "Поделиться");
    let file = saved(&mut w, &store);

    let (mut w, store) = open_with(FIDOO, "ui-share-keys-friend");
    click(&mut w, "Игры");
    click(&mut w, "Змейка");
    let before = state(&w);
    drop_file(&mut w, &file);
    assert!(state(&w) == before && app(&w).work().unwrap().draft.waiting() == 0, "nothing happens before the answer");
    click(&mut w, "Включить");
    let_it_write(&mut w);
    let after = state(&w);
    assert_eq!(after.0[0][CAPS as usize], 0x29);
    assert!((&after.1, after.2, after.3) == (&before.1, before.2, before.3), "only the keys have come");
    let copies = store.backups("qk61-v2").into_iter().map(|b| crate::store::read(&b.path).unwrap());
    assert!(copies.into_iter().any(|c: crate::draft::Snapshot| c.layers == before.0), "the old keymap has a copy");
    assert!(app(&w).shows_page(Page::Presets), "the way back is in sight");
    put_on(&mut w, "Как было");
    assert!(state(&w) == before);
}

#[test]
fn lighting_goes_without_the_keys() {
    let (mut w, store) = with_esc("ui-share-light");
    click(&mut w, "Игры");
    click(&mut w, "Змейка");
    let light = state(&w).2;
    click(&mut w, "Поделиться подсветкой");
    let file = saved(&mut w, &store);

    let (mut w, _store) = open_with(FIDOO, "ui-share-light-friend");
    w.state_mut().as_mut().unwrap().work_mut().draft.set(&[(cell(0, 2 * 16), 0x3E)]);
    settle(&mut w);
    let keys = state(&w).0;
    drop_file(&mut w, &file);
    click(&mut w, "Включить");
    let work = app(&w).work().unwrap();
    assert_eq!((state(&w).2, state(&w).0 == keys), (light, true));
    assert!(!app(&w).is_writing() && work.draft.waiting() == 1, "an edit that waits is neither written nor lost");

    // What such a card takes in later is still only a light.
    w.state_mut().as_mut().unwrap().go(Page::Light);
    settle(&mut w);
    click(&mut w, "Игры");
    click(&mut w, "Пинг-понг");
    w.state_mut().as_mut().unwrap().go(Page::Presets);
    settle(&mut w);
    click(&mut w, "Обновить");
    let kept = &app(&w).work().unwrap().presets.list[0];
    assert_ne!(kept.all.light, light);
    assert!(kept.parts().light && !kept.parts().layers.contains(&true) && !kept.parts().times);
}

#[test]
fn edits_that_wait_are_not_written_together_with_a_file() {
    let (mut w, store) = with_esc("ui-share-layer");
    click(&mut w, "Клавиши");
    click(&mut w, "Поделиться");
    for layer in ["Mac", "Fn Windows", "Fn Mac"] {
        tick(&mut w, layer);
    }
    let file = saved(&mut w, &store);

    let (mut w, _store) = open_with(FIDOO, "ui-share-layer-friend");
    w.state_mut().as_mut().unwrap().work_mut().draft.set(&[(cell(1, CAPS), 0x3E)]);
    settle(&mut w);
    let before = state(&w);
    drop_file(&mut w, &file);
    click(&mut w, "Включить");
    assert!(!app(&w).is_writing() && state(&w) == before);
    let draft = &app(&w).work().unwrap().draft;
    assert_eq!(draft.key_edits(), [(cell(0, CAPS), 0x29), (cell(1, CAPS), 0x3E)], "both wait for the button");
}

#[test]
fn macros_are_passed_on_only_when_asked_for() {
    let (mut w, store) = open_with(FIDOO, "ui-share-macro");
    w.state_mut().as_mut().unwrap().work_mut().draft.set(&[(cell(0, CAPS), 0x7701)]);
    settle(&mut w);
    click(&mut w, "Клавиши");
    let has_text = |path: &Path| {
        let p = crate::preset::open(path, &Board::new(Model::Qk61V2), false, Light::default()).unwrap();
        p.all.macros.windows(4).any(|x| x == b"Best")
    };
    click(&mut w, "Поделиться");
    let file = saved(&mut w, &store);
    assert!(!has_text(&file), "there may be a password in it");
    let (mut friend, _store) = open_with(FIDOO, "ui-share-macro-friend");
    drop_file(&mut friend, &file);
    click(&mut friend, "Включить");
    assert_eq!(app(&friend).work().unwrap().draft.code(cell(0, CAPS)), 0x39, "a key without its macro stays as it was");

    click(&mut w, "Поделиться");
    click(&mut w, "Макросы: 1");
    let file = saved(&mut w, &store);
    assert!(has_text(&file));
    drop_file(&mut friend, &file);
    click(&mut friend, "Включить");
    let_it_write(&mut friend);
    assert_eq!(state(&friend).0[0][CAPS as usize], 0x7701);
}

#[test]
fn a_file_is_refused_with_a_reason_or_kept_for_later() {
    let (mut w, store) = with_esc("ui-share-later");
    w.state_mut().as_mut().unwrap().go(Page::Presets);
    settle(&mut w);
    click(&mut w, "Поделиться");
    let file = saved(&mut w, &store);

    let (mut other, _store) = open(Model::Qk75, "ui-share-other");
    drop_file(&mut other, &file);
    assert!(app(&other).sharing.is_none());
    other.get_by_label("Файл от CIDOO QK61 V2, а у вас CIDOO QK75");
    let junk = store.dir().join("junk.json");
    std::fs::write(&junk, b"{}").unwrap();
    drop_file(&mut other, &junk);
    other.get_by_label("Файл не похож на настройки Fidoo");

    let (mut w, _store) = open_with(FIDOO, "ui-share-later-friend");
    let before = state(&w);
    drop_file(&mut w, &file);
    click(&mut w, "Отмена");
    let list = |w: &Window| app(w).work().unwrap().presets.list.len();
    assert!(app(&w).sharing.as_ref().is_none_or(|s| s.leaving) && list(&w) == 0);
    for _ in 0..30 {
        w.step();
    }
    drop_file(&mut w, &file);
    click(&mut w, "Только сохранить в пресеты");
    assert!(list(&w) == 1 && state(&w) == before && app(&w).shows_page(Page::Presets));
}
