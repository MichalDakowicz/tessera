//! Start menu painting: the search box, the pinned tiles and the result rows. Drawn once
//! per pass (twice on the alpha path), from data prepared once per frame.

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
    let (top, rows_shown, tiles_shown, px) = STATE.with(|s| {
        let s = s.borrow();
        let m = metrics(&s);
        let top = tile_top(raw_top, s.start_tiles.len(), &c, &m);
        (top, max_rows(&c, &m), view(false, s.start_tiles.len(), top, &c, &m), sc(&s, 28))
    });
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
            let ipx = sc(&s, 32);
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
    let spec = STATE.with(|s| material::spec(&s.borrow(), false));
    let frame = surface::begin(surface::Slot::Start, hdc, c.right, c.bottom, spec);
    let mem = frame.mem;

    for pass in 0..frame.passes() {
        frame.select(pass);
        STATE.with(|s| {
            let s = s.borrow();
            START.with(|st| {
                let st = st.borrow();
                let Some(st) = st.as_ref() else { return };
                let p = s.pal;
                let (bg, fg, dim, sel_bg, accent) = (
                    frame.bg(pass, rgb(p.menu_bg)),
                    rgb(p.menu_text),
                    rgb(p.menu_text_dim),
                    rgb(p.menu_sel),
                    rgb(p.accent),
                );
                fill(mem, &c, bg);
                // The search box: a 1 px outline and the fill, drawn here; the edit control sits
                // inside it on the same fill.
                let field = field_rect(&c, &metrics(&s));
                fill(mem, &field, rgb(p.face_edge));
                let mut inner = field;
                let _ = InflateRect(&mut inner, -1, -1);
                fill(mem, &inner, rgb(field_bg(&p)));
                let old = SelectObject(mem, if frame.alpha() { s.font_aa } else { s.font }.into());
                SetBkMode(mem, TRANSPARENT);
                // The footer holds the keyboard selection instead, while it has it.
                let sel = st.sel.filter(|_| st.foot_sel.is_none());

                let colours = start_tiles::Colours { fg, dim, sel_bg, accent };
                if searching {
                    start_tiles::rows(mem, &c, &s, st, sel, rows_shown, &mut subtitle, colours);
                } else {
                    start_tiles::tiles(mem, &c, &s, st, sel, top, tiles_shown.clone(), colours);
                }
                let font = if frame.alpha() { s.font_aa } else { s.font };
                start_footer::paint(mem, &c, &s, st, bg, font);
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
