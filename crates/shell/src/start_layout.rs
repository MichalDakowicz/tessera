//! Start menu geometry: metrics, the search field and edit control boxes, tile and row
//! rectangles. Pure maths over `RECT`, apart from reading a font's line height.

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
        foot: sc(s, 64),
        foot_btn: sc(s, 40),
        settings_w: sc(s, 120),
    }
}

/// A footer button: the tessera settings entry on the left, the power button on the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Foot {
    Settings,
    Power,
}

/// The footer strip along the bottom of the client area `c`, under the content.
pub(super) fn footer_rect(c: &RECT, m: &Metrics) -> RECT {
    RECT { left: 0, top: c.bottom - m.foot, right: c.right, bottom: c.bottom }
}

/// Button `f` in the footer, `foot_btn` tall and centred in the strip: settings from the left
/// padding (never past the power button), power a square at the right padding.
pub(super) fn foot_rect(f: Foot, c: &RECT, m: &Metrics) -> RECT {
    let strip = footer_rect(c, m);
    let top = strip.top + (m.foot - m.foot_btn) / 2;
    let power_left = c.right - m.pad - m.foot_btn;
    let (left, right) = match f {
        Foot::Settings => (m.pad, (m.pad + m.settings_w).min(power_left)),
        Foot::Power => (power_left, c.right - m.pad),
    };
    RECT { left, top, right, bottom: top + m.foot_btn }
}

/// The footer button under `p`, if any.
pub(super) fn foot_at(p: POINT, c: &RECT, m: &Metrics) -> Option<Foot> {
    [Foot::Settings, Foot::Power].into_iter().find(|&f| contains(&foot_rect(f, c, m), p))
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

pub(super) fn max_rows(c: &RECT, m: &Metrics) -> usize {
    (((c.bottom - m.foot - m.top - m.pad) / m.row).max(1)) as usize
}

pub(super) fn tile_cols(c: &RECT, m: &Metrics) -> usize {
    ((c.right - m.pad * 2) / m.tile_w).max(1) as usize
}

pub(super) fn tile_rect(i: usize, c: &RECT, m: &Metrics) -> RECT {
    let cols = tile_cols(c, m);
    let (col, row) = ((i % cols) as i32, (i / cols) as i32);
    let x = m.pad + col * m.tile_w;
    let y = m.top + row * m.tile_h;
    RECT { left: x, top: y, right: x + m.tile_w, bottom: y + m.tile_h }
}

pub(super) fn row_rect(i: usize, c: &RECT, m: &Metrics) -> RECT {
    let y = m.top + i as i32 * m.row;
    RECT { left: m.pad / 2, top: y, right: c.right - m.pad / 2, bottom: y + m.row }
}

pub(super) fn item_rect(i: usize, searching: bool, c: &RECT, m: &Metrics) -> RECT {
    if searching {
        row_rect(i, c, m)
    } else {
        tile_rect(i, c, m)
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
mod tests {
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

    fn sample() -> Metrics {
        Metrics {
            pad: 16,
            edit_h: 36,
            top: 68,
            row: 52,
            tile_w: 104,
            tile_h: 92,
            foot: 64,
            foot_btn: 40,
            settings_w: 120,
        }
    }

    #[test]
    fn footer_sits_at_the_bottom_and_shrinks_the_rows() {
        let m = sample();
        let c = RECT { left: 0, top: 0, right: 560, bottom: 660 };
        assert_eq!(footer_rect(&c, &m), RECT { left: 0, top: 596, right: 560, bottom: 660 });
        assert_eq!(foot_rect(Foot::Settings, &c, &m), RECT { left: 16, top: 608, right: 136, bottom: 648 });
        assert_eq!(foot_rect(Foot::Power, &c, &m), RECT { left: 504, top: 608, right: 544, bottom: 648 });
        // (660 - 64 - 68 - 16) / 52: the rows stop above the footer.
        assert_eq!(max_rows(&c, &m), 9);
        let last = row_rect(max_rows(&c, &m) - 1, &c, &m);
        assert!(last.bottom <= footer_rect(&c, &m).top);
    }

    #[test]
    fn footer_rects_scale_with_dpi() {
        let m = Metrics {
            pad: 24,
            edit_h: 54,
            top: 102,
            row: 78,
            tile_w: 156,
            tile_h: 138,
            foot: 96,
            foot_btn: 60,
            settings_w: 180,
        };
        let c = RECT { left: 0, top: 0, right: 840, bottom: 990 };
        assert_eq!(foot_rect(Foot::Settings, &c, &m), RECT { left: 24, top: 912, right: 204, bottom: 972 });
        assert_eq!(foot_rect(Foot::Power, &c, &m), RECT { left: 756, top: 912, right: 816, bottom: 972 });
    }

    #[test]
    fn settings_never_overlaps_power_on_a_narrow_menu() {
        let m = sample();
        let c = RECT { left: 0, top: 0, right: 150, bottom: 400 };
        let (s, p) = (foot_rect(Foot::Settings, &c, &m), foot_rect(Foot::Power, &c, &m));
        assert!(s.right <= p.left);
    }

    #[test]
    fn footer_hit_matches_button_rects() {
        let m = sample();
        let c = RECT { left: 0, top: 0, right: 560, bottom: 660 };
        assert_eq!(foot_at(POINT { x: 16, y: 608 }, &c, &m), Some(Foot::Settings));
        assert_eq!(foot_at(POINT { x: 135, y: 647 }, &c, &m), Some(Foot::Settings));
        assert_eq!(foot_at(POINT { x: 136, y: 620 }, &c, &m), None);
        assert_eq!(foot_at(POINT { x: 543, y: 620 }, &c, &m), Some(Foot::Power));
        assert_eq!(foot_at(POINT { x: 544, y: 620 }, &c, &m), None);
        assert_eq!(foot_at(POINT { x: 520, y: 600 }, &c, &m), None);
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
