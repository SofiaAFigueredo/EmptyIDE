#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autocomplete;
mod avd;
mod brand;
mod catalog;
mod components;
mod daemons;
mod device;
mod diagnostics;
mod dialog;
mod files;
mod gpu;
mod highlight;
mod icons;
mod lightbuild;
mod logcat;
mod lsp;
mod preview;
mod problems;
mod project;
mod quick;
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
    gpu::prefer_integrated();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 560.0])
            .with_title(theme::APP_NAME)
            .with_app_id("emptyide")
            .with_icon(brand::icon()),
        ..Default::default()
    };
    eframe::run_native(
        "EmptyIDE",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
