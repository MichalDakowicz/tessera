//! Which grid of one side is which grid of the base, for the three-way merge.
//!
//! A name alone is no identity: two grids may share one, and renaming or deleting the first
//! would make the second look like it. So a side's grids pair with the base's in passes, the
//! surest first:
//! 1. the shell's pin grid, the first `Pinned` in the taskbar, as the shell picks it;
//! 2. grids equal in every field, in order;
//! 3. grids of the same name, the most alike first (shared slots, then placement);
//! 4. renamed grids: another name with the same size and slots.
//!
//! A grid left over is new on that side; a base grid left over was deleted there.

use std::cmp::Reverse;

use tessera_core::{Grid, Placement, Slot, PINNED_GRID};

fn is_pins(g: &Grid) -> bool {
    g.name == PINNED_GRID && g.placement == Placement::InTaskbar
}

/// Filled slots of `a` that `b` also has.
fn shared(a: &Grid, b: &Grid) -> usize {
    a.slots.iter().filter(|s| !matches!(s, Slot::Empty) && b.slots.contains(s)).count()
}

fn renamed(a: &Grid, b: &Grid) -> bool {
    a.name != b.name && (a.columns, a.rows) == (b.columns, b.rows) && a.slots == b.slots
}

struct Pairs {
    out: Vec<Option<usize>>,
    used: Vec<bool>,
}

impl Pairs {
    fn link(&mut self, s: usize, b: usize) {
        if self.out[s].is_none() && !self.used[b] {
            self.out[s] = Some(b);
            self.used[b] = true;
        }
    }

    fn free(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.out.len()).filter(|&s| self.out[s].is_none())
    }

    /// Pair each free side grid, in order, with the first free base grid that `fits`.
    fn first(&mut self, base: &[Grid], side: &[Grid], fits: impl Fn(&Grid, &Grid) -> bool) {
        for s in self.free().collect::<Vec<_>>() {
            if let Some(b) = (0..base.len()).find(|&b| !self.used[b] && fits(&base[b], &side[s])) {
                self.link(s, b);
            }
        }
    }
}

/// For each grid of `side`, the index of the base grid it is, or None when it is new.
pub fn pair(base: &[Grid], side: &[Grid]) -> Vec<Option<usize>> {
    let mut p = Pairs { out: vec![None; side.len()], used: vec![false; base.len()] };
    if let (Some(b), Some(s)) = (base.iter().position(is_pins), side.iter().position(is_pins)) {
        p.link(s, b);
    }
    p.first(base, side, |b, s| b == s);
    let mut alike: Vec<_> = p
        .free()
        .flat_map(|s| (0..base.len()).map(move |b| (s, b)))
        .filter(|&(s, b)| !p.used[b] && base[b].name == side[s].name)
        .map(|(s, b)| (Reverse(shared(&side[s], &base[b])), base[b].placement != side[s].placement, s, b))
        .collect();
    alike.sort();
    for (_, _, s, b) in alike {
        p.link(s, b);
    }
    p.first(base, side, renamed);
    p.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Placement::*;

    fn grid(name: &str, placement: Placement, paths: &[&str]) -> Grid {
        let slots = paths.iter().map(|p| Slot::App { path: (*p).into(), label: None }).collect();
        Grid { name: name.into(), placement, columns: 3, rows: 1, slots }
    }

    #[test]
    fn duplicates_pair_by_content_not_by_position_among_equal_names() {
        let base = [grid("X", NextToTray, &["a"]), grid("Y", NextToStart, &[]), grid("X", NextToTray, &["b"])];
        // The first X was deleted, the second gained a slot.
        let side = [base[1].clone(), grid("X", NextToTray, &["b", "c"])];
        assert_eq!(pair(&base, &side), [Some(1), Some(2)]);
        // The first X was renamed; the second is unchanged.
        let side = [grid("Z", NextToTray, &["a"]), base[1].clone(), base[2].clone()];
        assert_eq!(pair(&base, &side), [Some(0), Some(1), Some(2)]);
        // A new grid and a deleted one.
        assert_eq!(pair(&base, &[grid("N", InTaskbar, &["n"])]), [None]);
    }

    #[test]
    fn the_shell_pin_grid_pairs_past_a_same_named_one() {
        let base = [grid(PINNED_GRID, StartMenu, &["s"]), grid(PINNED_GRID, InTaskbar, &["a"])];
        let side = [grid(PINNED_GRID, StartMenu, &["t"]), grid(PINNED_GRID, InTaskbar, &["a", "b"])];
        assert_eq!(pair(&base, &side), [Some(0), Some(1)]);
        let side = [grid(PINNED_GRID, InTaskbar, &["a", "b"])];
        assert_eq!(pair(&base, &side), [Some(1)]);
    }

    #[test]
    fn equal_duplicates_keep_their_order() {
        let base = [grid("X", NextToTray, &["a"]), grid("X", NextToTray, &["a"])];
        assert_eq!(pair(&base, &base), [Some(0), Some(1)]);
    }
}
