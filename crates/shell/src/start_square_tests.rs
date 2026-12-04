//! The Square style in Start: its full-width search box, the selection bar and the flush scroll
//! thumb inside the painted outline.

use super::super::start_home::Counts;
use super::super::start_home_thumb::thumb_rect;
use super::super::start_layout::tests::sample;
use super::*;
use crate::popover::Px;
use tessera_core::{COMPACT, SQUARE, WINDOWS};

const CLIENT: RECT = RECT { left: 0, top: 0, right: 626, bottom: 726 };

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT { left, top, right, bottom }
}

fn scrolling(c: &RECT, m: &Metrics) -> Home {
    Home::new(c, m, Counts { pins: 20, expanded: true, recent: 6, lines: 40, more_w: 80, rec_on: true })
}

#[test]
fn the_search_box_is_the_whole_band() {
    let m = Metrics::new(&Px::new(&SQUARE.metrics, 96));
    assert_eq!(field_rect(&CLIENT, &m), rect(0, 0, 626, 48));
    assert_eq!((m.field_radius, tile_cols(&CLIENT, &m)), (0, 6));
    for dpi in 96..=480 {
        let p = Px::new(&SQUARE.metrics, dpi);
        let (m, c) = (Metrics::new(&p), rect(0, 0, p.start_w, p.start_h));
        assert_eq!(field_rect(&c, &m), rect(0, 0, c.right, m.band), "{dpi}");
    }
}

#[test]
fn the_selection_bar_is_as_tall_as_its_row() {
    let m = Metrics::new(&Px::new(&SQUARE.metrics, 96));
    let r = row_rect(0, &CLIENT, &m);
    assert_eq!(pill_rect(&r, &m), rect(24, r.top, 27, r.bottom));
    // A row inset for its focus ring keeps the bar inside it.
    let inset = RECT { bottom: r.bottom - 2, ..r };
    assert_eq!(pill_rect(&inset, &m), rect(24, r.top, 27, r.bottom - 2));
    // The short Windows pill is unchanged.
    let w = sample();
    assert_eq!(pill_rect(&r, &w).bottom - pill_rect(&r, &w).top, 16);
}

#[test]
fn the_flush_thumb_stays_inside_a_painted_outline() {
    for dpi in [96, 120, 144, 480] {
        let p = Px::new(&SQUARE.metrics, dpi);
        let (m, c) = (Metrics::new(&p), rect(0, 0, p.start_w, p.start_h));
        let h = scrolling(&c, &m);
        let span = |line| thumb_rect(&h, 0, line).map(|t| (t.left, t.right)).unwrap();
        assert_eq!(span(0), (c.right - m.thumb_w, c.right), "{dpi}");
        assert_eq!(span(1), (c.right - 1 - m.thumb_w, c.right - 1), "{dpi}");
        // Top and bottom end at the band and footer, clear of the client's edges.
        for scroll in [0, h.max_scroll()] {
            let t = thumb_rect(&h, scroll, 1).unwrap();
            assert!(t.top >= m.band && t.bottom <= c.bottom - m.foot, "{dpi}");
        }
    }
}

#[test]
fn inset_thumbs_ignore_the_outline() {
    for d in [&WINDOWS, &COMPACT] {
        for dpi in [96, 120, 144, 480] {
            let p = Px::new(&d.metrics, dpi);
            let h = scrolling(&rect(0, 0, p.start_w, p.start_h), &Metrics::new(&p));
            assert_eq!(thumb_rect(&h, 0, 1), thumb_rect(&h, 0, 0), "{dpi}");
        }
    }
}
