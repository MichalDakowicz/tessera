//! Grids page: pick a grid, set its placement, size and order, edit its slots.

use eframe::egui;
use tessera_core::*;

use crate::grid_name::{draft_problem, name_box, NameDraft};
use crate::grid_order::*;
use crate::grid_rename::{rename_prompt, Rename};
use crate::grid_slots::{slots_len, slots_section};
use crate::widgets::*;

#[derive(Default)]
pub struct GridsState {
    pub selected_grid: usize,
    pub selected_slot: Option<usize>,
    /// A move waiting for its grid to get a name no other grid uses.
    rename: Option<Rename>,
    /// A name typed into the Name box that cannot be saved yet.
    name_draft: Option<NameDraft>,
}

impl GridsState {
    /// Drop the rename prompt and any unsaved name: after a reload, or while saving is off.
    pub fn drop_pending(&mut self) {
        self.rename = None;
        self.name_draft = None;
    }
}

pub fn selection_after_reload(old: &[Grid], index: usize, new: &[Grid]) -> Option<usize> {
    if new.is_empty() {
        return None;
    }
    old.get(index).and_then(|g| new.iter().position(|n| n.name == g.name)).or(Some(index.min(new.len() - 1)))
}

/// What the placement means on screen, shown under the picker.
fn placement_hint(g: &Grid) -> &'static str {
    if placement_locked(g) {
        return "Pins you make on the taskbar are saved here, so it stays in the taskbar";
    }
    match g.placement {
        Placement::InTaskbar => "Each filled slot is its own taskbar button",
        Placement::NextToStart => "One folder button beside Start opens this grid once a slot is filled",
        Placement::NextToTray => "One folder button at the clock end opens this grid once a slot is filled",
        Placement::StartMenu => "Filled slots appear under Pinned in Start",
    }
}

pub fn grids(ui: &mut egui::Ui, st: &mut GridsState, grids: &mut Vec<Grid>) -> bool {
    let mut changed = false;
    if ui.button("+ New grid").clicked() {
        grids.push(Grid {
            name: new_grid_name(grids),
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
    let can = [step_target(grids, gi, false).is_some(), step_target(grids, gi, true).is_some()];
    let (mut delete, mut resized, mut step) = (false, false, None);
    {
        changed |= section(ui, "Grid", |ui| {
            let mut c = row(ui, "Name", |ui| name_box(ui, &mut st.name_draft, grids, gi));
            if let Some(problem) = draft_problem(&mut st.name_draft, grids, gi) {
                hint(ui, problem);
            }
            let g = &mut grids[gi];
            let locked = placement_locked(g);
            c |= row(ui, "Placement", |ui| {
                ui.add_enabled_ui(!locked, |ui| combo(ui, "placement", &mut g.placement, PLACEMENTS)).inner
            });
            hint(ui, placement_hint(g));
            if movable(g) {
                row(ui, "Order", |ui| {
                    ui.horizontal(|ui| {
                        if ui.add_enabled(can[0], egui::Button::new("Move earlier")).clicked() {
                            step = Some(false);
                        }
                        if ui.add_enabled(can[1], egui::Button::new("Move later")).clicked() {
                            step = Some(true);
                        }
                    });
                    false
                });
                hint(ui, "Among grids placed here: earlier is left on a top or bottom bar, higher on a side bar");
            }
            // Edits only: a grid saved with more than 12 columns is not shrunk by being viewed,
            // but typing 255 in the box is clamped to the range.
            let edits = egui::SliderClamping::Edits;
            resized |=
                row(ui, "Columns", |ui| ui.add(egui::Slider::new(&mut g.columns, 1..=12).clamping(edits)).changed());
            if movable(g) {
                hint(ui, "Sets the popup width, as far as the screen allows");
            }
            resized |= row(ui, "Rows", |ui| ui.add(egui::Slider::new(&mut g.rows, 1..=6).clamping(edits)).changed());
            if movable(g) {
                hint(ui, "Only sizes this editor: the popup ends at the row of the last filled slot");
            }
            hint(ui, "Making the grid smaller keeps filled slots");
            c |= resized;
            row(ui, "", |ui| {
                delete = ui.button("Delete grid").clicked();
                false
            });
            c
        });
        let g = &mut grids[gi];
        if resized {
            g.columns = g.columns.max(1);
            g.rows = g.rows.max(1);
            let len = slots_len(&g.slots, g.columns, g.rows);
            g.slots.resize(len, Slot::Empty);
        }
        slots_section(ui, st, g, &mut changed);
    }
    if let Some(later) = step {
        if name_shared(grids, gi) {
            st.rename = Some(Rename::new(grids, gi, later));
        } else if let Some(j) = move_grid(grids, gi, later) {
            st.selected_grid = j;
            changed = true;
        }
    }
    if delete {
        grids.remove(gi);
        st.selected_slot = None;
        st.drop_pending();
        changed = true;
    }
    changed | rename_prompt(ui.ctx(), &mut st.rename, &mut st.selected_grid, grids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(name: &str) -> Grid {
        Grid { name: name.into(), placement: Placement::InTaskbar, columns: 1, rows: 1, slots: vec![] }
    }

    #[test]
    fn selection_kept_by_name_across_insert_remove_reorder_and_rename() {
        let old = vec![grid("A"), grid("B"), grid("C")];
        assert_eq!(selection_after_reload(&old, 1, &[grid("X"), grid("A"), grid("B")]), Some(2));
        assert_eq!(selection_after_reload(&old, 1, &[grid("B"), grid("C")]), Some(0));
        assert_eq!(selection_after_reload(&old, 1, &[grid("C"), grid("A"), grid("B")]), Some(2));
        assert_eq!(selection_after_reload(&old, 1, &[grid("A"), grid("renamed")]), Some(1));
        assert_eq!(selection_after_reload(&old, 2, &[grid("A")]), Some(0));
        assert_eq!(selection_after_reload(&old, 1, &[]), None);
    }

    #[test]
    fn placement_hints_name_the_pinned_lock() {
        assert!(placement_hint(&grid(PINNED_GRID)).contains("stays in the taskbar"));
        assert!(placement_hint(&grid("Agents")).contains("own taskbar button"));
        let tray = Grid { placement: Placement::NextToTray, ..grid("Agents") };
        assert!(placement_hint(&tray).contains("clock end"));
    }

    #[test]
    fn dropping_pending_state_forgets_an_unsaved_name() {
        let mut g = vec![grid("A"), grid("B")];
        let mut st = GridsState::default();
        crate::grid_name::type_name(&mut st.name_draft, &mut g, 0, "b".into());
        assert!(draft_problem(&mut st.name_draft, &g, 0).is_some());
        st.drop_pending();
        assert!(draft_problem(&mut st.name_draft, &g, 0).is_none());
        assert!(st.name_draft.is_none());
    }
}
