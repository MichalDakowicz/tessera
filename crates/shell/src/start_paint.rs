//! Start menu painting: the search box, the pinned tiles and the result rows. Drawn once
//! per pass (twice on the alpha path), from data prepared once per frame.

use super::*;

/// One result row, resolved once per frame so both passes draw the same thing.
struct Row {
    name: String,
    sub: String,
    icon: Option<Rc<start_icons::Icon>>,
}

/// The rows to draw in `c`, with their icons loaded. Done once per frame, before the passes.
unsafe fn rows(hwnd: HWND, shown: usize, px: i32) -> Vec<Row> {
    let paths: Vec<_> = START.with(|st| {
        let mut st = st.borrow_mut();
        let Some(st) = st.as_mut().filter(|st| st.win == hwnd && !st.closing) else { return vec![] };
        let shown = st.results.len().min(shown);
        start_icons::trim(st, shown);
        st.results[..shown]
            .iter()
            .map(|&i| {
                let e = &st.index[i];
                (e.name.clone(), e.path.clone(), e.is_app)
            })
            .collect()
    });
    // Shell icon extraction may dispatch messages. No menu or bar state is borrowed.
    paths
        .into_iter()
        .map(|(name, path, is_app)| {
            let icon = start_icons::get(hwnd, &path, px);
            let sub = if path.starts_with(start_search::APPS_FOLDER) {
                "App".to_string()
            } else if is_app {
                format!("App · {path}")
            } else {
                path
            };
            Row { name, sub, icon }
        })
        .collect()
}

/// A tile's shell image, with the target it was loaded for.
type TileIcon = (Option<String>, Option<Rc<start_icons::Icon>>);

/// The shell images of the tiles in `shown`, loaded once per frame before the passes, as the
/// rows are.
unsafe fn tiles(hwnd: HWND, shown: std::ops::Range<usize>) -> Vec<TileIcon> {
    let (targets, px) = STATE.with(|s| {
        let s = s.borrow();
        let targets: Vec<_> = s.start_tiles.get(shown).unwrap_or_default().iter().map(|t| t.target.clone()).collect();
        (targets, sc(&s, 32))
    });
    START.with(|st| {
        if let Some(st) = st.borrow_mut().as_mut().filter(|st| st.win == hwnd && !st.closing) {
            start_icons::trim(st, targets.len());
        }
    });
    // Shell image extraction may dispatch messages. No menu or bar state is borrowed.
    targets
        .into_iter()
        .map(|t| {
            let icon = t.as_deref().and_then(|t| start_icons::tile(hwnd, t, px));
            (t, icon)
        })
        .collect()
}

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
    let list = if searching { rows(hwnd, rows_shown, px) } else { vec![] };
    let tile_icons = if searching { vec![] } else { tiles(hwnd, tiles_shown.clone()) };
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
                let m = metrics(&s);
                let px = sc(&s, 28);
                // The footer holds the keyboard selection instead, while it has it.
                let sel = st.sel.filter(|_| st.foot_sel.is_none());

                if searching {
                    if list.is_empty() && rows_shown > 0 {
                        let mut r = RECT { left: 0, top: m.top, right: c.right, bottom: m.top + m.row * 2 };
                        SetTextColor(mem, dim);
                        let msg = if st.scanning { "Searching…" } else { "No results" };
                        text(mem, msg, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    }
                    for (i, row) in list.iter().enumerate() {
                        let r = row_rect(i, &c, &m);
                        if sel == Some(i) || st.hover == Some(i) {
                            fill(mem, &r, sel_bg);
                            if sel == Some(i) {
                                let bar = RECT {
                                    left: r.left,
                                    top: r.top + sc(&s, 8),
                                    right: r.left + sc(&s, 3),
                                    bottom: r.bottom - sc(&s, 8),
                                };
                                fill(mem, &bar, accent);
                            }
                        }
                        if let Some(icon) = &row.icon {
                            icon.draw(mem, &r, px, sc(&s, 14));
                        }
                        let tx = r.left + sc(&s, 14) + px + sc(&s, 12);
                        let mut nr = RECT {
                            left: tx,
                            top: r.top + sc(&s, 6),
                            right: r.right - sc(&s, 12),
                            bottom: r.top + m.row / 2 + sc(&s, 2),
                        };
                        SetTextColor(mem, fg);
                        text(mem, &row.name, &mut nr, DT_SINGLELINE | DT_END_ELLIPSIS);
                        let mut pr = RECT {
                            left: tx,
                            top: r.top + m.row / 2,
                            right: r.right - sc(&s, 12),
                            bottom: r.bottom - sc(&s, 4),
                        };
                        SetTextColor(mem, dim);
                        text(mem, &row.sub, &mut pr, DT_SINGLELINE | DT_PATH_ELLIPSIS);
                    }
                } else {
                    let mut hr =
                        RECT { left: m.pad, top: m.top - sc(&s, 4), right: c.right, bottom: m.top + sc(&s, 16) };
                    SetTextColor(mem, dim);
                    text(
                        mem,
                        if s.start_tiles.is_empty() {
                            "Pin items with a Start menu grid in tessera settings"
                        } else {
                            "Pinned"
                        },
                        &mut hr,
                        DT_SINGLELINE,
                    );
                    // Only the rows on screen above the footer, as hit testing and the keys see them.
                    let shown = s.start_tiles.get(tiles_shown.clone()).unwrap_or_default();
                    for ((i, t), (target, icon)) in tiles_shown.clone().zip(shown).zip(&tile_icons) {
                        let r = tile_rect(i, top, &c, &m);
                        if sel == Some(i) || st.hover == Some(i) {
                            let mut inner = r;
                            let _ = InflateRect(&mut inner, -sc(&s, 4), -sc(&s, 2));
                            fill(mem, &inner, sel_bg);
                        }
                        let icon_r = RECT { bottom: r.top + sc(&s, 56), ..r };
                        let ipx = sc(&s, 32);
                        // Shell calls pump messages, so a reload may have replaced the tiles since.
                        let icon = icon.as_deref().filter(|i| i.is_drawable() && *target == t.target);
                        match icon {
                            Some(icon) => icon.draw(mem, &icon_r, ipx, (icon_r.right - icon_r.left - ipx) / 2),
                            None => draw_icon(mem, t.icon, &icon_r, ipx, None),
                        }
                        let mut lr = RECT {
                            left: r.left + sc(&s, 4),
                            top: r.top + sc(&s, 56),
                            right: r.right - sc(&s, 4),
                            bottom: r.bottom - sc(&s, 4),
                        };
                        SetTextColor(mem, fg);
                        text(mem, &t.label, &mut lr, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    }
                }
                let font = if frame.alpha() { s.font_aa } else { s.font };
                start_footer::paint(mem, &c, &s, st, bg, font);
                SelectObject(mem, old);
            });
        });
    }
    surface::end(frame, hdc);
    let _ = EndPaint(hwnd, &ps);
}
