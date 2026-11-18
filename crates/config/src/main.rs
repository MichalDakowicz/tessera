//! tessera-config: on-demand settings and grid editor.
//!
//! Runs only while open, so its RAM cost does not count against the resident
//! shell. Edits `Config` and writes `%APPDATA%\tessera\config.json` on every
//! change; the shell reloads on file change, so edits show up live.

mod autostart;
mod general;
mod grids;
mod pages;
mod slots;
mod widgets;

use eframe::egui;
use tessera_core::Config;

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Appearance,
    Taskbar,
    Grids,
    Search,
    General,
}

const PAGES: [(Page, &str); 5] = [
    (Page::Appearance, "Appearance"),
    (Page::Taskbar, "Taskbar"),
    (Page::Grids, "Grids"),
    (Page::Search, "Search"),
    (Page::General, "General"),
];

struct App {
    cfg: Config,
    page: Page,
    grids: grids::GridsState,
    general: general::General,
    dirty: bool,
}

fn config_path() -> std::path::PathBuf {
    dirs::config_dir().unwrap_or_default().join("tessera").join("config.json")
}

impl App {
    fn new() -> Self {
        let cfg = std::fs::read_to_string(config_path()).map(|s| Config::load_lenient(&s)).unwrap_or_default();
        Self { cfg, page: Page::Appearance, grids: Default::default(), general: general::General::new(), dirty: false }
    }

    fn save(&mut self) {
        let p = config_path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = self.cfg.to_json() {
            // Write temp + rename so the shell never reads a half-written file.
            let tmp = p.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() && std::fs::rename(&tmp, &p).is_ok() {
                self.dirty = false;
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        egui::SidePanel::left("nav").exact_width(150.0).show(ctx, |ui| {
            ui.heading("tessera");
            ui.separator();
            for (p, name) in PAGES {
                ui.selectable_value(&mut self.page, p, name);
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.weak("changes save automatically");
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let c = &mut self.cfg;
                self.dirty |= match self.page {
                    Page::Grids => grids::grids(ui, &mut self.grids, &mut c.grids),
                    Page::Appearance => pages::appearance(ui, &mut c.theme),
                    Page::Taskbar => pages::taskbar(ui, &mut c.taskbar),
                    Page::Search => pages::search(ui, &mut c.search),
                    Page::General => self.general.ui(ui, c),
                };
            });
        });
        if self.dirty {
            self.save();
        }
    }
}

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([820.0, 600.0]).with_title("tessera settings"),
        ..Default::default()
    };
    eframe::run_native("tessera settings", opts, Box::new(|_| Ok(Box::new(App::new()))))
}
