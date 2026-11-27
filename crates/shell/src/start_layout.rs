//! Start menu geometry: metrics, the search field and edit control boxes, tile and row
//! rectangles. Pure maths over `RECT`, apart from reading a font's line height.

use std::ops::Range;

use super::*;

pub(super) fn work_area(bar: HWND) -> Option<RECT> {
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: the Start button belongs to the live bar, and info is sized for GetMonitorInfoW.
    unsafe {
        let monitor = MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info).as_bool().then_some(info.rcWork)
    }
}

pub(super) fn menu_rect(work: RECT, button: RECT, width: i32, height: i32, edge: Edge, anchor: Anchor) -> RECT {
    let w = width.min(work.right - work.left);
    let h = height.min(work.bottom - work.top);
    let align = |start, end, size| match anchor {
        Anchor::Left => start,
        Anchor::Center => start + (end - start - size) / 2,
    };
    let (x, y) = match edge {
        Edge::Top => (align(button.left, button.right, w), button.bottom),
        Edge::Bottom => (align(button.left, button.right, w), button.top - h),
        Edge::Left => (button.right, align(button.top, button.bottom, h)),
        Edge::Right => (button.left - w, align(button.top, button.bottom, h)),
    };
    let left = x.clamp(work.left, work.right - w);
    let top = y.clamp(work.top, work.bottom - h);
    RECT { left, top, right: left + w, bottom: top + h }
}

pub(super) struct Metrics {
    pub(super) pad: i32,
    pub(super) edit_h: i32,
    pub(super) top: i32,
    pub(super) row: i32,
    pub(super) tile_w: i32,
    pub(super) tile_h: i32,
    /// Height of the "Pinned" heading between the field and the first tile row.
    pub(super) label: i32,
    /// Footer strip height, and the height and settings-entry width of its buttons.
    pub(super) foot: i32,
    pub(super) foot_btn: i32,
    pub(super) settings_w: i32,
}

pub(super) fn metrics(s: &State) -> Metrics {
    let pad = sc(s, 16);
    let edit_h = sc(s, 36);
    Metrics {
        pad,
        edit_h,
        top: pad * 2 + edit_h,
        row: sc(s, 52),
        tile_w: sc(s, 104),
        tile_h: sc(s, 92),
        label: sc(s, 20),
        foot: sc(s, 64),
        foot_btn: sc(s, 40),
        settings_w: sc(s, 120),
    }
}

/// The search field: the full `edit_h` box, painted by the parent (fill plus 1 px outline). The
/// edit control sits inside it at its own line height, see `edit_pos`.
pub(super) fn field_rect(c: &RECT, m: &Metrics) -> RECT {
    RECT { left: m.pad, top: m.pad, right: c.right - m.pad, bottom: m.pad + m.edit_h }
}

/// Whether `p` is inside `r` (right and bottom edges excluded, as for GDI rectangles).
pub(super) fn contains(r: &RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

/// Where the edit control goes inside `field`: horizontal padding, `line_h` tall, centred.
pub(super) fn edit_pos(field: &RECT, line_h: i32, pad_x: i32) -> RECT {
    let top = field.top + ((field.bottom - field.top - line_h) / 2).max(0);
    RECT { left: field.left + pad_x, top, right: field.right - pad_x, bottom: top + line_h }
}

/// Line height of `font` in pixels.
pub(super) unsafe fn line_height(font: HFONT) -> i32 {
    let dc = GetDC(None);
    let old = SelectObject(dc, font.into());
    let mut tm = TEXTMETRICW::default();
    let _ = GetTextMetricsW(dc, &mut tm);
    SelectObject(dc, old);
    ReleaseDC(None, dc);
    tm.tmHeight.max(1)
}

/// Result rows that fit wholly above the footer; none on a menu too short for one.
pub(super) fn max_rows(c: &RECT, m: &Metrics) -> usize {
    ((c.bottom - m.foot - m.top - m.pad).max(0) / m.row.max(1)) as usize
}

pub(super) fn tile_cols(c: &RECT, m: &Metrics) -> usize {
    ((c.right - m.pad * 2) / m.tile_w).max(1) as usize
}

/// Tile `i` with tile row `top` scrolled to the top of the grid.
pub(super) fn tile_rect(i: usize, top: usize, c: &RECT, m: &Metrics) -> RECT {
    let cols = tile_cols(c, m);
    let (col, row) = ((i % cols) as i32, (i / cols) as i32 - top as i32);
    let x = m.pad + col * m.tile_w;
    let y = m.top + m.label + row * m.tile_h;
    RECT { left: x, top: y, right: x + m.tile_w, bottom: y + m.tile_h }
}

/// Tile rows that fit wholly above the footer, so none is drawn under it.
pub(super) fn tile_rows(c: &RECT, m: &Metrics) -> usize {
    let room = footer_rect(c, m).top - (m.top + m.label);
    (room.max(0) / m.tile_h.max(1)) as usize
}

/// The first tile row on screen for `len` tiles: the stored offset `top` clamped to the
/// current geometry. Painting, hit testing, keys and launching all take the offset from here,
/// so a stale one (fewer pins, a smaller menu) never puts tiles somewhere `view` does not.
pub(super) fn tile_top(top: usize, len: usize, c: &RECT, m: &Metrics) -> usize {
    start_scroll::clamp_top(top, len, tile_cols(c, m), tile_rows(c, m))
}

/// Which of `len` items the current view shows: result rows up to `max_rows`, tiles in the
/// rows above the footer from tile row `top` on. Painting, hit testing and launching all use it.
pub(super) fn view(searching: bool, len: usize, top: usize, c: &RECT, m: &Metrics) -> Range<usize> {
    if searching {
        0..len.min(max_rows(c, m))
    } else {
        start_scroll::visible(top, len, tile_cols(c, m), tile_rows(c, m))
    }
}

pub(super) fn row_rect(i: usize, c: &RECT, m: &Metrics) -> RECT {
    let y = m.top + i as i32 * m.row;
    RECT { left: m.pad / 2, top: y, right: c.right - m.pad / 2, bottom: y + m.row }
}

pub(super) fn item_rect(i: usize, searching: bool, top: usize, c: &RECT, m: &Metrics) -> RECT {
    if searching {
        row_rect(i, c, m)
    } else {
        tile_rect(i, top, c, m)
    }
}

pub(super) fn item_count(st: &Start, s: &State, searching: bool) -> usize {
    if searching {
        st.results.len()
    } else {
        s.start_tiles.len()
    }
}

#[cfg(test)]
pub(super) mod tests {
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
}
