//! Unit tests for `popup_rows_input::release`: which row clicks keep the popup open for a swap, and
//! what happens to it when the swap fails.

use super::*;

#[test]
fn row_reopens_popup_defers_close_only_for_overflow_popup_rows() {
    let (pin, win, grid) = (Kind::Pin(0), Kind::Win(0), Kind::Grid(0));
    // Overflow rows that open another popup stay open for ReplaceNow.
    assert!(row_reopens_popup(true, true, pin, true, 0), "overflow group pin");
    assert!(row_reopens_popup(true, true, pin, false, 2), "overflow multi-window app pin");
    assert!(row_reopens_popup(true, true, win, false, 2), "overflow multi-window group");
    assert!(row_reopens_popup(true, true, grid, false, 0), "overflow grid opens its tiles");
    // Overflow rows that launch or toggle close first.
    assert!(!row_reopens_popup(true, true, pin, false, 0), "overflow unopened app pin launches");
    assert!(!row_reopens_popup(true, true, pin, false, 1), "overflow single-window app pin toggles");
    assert!(!row_reopens_popup(true, true, win, false, 0), "overflow empty group");
    assert!(!row_reopens_popup(true, true, win, false, 1), "overflow single-window group toggles");
    // Non-overflow popups or popups without an owner bar always close first.
    assert!(!row_reopens_popup(false, true, pin, true, 2));
    assert!(!row_reopens_popup(false, true, win, false, 2));
    assert!(!row_reopens_popup(true, false, pin, true, 2));
    assert!(!row_reopens_popup(true, false, win, false, 2));
    assert!(!row_reopens_popup(true, false, grid, false, 0));
}

#[test]
fn a_failed_grid_swap_keeps_more_open() {
    assert!(!close_after_row(true, true, true), "More keeps the focus and stays");
    assert!(close_after_row(true, false, true), "a pin or window row's popup that did not open");
    // Replaced, closing or closed already, and rows that closed it before acting.
    assert!(!close_after_row(true, false, false));
    assert!(!close_after_row(true, true, false));
    assert!(!close_after_row(false, false, true));
}

#[test]
fn a_row_replaces_only_a_popup_still_open_after_capture() {
    assert!(row_may_act(true, true), "the open popup is replaced");
    assert!(!row_may_act(true, false), "a popup closing meanwhile is not replaced by a fresh open");
    // A row that closed the popup itself still launches or toggles.
    assert!(row_may_act(false, false) && row_may_act(false, true));
}
