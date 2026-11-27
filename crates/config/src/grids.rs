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
            // Never clamp: a grid saved with more than 12 columns must not shrink by being viewed.
            let never = egui::SliderClamping::Never;
            resized |=
                row(ui, "Columns", |ui| ui.add(egui::Slider::new(&mut g.columns, 1..=12).clamping(never)).changed());
            resized |= row(ui, "Rows", |ui| ui.add(egui::Slider::new(&mut g.rows, 1..=6).clamping(never)).changed());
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
    let Some(si) = st.selected_slot.filter(|&i| i < total) else { return };
    // Extend only now that a slot is being edited, never on view.
    if g.slots.len() <= si {
        g.slots.resize(si + 1, Slot::Empty);
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong(format!("Slot {}", si + 1));
        if ui.add_enabled(si > 0, egui::Button::new("◀ Move")).clicked() {
            g.slots.swap(si, si - 1);
            st.selected_slot = Some(si - 1);
            *changed = true;
        }
        if ui.add_enabled(si + 1 < total, egui::Button::new("Move ▶")).clicked() {
            if g.slots.len() <= si + 1 {
                g.slots.resize(si + 2, Slot::Empty);
            }
            g.slots.swap(si, si + 1);
            st.selected_slot = Some(si + 1);
            *changed = true;
        }
        if ui.button("Clear").clicked() {
            g.slots[si] = Slot::Empty;
            *changed = true;
        }
    });
    let sel = st.selected_slot.unwrap_or(si);
    *changed |= slot_editor(ui, &mut g.slots[sel], true, "kind");
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
