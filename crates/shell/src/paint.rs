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
fn face_radius(radius: i32, r: &RECT) -> i32 {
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

            let edge = s.cfg.taskbar.position;
            let line = match edge {
                Edge::Bottom => RECT { bottom: 1, ..client },
                Edge::Top => RECT { top: client.bottom - 1, ..client },
                Edge::Left => RECT { left: client.right - 1, ..client },
                Edge::Right => RECT { right: 1, ..client },
            };
            // A floating bar gets its own outline from the alpha pass instead.
            if !s.cfg.taskbar.floating {
                fill(mem, &line, rgb(p.bar_edge));
            }

            let px = icon_px(s);
            let horiz = is_horizontal(edge);
            let radius = sc(s, s.cfg.theme.corner_radius as i32);
            let inset = sc(s, 4);
            let pill = sc(s, 4);
            for b in &layout.buttons {
                let mut r = b.r;
                // Full bar height is the hit area; the visible face is inset.
                let face = if horiz {
                    RECT { top: r.top + inset, bottom: r.bottom - inset, ..r }
                } else {
                    RECT { left: r.left + inset, right: r.right - inset, ..r }
                };
                let face_state = s.pointer.face(b.kind);
                let hovered = face_state != pointer::Face::Plain;
                let ws = g.of_kind(b.kind);
                let is_active = ws.iter().any(|&j| s.wins[j].hwnd == s.active);
                // A selected or hovered group of several windows is drawn as a stack: the
                // front face takes 89% of the width and the full height, and a dimmer
                // card 30% wide and 72% tall peeks out behind it on the right.
                let many = ws.len() > 1;
                let mut front = face;
                let stacked = many && horiz && (is_active || hovered);
                if stacked {
                    // A titled button keeps the peek of an icon button, not one scaled to its width.
                    let fh = face.bottom - face.top;
                    let fw = (face.right - face.left).min(sc(s, s.cfg.taskbar.icon_size as i32 + 20));
                    front.right = face.right - (fw - fw * 89 / 100);
                    let back = RECT {
                        left: face.right - fw * 30 / 100,
                        right: face.right,
                        top: face.top + fh * 14 / 100,
                        bottom: face.bottom - fh * 14 / 100,
                    };
                    logo::fill_round(
                        mem,
                        &back,
                        rgb(p.back_card).0,
                        Some(rgb(p.back_card_edge).0),
                        face_radius(radius, &back),
                    );
                    // A 1 px gap in the bar colour splits the two cards.
                    let gap = RECT {
                        left: front.right,
                        right: front.right + sc(s, 1).max(1),
                        top: back.top - 1,
                        bottom: back.bottom + 1,
                    };
                    fill(mem, &gap, bg);
                    // Keep the icon centred on the front face.
                    r.right -= face.right - front.right;
                }
                // Faces carry a faint lighter border, like the default taskbar.
                // A held button shows pressed even when it is the active one.
                let fill_c = match face_state {
                    pointer::Face::Pressed => Some(p.pressed),
                    _ if is_active => Some(p.active),
                    pointer::Face::Hover => Some(p.hover),
                    pointer::Face::Plain => None,
                };
                if let Some(c) = fill_c {
                    logo::fill_round(mem, &front, rgb(c).0, Some(rgb(p.face_edge).0), face_radius(radius, &front));
                }
                // Running indicator: short dim pill, long accent pill when active, under the icon.
                let ir = labels::icon_rect(s, &Btn { r, ..*b }, horiz);
                let rr = ir;
                let indicator = |running: bool, active: bool| {
                    if !running {
                        return;
                    }
                    let len = if active { sc(s, 24) } else { sc(s, 8) };
                    let (cx, cy) = ((rr.left + rr.right) / 2, (rr.top + rr.bottom) / 2);
                    let ir = if horiz {
                        RECT {
                            left: cx - len / 2,
                            top: rr.bottom - pill - sc(s, 6),
                            right: cx + len / 2,
                            bottom: rr.bottom - sc(s, 6),
                        }
                    } else {
                        RECT {
                            left: rr.left + sc(s, 6),
                            top: cy - len / 2,
                            right: rr.left + sc(s, 6) + pill,
                            bottom: cy + len / 2,
                        }
                    };
                    round_fill(mem, &ir, rgb(if active { p.indicator_active } else { p.indicator }), pill / 2);
                };
                match b.kind {
                    Kind::Start => {
                        if let Some(l) = &s.start_logo {
                            logo::draw(
                                mem,
                                l,
                                (face.left + face.right - l.px) / 2,
                                (face.top + face.bottom - l.px) / 2,
                            );
                        }
                    }
                    Kind::Pin(i) => {
                        let p = &s.pins[i];
                        if let Some(img) = &p.img {
                            logo::draw(
                                mem,
                                img,
                                ir.left + (ir.right - ir.left - img.px) / 2,
                                ir.top + (ir.bottom - ir.top - img.px) / 2,
                            );
                        } else if p.icon.is_invalid() && !b.label {
                            text(mem, &p.label, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                        } else {
                            draw_icon(mem, p.icon, &ir, px, None);
                        }
                        indicator(!ws.is_empty(), is_active);
                    }
                    Kind::Win(_) => {
                        let first = &s.wins[ws[0]];
                        match &first.img {
                            Some(img) => logo::draw(
                                mem,
                                img,
                                ir.left + (ir.right - ir.left - img.px) / 2,
                                ir.top + (ir.bottom - ir.top - img.px) / 2,
                            ),
                            None => draw_icon(mem, first.icon, &ir, px, None),
                        }
                        indicator(true, is_active);
                    }
                    Kind::Overflow => labels::draw_overflow(mem, &face),
                    Kind::Grid(_) => {
                        if let Some(icon) = &s.grid_icon {
                            icon.draw(mem, &ir, px);
                        }
                    }
                    Kind::Clock => {
                        clock::draw(mem, &r, &now, &s.cfg, horiz, sc(s, if horiz { 10 } else { 3 }), &mut clock_lines);
                    }
                }
                if let Some(j) = labels::title_win(&s.wins, s.active, b.kind, g).filter(|_| b.label) {
                    labels::draw_title(mem, s, &r, &front, horiz, &s.wins[j].title, frame.alpha());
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
