//! The grid the shell edits on its own (pin, unpin, reorder), and how the settings app
//! keeps it when it saves over a file the shell changed.

use crate::{Config, Grid, Placement};

/// Name of the taskbar grid that holds pins made from the bar.
pub const PINNED_GRID: &str = "Pinned";

fn is_pinned(g: &Grid) -> bool {
    g.name == PINNED_GRID && g.placement == Placement::InTaskbar
}

/// Make `cfg`'s pinned grid the one in `disk` (removing it when `disk` has none); everything
/// else in `cfg` stays. The grid keeps the position the in-memory one had, or goes last.
pub fn adopt_pinned(cfg: &mut Config, disk: &Config) {
    let theirs = disk.grids.iter().find(|g| is_pinned(g)).cloned();
    let at = cfg.grids.iter().position(is_pinned);
    match (at, theirs) {
        (Some(i), Some(g)) => cfg.grids[i] = g,
        (Some(i), None) => {
            cfg.grids.remove(i);
        }
        (None, Some(g)) => cfg.grids.push(g),
        (None, None) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Slot;

    fn pinned(paths: &[&str]) -> Grid {
        Grid {
            name: PINNED_GRID.into(),
            placement: Placement::InTaskbar,
            columns: 1,
            rows: 1,
            slots: paths.iter().map(|p| Slot::App { path: (*p).into(), label: None }).collect(),
        }
    }

    #[test]
    fn adopts_replaces_and_removes() {
        let other = Grid { name: "Other".into(), ..pinned(&["x"]) };
        let mut mine = Config { grids: vec![pinned(&["a"]), other.clone()], ..Config::default() };
        let disk = Config { grids: vec![other.clone(), pinned(&["b", "c"])], ..Config::default() };
        adopt_pinned(&mut mine, &disk);
        assert_eq!(mine.grids, vec![pinned(&["b", "c"]), other.clone()]);
        adopt_pinned(&mut mine, &Config::default());
        assert_eq!(mine.grids, vec![other.clone()]);
        adopt_pinned(&mut mine, &disk);
        assert_eq!(mine.grids, vec![other, pinned(&["b", "c"])]);
    }
}
