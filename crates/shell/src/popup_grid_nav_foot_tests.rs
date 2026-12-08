//! Keyboard movement on a folder page with its Explorer row, with and without Back.

use super::*;

const ALL: fn(usize) -> bool = |_| true;

/// Six entries in rows of four: 0 1 2 3 / 4 5.
fn go(from: Spot, mv: Move, back: bool) -> Option<Spot> {
    with_foot(4, 6, from, mv, 2, back, ALL)
}

#[test]
fn going_down_past_the_last_row_reaches_the_explorer_row_and_stops() {
    for back in [false, true] {
        assert_eq!(go(Spot::Tile(4), Move::Down, back), Some(Spot::Explorer));
        assert_eq!(go(Spot::Tile(2), Move::Down, back), Some(Spot::Tile(5)), "the nearest tile below first");
        assert_eq!(go(Spot::Tile(5), Move::Right, back), Some(Spot::Explorer));
        assert_eq!(go(Spot::Tile(5), Move::PageDown, back), Some(Spot::Explorer));
        assert_eq!(go(Spot::Explorer, Move::Down, back), None);
        assert_eq!(go(Spot::Explorer, Move::Right, back), None);
    }
}

#[test]
fn going_up_from_the_explorer_row_reaches_the_last_tile() {
    for back in [false, true] {
        for mv in [Move::Up, Move::Left, Move::PageUp, Move::Prev, Move::Last] {
            assert_eq!(go(Spot::Explorer, mv, back), Some(Spot::Tile(5)), "{mv:?}");
        }
        assert_eq!(go(Spot::Explorer, Move::First, back), Some(Spot::Tile(0)));
    }
    // Up from the first row still reaches Back, never the Explorer row.
    assert_eq!(go(Spot::Tile(1), Move::Up, true), Some(Spot::Back));
    assert_eq!(go(Spot::Tile(1), Move::Up, false), None);
}

#[test]
fn tab_runs_back_then_tiles_then_explorer_and_round() {
    assert_eq!(go(Spot::Back, Move::Next, true), Some(Spot::Tile(0)));
    assert_eq!(go(Spot::Tile(5), Move::Next, true), Some(Spot::Explorer));
    assert_eq!(go(Spot::Explorer, Move::Next, true), Some(Spot::Back));
    // Shift+Tab the other way round.
    assert_eq!(go(Spot::Back, Move::Prev, true), Some(Spot::Explorer));
    assert_eq!(go(Spot::Tile(0), Move::Prev, true), Some(Spot::Back));
    assert_eq!(go(Spot::Tile(3), Move::Prev, true), Some(Spot::Tile(2)));
    // With no Back, the tiles and the Explorer row alone.
    assert_eq!(go(Spot::Tile(5), Move::Next, false), Some(Spot::Explorer));
    assert_eq!(go(Spot::Explorer, Move::Next, false), Some(Spot::Tile(0)));
    assert_eq!(go(Spot::Tile(0), Move::Prev, false), Some(Spot::Explorer));
    assert_eq!(go(Spot::Tile(4), Move::Next, false), Some(Spot::Tile(5)));
}

#[test]
fn a_page_with_no_entries_moves_between_its_action_rows() {
    let none = |from, mv, back| with_foot(4, 1, from, mv, 2, back, |_| false);
    assert_eq!(none(Spot::Back, Move::Down, true), Some(Spot::Explorer));
    assert_eq!(none(Spot::Back, Move::Next, true), Some(Spot::Explorer));
    assert_eq!(none(Spot::Explorer, Move::Up, true), Some(Spot::Back));
    assert_eq!(none(Spot::Explorer, Move::Next, true), Some(Spot::Back));
    // A page from the bar has the Explorer row alone: focus stays on it.
    for mv in [Move::Up, Move::Down, Move::Next, Move::Prev, Move::First, Move::Last] {
        assert_eq!(none(Spot::Explorer, mv, false), None, "{mv:?}");
    }
}

#[test]
fn single_entry_tab_goes_to_the_explorer_row_and_back() {
    let one = |from, mv| with_foot(4, 1, from, mv, 2, false, ALL);
    assert_eq!(one(Spot::Tile(0), Move::Next), Some(Spot::Explorer));
    assert_eq!(one(Spot::Tile(0), Move::Prev), Some(Spot::Explorer));
    assert_eq!(one(Spot::Explorer, Move::Next), Some(Spot::Tile(0)));
}

#[test]
fn after_a_scroll_the_explorer_row_still_ends_the_way_down_and_the_tab_cycle() {
    // Twelve entries in rows of two, rows 2 and 3 (slots 4..8) on screen, focus last on slot 0.
    let view = |mv, back| foot_view(2, 12, 4..8, 0, mv, back, ALL);
    assert_eq!(view(Move::Down, false), Some(Spot::Tile(4)), "the tile shown in its column first");
    assert_eq!(view(Move::Next, false), Some(Spot::Tile(4)));
    // From the last rows, with nothing further down.
    let end = |mv, back| foot_view(2, 12, 8..12, 0, mv, back, |i| i < 8);
    assert_eq!(end(Move::Down, false), Some(Spot::Explorer));
    assert_eq!(end(Move::Next, false), Some(Spot::Explorer), "Tab would wrap to the top");
    assert_eq!(end(Move::Next, true), Some(Spot::Explorer), "not Back: the Explorer row comes first");
    assert_eq!(end(Move::Prev, false), Some(Spot::Tile(7)));
    // At the top with nothing above: Shift+Tab wraps to the Explorer row, or Back.
    let top = |mv, back| foot_view(2, 12, 0..4, 9, mv, back, |i| i >= 4);
    assert_eq!(top(Move::Prev, false), Some(Spot::Explorer));
    assert_eq!(top(Move::Prev, true), Some(Spot::Back));
}
