//! tessera-config: on-demand settings and grid editor.
//!
//! Runs only while open, so its RAM cost does not count against the resident
//! shell. Edits `Config` and writes `%APPDATA%\tessera\config.json` after each
//! finished edit (not while dragging); the shell reloads on file change.

mod autostart;
mod fresh;
mod general;
mod grids;
mod load;
mod merge;
mod pages;
mod save;
mod slots;
mod start_icon;
mod system;
mod watch;
mod widgets;

mod app;

use app::App;
use eframe::egui;

/// The tessera app icon (Hidden T), for the window and its taskbar button.
const APP_ICON: &[u8] = include_bytes!("../../shell/assets/start-hidden-t.png");

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([820.0, 600.0]).with_title("tessera settings");
    // Without this eframe puts its own icon on the window, over the one in the executable.
    if let Ok(icon) = eframe::icon_data::from_png_bytes(APP_ICON) {
        viewport = viewport.with_icon(icon);
    }
    let opts = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("tessera settings", opts, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))))
}
