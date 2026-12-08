//! The inline Name box of the Grids page: it edits a draft and saves only a name the grid can
//! take, by the same rules as the rename before a move.

use eframe::egui;
use tessera_core::Grid;

use crate::grid_order::name_problem;

/// Text typed into the Name box that differs from the grid's saved name.
pub struct NameDraft {
    grid: usize,
    /// The grid's name when the draft was typed; the draft is dropped once it changes elsewhere.
    from: String,
    text: String,
}

/// Take `text` typed for grid `i`: a valid name is saved trimmed, an invalid one only drafted.
/// True when the grid's name changed.
pub fn type_name(draft: &mut Option<NameDraft>, grids: &mut [Grid], i: usize, text: String) -> bool {
    let mut changed = false;
    if name_problem(grids, i, &text).is_none() {
        let name = text.trim();
        changed = grids[i].name != name;
        grids[i].name = name.to_string();
    }
    let from = grids[i].name.clone();
    *draft = (text != from).then_some(NameDraft { grid: i, from, text });
    changed
}

/// The draft for grid `i`, dropped when it belongs to another grid or the name changed elsewhere.
fn current<'a>(draft: &'a mut Option<NameDraft>, grids: &[Grid], i: usize) -> Option<&'a NameDraft> {
    if draft.as_ref().is_some_and(|d| d.grid != i || grids.get(i).is_none_or(|g| g.name != d.from)) {
        *draft = None;
    }
    draft.as_ref()
}

/// Why the draft for grid `i` cannot be saved, if there is one.
pub fn draft_problem(draft: &mut Option<NameDraft>, grids: &[Grid], i: usize) -> Option<&'static str> {
    current(draft, grids, i).and_then(|d| name_problem(grids, i, &d.text))
}

/// The Name box for grid `i`. Leaving it with an invalid name shows the saved name again.
/// True when the grid's name changed.
pub fn name_box(ui: &mut egui::Ui, draft: &mut Option<NameDraft>, grids: &mut [Grid], i: usize) -> bool {
    let mut text = current(draft, grids, i).map_or_else(|| grids[i].name.clone(), |d| d.text.clone());
    let edit = ui.text_edit_singleline(&mut text);
    // A frame can both change the text and lose focus, so the draft is judged after the edit.
    let changed = edit.changed() && type_name(draft, grids, i, text);
    if edit.lost_focus() {
        *draft = None;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_core::{Placement, PINNED_GRID};

    fn grid(name: &str) -> Grid {
        Grid { name: name.into(), placement: Placement::NextToStart, columns: 1, rows: 1, slots: vec![] }
    }

    #[test]
    fn only_valid_names_are_saved_and_trimmed() {
        let mut g = vec![grid("Agents"), grid("Tools"), grid(PINNED_GRID)];
        let mut d = None;
        assert!(!type_name(&mut d, &mut g, 0, "tools".into()));
        assert_eq!(g[0].name, "Agents");
        assert!(draft_problem(&mut d, &g, 0).is_some_and(|p| p.contains("Another grid")));
        assert!(!type_name(&mut d, &mut g, 0, "  ".into()));
        assert!(!type_name(&mut d, &mut g, 0, "Pinned".into()));
        assert_eq!(g[0].name, "Agents");
        assert!(type_name(&mut d, &mut g, 0, "Apps ".into()));
        assert_eq!(g[0].name, "Apps");
        // The trailing space stays in the box while the name is saved without it.
        assert!(d.as_ref().is_some_and(|d| d.text == "Apps "));
        assert_eq!(draft_problem(&mut d, &g, 0), None);
        assert!(!type_name(&mut d, &mut g, 0, "Apps".into()));
        assert!(d.is_none());
    }

    #[test]
    fn a_draft_is_dropped_for_another_grid_or_an_outside_rename() {
        let mut g = vec![grid("Agents"), grid("Tools")];
        let mut d = None;
        type_name(&mut d, &mut g, 0, "Tools".into());
        assert!(draft_problem(&mut d, &g, 1).is_none() && d.is_none());
        type_name(&mut d, &mut g, 0, "Tools".into());
        g[0].name = "Renamed".into();
        assert!(draft_problem(&mut d, &g, 0).is_none() && d.is_none());
    }
}
