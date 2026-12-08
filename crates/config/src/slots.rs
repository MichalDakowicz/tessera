//! Slot editor: kind picker, path/label fields, how a folder opens and group items.

use eframe::egui;
use tessera_core::{FolderOpen, Placement, Slot};

use crate::widgets::combo;

const KINDS: [&str; 4] = ["Empty", "App", "Folder", "Group"];

/// What clicking a folder does on the taskbar, in dropdown order.
const FOLDER_OPENS: &[(FolderOpen, &str)] =
    &[(FolderOpen::Explorer, "In File Explorer"), (FolderOpen::Contents, "Show contents")];

/// True for placements whose folders honour the open choice: the taskbar and beside Start or
/// the tray. Start menu tiles always open File Explorer.
pub fn on_taskbar(placement: Placement) -> bool {
    placement != Placement::StartMenu
}

/// The line under a folder's open choice. Off the taskbar the choice is kept but not shown.
fn folder_open_hint(open: FolderOpen, taskbar: bool) -> &'static str {
    match (taskbar, open) {
        (true, FolderOpen::Explorer) => "Clicking the folder opens it in File Explorer",
        (true, FolderOpen::Contents) => {
            "Clicking the folder shows its subfolders and files in a popup, with Open in File Explorer"
        }
        (false, FolderOpen::Explorer) => "Folders in the Start menu open in File Explorer",
        (false, FolderOpen::Contents) => {
            "Folders in the Start menu open in File Explorer. Show contents applies again on the taskbar"
        }
    }
}

/// The folder's open choice on the taskbar, or only its hint in the Start menu.
fn folder_open_row(ui: &mut egui::Ui, open: &mut FolderOpen, taskbar: bool, id: &str) -> bool {
    let mut changed = false;
    if taskbar {
        ui.horizontal(|ui| {
            ui.label("Opens");
            changed = combo(ui, &format!("{id}-open"), open, FOLDER_OPENS);
        });
    }
    ui.weak(folder_open_hint(*open, taskbar));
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

/// Edit one slot. `taskbar` is [`on_taskbar`] of the grid's placement; it carries into group
/// items, so their folders get the same open choice.
pub fn slot_editor(ui: &mut egui::Ui, slot: &mut Slot, allow_group: bool, taskbar: bool, id: &str) -> bool {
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
            2 => Slot::Folder { path: String::new(), label: None, open: Default::default() },
            _ => Slot::Group { label: "Group".into(), items: vec![] },
        };
        changed = true;
    }
    let is_folder = matches!(slot, Slot::Folder { .. });
    match slot {
        Slot::Empty => {}
        Slot::App { path, label } | Slot::Folder { path, label, .. } => {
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
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                });
                changed |= slot_editor(ui, it, false, taskbar, &format!("{id}-{i}"));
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
    if let Slot::Folder { open, .. } = slot {
        changed |= folder_open_row(ui, open, taskbar, id);
    }
    changed
}

pub fn slot_text(slot: &Slot) -> String {
    let short = |p: &str| {
        std::path::Path::new(p).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string())
    };
    match slot {
        Slot::Empty => "+".into(),
        Slot::App { path, label } | Slot::Folder { path, label, .. } => label
            .clone()
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| if path.is_empty() { "(set path)".into() } else { short(path) }),
        Slot::Group { label, items } => format!("[{label}]\n{} items", items.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_core::{Config, Grid};

    fn folder(open: FolderOpen) -> Slot {
        Slot::Folder { path: r"C:\Data".into(), label: Some("Data".into()), open }
    }

    #[test]
    fn only_start_menu_folders_lose_the_choice() {
        assert!(on_taskbar(Placement::InTaskbar));
        assert!(on_taskbar(Placement::NextToStart));
        assert!(on_taskbar(Placement::NextToTray));
        assert!(!on_taskbar(Placement::StartMenu));
        let names: Vec<_> = FOLDER_OPENS.iter().map(|(_, n)| *n).collect();
        assert_eq!(names, ["In File Explorer", "Show contents"]);
        assert!(folder_open_hint(FolderOpen::Contents, false).contains("taskbar"));
        assert!(folder_open_hint(FolderOpen::Explorer, true).contains("File Explorer"));
    }

    #[test]
    fn open_choice_round_trips_and_survives_a_move_to_start() {
        let group = Slot::Group { label: "G".into(), items: vec![folder(FolderOpen::Contents)] };
        let slots = vec![folder(FolderOpen::Contents), group, folder(FolderOpen::Explorer)];
        let mut cfg = Config::default();
        cfg.grids.push(Grid { name: "g".into(), placement: Placement::NextToTray, columns: 3, rows: 1, slots });
        let (mut back, clean) = Config::load_checked(&cfg.to_json().unwrap());
        assert!(clean);
        assert_eq!(back.grids, cfg.grids);

        // Moving the grid to Start keeps the folder, its label and the saved choice.
        back.grids[0].placement = Placement::StartMenu;
        let (start, clean) = Config::load_checked(&back.to_json().unwrap());
        assert!(clean);
        assert_eq!(start.grids[0].slots, cfg.grids[0].slots);
        // And back on the taskbar it applies again.
        let mut moved = start;
        moved.grids[0].placement = Placement::InTaskbar;
        let (again, _) = Config::load_checked(&moved.to_json().unwrap());
        assert_eq!(again.grids[0].slots, cfg.grids[0].slots);
    }
}
