//! Grids page: pick a grid, set its placement and size, edit its slots.

use eframe::egui;
use tessera_core::*;

use crate::slots::{slot_editor, slot_text};
use crate::widgets::*;

#[derive(Default)]
pub struct GridsState {
    pub selected_grid: usize,
    pub selected_slot: Option<usize>,
}

pub fn selection_after_reload(old: &[Grid], index: usize, new: &[Grid]) -> Option<usize> {
    if new.is_empty() {
        return None;
    }
    old.get(index).and_then(|g| new.iter().position(|n| n.name == g.name)).or(Some(index.min(new.len() - 1)))
}

pub fn grids(ui: &mut egui::Ui, st: &mut GridsState, grids: &mut Vec<Grid>) -> bool {
    let mut changed = false;
    if ui.button("+ New grid").clicked() {
        grids.push(Grid {
            name: format!("Grid {}", grids.len() + 1),
            placement: Placement::InTaskbar,
            columns: 3,
            rows: 1,
            slots: vec![Slot::Empty; 3],
        });
        st.selected_grid = grids.len() - 1;
        st.selected_slot = None;
        changed = true;
    }
    ui.separator();
    if grids.is_empty() {
        ui.label("No grids yet. Create one to place apps and folders in the taskbar or the Start menu.");
        return changed;
    }
    ui.horizontal_wrapped(|ui| {
        for (i, g) in grids.iter().enumerate() {
            if ui.selectable_value(&mut st.selected_grid, i, &g.name).clicked() {
                st.selected_slot = None;
            }
        }
    });
    st.selected_grid = st.selected_grid.min(grids.len() - 1);
    let gi = st.selected_grid;
    let mut delete = false;
    let mut resized = false;
    {
        let g = &mut grids[gi];
        changed |= section(ui, "Grid", |ui| {
            let mut c = row(ui, "Name", |ui| ui.text_edit_singleline(&mut g.name).changed());
            c |= row(ui, "Placement", |ui| placement_combo(ui, "placement", &mut g.placement));
            // Edits only: a grid saved with more than 12 columns is not shrunk by being viewed,
            // but typing 255 in the box is clamped to the range.
            let edits = egui::SliderClamping::Edits;
            resized |=
                row(ui, "Columns", |ui| ui.add(egui::Slider::new(&mut g.columns, 1..=12).clamping(edits)).changed());
            resized |= row(ui, "Rows", |ui| ui.add(egui::Slider::new(&mut g.rows, 1..=6).clamping(edits)).changed());
            c |= resized;
            row(ui, "", |ui| {
                delete = ui.button("Delete grid").clicked();
                false
            });
            c
        });
        if resized {
            g.columns = g.columns.max(1);
            g.rows = g.rows.max(1);
            let len = slots_len(&g.slots, g.columns, g.rows);
            g.slots.resize(len, Slot::Empty);
        }
        slots_section(ui, st, g, &mut changed);
    }
    if delete {
        grids.remove(gi);
        st.selected_slot = None;
        changed = true;
    }
    changed
}

/// How many slots a grid of this size keeps: the cells it shows, but never fewer than up to
/// the last filled slot, so shrinking the grid hides pins instead of deleting them.
fn slots_len(slots: &[Slot], columns: u8, rows: u8) -> usize {
    let used = slots.iter().rposition(|s| *s != Slot::Empty).map_or(0, |i| i + 1);
    (columns as usize * rows as usize).max(used)
}

fn slots_section(ui: &mut egui::Ui, st: &mut GridsState, g: &mut Grid, changed: &mut bool) {
    ui.add_space(8.0);
    ui.heading("Slots");
    ui.add_space(4.0);
    let cols = (g.columns as usize).max(1);
    let total = cols * g.rows as usize;
    egui::ScrollArea::both().id_salt("slots_scroll").auto_shrink([false, true]).show(ui, |ui| {
        egui::Grid::new("slots").spacing([6.0, 6.0]).show(ui, |ui| {
            for i in 0..total {
                // A grid saved with fewer slots shows the missing cells as empty.
                let slot = g.slots.get(i).unwrap_or(&Slot::Empty);
                let b = egui::Button::new(slot_text(slot)).selected(st.selected_slot == Some(i));
                if ui.add_sized([84.0, 64.0], b).clicked() {
                    st.selected_slot = Some(i);
                }
                if (i + 1) % cols == 0 {
                    ui.end_row();
                }
            }
        });
    });
    let Some(si) = st.selected_slot.filter(|&i| i < total) else { return };
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong(format!("Slot {}", si + 1));
        if ui.add_enabled(si > 0, egui::Button::new("◀ Move")).clicked() {
            *changed |= swap_slots(&mut g.slots, si, si - 1);
            st.selected_slot = Some(si - 1);
        }
        if ui.add_enabled(si + 1 < total, egui::Button::new("Move ▶")).clicked() {
            *changed |= swap_slots(&mut g.slots, si, si + 1);
            st.selected_slot = Some(si + 1);
        }
        if ui.button("Clear").clicked() {
            *changed |= set_slot(&mut g.slots, si, Slot::Empty);
        }
    });
    // Edit a copy; the grid only grows when the editor reports a change.
    let mut slot = g.slots.get(si).cloned().unwrap_or(Slot::Empty);
    if slot_editor(ui, &mut slot, true, "kind") {
        set_slot(&mut g.slots, si, slot);
        *changed = true;
    }
}

/// Put `slot` at `i`, extending the list only when that changes something. True when changed.
fn set_slot(slots: &mut Vec<Slot>, i: usize, slot: Slot) -> bool {
    if slots.get(i).unwrap_or(&Slot::Empty) == &slot {
        return false;
    }
    if slots.len() <= i {
        slots.resize(i + 1, Slot::Empty);
    }
    slots[i] = slot;
    true
}

/// Swap two slots (either may lie past the end). True when anything changed.
fn swap_slots(slots: &mut Vec<Slot>, a: usize, b: usize) -> bool {
    let (sa, sb) = (slots.get(a).cloned().unwrap_or(Slot::Empty), slots.get(b).cloned().unwrap_or(Slot::Empty));
    set_slot(slots, a, sb) | set_slot(slots, b, sa)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_kept_by_name_across_insert_remove_reorder_and_rename() {
        let grid = |name: &str| Grid {
            name: name.into(),
            placement: Placement::InTaskbar,
            columns: 1,
            rows: 1,
            slots: vec![],
        };
        let old = vec![grid("A"), grid("B"), grid("C")];
        assert_eq!(selection_after_reload(&old, 1, &[grid("X"), grid("A"), grid("B")]), Some(2));
        assert_eq!(selection_after_reload(&old, 1, &[grid("B"), grid("C")]), Some(0));
        assert_eq!(selection_after_reload(&old, 1, &[grid("C"), grid("A"), grid("B")]), Some(2));
        assert_eq!(selection_after_reload(&old, 1, &[grid("A"), grid("renamed")]), Some(1));
        assert_eq!(selection_after_reload(&old, 2, &[grid("A")]), Some(0));
        assert_eq!(selection_after_reload(&old, 1, &[]), None);
    }

    #[test]
    fn shrinking_never_drops_filled_slots() {
        let app = Slot::App { path: "a".into(), label: None };
        let mut slots = vec![Slot::Empty; 15];
        slots[13] = app;
        assert_eq!(slots_len(&slots, 3, 1), 14);
        assert_eq!(slots_len(&slots, 15, 1), 15);
        assert_eq!(slots_len(&vec![Slot::Empty; 4], 2, 1), 2);
        assert_eq!(slots_len(&[], 3, 2), 6);
    }

    #[test]
    fn slots_grow_only_on_real_change() {
        let app = Slot::App { path: "a".into(), label: None };
        let mut slots = vec![Slot::Empty; 2];
        assert!(!set_slot(&mut slots, 5, Slot::Empty));
        assert!(!swap_slots(&mut slots, 4, 5));
        assert_eq!(slots.len(), 2);
        assert!(set_slot(&mut slots, 5, app.clone()));
        assert_eq!(slots.len(), 6);
        assert!(swap_slots(&mut slots, 5, 6));
        assert_eq!(slots[6], app);
        assert_eq!(slots[5], Slot::Empty);
    }
}
