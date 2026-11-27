//! Start menu content painting in the popover style: rounded item fills with the focus ring,
//! then the pinned tiles or the search result rows over them, one pass at a time.

use std::ops::Range;

use super::*;

const EMPTY_PINS: &str = "Pin items with a Start menu grid in tessera settings";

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

/// An item's hover or pressed `fill`, inside the Fluent focus ring when `ring` (outer colour,
/// then the surface colour the item sits on) is given: the ring lies outside the item.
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
        rfill(g, mem, &grow(m.ring + m.ring_gap), outer, None, m.radius + m.ring + m.ring_gap);
        rfill(g, mem, &grow(m.ring_gap), inner, None, m.radius + m.ring_gap);
    }
    if let Some(f) = fill {
        rfill(g, mem, r, f, None, m.radius);
    }
}

/// The fills of the items in `shown`: pressed under a press in the content, hover under the
/// mouse or on the selection. A result row's selection gets the accent pill; the focus ring
/// only shows once the keyboard has moved the selection (`Start::keyed`).
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn fills(
    g: &mut Option<logo::Round>,
    mem: HDC,
    c: &RECT,
    m: &Metrics,
    st: &Start,
    sel: Option<usize>,
    searching: bool,
    top: usize,
    shown: Range<usize>,
) {
    let k = &st.look.st.c;
    let pressing = st.press == Some(Press::Content);
    // The selected item last, so no neighbour's fill covers its ring.
    let last = sel.filter(|i| shown.contains(i));
    for i in shown.filter(|&i| sel != Some(i)).chain(last) {
        let r = item_rect(i, searching, top, c, m);
        let (hot, selected) = (st.hover == Some(i), sel == Some(i));
        let colour = if hot && pressing {
            Some(k.pressed)
        } else if hot || selected {
            Some(k.hover)
        } else {
            None
        };
        let ring = (selected && st.keyed).then(|| (rgb(k.focus_outer), rgb(k.surface)));
        item(g, mem, &r, colour.map(rgb), ring, m);
        if searching && selected {
            rfill(g, mem, &pill_rect(&r, m), rgb(k.accent_mark), None, m.pill_w / 2);
        }
    }
}

/// The "Pinned" header and the tiles on screen (icon over a two-line caption), or a hint when
/// nothing is pinned.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn tiles(
    mem: HDC,
    c: &RECT,
    m: &Metrics,
    s: &State,
    st: &Start,
    top: usize,
    shown: Range<usize>,
    fallback: HFONT,
) {
    let (look, k) = (&st.look, &st.look.st.c);
    SelectObject(mem, pick(look.fonts.strong, fallback).into());
    SetTextColor(mem, rgb(k.text));
    text(mem, "Pinned", &mut header_rect(c, m), DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
    SelectObject(mem, pick(look.fonts.caption, fallback).into());
    if s.start_tiles.is_empty() {
        let mut r = RECT { left: m.header_x, top: m.grid_top, right: c.right - m.x, bottom: m.grid_top + m.tile_h };
        SetTextColor(mem, rgb(k.text_secondary));
        text(mem, EMPTY_PINS, &mut r, DT_WORDBREAK | DT_NOPREFIX);
        return;
    }
    let px = m.tile_icon;
    for (i, t) in shown.clone().zip(s.start_tiles.get(shown).unwrap_or_default()) {
        let r = tile_rect(i, top, c, m);
        let icon_r = tile_icon_rect(&r, m);
        // Looked up from the live tile, so a reload since cannot mismatch them.
        match start_icons::tile_icon(st, t, px).filter(|i| i.is_drawable()) {
            Some(icon) => icon.draw(mem, &icon_r, px, 0),
            None => draw_icon(mem, t.icon, &icon_r, px, None),
        }
        let flags = DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS | DT_NOPREFIX;
        text(mem, &t.label, &mut tile_label_rect(&r, m), flags);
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
        let tail = extent(mem, PATH_CUT) + extent(mem, path_tail(sub));
        let flags = DT_SINGLELINE | DT_NOPREFIX | cut(sub, tail, pr.right - pr.left);
        text(mem, sub, &mut pr, flags);
    }
}

/// What a path ellipsis leaves of a path that does not fit: the cut, then the last part.
const PATH_CUT: &str = "...\\";

/// The last part of a path (the file name), or all of `s` when it has no separator.
fn path_tail(s: &str) -> &str {
    s.rsplit(['\\', '/']).next().unwrap_or(s)
}

/// The ellipsis for a secondary line `s` in `width` px, `tail` px being the width of the cut
/// plus its last part. Path ellipsis keeps that last part whole and clips it with no ellipsis
/// when it alone is too wide, so such a line (and one with no separator) ends in an ellipsis.
fn cut(s: &str, tail: i32, width: i32) -> DRAW_TEXT_FORMAT {
    if path_tail(s).len() < s.len() && tail <= width {
        DT_PATH_ELLIPSIS
    } else {
        DT_END_ELLIPSIS
    }
}

/// Width of `s` in the DC's font, in px; through a stack buffer, so painting does not allocate.
unsafe fn extent(hdc: HDC, s: &str) -> i32 {
    let mut buf = [0u16; 256];
    let mut n = 0;
    for u in s.encode_utf16().take(buf.len()) {
        buf[n] = u;
        n += 1;
    }
    let mut size = SIZE::default();
    let _ = GetTextExtentPoint32W(hdc, &buf[..n], &mut size);
    size.cx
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
    fn long_file_names_end_in_an_ellipsis() {
        assert_eq!(path_tail(r"C:\a\b\XAMPP Control Panel.lnk"), "XAMPP Control Panel.lnk");
        assert_eq!(path_tail("C:/a/b.txt"), "b.txt");
        assert_eq!(path_tail("App"), "App");
        let p = r"C:\ProgramData\Start Menu\XAMPP Control Panel.lnk";
        assert_eq!(cut(p, 120, 200), DT_PATH_ELLIPSIS);
        assert_eq!(cut(p, 200, 200), DT_PATH_ELLIPSIS);
        assert_eq!(cut(p, 201, 200), DT_END_ELLIPSIS);
        assert_eq!(cut("App · Microsoft.WindowsCalculator", 10, 200), DT_END_ELLIPSIS);
    }

    #[test]
    fn subtitle_reuses_capacity() {
        let mut buffer = String::with_capacity(128);
        let ptr = buffer.as_ptr();
        assert_eq!(app_subtitle(&mut buffer, "first"), "App · first");
        assert_eq!(app_subtitle(&mut buffer, "second"), "App · second");
        assert_eq!(buffer.as_ptr(), ptr);
    }
}
