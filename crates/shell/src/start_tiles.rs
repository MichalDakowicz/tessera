//! Start menu item painting in the popover style: rounded fills with the focus ring, shared
//! with the home view, and the search result rows over them, one pass at a time.

use std::ops::Range;

use super::*;
use crate::popover::corners;

/// A rounded fill of `r` in `colour` with an optional 1 px `edge`, through the pass's GDI+
/// graphics; a square GDI fill when GDI+ is not available.
pub(super) unsafe fn rfill(
    g: &mut Option<logo::Round>,
    mem: HDC,
    r: &RECT,
    colour: COLORREF,
    edge: Option<COLORREF>,
    radius: i32,
) {
    match g {
        Some(g) => g.fill(r, colour.0, edge.map(|e| e.0), radius),
        None => {
            fill(mem, r, edge.unwrap_or(colour));
            fill(mem, &RECT { left: r.left + 1, top: r.top + 1, right: r.right - 1, bottom: r.bottom - 1 }, colour);
        }
    }
}

/// Inset `r` along the viewport's top or bottom edge when the item sits inside that edge but
/// its outer focus ring (`m.ring + m.ring_gap`) would extend under the adjacent band (for
/// instance, a last row flush with the footer when the list fits without scrolling). Items
/// partially scrolled past an edge are left alone.
pub(super) fn fit_ring(r: RECT, view_top: i32, view_bottom: i32, m: &Metrics) -> RECT {
    let pad = m.ring + m.ring_gap;
    let top = if r.top >= view_top && r.top - pad < view_top { (view_top + pad).min(r.bottom) } else { r.top };
    let bottom =
        if r.bottom <= view_bottom && r.bottom + pad > view_bottom { (view_bottom - pad).max(top) } else { r.bottom };
    RECT { top, bottom, ..r }
}

/// An item's hover or pressed `fill`, inside the Fluent focus ring when `ring` (outer colour,
/// then the surface colour the item sits on) is given: the ring lies outside the item. A square
/// item gets a square ring.
pub(super) unsafe fn item(
    g: &mut Option<logo::Round>,
    mem: HDC,
    r: &RECT,
    fill: Option<COLORREF>,
    ring: Option<(COLORREF, COLORREF)>,
    m: &Metrics,
) {
    if let Some((outer, inner)) = ring {
        let grow = |by: i32| RECT { left: r.left - by, top: r.top - by, right: r.right + by, bottom: r.bottom + by };
        rfill(g, mem, &grow(m.ring + m.ring_gap), outer, None, corners::ring(m.radius, m.ring + m.ring_gap));
        rfill(g, mem, &grow(m.ring_gap), inner, None, corners::ring(m.radius, m.ring_gap));
    }
    if let Some(f) = fill {
        rfill(g, mem, r, f, None, m.radius);
    }
}

/// The fills of the result rows in `shown`: pressed under a press in the content, hover under
/// the mouse or on the selection, which also gets the accent pill. The focus ring only shows
/// once the keyboard has moved the selection (`Start::keyed`).
pub(super) unsafe fn fills(
    g: &mut Option<logo::Round>,
    mem: HDC,
    c: &RECT,
    m: &Metrics,
    st: &Start,
    sel: Option<usize>,
    shown: Range<usize>,
) {
    let k = &st.look.st.c;
    let pressing = st.press == Some(Press::Content);
    // The selected item last, so no neighbour's fill covers its ring.
    let last = sel.filter(|i| shown.contains(i));
    for i in shown.filter(|&i| sel != Some(i)).chain(last) {
        let r = row_rect(i, c, m);
        let (hot, selected) = (st.hover == Some(i), sel == Some(i));
        let colour = if hot && pressing {
            Some(k.pressed)
        } else if hot || selected {
            Some(k.hover)
        } else {
            None
        };
        let ring = (selected && st.keyed).then(|| (rgb(k.focus_outer), rgb(k.surface)));
        let box_r = if ring.is_some() { fit_ring(r, m.band, footer_rect(c, m).top, m) } else { r };
        item(g, mem, &box_r, colour.map(rgb), ring, m);
        if selected {
            rfill(g, mem, &pill_rect(&box_r, m), rgb(k.accent_mark), None, corners::cap(m.radius, m.pill_w));
        }
    }
}

/// Result rows (icon, then title over a secondary line, both caption), or the searching /
/// no-results message.
pub(super) unsafe fn rows(
    mem: HDC,
    c: &RECT,
    m: &Metrics,
    st: &Start,
    rows_shown: usize,
    subtitle: &mut String,
    fallback: HFONT,
) {
    let (look, k) = (&st.look, &st.look.st.c);
    if st.results.is_empty() && rows_shown > 0 {
        let mut r = RECT { left: 0, top: m.rows_top, right: c.right, bottom: m.rows_top + m.row * 2 };
        SelectObject(mem, pick(look.fonts.body, fallback).into());
        SetTextColor(mem, rgb(k.text_secondary));
        let msg = if st.scanning { "Searching…" } else { "No results" };
        text(mem, msg, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    }
    SelectObject(mem, pick(look.fonts.caption, fallback).into());
    let (px, lh) = (m.row_icon, look.caption_h);
    for (i, &index) in st.results.iter().take(rows_shown).enumerate() {
        let row = &st.index[index];
        let r = row_rect(i, c, m);
        if let Some(icon) = start_icons::row_icon(st, &row.path, px) {
            icon.draw(mem, &r, px, m.row_pad);
        }
        // Title and secondary line stacked and centred on the icon.
        let y = r.top + (r.bottom - r.top - lh * 2) / 2;
        let mut nr = RECT { left: r.left + m.row_pad * 2 + px, top: y, right: r.right - m.row_pad, bottom: y + lh };
        SetTextColor(mem, rgb(k.text));
        text(mem, &row.name, &mut nr, DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
        let mut pr = RECT { top: y + lh, bottom: y + lh * 2, ..nr };
        SetTextColor(mem, rgb(k.text_secondary));
        let sub = if row.path.starts_with(start_search::APPS_FOLDER) {
            "App"
        } else if row.is_app {
            app_subtitle(subtitle, &row.path)
        } else {
            &row.path
        };
        let width = pr.right - pr.left;
        let flags = DT_SINGLELINE | DT_NOPREFIX | cut(is_path(sub), path_cut_width(mem, sub, width), width);
        text(mem, sub, &mut pr, flags);
    }
}

/// Whether `s` has a path separator, so a path ellipsis has a last part to keep.
fn is_path(s: &str) -> bool {
    s.contains(['\\', '/'])
}

/// The ellipsis for a secondary line in `width` px, `measured` being the width of what a path
/// ellipsis actually leaves of it (`None` when it could not be measured). DrawText's path
/// ellipsis keeps the last part whole and does not always shorten the line to fit, so it is
/// only trusted when its measured result fits; anything else ends in an ellipsis.
fn cut(path: bool, measured: Option<i32>, width: i32) -> DRAW_TEXT_FORMAT {
    if path && measured.is_some_and(|w| w <= width) {
        DT_PATH_ELLIPSIS
    } else {
        DT_END_ELLIPSIS
    }
}

/// Longest line measured for a path ellipsis; longer ones end in an ellipsis unmeasured.
const CUT_MAX: usize = 256;

/// Width in px of `s` after DrawText's path ellipsis for `width` px in the DC's font, through a
/// stack buffer, so painting does not allocate. `None` when `s` is longer than `CUT_MAX`.
unsafe fn path_cut_width(hdc: HDC, s: &str, width: i32) -> Option<i32> {
    // DT_MODIFYSTRING may write up to four characters past the text and a terminator: the
    // buffer keeps that room past the `n` units handed to DrawText, all zero beforehand.
    let mut buf = [0u16; CUT_MAX + 5];
    let mut n = 0;
    for u in s.encode_utf16() {
        if n == CUT_MAX {
            return None;
        }
        buf[n] = u;
        n += 1;
    }
    let mut r = RECT { left: 0, top: 0, right: width, bottom: 0 };
    let flags = DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX | DT_PATH_ELLIPSIS | DT_MODIFYSTRING;
    DrawTextW(hdc, &mut buf[..n], &mut r, flags);
    // The shortened text ends at its terminator, or fills the buffer when left unchanged.
    let len = buf.iter().position(|&u| u == 0).unwrap_or(buf.len()).min(n + 4);
    let mut size = SIZE::default();
    let _ = GetTextExtentPoint32W(hdc, &buf[..len], &mut size);
    Some(size.cx)
}

fn app_subtitle<'a>(buffer: &'a mut String, path: &str) -> &'a str {
    buffer.clear();
    buffer.push_str("App · ");
    buffer.push_str(path);
    buffer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_ellipsis_only_when_its_measured_result_fits() {
        assert!(is_path(r"C:\a\b\XAMPP Control Panel.lnk"));
        assert!(is_path("C:/a/b.txt"));
        assert!(!is_path("App · Microsoft.WindowsCalculator"));
        // A path whose ellipsis result fits keeps its file name.
        assert_eq!(cut(true, Some(120), 200), DT_PATH_ELLIPSIS);
        assert_eq!(cut(true, Some(200), 200), DT_PATH_ELLIPSIS);
        // DrawText left it wider than the column (the XAMPP case): end ellipsis instead.
        assert_eq!(cut(true, Some(201), 200), DT_END_ELLIPSIS);
        assert_eq!(cut(true, Some(260), 200), DT_END_ELLIPSIS);
        // Too long to measure, or no separator: end ellipsis.
        assert_eq!(cut(true, None, 200), DT_END_ELLIPSIS);
        assert_eq!(cut(false, Some(10), 200), DT_END_ELLIPSIS);
    }

    #[test]
    fn subtitle_reuses_capacity() {
        let mut buffer = String::with_capacity(128);
        let ptr = buffer.as_ptr();
        assert_eq!(app_subtitle(&mut buffer, "first"), "App · first");
        assert_eq!(app_subtitle(&mut buffer, "second"), "App · second");
        assert_eq!(buffer.as_ptr(), ptr);
    }

    #[test]
    fn focus_ring_insets_only_when_flush_with_viewport_edges() {
        let m = start_layout::tests::sample();
        let pad = m.ring + m.ring_gap;
        let rect = |top, bottom| RECT { left: 32, top, right: 610, bottom };
        let (vtop, vbot) = (64, 662);

        // Flush with the footer: bottom inset by the full ring thickness so the outer ring lands at vbot.
        assert_eq!(fit_ring(rect(622, 662), vtop, vbot, &m), rect(622, 662 - pad));
        // 1 px clear of the footer: inset only enough to keep the outer ring above vbot.
        assert_eq!(fit_ring(rect(621, 661), vtop, vbot, &m), rect(621, 662 - pad));
        // Enough room already: untouched.
        assert_eq!(fit_ring(rect(619, 659), vtop, vbot, &m), rect(619, 659));
        // Partially scrolled under the footer: untouched so it clips naturally.
        assert_eq!(fit_ring(rect(630, 670), vtop, vbot, &m), rect(630, 670));
        // Flush with the top band: top inset by the ring thickness.
        assert_eq!(fit_ring(rect(64, 104), vtop, vbot, &m), rect(64 + pad, 104));
        // Partially scrolled under the top band: untouched.
        assert_eq!(fit_ring(rect(60, 100), vtop, vbot, &m), rect(60, 100));
    }
}
