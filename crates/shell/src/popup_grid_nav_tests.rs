//! Grid popup keyboard movement over slot indices.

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

#[test]
fn a_key_with_no_focus_after_scrolling_starts_from_the_view() {
    // Row 1 (3 4 5) is shown but holds nothing: only 0 above and 6, 7 below.
    let ok = |i: usize| [0, 6, 7].contains(&i);
    let go = |anchor, mv| from_view(3, 8, 3..6, anchor, mv, ok);
    assert_eq!(go(1, Down), Some(7), "the anchor's column below");
    assert_eq!(go(0, PageDown), Some(6));
    assert_eq!(go(1, Up), Some(0));
    assert_eq!((go(1, Right), go(1, Next)), (Some(6), Some(6)), "on from the view, not from the top");
    assert_eq!((go(1, Left), go(1, Prev)), (Some(0), Some(0)));
    assert_eq!((go(1, First), go(1, Last)), (Some(0), Some(7)));
    // With a tile on screen every arrow lands in view.
    for mv in [Left, Right, Up, Down, Next, Prev, PageUp, PageDown] {
        assert_eq!(from_view(3, 8, 6..8, 1, mv, ok), Some(7), "{mv:?}");
    }
}
