#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod access;
mod app;
mod board;
mod demo;
mod draft;
mod drawing;
mod effects;
mod engine;
mod firmware;
mod hid;
mod i18n;
mod keycodes;
mod lamps;
mod loader;
mod log;
mod macros;
mod preset;
mod sound;
mod stage;
mod store;
mod ui;
mod update;
mod via;
mod worker;

use app::{App, Page, Shot};
use board::Board;
use eframe::egui;
use store::Store;
use worker::Example;

/// Everything still fits into a window of this size.
const SMALLEST: [f32; 2] = [1080.0, 700.0];

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    // A running version asks a new one for this before it steps aside.
    if args.iter().any(|a| a == "--version") {
        println!("{}", update::Version::own());
        return Ok(());
    }
    if args.iter().any(|a| a == "--update") {
        let done = update::by_hand();
        println!("{}", done.as_ref().unwrap_or_else(|e| e));
        std::process::exit(done.is_err() as i32);
    }
    update::tidy();
    let after = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str);
    let fidoo = args.iter().any(|a| a == "--fidoo");
    let demo = after("--demo").and_then(Board::by_id).map(|model| Example { model, fidoo });
    let shot = after("--shot").map(|file| Shot {
        file: file.into(),
        page: match after("--page") {
            Some("keys") => Page::Keys,
            Some("macros") => Page::Macros,
            Some("presets") => Page::Presets,
            Some("device") => Page::Device,
            Some("about") => Page::About,
            _ => Page::Light,
        },
        select: after("--select").and_then(|n| n.parse().ok()),
        ask: args.iter().any(|a| a == "--ask"),
        effect: after("--effect").and_then(|n| n.parse().ok()),
        lamp: after("--lamp").and_then(|n| n.parse().ok()),
        paint: args.iter().any(|a| a == "--paint"),
        install: args.iter().any(|a| a == "--install"),
        share: args.iter().any(|a| a == "--share"),
        news: args.iter().any(|a| a == "--news"),
        // By frame 110 every movement at the start is over.
        frame: after("--frame").and_then(|n| n.parse().ok()).unwrap_or(110),
    });
    let store = if demo.is_some() { app::demo_store() } else { Store::open() };
    if demo.is_none() {
        log::open(store.dir());
    }
    let asked = after("--lang").map(|l| l == "ru").or(store.settings().russian);
    i18n::set_russian(asked.unwrap_or_else(|| {
        let system = sys_locale::get_locale().unwrap_or_default();
        ["ru", "uk", "be", "kk"].iter().any(|l| system.starts_with(l))
    }));

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).unwrap_or_default();
    let window = egui::ViewportBuilder::default()
        .with_title("Fidoo App")
        .with_app_id("fidoo-app")
        .with_icon(icon)
        .with_decorations(false)
        .with_inner_size(if args.iter().any(|a| a == "--small") { SMALLEST } else { [1160.0, 820.0] })
        .with_min_inner_size(SMALLEST);
    let options = eframe::NativeOptions { viewport: window, ..Default::default() };
    eframe::run_native("Fidoo App", options, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx, store, demo, shot)))))
}
