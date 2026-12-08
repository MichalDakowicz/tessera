//! Keyboard movement on a folder page, whose Open in File Explorer row sits below the tiles (and
//! Back above them when there is a page to go back to). Index maths only, built on
//! `popup_grid_nav`: the row is the last stop going down and the end of the Tab cycle.

use std::ops::Range;

use crate::popup_grid_nav::{from_view, from_view_back, in_view, target, with_back, Move, Spot};

/// Whether `mv` heads down the page: past the last row it reaches the Explorer row.
fn downward(mv: Move) -> bool {
    matches!(mv, Move::Down | Move::Right | Move::PageDown)
}

/// Where `mv` takes focus from `from` on a folder page, or None when it stays. `back` says the
/// page has a Back row above its tiles. From the Explorer row, Up, Left, PageUp, Shift+Tab and End
/// go to the last tile (Back when there is none), Home to the first, and Tab round to Back or the
/// first tile. Going down past the last tile, or Tab from it, reaches the Explorer row, as does
/// Shift+Tab from Back or, with no Back, from the first tile.
pub(crate) fn with_foot(
    cols: usize,
    len: usize,
    from: Spot,
    mv: Move,
    page: usize,
    back: bool,
    ok: impl Fn(usize) -> bool,
) -> Option<Spot> {
    let top = back.then_some(Spot::Back);
    if from == Spot::Explorer {
        let first = (0..len).find(|&i| ok(i)).map(Spot::Tile);
        let last = (0..len).rev().find(|&i| ok(i)).map(Spot::Tile);
        return match mv {
            Move::Up | Move::Left | Move::PageUp | Move::Prev | Move::Last => last.or(top),
            Move::First => first.or(top),
            Move::Next => top.or(first),
            Move::Down | Move::Right | Move::PageDown => None,
        };
    }
    let to = match from {
        Spot::Tile(i) if !back => target(cols, len, Some(i), mv, page, &ok).map(Spot::Tile),
        _ => with_back(cols, len, from, mv, page, &ok),
    };
    let wrapped = match (mv, from, to) {
        (Move::Next, _, None | Some(Spot::Back)) => true,
        (Move::Next, Spot::Tile(i), Some(Spot::Tile(t))) => t < i,
        (Move::Prev, Spot::Back, _) => true,
        (Move::Prev, Spot::Tile(i), t) if !back => !matches!(t, Some(Spot::Tile(t)) if t < i),
        _ => false,
    };
    if wrapped || (downward(mv) && to.is_none()) {
        Some(Spot::Explorer)
    } else {
        to
    }
}

/// `with_foot` when a scroll left no tile focused: the key goes on from the `visible` slots, as
/// `from_view` (`from_view_back` with a Back row) has it, except that the Explorer row ends the
/// way down and the Tab cycle where that would wrap to the top.
pub(crate) fn foot_view(
    cols: usize,
    len: usize,
    visible: Range<usize>,
    anchor: usize,
    mv: Move,
    back: bool,
    ok: impl Fn(usize) -> bool,
) -> Option<Spot> {
    let to = if back {
        from_view_back(cols, len, visible.clone(), anchor, mv, &ok)
    } else {
        from_view(cols, len, visible.clone(), anchor, mv, &ok).map(Spot::Tile)
    };
    let shown = in_view(cols, visible.clone(), anchor, &ok).is_some();
    let wrapped = !shown
        && match (mv, to) {
            (Move::Next, None | Some(Spot::Back)) => true,
            (Move::Next, Some(Spot::Tile(t))) => t < visible.start,
            (Move::Prev, t) if !back => !matches!(t, Some(Spot::Tile(t)) if t < visible.start),
            _ => false,
        };
    if wrapped || (downward(mv) && to.is_none()) {
        Some(Spot::Explorer)
    } else {
        to
    }
}

#[cfg(test)]
#[path = "popup_grid_nav_foot_tests.rs"]
mod tests;
