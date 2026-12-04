//! Start menu painting in the popover style: the home view or the result rows, then the search
//! band and pill and the footer band over them. Drawn once per pass (twice on the alpha path),
//! from data prepared once per frame. Each layer's rounded fills go first through a GDI+
//! graphics, dropped before any GDI text or icon is drawn on top.

use super::*;

pub(super) unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let c = client_rect(hwnd);
    let Some(edit) = paint_edit(hwnd) else {
        let _ = EndPaint(hwnd, &ps);
        return;
    };

    // Per-frame data, taken once: the mode, the layout and the scroll offset.
    let searching = is_searching(edit);
    let m = STATE.with(|s| metrics(&s.borrow()));
    let rows_shown = max_rows(&c, &m);
    // The paint at the end of the slide will request any uncached icons. A shell icon
    // batch can block the UI thread long enough to miss multiple animation ticks.
    let animating = popover::motion::running(hwnd);
    let home = STATE.with(|s| {
        let s = s.borrow();
        let pins = s.start_tiles.len();
        START.with(|st| {
            let mut st = st.borrow_mut();
            // Painted also while fading out (the layered bitmap is filled again), without
            // asking for icons then.
            let st = st.as_mut().filter(|st| st.win == hwnd)?;
            let h = start_home::of(st, pins, &c, &m);
            let missing = if st.closing || animating {
                false
            } else if searching {
                start_icon_load::rows_missing(st, rows_shown, m.row_icon)
            } else {
                start_icon_load::home_missing(st, &s, &h)
            };
            if missing {
                start_icon_load::request_tiles(hwnd, st);
            }
            Some(h)
        })
    });
    let mut subtitle =
        START.with(|st| st.borrow_mut().as_mut().map(|st| std::mem::take(&mut st.row_subtitle)).unwrap_or_default());
    let (Some(home), Some(edit_now)) = (home, paint_edit(hwnd)) else {
        let _ = EndPaint(hwnd, &ps);
        return;
    };
    if edit_now != edit {
        let _ = EndPaint(hwnd, &ps);
        return;
    }
    let spec = STATE.with(|s| {
        let s = s.borrow();
        let look = START.with(|st| st.borrow().as_ref().map(|st| (st.look.st, st.look.outline, st.look.backdrop)));
        look.and_then(|(st, outline, got)| material::popover_spec(&s, &st, outline, st.c.surface, got))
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
                let fallback = if frame.alpha() { s.font_aa } else { s.font };
                let look = &st.look;
                // The footer holds the keyboard selection instead, while it has it.
                let sel = st.sel.filter(|_| st.foot_sel.is_none());
                fill(mem, &c, body);
                SetBkMode(mem, TRANSPARENT);
                let old = SelectObject(mem, pick(look.fonts.caption, fallback).into());

                // The content first: the bands painted next cover what scrolls under them.
                let mut g = logo::Round::new(mem);
                let scroll = st.scroll.clamp(0, home.max_scroll());
                if searching {
                    start_tiles::fills(&mut g, mem, &c, &m, st, sel, rows_view(st.results.len(), &c, &m));
                } else {
                    let line = look.outline.width(frame.alpha());
                    start_home_paint::fills(&mut g, mem, &home, scroll, st, sel, line);
                    start_tile_face::placeholders(&mut g, mem, &home, scroll, &s, st);
                }
                drop(g);
                if searching {
                    start_tiles::rows(mem, &c, &m, st, rows_shown, &mut subtitle, fallback);
                } else {
                    start_home_paint::paint(mem, &home, scroll, &s, st, fallback);
                }

                bands(mem, &c, &m, band, divider);
                let field = field_rect(&c, &m);
                let mut g = logo::Round::new(mem);
                start_tiles::rfill(&mut g, mem, &field, rgb(k.field), Some(rgb(k.field_edge)), m.field_radius);
                start_footer::fills(&mut g, mem, &c, &m, &s, st);
                drop(g);
                SelectObject(mem, pick(look.fonts.glyph, fallback).into());
                SetTextColor(mem, rgb(k.field_text_tertiary));
                text(mem, SEARCH_GLYPH, &mut glyph_rect(&field, &m), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                start_footer::paint(mem, &c, &m, &s, st, fallback);
                // Last, over the bands. The alpha path draws it into the frame instead.
                look.outline.draw(mem, &c, rgb(k.border), frame.alpha());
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
