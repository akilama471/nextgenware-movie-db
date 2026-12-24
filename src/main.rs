#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod db;
mod duplicates;
mod error;
mod models;
mod parser;
mod scanner;
mod thumbnail;
mod tmdb;
mod ui;
mod util;

use eframe::egui;

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("NextGenWare Movie DB")
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([900.0, 600.0]);

    if let Some(icon) = util::load_app_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "NextGenWare Movie DB",
        options,
        Box::new(|cc| Ok(Box::new(ui::MovieDbApp::new(cc)?))),
    )
}
