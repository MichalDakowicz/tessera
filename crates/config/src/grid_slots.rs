//! Slots of the selected grid: the editor matrix, slot moves and the slot editor.

use eframe::egui;
use tessera_core::*;

use crate::grids::GridsState;
use crate::slots::{on_taskbar, slot_editor, slot_text};

/// How many slots a grid of this size keeps: the cells it shows, but never fewer than up to
/// the last filled slot, so shrinking the grid hides pins instead of deleting them.
pub fn slots_len(slots: &[Slot], columns: u8, rows: u8) -> usize {
    let used = slots.iter().rposition(|s| *s != Slot::Empty).map_or(0, |i| i + 1);
    (columns as usize * rows as usize).max(used)
}

/// Filled slots kept past the editor matrix after it shrank.
fn hidden_filled(slots: &[Slot], total: usize) -> usize {
    slots.iter().skip(total).filter(|s| **s != Slot::Empty).count()
}

pub fn slots_section(ui: &mut egui::Ui, st: &mut GridsState, g: &mut Grid, changed: &mut bool) {
    ui.add_space(8.0);
    ui.heading("Slots");
    ui.add_space(4.0);
    let cols = (g.columns as usize).max(1);
    let total = cols * g.rows as usize;
    let hidden = hidden_filled(&g.slots, total);
    match hidden {
        0 => {}
        1 => _ = ui.weak("1 filled slot is kept past this matrix. Make the grid larger to edit it."),
        n => _ = ui.weak(format!("{n} filled slots are kept past this matrix. Make the grid larger to edit them.")),
    }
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
    if slot_editor(ui, &mut slot, true, on_taskbar(g.placement), "kind") {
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
    fn shrinking_never_drops_filled_slots() {
        let app = Slot::App { path: "a".into(), label: None };
        let mut slots = vec![Slot::Empty; 15];
        slots[13] = app;
        assert_eq!(slots_len(&slots, 3, 1), 14);
        assert_eq!(slots_len(&slots, 15, 1), 15);
        assert_eq!(slots_len(&vec![Slot::Empty; 4], 2, 1), 2);
        assert_eq!(slots_len(&[], 3, 2), 6);
        assert_eq!(hidden_filled(&slots, 3), 1);
        assert_eq!(hidden_filled(&slots, 14), 0);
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
