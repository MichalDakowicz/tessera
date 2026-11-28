//! Start menu geometry from the popover style: the search band and pill, the "Pinned" header,
//! tile and result row rectangles. Pure maths over `RECT`, apart from reading a font's line
//! height.

use std::ops::Range;

use super::*;
use crate::popover::Px;

/// The Start menu's pixel metrics, derived once from the resolved style metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Metrics {
    /// Search band height, its 1 px divider included.
    pub(super) band: i32,
    pub(super) field_h: i32,
    pub(super) field_x: i32,
    /// Search glyph box: its left inset in the pill and its size.
    pub(super) field_glyph: i32,
    pub(super) glyph: i32,
    /// Where the edit text starts, from the pill's left.
    pub(super) field_text_x: i32,
    /// Left and right inset of the tile grid and the result rows.
    pub(super) x: i32,
    /// "Pinned" header text box: left edge, top and height.
    pub(super) header_x: i32,
    pub(super) header_y: i32,
    pub(super) header_h: i32,
    /// Top of the first tile row and of the first result row.
    pub(super) grid_top: i32,
    pub(super) rows_top: i32,
    pub(super) tile_w: i32,
    pub(super) tile_h: i32,
    pub(super) tile_icon: i32,
    pub(super) tile_icon_top: i32,
    pub(super) tile_label_gap: i32,
    pub(super) row: i32,
    pub(super) row_icon: i32,
    /// Icon inset in a row, and the gap between icon and text.
    pub(super) row_pad: i32,
    /// Corner radius of hover, pressed and focus fills.
    pub(super) radius: i32,
    /// Focus ring: outer width, and the inner ring of the surface colour.
    pub(super) ring: i32,
    pub(super) ring_gap: i32,
    /// The accent pill of the selected result row.
    pub(super) pill_w: i32,
    pub(super) pill_h: i32,
    /// Footer strip height incl. its divider, button size, side padding and the gap between
    /// the gear and power buttons.
    pub(super) foot: i32,
    pub(super) foot_btn: i32,
    pub(super) foot_pad: i32,
    pub(super) foot_gap: i32,
    /// The account button: avatar size, and the inset and gap around avatar and name.
    pub(super) avatar: i32,
    pub(super) user_pad: i32,
}

impl Metrics {
    pub(super) fn new(p: &Px) -> Metrics {
        // The header sits by its ink: cap top `header_top` below the band. A Segoe UI line is
        // about 10/7 of the em with the cap top 5/14 down and the cap 5/7 tall.
        let header_y = p.band_h + p.header_top - p.header_text * 5 / 14;
        let grid_top = p.band_h + p.header_top + p.header_text * 5 / 7 + p.header_gap;
        Metrics {
            band: p.band_h,
            field_h: p.field_h,
            field_x: p.field_x,
            field_glyph: p.field_glyph,
            glyph: p.glyph,
            field_text_x: p.field_text_x,
            x: p.content_x,
            header_x: p.header_x,
            header_y,
            header_h: p.header_text * 10 / 7,
            grid_top,
            rows_top: p.band_h + p.header_gap,
            tile_w: p.tile_w,
            tile_h: p.tile_h,
            tile_icon: p.tile_icon,
            tile_icon_top: p.tile_icon_top,
            tile_label_gap: p.tile_label_gap,
            row: p.row_h,
            row_icon: p.row_icon,
            row_pad: (p.list_text_x - p.list_icon) / 2,
            radius: p.item_radius,
            ring: p.focus_outer,
            ring_gap: p.focus_inner,
            pill_w: p.sel_pill_w,
            pill_h: p.sel_pill_h,
            foot: p.footer_h,
            foot_btn: p.foot_btn,
            foot_pad: p.foot_pad,
            foot_gap: p.foot_gap,
            avatar: p.avatar,
            user_pad: p.gap,
        }
    }
}

/// The metrics of the style the bar's theme names, at the bar's DPI.
pub(super) fn metrics(s: &State) -> Metrics {
    Metrics::new(&Px::new(&tessera_core::def(s.cfg.theme.popover_style).metrics, s.dpi))
}

/// The search band across the top, without its divider line.
pub(super) fn band_rect(c: &RECT, m: &Metrics) -> RECT {
    RECT { left: 0, top: 0, right: c.right, bottom: m.band - 1 }
}

/// The search pill, painted by the parent, centred in the band. The edit control sits inside
/// it at its own line height, see `edit_pos`.
pub(super) fn field_rect(c: &RECT, m: &Metrics) -> RECT {
    let top = (m.band - m.field_h) / 2;
    RECT { left: m.field_x, top, right: c.right - m.field_x, bottom: top + m.field_h }
}

/// The search glyph's box in the pill.
pub(super) fn glyph_rect(field: &RECT, m: &Metrics) -> RECT {
    let left = field.left + m.field_glyph;
    RECT { left, right: left + m.glyph, ..*field }
}

/// Where the edit control goes inside `field`: from the text inset to the pill's round end,
/// `line_h` tall, centred.
pub(super) fn edit_pos(field: &RECT, line_h: i32, m: &Metrics) -> RECT {
    let top = field.top + ((field.bottom - field.top - line_h) / 2).max(0);
    let right = (field.right - m.field_h / 2).max(field.left + m.field_text_x);
    RECT { left: field.left + m.field_text_x, top, right, bottom: top + line_h }
}

/// The "Pinned" header's text box.
pub(super) fn header_rect(c: &RECT, m: &Metrics) -> RECT {
    RECT { left: m.header_x, top: m.header_y, right: c.right - m.x, bottom: m.header_y + m.header_h }
}

/// Whether `p` is inside `r` (right and bottom edges excluded, as for GDI rectangles).
pub(super) fn contains(r: &RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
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
    ((footer_rect(c, m).top - m.rows_top).max(0) / m.row.max(1)) as usize
}

pub(super) fn tile_cols(c: &RECT, m: &Metrics) -> usize {
    ((c.right - m.x * 2) / m.tile_w.max(1)).max(1) as usize
}

/// Tile `i` with tile row `top` scrolled to the top of the grid.
pub(super) fn tile_rect(i: usize, top: usize, c: &RECT, m: &Metrics) -> RECT {
    let cols = tile_cols(c, m);
    let (col, row) = ((i % cols) as i32, (i / cols) as i32 - top as i32);
    let x = m.x + col * m.tile_w;
    let y = m.grid_top + row * m.tile_h;
    RECT { left: x, top: y, right: x + m.tile_w, bottom: y + m.tile_h }
}

/// A tile's icon box, centred along the top of the tile `r`.
pub(super) fn tile_icon_rect(r: &RECT, m: &Metrics) -> RECT {
    let left = r.left + (r.right - r.left - m.tile_icon) / 2;
    let top = r.top + m.tile_icon_top;
    RECT { left, top, right: left + m.tile_icon, bottom: top + m.tile_icon }
}

/// A tile's label box under its icon: two caption lines, inset by the corner radius.
pub(super) fn tile_label_rect(r: &RECT, m: &Metrics) -> RECT {
    let top = r.top + m.tile_icon_top + m.tile_icon + m.tile_label_gap;
    RECT { left: r.left + m.radius, top, right: r.right - m.radius, bottom: r.bottom }
}

/// Tile rows that fit wholly above the footer, so none is drawn under it.
pub(super) fn tile_rows(c: &RECT, m: &Metrics) -> usize {
    let room = footer_rect(c, m).top - m.grid_top;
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

/// Result row `i`, across the content columns.
pub(super) fn row_rect(i: usize, c: &RECT, m: &Metrics) -> RECT {
    let y = m.rows_top + i as i32 * m.row;
    RECT { left: m.x, top: y, right: c.right - m.x, bottom: y + m.row }
}

/// The selected row's accent pill, at the row's left edge and centred on it.
pub(super) fn pill_rect(r: &RECT, m: &Metrics) -> RECT {
    let top = r.top + (r.bottom - r.top - m.pill_h) / 2;
    RECT { left: r.left, top, right: r.left + m.pill_w, bottom: top + m.pill_h }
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
#[path = "start_layout_tests.rs"]
pub(super) mod tests;
