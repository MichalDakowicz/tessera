//! The Soft style in Start: five pinned columns at every DPI, its pill search box in the tall
//! band, and the footer buttons in the strip.

use super::super::start_footer_layout::{foot_rect, footer_rect, Foot};
use super::super::start_home::{Counts, Slot};
use super::*;
use crate::popover::Px;
use tessera_core::SOFT;

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT { left, top, right, bottom }
}

fn home(c: &RECT, m: &Metrics) -> Home {
    Home::new(c, m, Counts { pins: 20, expanded: true, recent: 6, lines: 40, more_w: 80, rec_on: true })
}

#[test]
fn five_pinned_columns_fit_inside_the_content_at_every_dpi() {
    for dpi in 96..=480 {
        let p = Px::new(&SOFT.metrics, dpi);
        let (m, c) = (Metrics::new(&p), rect(0, 0, p.start_w, p.start_h));
        assert_eq!(tile_cols(&c, &m), 5, "{dpi}");
        let h = home(&c, &m);
        assert_eq!(h.cols, 5, "{dpi}");
        // The fifth tile ends inside the right padding; the sixth would not fit.
        assert!(h.rect(Slot::Tile(4), 0).right <= c.right - m.x, "{dpi}");
        assert!(h.rect(Slot::Tile(5), 0).left == m.x && h.rect(Slot::Tile(5), 0).top > h.rect(Slot::Tile(0), 0).top);
    }
}

#[test]
fn the_search_pill_is_round_and_centred_in_its_band() {
    let p = Px::new(&SOFT.metrics, 96);
    let (m, c) = (Metrics::new(&p), rect(0, 0, 608, 720));
    let field = field_rect(&c, &m);
    assert_eq!(field, rect(32, 18, 576, 62));
    assert_eq!((m.field_radius, m.field_h / 2), (22, 22));
    // 18 px above it and 18 px between it and the band edge (its divider row included).
    assert_eq!((field.top, m.band - field.bottom), (18, 18));
    // The edit control sits clear of the glyph and of the pill's round end.
    let edit = edit_pos(&field, 20, &m);
    assert!(edit.left >= glyph_rect(&field, &m).right && edit.right <= field.right - m.field_radius);
    for dpi in 96..=480 {
        let p = Px::new(&SOFT.metrics, dpi);
        let (m, c) = (Metrics::new(&p), rect(0, 0, p.start_w, p.start_h));
        let f = field_rect(&c, &m);
        assert_eq!(m.field_radius, m.field_h / 2, "{dpi}");
        assert!(f.top >= 0 && f.bottom < m.band, "{dpi}");
        assert_eq!((f.left, c.right - f.right), (m.field_x, m.field_x), "{dpi}");
    }
}

#[test]
fn the_footer_buttons_fit_the_strip_at_every_dpi() {
    for dpi in 96..=480 {
        let p = Px::new(&SOFT.metrics, dpi);
        let (m, c) = (Metrics::new(&p), rect(0, 0, p.start_w, p.start_h));
        let strip = footer_rect(&c, &m);
        let acct = 3 * m.user_pad + m.avatar + 160;
        let [a, g, w] = [Foot::Account, Foot::Settings, Foot::Power].map(|f| foot_rect(f, &c, &m, acct));
        for r in [a, g, w] {
            assert!(r.top >= strip.top && r.bottom <= strip.bottom, "{dpi}");
        }
        // The account stops short of the gear, which keeps its gap from the power button.
        assert!(a.right < g.left && g.right < w.left, "{dpi}");
        assert_eq!(c.right - w.right, m.foot_pad, "{dpi}");
        assert_eq!(a.left, m.foot_pad, "{dpi}");
    }
}
