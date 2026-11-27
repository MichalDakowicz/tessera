//! Start menu painting in the popover style: the search band and pill, the pinned tiles or the
//! result rows, the footer band. Drawn once per pass (twice on the alpha path), from data
//! prepared once per frame. Rounded fills go first through one GDI+ graphics, dropped before any
//! GDI text or icon is drawn on top.

use super::*;

pub(super) unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let c = client_rect(hwnd);
    let Some(edit) = menu_edit(hwnd) else {
        let _ = EndPaint(hwnd, &ps);
        return;
    };

    // Per-frame data, taken once: the mode, the field rectangle and the result rows.
    let searching = is_searching(edit);
    let raw_top = START.with(|st| st.borrow().as_ref().map_or(0, |st| st.top));
    let m = STATE.with(|s| metrics(&s.borrow()));
    let (top, rows_shown, tiles_shown) = STATE.with(|s| {
        let s = s.borrow();
        let top = tile_top(raw_top, s.start_tiles.len(), &c, &m);
        (top, max_rows(&c, &m), view(false, s.start_tiles.len(), top, &c, &m))
    });
    let px = m.row_icon;
    if searching {
        START.with(|st| {
            if let Some(st) = st.borrow_mut().as_mut().filter(|st| st.win == hwnd && !st.closing) {
                if start_icons::rows_missing(st, rows_shown, px) {
                    start_icons::request_tiles(hwnd, st);
                }
            }
        });
    }
    let mut subtitle =
        START.with(|st| st.borrow_mut().as_mut().map(|st| std::mem::take(&mut st.row_subtitle)).unwrap_or_default());
    if !searching {
        STATE.with(|s| {
            let s = s.borrow();
            let shown = s.start_tiles.get(tiles_shown.clone()).unwrap_or_default();
            let ipx = m.tile_icon;
            START.with(|st| {
                if let Some(st) = st.borrow_mut().as_mut().filter(|st| start_icons::tiles_missing(st, shown, ipx)) {
                    start_icons::request_tiles(hwnd, st);
                }
            });
        });
    }
    if menu_edit(hwnd) != Some(edit) {
        let _ = EndPaint(hwnd, &ps);
        return;
    }
    let spec = STATE.with(|s| {
        let s = s.borrow();
        let look = START.with(|st| st.borrow().as_ref().map(|st| (st.look.st, st.look.framed)));
        look.and_then(|(st, framed)| material::popover_spec(&s, &st, framed, st.c.surface))
    });
    let frame = surface::begin(surface::Slot::Start, hdc, c.right, c.bottom, spec);
    let mem = frame.mem;

    for pass in 0..frame.passes() {
        frame.select(pass);
        STATE.with(|s| {
            let s = s.borrow();
            START.with(|st| {
                let st = st.borrow();
                let Some(st) = st.as_ref() else { return };
                let k = &st.look.st.c;
                // Under glass the bands stay clear like the body; their dividers stay drawn,
                // in text at low alpha so they read over whatever shows through.
                let body = frame.bg(pass, rgb(k.surface));
                let (band, divider) = if frame.alpha() {
                    (body, frame.ink(pass, k.divider_glass))
                } else {
                    (rgb(k.band), rgb(k.divider))
                };
                fill(mem, &c, body);
                bands(mem, &c, &m, band, divider);
                // The footer holds the keyboard selection instead, while it has it.
                let sel = st.sel.filter(|_| st.foot_sel.is_none());
                let shown = if searching { 0..st.results.len().min(rows_shown) } else { tiles_shown.clone() };
                let field = field_rect(&c, &m);
                let mut g = logo::Round::new(mem);
                start_tiles::rfill(&mut g, mem, &field, rgb(k.field), Some(rgb(k.field_edge)), m.field_h / 2);
                start_tiles::fills(&mut g, mem, &c, &m, st, sel, searching, top, shown);
                start_footer::fills(&mut g, mem, &c, &m, &s, st);
                drop(g);

                let fallback = if frame.alpha() { s.font_aa } else { s.font };
                let look = &st.look;
                let old = SelectObject(mem, pick(look.fonts.glyph, fallback).into());
                SetBkMode(mem, TRANSPARENT);
                SetTextColor(mem, rgb(k.field_text_tertiary));
                text(mem, SEARCH_GLYPH, &mut glyph_rect(&field, &m), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                if searching {
                    start_tiles::rows(mem, &c, &m, st, rows_shown, &mut subtitle, fallback);
                } else {
                    start_tiles::tiles(mem, &c, &m, &s, st, top, tiles_shown.clone(), fallback);
                }
                start_footer::paint(mem, &c, &m, &s, st, fallback);
                SelectObject(mem, old);
            });
        });
    }
    START.with(|st| {
        if let Some(st) = st.borrow_mut().as_mut().filter(|st| st.win == hwnd) {
            st.row_subtitle = subtitle;
        }
    });
    surface::end(frame, hdc);
    let _ = EndPaint(hwnd, &ps);
}

const SEARCH_GLYPH: &str = "\u{E721}";

/// The search band and the footer band, each with its 1 px divider towards the content.
unsafe fn bands(mem: HDC, c: &RECT, m: &Metrics, band: COLORREF, divider: COLORREF) {
    let top = band_rect(c, m);
    fill(mem, &top, band);
    fill(mem, &RECT { top: top.bottom, bottom: m.band, ..top }, divider);
    let strip = footer_rect(c, m);
    fill(mem, &strip, band);
    fill(mem, &RECT { bottom: strip.top + 1, ..strip }, divider);
}
