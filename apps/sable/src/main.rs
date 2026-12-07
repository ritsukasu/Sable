//! Sable — an open-source layered image editor.

// On Windows a GUI build should not open a console behind the window. In a
// debug build the console is useful, so keep it there.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod actions;
mod app;
mod brushes;
mod canvas;
mod dialogs;
mod dock;
mod exportpanel;
mod fonts;
mod gallery;
mod guides;
mod icon_data;
mod icons;
mod motion;
mod panels;
mod pathedit;
mod pen;
mod rulers;
mod tabs;
mod theme;
mod tools;
mod warpsession;
mod widgets;

use std::path::PathBuf;

/// The window and dock icon, decoded from the bundled PNG.
///
/// A missing or corrupt icon is not worth refusing to start over, so this
/// returns `None` and the platform's default is used.
fn window_icon() -> Option<std::sync::Arc<egui::IconData>> {
    const BYTES: &[u8] =
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icon-256.png"));
    let img = image::load_from_memory(BYTES).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(std::sync::Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Sable {}\n\n\
             Usage: sable [FILE]\n\n\
             Opens FILE if given: a .sable project, or any image Sable can read.\n\
             For batch processing without a window, use sable-cli.",
            sable_core::VERSION
        );
        return Ok(());
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("sable {}", sable_core::VERSION);
        return Ok(());
    }
    let initial: Option<PathBuf> = args.iter().find(|a| !a.starts_with('-')).map(PathBuf::from);

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1440.0, 920.0])
        .with_min_inner_size([900.0, 600.0])
        .with_title("Sable")
        .with_app_id("org.sable.Sable");
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        vsync: true,
        ..Default::default()
    };

    eframe::run_native(
        "Sable",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, initial)))),
    )
}
