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

#[test]
fn only_square_thumbs_fill_in_exact_pixels() {
    use super::super::start_home_thumb::exact_fill;
    use crate::popover::corners::cap;
    let exact = |d: &tessera_core::PopoverDef| {
        let m = Metrics::new(&Px::new(&d.metrics, 96));
        exact_fill(cap(m.radius, m.thumb_w))
    };
    assert_eq!([exact(&SQUARE), exact(&WINDOWS), exact(&COMPACT)], [true, false, false]);
}

#[test]
fn the_square_thumb_paints_flush_against_the_outline() {
    use super::super::start_home_thumb::paint;
    for dpi in [96, 120, 144] {
        let p = Px::new(&SQUARE.metrics, dpi);
        let (m, c) = (Metrics::new(&p), rect(0, 0, p.start_w, p.start_h));
        let h = scrolling(&c, &m);
        let t = thumb_rect(&h, 0, 1).unwrap();
        // SAFETY: the test owns the DC and bitmap, drops the GDI+ state before reading pixels
        // and deselects the bitmap before deleting it.
        unsafe {
            logo::startup();
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, c.right, c.bottom);
            ReleaseDC(None, screen);
            assert!(!dc.is_invalid() && !bitmap.is_invalid());
            let old = SelectObject(dc, bitmap.into());
            let _ = PatBlt(dc, 0, 0, c.right, c.bottom, WHITENESS);
            let mut g = logo::Round::new(dc);
            paint(&mut g, dc, &h, 0, 0x0000_0000, 1);
            drop(g);
            let y = (t.top + t.bottom) / 2;
            let row: Vec<COLORREF> = (t.left - 1..=c.right - 1).map(|x| GetPixel(dc, x, y)).collect();
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
            let (black, white) = (COLORREF(0), COLORREF(0x00FF_FFFF));
            // Clear of the thumb on its left, solid across its width, clear in the outline's column.
            assert_eq!(row[0], white, "{dpi}");
            assert!(row[1..=(t.right - t.left) as usize].iter().all(|&px| px == black), "{dpi}");
            assert_eq!(*row.last().unwrap(), white, "{dpi}");
            assert_eq!(t.right, c.right - 1, "{dpi}");
        }
    }
}
