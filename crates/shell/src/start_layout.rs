//! Start menu geometry: metrics, the search field and edit control boxes, tile and row
//! rectangles. Pure maths over `RECT`, apart from reading a font's line height.

use super::*;

pub(super) struct Metrics {
    pub(super) pad: i32,
    pub(super) edit_h: i32,
    pub(super) top: i32,
    pub(super) row: i32,
    pub(super) tile_w: i32,
    pub(super) tile_h: i32,
}

pub(super) fn metrics(s: &State) -> Metrics {
    let pad = sc(s, 16);
    let edit_h = sc(s, 36);
    Metrics { pad, edit_h, top: pad * 2 + edit_h, row: sc(s, 52), tile_w: sc(s, 104), tile_h: sc(s, 92) }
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
    (((c.bottom - m.top - m.pad) / m.row).max(1)) as usize
}

pub(super) fn tile_rect(i: usize, c: &RECT, m: &Metrics) -> RECT {
    let cols = (((c.right - m.pad * 2) / m.tile_w).max(1)) as usize;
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
    fn contains_excludes_right_and_bottom_edges() {
        let r = RECT { left: 10, top: 20, right: 30, bottom: 40 };
        assert!(contains(&r, POINT { x: 10, y: 20 }));
        assert!(contains(&r, POINT { x: 29, y: 39 }));
        assert!(!contains(&r, POINT { x: 30, y: 25 }));
        assert!(!contains(&r, POINT { x: 15, y: 40 }));
        assert!(!contains(&r, POINT { x: 9, y: 25 }));
    }
}
