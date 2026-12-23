//! Clicks through the real window code with the keyboard made of memory.

use crate::app::{App, Page};
use crate::board::{Board, Model};
use crate::draft::{Place, Spot};
use crate::keycodes::{ALT, Action, CTRL, Codec, RIGHT, SHIFT};
use crate::stage::Source;
use crate::store::{Flashing, Store, now, temporary};
use crate::ui::device::Kind;
use crate::worker::Example;
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};
use std::time::{Duration, Instant};

type Window = Harness<'static, Option<App>>;

fn open(model: Model, name: &str) -> (Window, Store) {
    open_with(Example { model, fidoo: false }, name)
}

fn open_with(example: Example, name: &str) -> (Window, Store) {
    let store = temporary(name);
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
    assert!(store.drawings("qk75").iter().all(Option::is_none));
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
    settings.flashing = Some(Flashing { copy: path, since: now(), new_firmware: false, factory: !example.fidoo });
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
fn the_steps_for_flashing_come_after_a_fresh_copy() {
    let (mut w, store) = open(Model::Qk61V2, "ui-steps");
    let copies = store.backups("qk61-v2").len();
    // All sections of the page have to be on the screen.
    w.set_size(eframe::egui::vec2(1160.0, 1500.0));
    let a = w.state_mut().as_mut().unwrap();
    a.go(Page::Device);
    a.device.has(Kind::Factory, "factory.bin");
    settle(&mut w);
    assert!(w.query_by_label("Показать файл").is_none());
    click(&mut w, "Сохранить копию и показать шаги");
    wait(&mut w, |a| a.settings.flashing.is_some());
    assert!(w.query_by_label("Показать файл").is_some());
    assert_eq!(store.backups("qk61-v2").len(), copies + 1);
    let flashing = store.settings().flashing.unwrap();
    assert!(flashing.factory && flashing.copy.is_file());
}

#[test]
fn every_page_of_every_keyboard_draws() {
    let all = [(Model::Qk61V1, false), (Model::Qk61V2, false), (Model::Qk61V2, true), (Model::Qk75, true)];
    for (model, fidoo) in all {
        let name = &format!("ui-{model:?}-{fidoo}");
        let (mut w, _store) = open_with(Example { model, fidoo }, name);
        for page in [Page::Light, Page::Keys, Page::Macros, Page::Device, Page::About] {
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
