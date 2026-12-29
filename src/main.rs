#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autocomplete;
mod avd;
mod catalog;
mod components;
mod device;
mod diagnostics;
mod files;
mod highlight;
mod icons;
mod logcat;
mod lsp;
mod problems;
mod project;
mod recent;
mod sdk;
mod search;
mod simulator;
mod servers;
mod terminal;
mod theme;
mod thermal;
mod toolchain;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 560.0])
            .with_title(theme::APP_NAME),
        ..Default::default()
    };
    eframe::run_native(
        "EmptyIDE",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
