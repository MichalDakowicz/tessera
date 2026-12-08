//! The rename asked for before moving a grid whose name another grid shares.

use eframe::egui;
use tessera_core::Grid;

use crate::grid_order::{distinct_name, move_grid, name_problem};

pub struct Rename {
    grid: usize,
    /// The shared name; the prompt closes if the grid no longer has it (a reload, a delete).
    from: String,
    later: bool,
    name: String,
    focus: bool,
}

impl Rename {
    /// Prompt for grid `i`, about to move one step earlier or later, with a free name filled in.
    pub fn new(grids: &[Grid], i: usize, later: bool) -> Self {
        let from = grids[i].name.clone();
        let name = distinct_name(grids, i, &from);
        Rename { grid: i, from, later, name, focus: true }
    }
}

/// Asks for a distinct name before moving a grid whose name another grid shares, then renames
/// and moves it. True when the grids changed.
pub fn rename_prompt(
    ctx: &egui::Context,
    pending: &mut Option<Rename>,
    selected: &mut usize,
    grids: &mut [Grid],
) -> bool {
    let Some(r) = pending else { return false };
    if grids.get(r.grid).is_none_or(|g| g.name != r.from) {
        *pending = None;
        return false;
    }
    let (mut go, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::new("grid_rename")).show(ctx, |ui| {
        ui.heading("Rename grid");
        ui.add_space(8.0);
        ui.label(format!(
            "Another grid is also called \u{201c}{}\u{201d}. Give this one its own name to move it.",
            r.from
        ));
        ui.add_space(8.0);
        let edit = ui.text_edit_singleline(&mut r.name);
        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let problem = name_problem(grids, r.grid, &r.name);
        // Enter on a name that cannot be used keeps the box focused, so typing goes on.
        if std::mem::take(&mut r.focus) || (enter && problem.is_some()) {
            edit.request_focus();
        }
        if let Some(p) = problem {
            ui.weak(p);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let ok = problem.is_none();
            go = ui.add_enabled(ok, egui::Button::new("Rename and move")).clicked() || (ok && enter);
            cancel = ui.button("Cancel").clicked();
        });
    });
    if !go {
        if cancel || modal.should_close() {
            *pending = None;
        }
        return false;
    }
    let (i, later) = (r.grid, r.later);
    grids[i].name = r.name.trim().to_string();
    *pending = None;
    if let Some(j) = move_grid(grids, i, later) {
        *selected = j;
    }
    true
}
