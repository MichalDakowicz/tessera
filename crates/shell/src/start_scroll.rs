//! Scrolling of the Start menu's pinned tiles, in whole tile rows: which tiles are on screen, the
//! mouse wheel, and keeping the keyboard selection in view. Pure, so it is tested here.

use std::ops::Range;

/// One mouse wheel notch, as Windows reports it.
const NOTCH: i32 = 120;

/// Tile rows needed for `len` tiles in `cols` columns.
fn total_rows(len: usize, cols: usize) -> usize {
    len.div_ceil(cols.max(1))
}

/// The first row shown, kept so the last row never leaves a gap under it in the `rows` on
/// screen. A stale `top` (fewer pins, a smaller menu) is pulled back here.
pub(super) fn clamp_top(top: usize, len: usize, cols: usize, rows: usize) -> usize {
    top.min(total_rows(len, cols).saturating_sub(rows))
}

/// Indices of the tiles on screen with row `top` first.
pub(super) fn visible(top: usize, len: usize, cols: usize, rows: usize) -> Range<usize> {
    let cols = cols.max(1);
    let top = clamp_top(top, len, cols, rows);
    (top * cols).min(len)..((top + rows) * cols).min(len)
}

/// Apply a wheel `delta` to the first row `top`: one row per notch, up for a positive delta.
/// The part below one notch is returned with it, so touchpads scroll in steps too.
pub(super) fn wheel(top: usize, acc: i32, delta: i32, len: usize, cols: usize, rows: usize) -> (usize, i32) {
    let acc = acc.saturating_add(delta);
    let max = total_rows(len, cols).saturating_sub(rows) as isize;
    let top = clamp_top(top, len, cols, rows) as isize - (acc / NOTCH) as isize;
    (top.clamp(0, max) as usize, acc % NOTCH)
}

/// The first row that keeps row `row` among the `rows` on screen, moving as little as possible.
pub(super) fn follow(top: usize, row: usize, rows: usize) -> usize {
    if rows == 0 || row < top {
        row
    } else if row >= top + rows {
        row + 1 - rows
    } else {
        top
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_range_follows_the_first_row() {
        // 30 pins in 5 columns, 5 rows on screen: one row hidden at first.
        assert_eq!(visible(0, 30, 5, 5), 0..25);
        assert_eq!(visible(1, 30, 5, 5), 5..30);
        // Past the end it is pulled back so the last row sits at the bottom.
        assert_eq!(visible(4, 30, 5, 5), 5..30);
        assert_eq!(visible(3, 7, 5, 5), 0..7);
        assert_eq!(visible(0, 40, 5, 0), 0..0);
        assert_eq!(visible(0, 0, 5, 5), 0..0);
    }

    #[test]
    fn wheel_moves_a_row_per_notch_and_clamps() {
        assert_eq!(wheel(0, 0, -120, 30, 5, 5), (1, 0));
        assert_eq!(wheel(1, 0, -240, 30, 5, 5), (1, 0));
        assert_eq!(wheel(1, 0, 120, 30, 5, 5), (0, 0));
        assert_eq!(wheel(0, 0, 360, 30, 5, 5), (0, 0));
        assert_eq!(wheel(0, 0, -120, 25, 5, 5), (0, 0));
        assert_eq!(wheel(0, 0, -480, 60, 5, 5), (4, 0));
    }

    #[test]
    fn touchpad_deltas_accumulate_to_a_notch() {
        let (top, acc) = wheel(0, 0, -40, 30, 5, 5);
        assert_eq!((top, acc), (0, -40));
        let (top, acc) = wheel(top, acc, -40, 30, 5, 5);
        assert_eq!((top, acc), (0, -80));
        assert_eq!(wheel(top, acc, -50, 30, 5, 5), (1, -10));
    }

    #[test]
    fn selection_is_kept_in_view() {
        assert_eq!(follow(0, 3, 5), 0);
        assert_eq!(follow(0, 5, 5), 1);
        assert_eq!(follow(2, 1, 5), 1);
        assert_eq!(follow(1, 5, 5), 1);
        assert_eq!(follow(3, 0, 0), 0);
    }
}
