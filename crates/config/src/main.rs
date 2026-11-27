//! tessera-config: on-demand settings and grid editor.
//!
//! Runs only while open, so its RAM cost does not count against the resident
//! shell. Edits `Config` and writes `%APPDATA%\tessera\config.json` on every
//! change; the shell reloads on file change, so edits show up live.

use std::fmt::Debug;

use eframe::egui;
use tessera_core::*;

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Appearance,
    Taskbar,
    Grids,
    Search,
}

struct App {
    cfg: Config,
    page: Page,
    selected_grid: usize,
    selected_slot: Option<usize>,
    dirty: bool,
}

fn config_path() -> std::path::PathBuf {
    dirs::config_dir().unwrap_or_default().join("tessera").join("config.json")
}

fn enum_combo<T: PartialEq + Copy + Debug>(ui: &mut egui::Ui, label: &str, value: &mut T, all: &[T]) -> bool {
    let mut changed = false;
    egui::ComboBox::from_label(label).selected_text(format!("{value:?}")).show_ui(ui, |ui| {
        for v in all {
            changed |= ui.selectable_value(value, *v, format!("{v:?}")).changed();
        }
    });
    changed
}

fn path_row(ui: &mut egui::Ui, path: &mut String, folder: bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        changed |= ui.add(egui::TextEdit::singleline(path).desired_width(300.0).hint_text("path")).changed();
        if ui.button("Browse…").clicked() {
            let picked = if folder {
                rfd::FileDialog::new().pick_folder()
            } else {
                rfd::FileDialog::new().add_filter("Programs and shortcuts", &["exe", "lnk", "bat", "cmd"]).pick_file()
            };
            if let Some(p) = picked {
                *path = p.to_string_lossy().into_owned();
                changed = true;
            }
        }
    });
    changed
}

const KINDS: [&str; 4] = ["Empty", "App", "Folder", "Group"];

fn slot_editor(ui: &mut egui::Ui, slot: &mut Slot, allow_group: bool, id: &str) -> bool {
    let mut changed = false;
    let mut kind = match slot {
        Slot::Empty => 0,
        Slot::App { .. } => 1,
        Slot::Folder { .. } => 2,
        Slot::Group { .. } => 3,
    };
    let prev = kind;
    egui::ComboBox::from_id_salt(id).selected_text(KINDS[kind]).show_ui(ui, |ui| {
        for (i, n) in KINDS.iter().enumerate() {
            if i == 3 && !allow_group {
                continue;
            }
            ui.selectable_value(&mut kind, i, *n);
        }
    });
    if kind != prev {
        *slot = match kind {
            0 => Slot::Empty,
            1 => Slot::App { path: String::new(), label: None },
            2 => Slot::Folder { path: String::new(), label: None },
            _ => Slot::Group { label: "Group".into(), items: vec![] },
        };
        changed = true;
    }
    let is_folder = matches!(slot, Slot::Folder { .. });
    match slot {
        Slot::Empty => {}
        Slot::App { path, label } | Slot::Folder { path, label } => {
            changed |= path_row(ui, path, is_folder);
            let mut l = label.clone().unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label("Label");
                if ui.add(egui::TextEdit::singleline(&mut l).hint_text("(file name)")).changed() {
                    *label = if l.is_empty() { None } else { Some(l.clone()) };
                    changed = true;
                }
            });
        }
        Slot::Group { label, items } => {
            ui.horizontal(|ui| {
                ui.label("Group name");
                changed |= ui.text_edit_singleline(label).changed();
            });
            let mut remove = None;
            for (i, it) in items.iter_mut().enumerate() {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(format!("{}.", i + 1));
                    if ui.small_button("remove").clicked() {
                        remove = Some(i);
                    }
                });
                changed |= slot_editor(ui, it, false, &format!("{id}-{i}"));
            }
            if let Some(i) = remove {
                items.remove(i);
                changed = true;
            }
            if ui.button("+ Add item").clicked() {
                items.push(Slot::App { path: String::new(), label: None });
                changed = true;
            }
        }
    }
    changed
}

fn slot_text(slot: &Slot) -> String {
    let short = |p: &str| {
        std::path::Path::new(p).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string())
    };
    match slot {
        Slot::Empty => "+".into(),
        Slot::App { path, label } | Slot::Folder { path, label } => label
            .clone()
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| if path.is_empty() { "(set path)".into() } else { short(path) }),
        Slot::Group { label, items } => format!("[{label}]\n{} items", items.len()),
    }
}

impl App {
    fn new() -> Self {
        let cfg = std::fs::read_to_string(config_path())
            .ok()
            .and_then(|s| Config::from_json(s.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default();
        Self { cfg, page: Page::Grids, selected_grid: 0, selected_slot: None, dirty: false }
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

    fn appearance_page(&mut self, ui: &mut egui::Ui) {
        let t = &mut self.cfg.theme;
        let mut c = false;
        c |= enum_combo(ui, "Theme", &mut t.mode, &[ThemeMode::System, ThemeMode::Light, ThemeMode::Dark]);
        c |= enum_combo(
            ui,
            "Backdrop (blur costs GPU/RAM)",
            &mut t.backdrop,
            &[Backdrop::Solid, Backdrop::Acrylic, Backdrop::Mica],
        );
        let h = t.accent.trim_start_matches('#');
        let v = u32::from_str_radix(h, 16).unwrap_or(0x22D3EE);
        let mut rgb = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
        ui.horizontal(|ui| {
            ui.label("Accent");
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                t.accent = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                c = true;
            }
        });
        c |= ui.add(egui::Slider::new(&mut t.corner_radius, 0..=24).text("Corner radius")).changed();
        self.dirty |= c;
    }

    fn taskbar_page(&mut self, ui: &mut egui::Ui) {
        let t = &mut self.cfg.taskbar;
        let mut c = false;
        c |= enum_combo(ui, "Position", &mut t.position, &[Edge::Bottom, Edge::Top, Edge::Left, Edge::Right]);
        c |= ui.add(egui::Slider::new(&mut t.icon_size, 16..=64).text("Icon size")).changed();
        c |= enum_combo(ui, "Start button", &mut t.start_button, &[Anchor::Left, Anchor::Center]);
        c |= ui.checkbox(&mut t.sync_windows_pins, "Show the Windows taskbar pins first (read only)").changed();
        self.dirty |= c;
    }

    fn search_page(&mut self, ui: &mut egui::Ui) {
        let s = &mut self.cfg.search;
        let mut c = ui.checkbox(&mut s.enabled, "Enable search").changed();
        c |= enum_combo(
            ui,
            "Sort by",
            &mut s.sort,
            &[SearchSort::Relevance, SearchSort::Recent, SearchSort::Name, SearchSort::Size, SearchSort::Modified],
        );
        ui.separator();
        ui.label("Extra folders to search (Start menu apps are always included)");
        let mut remove = None;
        for (i, p) in s.index_paths.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(p);
                if ui.small_button("remove").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            s.index_paths.remove(i);
            c = true;
        }
        if ui.button("+ Add folder").clicked() {
            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                s.index_paths.push(p.to_string_lossy().into_owned());
                c = true;
            }
        }
        self.dirty |= c;
    }

    fn grids_page(&mut self, ui: &mut egui::Ui) {
        if ui.button("+ New grid").clicked() {
            self.cfg.grids.push(Grid {
                name: format!("Grid {}", self.cfg.grids.len() + 1),
                placement: Placement::InTaskbar,
                columns: 3,
                rows: 1,
                slots: vec![Slot::Empty; 3],
            });
            self.selected_grid = self.cfg.grids.len() - 1;
            self.selected_slot = None;
            self.dirty = true;
        }
        ui.separator();
        if self.cfg.grids.is_empty() {
            ui.label("No grids yet. Create one to place apps and folders on the taskbar or in the Start menu.");
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (i, g) in self.cfg.grids.iter().enumerate() {
                if ui.selectable_value(&mut self.selected_grid, i, &g.name).clicked() {
                    self.selected_slot = None;
                }
            }
        });
        self.selected_grid = self.selected_grid.min(self.cfg.grids.len() - 1);
        let gi = self.selected_grid;
        let mut changed = false;
        let mut delete = false;
        {
            let g = &mut self.cfg.grids[gi];
            ui.horizontal(|ui| {
                changed |= ui.text_edit_singleline(&mut g.name).changed();
                if ui.button("Delete grid").clicked() {
                    delete = true;
                }
            });
            changed |= enum_combo(
                ui,
                "Placement",
                &mut g.placement,
                &[Placement::InTaskbar, Placement::NextToStart, Placement::NextToTray, Placement::StartMenu],
            );
            changed |= ui.add(egui::Slider::new(&mut g.columns, 1..=12).text("columns")).changed();
            changed |= ui.add(egui::Slider::new(&mut g.rows, 1..=6).text("rows")).changed();
            g.slots.resize(g.columns as usize * g.rows as usize, Slot::Empty);
            ui.separator();
            let cols = g.columns as usize;
            egui::Grid::new("slots").spacing([6.0, 6.0]).show(ui, |ui| {
                for (i, slot) in g.slots.iter().enumerate() {
                    let b = egui::Button::new(slot_text(slot)).selected(self.selected_slot == Some(i));
                    if ui.add_sized([84.0, 64.0], b).clicked() {
                        self.selected_slot = Some(i);
                    }
                    if (i + 1) % cols == 0 {
                        ui.end_row();
                    }
                }
            });
            if let Some(si) = self.selected_slot.filter(|&i| i < g.slots.len()) {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.strong(format!("Slot {}", si + 1));
                    if ui.add_enabled(si > 0, egui::Button::new("◀ move")).clicked() {
                        g.slots.swap(si, si - 1);
                        self.selected_slot = Some(si - 1);
                        changed = true;
                    }
                    if ui.add_enabled(si + 1 < g.slots.len(), egui::Button::new("move ▶")).clicked() {
                        g.slots.swap(si, si + 1);
                        self.selected_slot = Some(si + 1);
                        changed = true;
                    }
                    if ui.button("Clear").clicked() {
                        g.slots[si] = Slot::Empty;
                        changed = true;
                    }
                });
                let sel = self.selected_slot.unwrap_or(si);
                changed |= slot_editor(ui, &mut g.slots[sel], true, "kind");
            }
        }
        if delete {
            self.cfg.grids.remove(gi);
            self.selected_slot = None;
            changed = true;
        }
        self.dirty |= changed;
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        egui::SidePanel::left("nav").exact_width(150.0).show(ctx, |ui| {
            ui.heading("tessera");
            ui.separator();
            for (p, name) in [
                (Page::Appearance, "Appearance"),
                (Page::Taskbar, "Taskbar"),
                (Page::Grids, "Grids"),
                (Page::Search, "Search"),
            ] {
                ui.selectable_value(&mut self.page, p, name);
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.weak("changes save automatically");
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| match self.page {
                Page::Grids => self.grids_page(ui),
                Page::Appearance => self.appearance_page(ui),
                Page::Taskbar => self.taskbar_page(ui),
                Page::Search => self.search_page(ui),
            });
        });
        if self.dirty {
            self.save();
        }
    }
}

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([820.0, 600.0]).with_title("tessera config"),
        ..Default::default()
    };
    eframe::run_native("tessera config", opts, Box::new(|_| Ok(Box::new(App::new()))))
}
