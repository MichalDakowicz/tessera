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
mod tests {
    use super::*;
    use Move::*;

    /// Three columns, holes at 1 and 7, the last row partial:
    ///   0 . 2
    ///   3 4 5
    ///   6 . 8
    ///   9
    fn ok(i: usize) -> bool {
        ![1, 7].contains(&i)
    }
    const LEN: usize = 10;

    fn go(from: Option<usize>, mv: Move) -> Option<usize> {
        target(3, LEN, from, mv, 2, ok)
    }

    #[test]
    fn left_and_right_walk_reading_order_past_holes_and_stop_at_the_ends() {
        assert_eq!(go(Some(0), Right), Some(2), "skips the hole");
        assert_eq!(go(Some(2), Right), Some(3), "crosses to the next row");
        assert_eq!(go(Some(3), Left), Some(2));
        assert_eq!(go(Some(9), Right), None);
        assert_eq!(go(Some(0), Left), None);
    }

    #[test]
    fn up_and_down_take_the_nearest_column_and_skip_rows_with_nothing() {
        assert_eq!(go(Some(0), Down), Some(3));
        assert_eq!(go(Some(4), Down), Some(6), "6 and 8 are as near: the left one");
        assert_eq!(go(Some(5), Down), Some(8));
        assert_eq!(go(Some(8), Down), Some(9), "the last row is partial");
        assert_eq!(go(Some(9), Down), None);
        assert_eq!(go(Some(4), Up), Some(0), "hole above: nearest in the row");
        assert_eq!(go(Some(0), Up), None);
        // A row that is all holes is stepped over.
        assert_eq!(target(1, 3, Some(0), Down, 1, |i| i != 1), Some(2));
    }

    #[test]
    fn home_end_and_tab_wrap_or_stop_as_specified() {
        assert_eq!(go(Some(4), First), Some(0));
        assert_eq!(go(Some(0), First), None);
        assert_eq!(go(Some(4), Last), Some(9));
        assert_eq!(go(Some(9), Next), Some(0), "Tab wraps");
        assert_eq!(go(Some(0), Prev), Some(9), "Shift+Tab wraps");
        assert_eq!(go(Some(6), Next), Some(8));
        assert_eq!(go(Some(2), Prev), Some(0));
    }

    #[test]
    fn page_keys_move_whole_rows_and_stop_at_the_ends() {
        let tall = |from, mv| target(1, 8, from, mv, 3, |_| true);
        assert_eq!(tall(Some(1), PageDown), Some(4));
        assert_eq!(tall(Some(6), PageDown), Some(7), "stops at the last row");
        assert_eq!(tall(Some(7), PageDown), None);
        assert_eq!(tall(Some(2), PageUp), Some(0));
        assert_eq!(tall(Some(0), PageUp), None);
    }

    #[test]
    fn without_focus_keys_land_on_the_first_tile_and_shift_tab_on_the_last() {
        for mv in [Left, Right, Up, Down, Next, PageUp, PageDown] {
            assert_eq!(go(None, mv), Some(0), "{mv:?}");
        }
        assert_eq!(go(None, Prev), Some(9));
        assert_eq!(target(3, 4, None, Down, 1, |_| false), None, "nothing can take focus");
        assert_eq!(go(Some(40), Right), Some(0), "a stale focus counts as none");
    }

    #[test]
    fn focus_scrolled_out_of_sight_moves_to_its_column_on_screen() {
        // Rows 1 and 2 shown: 3 4 5 / 6 . 8
        assert_eq!(in_view(3, 3..9, 4, ok), Some(4), "still shown: it stays");
        assert_eq!(in_view(3, 3..9, 0, ok), Some(3), "above: the nearest row in its column");
        assert_eq!(in_view(3, 3..9, 9, ok), Some(6), "below: the nearest row in its column");
        assert_eq!(in_view(3, 3..9, 2, ok), Some(5));
        // Row 2 alone: its middle column is a hole, so the first shown tile takes focus.
        assert_eq!(in_view(3, 6..9, 1, ok), Some(6));
        assert_eq!(in_view(3, 6..9, 0, |_| false), None, "nothing shown can take focus");
        assert_eq!(in_view(3, 0..0, 4, ok), None, "nothing shown");
    }

    #[test]
    fn a_page_of_zero_rows_still_moves_one() {
        assert_eq!(target(1, 4, Some(0), PageDown, 0, |_| true), Some(1));
    }
}
