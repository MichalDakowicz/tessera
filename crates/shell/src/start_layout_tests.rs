//! Start menu geometry tests, against the Windows popover style.

use super::*;
use tessera_core::WINDOWS;

/// The Windows style's metrics at 100 %.
pub(in super::super) fn sample() -> Metrics {
    Metrics::new(&Px::new(&WINDOWS.metrics, 96))
}

/// The 642 x 726 client of the Windows Start menu at 100 %.
pub(in super::super) const CLIENT: RECT = RECT { left: 0, top: 0, right: 642, bottom: 726 };

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT { left, top, right, bottom }
}

#[test]
fn band_pill_and_edit_follow_the_style() {
    let (m, c) = (sample(), CLIENT);
    assert_eq!(band_rect(&c, &m), rect(0, 0, 642, 63));
    let field = field_rect(&c, &m);
    assert_eq!(field, rect(32, 16, 610, 48));
    assert_eq!(glyph_rect(&field, &m), rect(48, 16, 64, 48));
    // Text 44 from the pill's left, ending at its round end; a 19 px line centred.
    assert_eq!(edit_pos(&field, 19, &m), rect(76, 22, 594, 41));
}

#[test]
fn header_and_tiles_sit_where_windows_puts_them() {
    let (m, c) = (sample(), CLIENT);
    // Cap top 34 below the band, text left at 64, in line with the first tile's icon.
    assert_eq!(header_rect(&c, &m), rect(64, 93, 610, 113));
    let first = tile_rect(0, 0, &c, &m);
    assert_eq!(first, rect(32, 128, 128, 212));
    assert_eq!(tile_icon_rect(&first, &m), rect(64, 140, 96, 172));
    assert_eq!(tile_label_rect(&first, &m), rect(36, 180, 124, 212));
    assert_eq!(tile_rect(5, 0, &c, &m), rect(512, 128, 608, 212));
    assert_eq!((tile_cols(&c, &m), tile_rows(&c, &m)), (6, 6));
}

#[test]
fn rows_span_the_content_columns() {
    let (m, c) = (sample(), CLIENT);
    let r = row_rect(0, &c, &m);
    assert_eq!(r, rect(32, 84, 610, 140));
    assert_eq!(pill_rect(&r, &m), rect(32, 104, 35, 120));
    assert_eq!(max_rows(&c, &m), 10);
    assert!(row_rect(9, &c, &m).bottom <= footer_rect(&c, &m).top);
}

#[test]
fn geometry_scales_at_125_percent() {
    let m = Metrics::new(&Px::new(&WINDOWS.metrics, 120));
    let c = rect(0, 0, 803, 908);
    assert_eq!(field_rect(&c, &m), rect(40, 20, 763, 60));
    assert_eq!((m.header_y, m.grid_top, m.rows_top), (117, 160, 105));
    assert_eq!(tile_rect(0, 0, &c, &m), rect(40, 160, 160, 265));
    assert_eq!((tile_cols(&c, &m), tile_rows(&c, &m), max_rows(&c, &m)), (6, 6, 10));
}

#[test]
fn only_tiles_above_the_footer_are_shown() {
    let (m, c) = (sample(), CLIENT);
    assert_eq!(view(false, 40, 0, &c, &m), 0..36);
    assert_eq!(view(false, 7, 0, &c, &m), 0..7);
    assert_eq!(view(true, 40, 0, &c, &m), 0..10);
    let foot = footer_rect(&c, &m).top;
    assert!(tile_rect(35, 0, &c, &m).bottom <= foot);
    assert!(tile_rect(36, 0, &c, &m).bottom > foot);
    let tiny = RECT { bottom: 200, ..c };
    assert_eq!(view(false, 40, 0, &tiny, &m), 0..0);
}

#[test]
fn scrolled_tiles_stay_between_heading_and_footer() {
    let (m, c) = (sample(), CLIENT);
    // 40 pins: the seventh row comes into view one row down.
    assert_eq!(view(false, 40, 1, &c, &m), 6..40);
    assert_eq!(tile_rect(6, 1, &c, &m), tile_rect(0, 0, &c, &m));
    assert!(tile_rect(39, 1, &c, &m).bottom <= footer_rect(&c, &m).top);
    // A stale offset past the end is pulled back.
    assert_eq!(view(false, 40, 9, &c, &m), 6..40);
    assert_eq!(view(true, 40, 9, &c, &m), 0..10);
}

#[test]
fn shrinking_pins_clamps_the_offset() {
    let (m, c) = (sample(), CLIENT);
    // Scrolled three rows down over 60 pins (10 rows), then the pins shrink to 39 (7 rows).
    assert_eq!(tile_top(3, 60, &c, &m), 3);
    let top = tile_top(3, 39, &c, &m);
    assert_eq!(top, 1);
    let shown = view(false, 39, top, &c, &m);
    assert_eq!(shown, 6..39);
    // The first visible tile sits in the first grid slot, not above the heading.
    assert_eq!(tile_rect(shown.start, top, &c, &m), tile_rect(0, 0, &c, &m));
    // Fewer pins than one screen: back to the top.
    assert_eq!(tile_top(3, 12, &c, &m), 0);
    assert_eq!(view(false, 12, tile_top(3, 12, &c, &m), &c, &m), 0..12);
}

#[test]
fn no_result_row_when_none_fits_above_the_footer() {
    let m = sample();
    // 64 footer + 84 to the first row leave 55 px: less than one 56 px row.
    let c = RECT { bottom: 203, ..CLIENT };
    assert_eq!(max_rows(&c, &m), 0);
    assert_eq!(view(true, 5, 0, &c, &m), 0..0);
    assert_eq!(max_rows(&RECT { bottom: 204, ..c }, &m), 1);
    assert_eq!(max_rows(&RECT { bottom: 50, ..c }, &m), 0);
}

#[test]
fn contains_excludes_right_and_bottom_edges() {
    let r = rect(10, 20, 30, 40);
    assert!(contains(&r, POINT { x: 10, y: 20 }));
    assert!(contains(&r, POINT { x: 29, y: 39 }));
    assert!(!contains(&r, POINT { x: 30, y: 25 }));
    assert!(!contains(&r, POINT { x: 15, y: 40 }));
    assert!(!contains(&r, POINT { x: 9, y: 25 }));
}
