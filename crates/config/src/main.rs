//! tessera-config: on-demand settings and grid editor.
//!
//! Runs only while open, so its RAM cost does not count against the resident
//! shell. Edits `Config` and writes `%APPDATA%\tessera\config.json`; the shell
//! reloads on file change.

use eframe::egui;
use tessera_core::{Config, Grid, Placement, Slot};

#[derive(PartialEq, Clone, Copy)]
enum Page { Appearance, Taskbar, Grids, Search }

struct App {
    cfg: Config,
    page: Page,
    selected_grid: usize,
    dirty: bool,
}

fn config_path() -> std::path::PathBuf {
    dirs::config_dir().unwrap_or_default().join("tessera").join("config.json")
}

impl App {
    fn new() -> Self {
        let cfg = std::fs::read_to_string(config_path())
            .ok()
            .and_then(|s| Config::from_json(&s).ok())
            .unwrap_or_default();
        Self { cfg, page: Page::Grids, selected_grid: 0, dirty: false }
    }

    fn save(&mut self) {
        let p = config_path();
        if let Some(dir) = p.parent() { let _ = std::fs::create_dir_all(dir); }
        if let Ok(json) = self.cfg.to_json() {
            // Write temp + rename so the shell never reads a half-written file.
            let tmp = p.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() && std::fs::rename(&tmp, &p).is_ok() {
                self.dirty = false;
            }
        }
    }

    fn grids_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("+ New grid").clicked() {
                self.cfg.grids.push(Grid {
                    name: format!("Grid {}", self.cfg.grids.len() + 1),
                    placement: Placement::InTaskbar,
                    columns: 3,
                    rows: 1,
                    slots: vec![Slot::Empty; 3],
                });
                self.selected_grid = self.cfg.grids.len() - 1;
                self.dirty = true;
            }
        });
        ui.separator();
        if self.cfg.grids.is_empty() {
            ui.label("No grids yet. Create one to place apps and folders on the taskbar.");
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (i, g) in self.cfg.grids.iter().enumerate() {
                ui.selectable_value(&mut self.selected_grid, i, &g.name);
            }
        });
        self.selected_grid = self.selected_grid.min(self.cfg.grids.len() - 1);
        let g = &mut self.cfg.grids[self.selected_grid];
        let mut changed = ui.text_edit_singleline(&mut g.name).changed();
        egui::ComboBox::from_label("Placement")
            .selected_text(format!("{:?}", g.placement))
            .show_ui(ui, |ui| {
                for p in [Placement::InTaskbar, Placement::NextToStart, Placement::NextToTray, Placement::StartMenu] {
                    changed |= ui.selectable_value(&mut g.placement, p, format!("{p:?}")).changed();
                }
            });
        changed |= ui.add(egui::Slider::new(&mut g.columns, 1..=12).text("columns")).changed();
        changed |= ui.add(egui::Slider::new(&mut g.rows, 1..=6).text("rows")).changed();
        g.slots.resize(g.columns as usize * g.rows as usize, Slot::Empty);
        ui.separator();
        egui::Grid::new("slots").spacing([6.0, 6.0]).show(ui, |ui| {
            for (i, slot) in g.slots.iter().enumerate() {
                let text = match slot {
                    Slot::Empty => "+".to_string(),
                    Slot::App { label, path } | Slot::Folder { label, path } =>
                        label.clone().unwrap_or_else(|| path.clone()),
                    Slot::Group { label, .. } => format!("[{label}]"),
                };
                ui.add_sized([72.0, 72.0], egui::Button::new(text));
                if (i + 1) % g.columns as usize == 0 { ui.end_row(); }
            }
        });
        ui.label("Slot editing (pick app/folder, make group, drag to reorder): next.");
        self.dirty |= changed;
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        egui::SidePanel::left("nav").exact_width(150.0).show(ctx, |ui| {
            ui.heading("tessera");
            ui.separator();
            for (p, name) in [(Page::Appearance, "Appearance"), (Page::Taskbar, "Taskbar"), (Page::Grids, "Grids"), (Page::Search, "Search")] {
                ui.selectable_value(&mut self.page, p, name);
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                if ui.add_enabled(self.dirty, egui::Button::new("Save")).clicked() { self.save(); }
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| match self.page {
            Page::Grids => self.grids_page(ui),
            Page::Appearance => { ui.label("Theme mode, accent, backdrop, corner radius: next."); }
            Page::Taskbar => { ui.label("Position, icon size, start button anchor: next."); }
            Page::Search => { ui.label("Index paths, sort order: next."); }
        });
    }
}

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([760.0, 520.0]).with_title("tessera config"),
        ..Default::default()
    };
    eframe::run_native("tessera config", opts, Box::new(|_| Ok(Box::new(App::new()))))
}
