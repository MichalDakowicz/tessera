//! tessera-config: on-demand settings and grid editor.
//!
//! Runs only while open, so its RAM cost does not count against the resident
//! shell. Edits `Config` and writes `%APPDATA%\tessera\config.json` after each
//! finished edit (not while dragging); the shell reloads on file change.

mod autostart;
mod fresh;
mod general;
mod grid_name;
mod grid_order;
mod grid_pair;
mod grid_rename;
mod grid_slots;
mod grids;
mod load;
mod merge;
mod merge_grids;
#[cfg(test)]
mod merge_grids_tests;
mod pages;
mod save;
mod slots;
mod start_icon;
mod system;
mod watch;
mod widgets;
mod window;

mod app;

use app::App;
use eframe::egui;

/// The tessera app icon (Hidden T), for the window and its taskbar button.
const APP_ICON: &[u8] = include_bytes!("../../shell/assets/start-hidden-t.png");

/// Default client size of the settings window in egui logical points.
const DEFAULT_SIZE: [f32; 2] = [820.0, 600.0];

fn main() -> eframe::Result {
    window::enable_dpi_awareness();
    let mut viewport = egui::ViewportBuilder::default().with_title("tessera settings").with_inner_size(DEFAULT_SIZE);
    // Without this eframe puts its own icon on the window, over the one in the executable.
    if let Ok(icon) = eframe::icon_data::from_png_bytes(APP_ICON) {
        viewport = viewport.with_icon(icon);
    }
    let opts = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "tessera settings",
        opts,
        Box::new(|cc| {
            window::place(cc, DEFAULT_SIZE);
            Ok(Box::new(App::new(&cc.egui_ctx)))
        }),
    )
}
