//! Slot editor: kind picker, path/label fields and group items.

use eframe::egui;
use tessera_core::Slot;

const KINDS: [&str; 4] = ["Empty", "App", "Folder", "Group"];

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

pub fn slot_editor(ui: &mut egui::Ui, slot: &mut Slot, allow_group: bool, id: &str) -> bool {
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
