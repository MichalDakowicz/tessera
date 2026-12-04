//! Start menu geometry tests, against the Windows popover style.

use super::super::start_home::{Counts, Home, Slot};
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
fn tile_parts_sit_where_windows_puts_them() {
    let m = sample();
    let first = rect(32, 128, 128, 212);
    assert_eq!(m.header_y, 93);
    assert_eq!(m.grid_top, first.top);
    assert_eq!(tile_icon_rect(&first, &m), rect(64, 140, 96, 172));
    assert_eq!(tile_label_rect(&first, &m), rect(36, 180, 124, 212));
    assert_eq!(tile_cols(&CLIENT, &m), 6);
}

#[test]
fn padding_does_not_follow_the_corner_radius() {
    let tile = rect(32, 128, 128, 212);
    for item_radius in [0, 12] {
        let style = tessera_core::PopoverMetrics { item_radius, ..WINDOWS.metrics };
        let m = Metrics::new(&Px::new(&style, 96));
        assert_eq!((m.radius, m.item_pad), (i32::from(item_radius), 4));
        assert_eq!(tile_label_rect(&tile, &m), rect(36, 180, 124, 212));
    }
}

#[test]
fn show_all_padding_does_not_follow_the_corner_radius() {
    for item_radius in [0, 12] {
        let style = tessera_core::PopoverMetrics { item_radius, ..tessera_core::WINDOWS.metrics };
        let m = Metrics::new(&crate::popover::Px::new(&style, 96));
        let h = Home::new(
            &CLIENT,
            &m,
            Counts { pins: 20, expanded: false, recent: 5, lines: 10, more_w: 80, rec_on: true },
        );
        assert_eq!(h.rect(Slot::More, 0), rect(506, 89, 586, 117), "radius {item_radius}");
    }
}

#[test]
fn built_styles_keep_their_pixels_at_every_dpi() {
    for d in [&WINDOWS, &tessera_core::COMPACT] {
        for dpi in 96..=480 {
            let p = Px::new(&d.metrics, dpi);
            let m = Metrics::new(&p);
            // The search pill stays fully round; the paddings equal what they were borrowed from.
            assert_eq!(m.field_radius, m.field_h / 2, "{dpi}");
            assert_eq!((m.item_pad, m.user_pad), (p.item_radius, p.gap), "{dpi}");
        }
    }
}

#[test]
fn the_search_box_radius_follows_the_style_up_to_half_its_height() {
    for dpi in [96, 120, 144, 480] {
        let radius = |field_radius| {
            let style = tessera_core::PopoverMetrics { field_radius, ..WINDOWS.metrics };
            let m = Metrics::new(&Px::new(&style, dpi));
            (m.field_radius, m.field_h / 2)
        };
        assert_eq!(radius(0).0, 0, "{dpi}");
        let (got, half) = radius(200);
        assert_eq!(got, half, "{dpi}");
    }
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
    assert_eq!((m.tile_w, m.tile_h, m.x), (120, 105, 40));
    assert_eq!((tile_cols(&c, &m), max_rows(&c, &m)), (6, 10));
}

#[test]
fn only_result_rows_above_the_footer_are_shown() {
    let (m, c) = (sample(), CLIENT);
    assert_eq!(rows_view(40, &c, &m), 0..10);
    assert_eq!(rows_view(3, &c, &m), 0..3);
    assert!(row_rect(9, &c, &m).bottom <= footer_rect(&c, &m).top);
}

#[test]
fn no_result_row_when_none_fits_above_the_footer() {
    let m = sample();
    // 64 footer + 84 to the first row leave 55 px: less than one 56 px row.
    let c = RECT { bottom: 203, ..CLIENT };
    assert_eq!(max_rows(&c, &m), 0);
    assert_eq!(rows_view(5, &c, &m), 0..0);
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
