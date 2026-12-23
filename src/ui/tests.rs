//! Clicks through the real window code with the keyboard made of memory.

use crate::app::{App, Page};
use crate::board::{Board, Model};
use crate::draft::{Place, Spot};
use crate::keycodes::{ALT, Action, CTRL, Codec, RIGHT, SHIFT};
use crate::store::{Store, temporary};
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};
use std::time::{Duration, Instant};

type Window = Harness<'static, Option<App>>;

fn open(model: Model, name: &str) -> (Window, Store) {
    let store = temporary(name);
    let for_app = store.clone();
    let mut w = Harness::builder().with_size([1160.0, 820.0]).build_ui_state(
        move |ui, state: &mut Option<App>| match state {
            // Fonts chosen here work from the next frame on.
            None => *state = Some(App::new(ui.ctx(), for_app.clone(), Some(model), None)),
            Some(app) => app.draw(ui),
        },
        None,
    );
    wait(&mut w, |a| a.work().is_some());
    (w, store)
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
fn every_page_of_every_keyboard_draws() {
    for (model, name) in [(Model::Qk61V1, "ui-v1"), (Model::Qk61V2, "ui-v2"), (Model::Qk75, "ui-75")] {
        let (mut w, _store) = open(model, name);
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
