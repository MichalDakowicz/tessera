//! Pure rules of the Grids page: which grids move, how they move, and the names they need.

use tessera_core::{Grid, Placement, PINNED_GRID};

/// Grids drawn as one bar button each, whose config order is their order on the bar.
pub fn movable(g: &Grid) -> bool {
    matches!(g.placement, Placement::NextToStart | Placement::NextToTray)
}

/// The shell's own pin grid: pin, unpin and reorder on the bar edit it, so it stays in the taskbar.
pub fn placement_locked(g: &Grid) -> bool {
    g.name == PINNED_GRID && g.placement == Placement::InTaskbar
}

/// The grid that `i` trades places with to move one step earlier or later among the grids of
/// its placement. Grids of other placements in between keep their positions.
pub fn step_target(grids: &[Grid], i: usize, later: bool) -> Option<usize> {
    let g = grids.get(i).filter(|g| movable(g))?;
    let same = |j: &usize| grids[*j].placement == g.placement;
    if later {
        (i + 1..grids.len()).find(same)
    } else {
        (0..i).rev().find(same)
    }
}

/// Move grid `i` one step; returns its new index, or None when it cannot move that way.
pub fn move_grid(grids: &mut [Grid], i: usize, later: bool) -> Option<usize> {
    let j = step_target(grids, i, later)?;
    grids.swap(i, j);
    Some(j)
}

/// True when another grid has the same name. Merging with outside edits pairs grids by name
/// and by position among equal names, so such a grid gets a distinct name before it moves.
pub fn name_shared(grids: &[Grid], i: usize) -> bool {
    let Some(g) = grids.get(i) else { return false };
    grids.iter().enumerate().any(|(j, o)| j != i && o.name == g.name)
}

/// True when `name` is non-empty and no grid other than `i` uses it.
pub fn name_free(grids: &[Grid], i: usize, name: &str) -> bool {
    !name.trim().is_empty() && grids.iter().enumerate().all(|(j, g)| j == i || g.name != name)
}

/// The first of "`name` 2", "`name` 3", ... that no grid other than `i` uses.
pub fn distinct_name(grids: &[Grid], i: usize, name: &str) -> String {
    (2..).map(|n| format!("{name} {n}")).find(|c| name_free(grids, i, c)).unwrap_or_default()
}

/// Name for a new grid: "Grid n" from the next number, skipping names already in use.
pub fn new_grid_name(grids: &[Grid]) -> String {
    (grids.len() + 1..).map(|n| format!("Grid {n}")).find(|c| name_free(grids, usize::MAX, c)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Placement::*;

    fn grid(name: &str, placement: Placement) -> Grid {
        Grid { name: name.into(), placement, columns: 1, rows: 1, slots: vec![] }
    }

    fn names(grids: &[Grid]) -> Vec<&str> {
        grids.iter().map(|g| g.name.as_str()).collect()
    }

    #[test]
    fn only_adjacent_grids_move() {
        assert!(movable(&grid("a", NextToStart)) && movable(&grid("a", NextToTray)));
        assert!(!movable(&grid("a", InTaskbar)) && !movable(&grid("a", StartMenu)));
        let mut g = vec![grid("a", InTaskbar), grid("b", InTaskbar)];
        assert_eq!(move_grid(&mut g, 0, true), None);
        assert_eq!(names(&g), ["a", "b"]);
    }

    #[test]
    fn moves_skip_other_placements_and_stop_at_the_ends() {
        let mut g = vec![
            grid("s1", NextToStart),
            grid("p", InTaskbar),
            grid("t1", NextToTray),
            grid("s2", NextToStart),
            grid("m", StartMenu),
        ];
        assert_eq!(step_target(&g, 0, false), None);
        assert_eq!(step_target(&g, 3, true), None);
        assert_eq!(step_target(&g, 2, true), None);
        assert_eq!(step_target(&g, 9, true), None);
        assert_eq!(move_grid(&mut g, 3, false), Some(0));
        assert_eq!(names(&g), ["s2", "p", "t1", "s1", "m"]);
        assert_eq!(move_grid(&mut g, 0, true), Some(3));
        assert_eq!(names(&g), ["s1", "p", "t1", "s2", "m"]);
    }

    #[test]
    fn only_the_taskbar_pinned_grid_is_locked() {
        assert!(placement_locked(&grid(PINNED_GRID, InTaskbar)));
        assert!(!placement_locked(&grid(PINNED_GRID, StartMenu)));
        assert!(!placement_locked(&grid("Agents", InTaskbar)));
    }

    #[test]
    fn shared_names_need_a_distinct_one() {
        let g = vec![grid("Agents", NextToStart), grid("Tools", NextToTray), grid("Agents", NextToTray)];
        assert!(name_shared(&g, 0) && name_shared(&g, 2));
        assert!(!name_shared(&g, 1) && !name_shared(&g, 7));
        assert!(!name_free(&g, 0, "Agents") && !name_free(&g, 0, "Tools") && !name_free(&g, 0, "  "));
        assert!(name_free(&g, 1, "Tools"));
        assert_eq!(distinct_name(&g, 2, "Agents"), "Agents 2");
        let g2 = [g.clone(), vec![grid("Agents 2", StartMenu)]].concat();
        assert_eq!(distinct_name(&g2, 2, "Agents"), "Agents 3");
    }

    #[test]
    fn new_grids_get_unused_names() {
        assert_eq!(new_grid_name(&[]), "Grid 1");
        let g = vec![grid("Grid 2", InTaskbar), grid("x", InTaskbar)];
        assert_eq!(new_grid_name(&g), "Grid 3");
        let g = vec![grid("Grid 3", InTaskbar), grid("x", InTaskbar)];
        assert_eq!(new_grid_name(&g), "Grid 4");
    }
}
