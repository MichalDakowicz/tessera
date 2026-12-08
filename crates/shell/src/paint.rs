//! Bar painting: GDI helpers and the double-buffered paint of every button.

use super::*;

pub(crate) unsafe fn fill(hdc: HDC, r: &RECT, c: COLORREF) {
    // FillRect uses the stock brush with this DC's color.
    SetDCBrushColor(hdc, c);
    FillRect(hdc, r, HBRUSH(GetStockObject(DC_BRUSH).0));
}

/// Draw `s` in `r`. Text up to 256 UTF-16 units (every window title) goes through a stack
/// buffer, so painting titles does not allocate.
pub(crate) unsafe fn text(hdc: HDC, s: &str, r: &mut RECT, flags: DRAW_TEXT_FORMAT) {
    let mut buf = [0u16; 256];
    let mut n = 0;
    for u in s.encode_utf16() {
        if n == buf.len() {
            let mut t: Vec<u16> = s.encode_utf16().collect();
            DrawTextW(hdc, &mut t, r, flags | DT_NOPREFIX);
            return;
        }
        buf[n] = u;
        n += 1;
    }
    DrawTextW(hdc, &mut buf[..n], r, flags | DT_NOPREFIX);
}

pub(crate) unsafe fn draw_icon(hdc: HDC, icon: HICON, r: &RECT, px: i32, left_pad: Option<i32>) {
    if icon.is_invalid() {
        return;
    }
    let x = match left_pad {
        Some(p) => r.left + p,
        None => r.left + (r.right - r.left - px) / 2,
    };
    let y = r.top + (r.bottom - r.top - px) / 2;
    if !logo::draw_hicon(hdc, icon, x, y, px) {
        let _ = DrawIconEx(hdc, x, y, icon, px, px, 0, None, DI_NORMAL);
    }
}

pub(crate) unsafe fn round_fill(hdc: HDC, r: &RECT, c: COLORREF, radius: i32) {
    logo::fill_round(hdc, r, c.0, None, radius);
}

/// Corner radius limited to half the shorter side of `r`, so large radii stay a valid shape.
pub(crate) fn face_radius(radius: i32, r: &RECT) -> i32 {
    radius.min((r.right - r.left).min(r.bottom - r.top) / 2).max(0)
}

pub(crate) unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    paint_frame(hdc, client_rect(hwnd));
    let _ = EndPaint(hwnd, &ps);
}

/// Paint the bar into a live destination DC on the UI thread.
pub(crate) unsafe fn paint_frame(hdc: HDC, client: RECT) {
    let (cw, ch) = (client.right, client.bottom);

    let spec = STATE.with(|s| material::spec(&s.borrow(), true));
    let frame = surface::begin(surface::Slot::Bar, hdc, cw, ch, spec);
    let mem = frame.mem;
    // Per-frame values are taken once, so both passes show the same minute and text.
    let now = GetLocalTime();
    let mut clock_lines: Option<Vec<String>> = None;
    with_bar_layout(client, |s, layout| {
        let g = &layout.groups;
        for pass in 0..frame.passes() {
            frame.select(pass);
            let p = s.pal;
            let (bg, fg) = (frame.bg(pass, rgb(p.bar_bg)), rgb(p.text));
            fill(mem, &client, bg);
            let old_font = SelectObject(mem, if frame.alpha() { s.font_aa } else { s.font }.into());
            SetBkMode(mem, TRANSPARENT);
            SetTextColor(mem, fg);

            // The Windows 11 look unless the classic one is picked.
            // SAFETY: `mem` has this pass's bitmap selected until `look` drops at the end of the pass.
            let mut look =
                (!s.cfg.taskbar.button_style.is_classic()).then(|| unsafe { face_windows::Look::new(s, mem) });
            let edge = s.cfg.taskbar.position;
            let line = match edge {
                Edge::Bottom => RECT { bottom: 1, ..client },
                Edge::Top => RECT { top: client.bottom - 1, ..client },
                Edge::Left => RECT { left: client.right - 1, ..client },
                Edge::Right => RECT { right: 1, ..client },
            };
            // A floating bar gets its own outline from the alpha pass instead. The Windows look
            // draws the line Windows 11 draws along its taskbar.
            if !s.cfg.taskbar.floating {
                fill(mem, &line, rgb(look.as_ref().map_or(p.bar_edge, |l| l.c.bar_line)));
            }

            let horiz = is_horizontal(edge);
            let inset = sc(s, 4);
            for b in &layout.buttons {
                let mut r = b.r;
                // Full bar height is the hit area; the visible face is inset.
                let face = if horiz {
                    RECT { top: r.top + inset, bottom: r.bottom - inset, ..r }
                } else {
                    RECT { left: r.left + inset, right: r.right - inset, ..r }
                };
                let face_state = s.pointer.face(b.kind);
                let ws = g.of_kind(b.kind);
                let is_active = ws.iter().any(|&j| s.wins[j].hwnd == s.active);
                let many = ws.len() > 1;
                // `plate` is where the pill sits, `front` where a title goes.
                let (plate, front) = match &mut look {
                    Some(l) => {
                        let stacked = many && (is_active || face_state != pointer::Face::Plain);
                        let fill = face_geom::fill(face_state, is_active);
                        let front = face_windows::plate(l, b.r, horiz, stacked, fill, bg);
                        (face_geom::plate(b.r, &l.m, horiz), front)
                    }
                    None => {
                        let (front, icon_r) =
                            face_classic::plate(mem, s, face, r, horiz, many, is_active, face_state, bg);
                        r = icon_r;
                        (face, front)
                    }
                };
                let ir = labels::icon_rect(s, &Btn { r, ..*b }, horiz);
                let at = paint_button::Spot { r, face, front, ir };
                let mut pass = paint_button::Pass { now: &now, alpha: frame.alpha(), clock_lines: &mut clock_lines };
                // Icons and titles are GDI. Once the look made its GDI+ graphics they go through
                // it, so GDI and GDI+ never draw on the DC at the same time, and stay in order:
                // plate under the icon, pill over both.
                // SAFETY: each DC handed in is this pass's, with font, colours and bitmap selected.
                let mut content = |dc: HDC| unsafe { paint_button::content(dc, s, b, g, &at, &mut pass) };
                match &mut look {
                    Some(l) => l.gdi(content),
                    None => content(mem),
                }
                // Pins and windows carry the running indicator.
                let running = match b.kind {
                    Kind::Pin(_) => Some(!ws.is_empty()),
                    Kind::Win(_) => Some(true),
                    _ => None,
                };
                if let Some(run) = running {
                    match &mut look {
                        Some(l) => face_windows::pill(l, plate, edge, run, is_active),
                        None => face_classic::indicator(mem, s, ir, horiz, run, is_active),
                    }
                }
            }
            SelectObject(mem, old_font);
        }
    });

    surface::end(frame, hdc);
}

#[cfg(test)]
#[path = "grid_cells_tests.rs"]
mod grid_cells_tests;
