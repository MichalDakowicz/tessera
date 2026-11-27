//! Start menu content painting: the search result rows and the pinned tiles, one pass at a time.

use super::*;

/// The colours one pass paints the content with.
#[derive(Clone, Copy)]
pub(super) struct Colours {
    pub fg: COLORREF,
    pub dim: COLORREF,
    pub sel_bg: COLORREF,
    pub accent: COLORREF,
}

/// Result rows, or the searching / no-results message, into `mem`.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn rows(
    mem: HDC,
    c: &RECT,
    s: &State,
    st: &Start,
    sel: Option<usize>,
    rows_shown: usize,
    subtitle: &mut String,
    k: Colours,
) {
    let Colours { fg, dim, sel_bg, accent } = k;
    let c = *c;
    let m = metrics(s);
    let px = sc(s, 28);
    if st.results.is_empty() && rows_shown > 0 {
        let mut r = RECT { left: 0, top: m.top, right: c.right, bottom: m.top + m.row * 2 };
        SetTextColor(mem, dim);
        let msg = if st.scanning { "Searching…" } else { "No results" };
        text(mem, msg, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    }
    for (i, &index) in st.results.iter().take(rows_shown).enumerate() {
        let row = &st.index[index];
        let r = row_rect(i, &c, &m);
        if sel == Some(i) || st.hover == Some(i) {
            fill(mem, &r, sel_bg);
            if sel == Some(i) {
                let bar =
                    RECT { left: r.left, top: r.top + sc(s, 8), right: r.left + sc(s, 3), bottom: r.bottom - sc(s, 8) };
                fill(mem, &bar, accent);
            }
        }
        if let Some(icon) = start_icons::row_icon(st, &row.path, px) {
            icon.draw(mem, &r, px, sc(s, 14));
        }
        let tx = r.left + sc(s, 14) + px + sc(s, 12);
        let mut nr =
            RECT { left: tx, top: r.top + sc(s, 6), right: r.right - sc(s, 12), bottom: r.top + m.row / 2 + sc(s, 2) };
        SetTextColor(mem, fg);
        text(mem, &row.name, &mut nr, DT_SINGLELINE | DT_END_ELLIPSIS);
        let mut pr = RECT { left: tx, top: r.top + m.row / 2, right: r.right - sc(s, 12), bottom: r.bottom - sc(s, 4) };
        SetTextColor(mem, dim);
        let sub = if row.path.starts_with(start_search::APPS_FOLDER) {
            "App"
        } else if row.is_app {
            app_subtitle(subtitle, &row.path)
        } else {
            &row.path
        };
        text(mem, sub, &mut pr, DT_SINGLELINE | DT_PATH_ELLIPSIS);
    }
}

/// The "Pinned" heading and the tiles on screen, into `mem`.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn tiles(
    mem: HDC,
    c: &RECT,
    s: &State,
    st: &Start,
    sel: Option<usize>,
    top: usize,
    tiles_shown: std::ops::Range<usize>,
    k: Colours,
) {
    let Colours { fg, dim, sel_bg, .. } = k;
    let c = *c;
    let m = metrics(s);
    let mut hr = RECT { left: m.pad, top: m.top - sc(s, 4), right: c.right, bottom: m.top + sc(s, 16) };
    SetTextColor(mem, dim);
    text(
        mem,
        if s.start_tiles.is_empty() { "Pin items with a Start menu grid in tessera settings" } else { "Pinned" },
        &mut hr,
        DT_SINGLELINE,
    );
    // Only the rows on screen above the footer, as hit testing and the keys see them.
    let shown = s.start_tiles.get(tiles_shown.clone()).unwrap_or_default();
    for (i, t) in tiles_shown.clone().zip(shown) {
        let r = tile_rect(i, top, &c, &m);
        if sel == Some(i) || st.hover == Some(i) {
            let mut inner = r;
            let _ = InflateRect(&mut inner, -sc(s, 4), -sc(s, 2));
            fill(mem, &inner, sel_bg);
        }
        let icon_r = RECT { bottom: r.top + sc(s, 56), ..r };
        let ipx = sc(s, 32);
        // Looked up from the live tile, so a reload since cannot mismatch them.
        match start_icons::tile_icon(st, t, ipx).filter(|i| i.is_drawable()) {
            Some(icon) => icon.draw(mem, &icon_r, ipx, (icon_r.right - icon_r.left - ipx) / 2),
            None => draw_icon(mem, t.icon, &icon_r, ipx, None),
        }
        let mut lr = RECT {
            left: r.left + sc(s, 4),
            top: r.top + sc(s, 56),
            right: r.right - sc(s, 4),
            bottom: r.bottom - sc(s, 4),
        };
        SetTextColor(mem, fg);
        text(mem, &t.label, &mut lr, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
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
    fn subtitle_reuses_capacity() {
        let mut buffer = String::with_capacity(128);
        let ptr = buffer.as_ptr();
        assert_eq!(app_subtitle(&mut buffer, "first"), "App · first");
        assert_eq!(app_subtitle(&mut buffer, "second"), "App · second");
        assert_eq!(buffer.as_ptr(), ptr);
    }
}
