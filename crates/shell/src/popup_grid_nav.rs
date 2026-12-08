//! Keyboard movement over the grid popup's tiles: index maths on a row-major slot list, with no
//! window and no allocation. A slot can take focus when `ok` says so (not a hole, not disabled).

use std::ops::Range;

/// One navigation key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Move {
    Left,
    Right,
    Up,
    Down,
    First,
    Last,
    PageUp,
    PageDown,
    /// Tab: the next tile, wrapping past the last.
    Next,
    /// Shift+Tab.
    Prev,
}

/// The slot `mv` moves focus to, or None when focus stays. `cols` columns over `len` slots;
/// `from` is the focused slot, `page` the rows a page key moves.
///
/// Left and Right walk reading order, crossing rows. Up and Down take the nearest filled slot
/// by column in the next row that has one, so every tile stays reachable past holes. Home and
/// End go to the first and last tile. With no focus yet, a key lands on the first tile (the
/// last for Shift+Tab). Tab wraps, the arrows and page keys stop at the ends.
pub(crate) fn target(
    cols: usize,
    len: usize,
    from: Option<usize>,
    mv: Move,
    page: usize,
    ok: impl Fn(usize) -> bool,
) -> Option<usize> {
    let cols = cols.max(1);
    let from = from.filter(|&i| i < len);
    let first = || (0..len).find(|&i| ok(i));
    let last = || (0..len).rev().find(|&i| ok(i));
    let to = match (mv, from) {
        (Move::First, _) => first(),
        (Move::Last, _) | (Move::Prev, None) => last(),
        (_, None) => first(),
        (Move::Right, Some(i)) => (i + 1..len).find(|&j| ok(j)),
        (Move::Left, Some(i)) => (0..i).rev().find(|&j| ok(j)),
        (Move::Next, Some(i)) => (i + 1..len).chain(0..i).find(|&j| ok(j)),
        (Move::Prev, Some(i)) => (0..i).rev().chain((i + 1..len).rev()).find(|&j| ok(j)),
        (Move::Down, Some(i)) => by_row(cols, len, i, true, &ok),
        (Move::Up, Some(i)) => by_row(cols, len, i, false, &ok),
        (Move::PageDown | Move::PageUp, Some(i)) => {
            let down = mv == Move::PageDown;
            let mut at = i;
            for _ in 0..page.max(1) {
                match by_row(cols, len, at, down, &ok) {
                    Some(next) => at = next,
                    None => break,
                }
            }
            Some(at)
        }
    };
    to.filter(|&t| Some(t) != from)
}

/// Where focus is on a page with an action row (Back) above its tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    Back,
    Tile(usize),
    /// A folder page's Open in File Explorer row, below the tiles (`popup_grid_nav_foot`).
    Explorer,
}

/// Where `mv` takes focus from `from` on a page whose Back row sits above the tiles, or None when
/// it stays. Up, Left and PageUp reach Back from where the tiles end that way; Tab and Shift+Tab
/// pass through it on their way round. From Back, any other key enters the tiles as `target`
/// does with no focus yet.
pub(crate) fn with_back(
    cols: usize,
    len: usize,
    from: Spot,
    mv: Move,
    page: usize,
    ok: impl Fn(usize) -> bool,
) -> Option<Spot> {
    let up = matches!(mv, Move::Up | Move::Left | Move::PageUp);
    let Spot::Tile(i) = from else {
        return if up { None } else { target(cols, len, None, mv, page, ok).map(Spot::Tile) };
    };
    let to = target(cols, len, Some(i), mv, page, ok);
    let back = match mv {
        _ if up => to.is_none(),
        Move::Next => to.is_none_or(|t| t < i),
        Move::Prev => to.is_none_or(|t| t > i),
        _ => false,
    };
    if back {
        Some(Spot::Back)
    } else {
        to.map(Spot::Tile)
    }
}

/// Where focus on `from` goes once only the `visible` slots are on screen, so a key never acts
/// on a tile out of sight: `from` itself while shown, else the shown slot that is `ok` nearest
/// to it in its column, else the first shown one. None when nothing shown can take focus.
pub(crate) fn in_view(cols: usize, visible: Range<usize>, from: usize, ok: impl Fn(usize) -> bool) -> Option<usize> {
    if visible.contains(&from) {
        return Some(from);
    }
    let cols = cols.max(1);
    let column = visible.clone().filter(|&j| j % cols == from % cols && ok(j));
    column.min_by_key(|&j| (j / cols).abs_diff(from / cols)).or_else(|| visible.clone().find(|&j| ok(j)))
}

/// The slot `mv` moves focus to when scrolling left none focused, starting from the `visible`
/// slots and never from the top of the page. `anchor` is the slot focus was last on: a tile on
/// screen takes focus as `in_view` picks it. With none on screen the key goes on from the view
/// the way it points, Up and Down by the anchor's column; Home, End and a wrapping Tab still
/// reach the ends.
pub(crate) fn from_view(
    cols: usize,
    len: usize,
    visible: Range<usize>,
    anchor: usize,
    mv: Move,
    ok: impl Fn(usize) -> bool,
) -> Option<usize> {
    let cols = cols.max(1);
    let first = || (0..len).find(|&i| ok(i));
    let last = || (0..len).rev().find(|&i| ok(i));
    match mv {
        Move::First => return first(),
        Move::Last => return last(),
        _ => {}
    }
    if let Some(shown) = in_view(cols, visible.clone(), anchor, &ok) {
        return Some(shown);
    }
    let at = visible.start + anchor % cols;
    let after = || (visible.start..len).find(|&i| ok(i));
    let before = || (0..visible.start.min(len)).rev().find(|&i| ok(i));
    match mv {
        Move::Down | Move::PageDown => by_row(cols, len, at, true, &ok),
        Move::Up | Move::PageUp => by_row(cols, len, at, false, &ok),
        Move::Right => after(),
        Move::Left => before(),
        Move::Next => after().or_else(first),
        Move::Prev => before().or_else(last),
        Move::First | Move::Last => None,
    }
}

/// `from_view` on a page whose Back row sits above the tiles, so Back stays in the way round: a
/// Tab or Shift+Tab that would wrap past the end of the tiles stops on Back, and Up, Left or
/// PageUp with no tile that way reach it, as `with_back` does from a focused tile.
pub(crate) fn from_view_back(
    cols: usize,
    len: usize,
    visible: Range<usize>,
    anchor: usize,
    mv: Move,
    ok: impl Fn(usize) -> bool,
) -> Option<Spot> {
    let shown = !matches!(mv, Move::First | Move::Last) && in_view(cols, visible.clone(), anchor, &ok).is_some();
    let to = from_view(cols, len, visible.clone(), anchor, mv, &ok);
    let back = !shown
        && match mv {
            Move::Next => to.is_none_or(|t| t < visible.start),
            Move::Prev => to.is_none_or(|t| t >= visible.start),
            Move::Up | Move::Left | Move::PageUp => to.is_none(),
            _ => false,
        };
    if back {
        Some(Spot::Back)
    } else {
        to.map(Spot::Tile)
    }
}

/// The slot in the nearest row below (or above) `from` that has one `ok`, in the column closest
/// to `from`'s, the left one on a tie.
fn by_row(cols: usize, len: usize, from: usize, down: bool, ok: &impl Fn(usize) -> bool) -> Option<usize> {
    let (row, col) = (from / cols, from % cols);
    let pick =
        |r: usize| (r * cols..((r + 1) * cols).min(len)).filter(|&j| ok(j)).min_by_key(|&j| (j % cols).abs_diff(col));
    if down {
        (row + 1..len.div_ceil(cols)).find_map(pick)
    } else {
        (0..row).rev().find_map(pick)
    }
}

#[cfg(test)]
#[path = "popup_grid_nav_tests.rs"]
mod tests;
