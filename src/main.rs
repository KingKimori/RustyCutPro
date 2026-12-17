mod ai_editor;
mod audio;
mod color;
mod haptics;
mod media;
mod model;
mod safe_io;
mod sysinfo;
mod ui;

use std::sync::Arc;
use ui::FcpApp;

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Rusty Cut Pro v1.0.0")
        .with_app_id("rusty-cut-pro")
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([1220.0, 740.0])
        .with_drag_and_drop(true);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        vsync: true,
        ..Default::default()
    };

    eframe::run_native(
        "Rusty Cut Pro",
        options,
        Box::new(|cc| Ok(Box::new(FcpApp::new(cc)))),
    )
}
