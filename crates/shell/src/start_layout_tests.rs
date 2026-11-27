//! Start menu geometry tests.

use super::*;

#[test]
fn anchors_to_button_on_every_edge() {
    let work = RECT { left: -1000, top: -300, right: 0, bottom: 700 };
    let cases = [
        (Edge::Top, (-600, -340), (-600, -300), (-680, -300)),
        (Edge::Bottom, (-600, 700), (-600, 400), (-680, 400)),
        (Edge::Left, (-1040, 100), (-1000, 100), (-1000, -30)),
        (Edge::Right, (0, 100), (-200, 100), (-200, -30)),
    ];
    for (edge, (x, y), at_start, at_center) in cases {
        let button = RECT { left: x, top: y, right: x + 40, bottom: y + 40 };
        for (anchor, (left, top)) in [(Anchor::Left, at_start), (Anchor::Center, at_center)] {
            let r = menu_rect(work, button, 200, 300, edge, anchor);
            assert_eq!(r, RECT { left, top, right: left + 200, bottom: top + 300 });
        }
    }
}

#[test]
fn clamps_to_monitor_work_area() {
    let work = RECT { left: 1000, top: 50, right: 1800, bottom: 550 };
    let button = RECT { left: 1760, top: 0, right: 1800, bottom: 40 };
    assert_eq!(
        menu_rect(work, button, 200, 300, Edge::Top, Anchor::Left),
        RECT { left: 1600, top: 50, right: 1800, bottom: 350 }
    );
    assert_eq!(menu_rect(work, button, 2000, 1000, Edge::Top, Anchor::Center), work);
}

pub(in super::super) fn sample() -> Metrics {
    Metrics {
        pad: 16,
        edit_h: 36,
        top: 68,
        row: 52,
        tile_w: 104,
        tile_h: 92,
        label: 20,
        foot: 64,
        foot_btn: 40,
        settings_w: 120,
    }
}

#[test]
fn only_tiles_above_the_footer_are_shown() {
    let m = sample();
    let c = RECT { left: 0, top: 0, right: 560, bottom: 660 };
    // (596 - 88) / 92 = 5 rows of (560 - 32) / 104 = 5 columns.
    assert_eq!((tile_rows(&c, &m), tile_cols(&c, &m)), (5, 5));
    assert_eq!(view(false, 40, 0, &c, &m), 0..25);
    assert_eq!(view(false, 7, 0, &c, &m), 0..7);
    assert_eq!(view(true, 40, 0, &c, &m), 0..9);
    let foot = footer_rect(&c, &m).top;
    assert!(tile_rect(24, 0, &c, &m).bottom <= foot);
    assert!(tile_rect(25, 0, &c, &m).bottom > foot);
    let tiny = RECT { bottom: 200, ..c };
    assert_eq!(view(false, 40, 0, &tiny, &m), 0..0);
}

#[test]
fn scrolled_tiles_stay_between_heading_and_footer() {
    let m = sample();
    let c = RECT { left: 0, top: 0, right: 560, bottom: 660 };
    // 30 pins: the sixth row comes into view one row down.
    assert_eq!(view(false, 30, 1, &c, &m), 5..30);
    assert_eq!(tile_rect(5, 1, &c, &m), tile_rect(0, 0, &c, &m));
    assert!(tile_rect(29, 1, &c, &m).bottom <= footer_rect(&c, &m).top);
    // A stale offset past the end is pulled back.
    assert_eq!(view(false, 30, 9, &c, &m), 5..30);
    assert_eq!(view(true, 30, 9, &c, &m), 0..9);
}

#[test]
fn shrinking_pins_clamps_the_offset() {
    let m = sample();
    let c = RECT { left: 0, top: 0, right: 560, bottom: 660 };
    // Scrolled three rows down over 50 pins (10 rows), then the pins shrink to 27 (6 rows).
    assert_eq!(tile_top(3, 50, &c, &m), 3);
    let top = tile_top(3, 27, &c, &m);
    assert_eq!(top, 1);
    let shown = view(false, 27, top, &c, &m);
    assert_eq!(shown, 5..27);
    // The first visible tile sits in the first grid slot, not above the heading.
    assert_eq!(tile_rect(shown.start, top, &c, &m), tile_rect(0, 0, &c, &m));
    // Fewer pins than one screen: back to the top.
    assert_eq!(tile_top(3, 12, &c, &m), 0);
    assert_eq!(view(false, 12, tile_top(3, 12, &c, &m), &c, &m), 0..12);
}

#[test]
fn no_result_row_when_none_fits_above_the_footer() {
    let m = sample();
    // 64 footer + 68 top + 16 pad leave 51 px: less than one 52 px row.
    let c = RECT { left: 0, top: 0, right: 560, bottom: 199 };
    assert_eq!(max_rows(&c, &m), 0);
    assert_eq!(view(true, 5, 0, &c, &m), 0..0);
    assert_eq!(max_rows(&RECT { bottom: 200, ..c }, &m), 1);
    assert_eq!(max_rows(&RECT { bottom: 50, ..c }, &m), 0);
}

#[test]
fn contains_excludes_right_and_bottom_edges() {
    let r = RECT { left: 10, top: 20, right: 30, bottom: 40 };
    assert!(contains(&r, POINT { x: 10, y: 20 }));
    assert!(contains(&r, POINT { x: 29, y: 39 }));
    assert!(!contains(&r, POINT { x: 30, y: 25 }));
    assert!(!contains(&r, POINT { x: 15, y: 40 }));
    assert!(!contains(&r, POINT { x: 9, y: 25 }));
}
