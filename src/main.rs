#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod android;
mod app;
mod editor;
mod system;
mod ui;

fn main() -> eframe::Result {
    system::gpu::prefer_integrated();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 560.0])
            .with_title(ui::theme::APP_NAME)
            .with_app_id("emptyide")
            .with_icon(ui::brand::icon()),
        ..Default::default()
    };
    eframe::run_native(
        "EmptyIDE",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
