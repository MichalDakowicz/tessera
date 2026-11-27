//! Bar painting: GDI helpers and the double-buffered paint of every button.

use super::*;

pub(crate) unsafe fn fill(hdc: HDC, r: &RECT, c: COLORREF) {
    let b = CreateSolidBrush(c);
    FillRect(hdc, r, b);
    let _ = DeleteObject(b.into());
}

pub(crate) unsafe fn text(hdc: HDC, s: &str, r: &mut RECT, flags: DRAW_TEXT_FORMAT) {
    let mut t: Vec<u16> = s.encode_utf16().collect();
    DrawTextW(hdc, &mut t, r, flags | DT_NOPREFIX);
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

pub(crate) unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let client = client_rect(hwnd);
    let (cw, ch) = (client.right, client.bottom);

    let mem = CreateCompatibleDC(Some(hdc));
    let bmp = CreateCompatibleBitmap(hdc, cw, ch);
    let old_bmp = SelectObject(mem, bmp.into());

    STATE.with(|s| {
        let s = s.borrow();
        let dark = !matches!(s.cfg.theme.mode, ThemeMode::Light);
        let bg = if dark { COLORREF(0x001C1C1C) } else { COLORREF(0x00F0F0F0) };
        let edge_line = if dark { COLORREF(0x002D2D2D) } else { COLORREF(0x00D5D5D5) };
        let fg = if dark { COLORREF(0x00FFFFFF) } else { COLORREF(0x00000000) };
        let hover_bg = if dark { COLORREF(0x00242424) } else { COLORREF(0x00E3E3E3) };
        let active_bg = if dark { COLORREF(0x00282828) } else { COLORREF(0x00FFFFFF) };
        let face_edge = if dark { COLORREF(0x00363636) } else { COLORREF(0x00D0D0D0) };
        let dim = if dark { COLORREF(0x008E8E8E) } else { COLORREF(0x00707070) };
        let lit = if dark { COLORREF(0x00D0D0D0) } else { COLORREF(0x00303030) };

        fill(mem, &client, bg);
        let old_font = SelectObject(mem, s.font.into());
        SetBkMode(mem, TRANSPARENT);
        SetTextColor(mem, fg);

        let edge = s.cfg.taskbar.position;
        let line = match edge {
            Edge::Bottom => RECT { bottom: 1, ..client },
            Edge::Top => RECT { top: client.bottom - 1, ..client },
            Edge::Left => RECT { left: client.right - 1, ..client },
            Edge::Right => RECT { right: 1, ..client },
        };
        fill(mem, &line, edge_line);

        let px = icon_px(&s);
        let horiz = is_horizontal(edge);
        let radius = sc(&s, (s.cfg.theme.corner_radius as i32).min(8));
        let inset = sc(&s, 4);
        let pill = sc(&s, 3);
        let grp = groups(&s);
        for b in layout(&client, &s) {
            let mut r = b.r;
            // Full bar height is the hit area; the visible face is inset.
            let face = if horiz {
                RECT { top: r.top + inset, bottom: r.bottom - inset, ..r }
            } else {
                RECT { left: r.left + inset, right: r.right - inset, ..r }
            };
            let hovered = s.hover == Some(b.kind);
            let is_active = match b.kind {
                Kind::Win(g) => grp.get(g).is_some_and(|ws| ws.iter().any(|&j| s.wins[j].hwnd == s.active)),
                Kind::Pin(i) => pin_wins(&s, i).iter().any(|&j| s.wins[j].hwnd == s.active),
                _ => false,
            };
            // A selected or hovered group of several windows is drawn as a stack: the
            // front face takes 89% of the width and the full height, and a dimmer
            // card 30% wide and 72% tall peeks out behind it on the right.
            let many = match b.kind {
                Kind::Win(g) => grp.get(g).is_some_and(|ws| ws.len() > 1),
                Kind::Pin(i) => pin_wins(&s, i).len() > 1,
                _ => false,
            };
            let mut front = face;
            let stacked = many && horiz && (is_active || hovered);
            if stacked {
                let (fw, fh) = (face.right - face.left, face.bottom - face.top);
                front.right = face.left + fw * 89 / 100;
                let back = RECT {
                    left: face.right - fw * 30 / 100,
                    right: face.right,
                    top: face.top + fh * 14 / 100,
                    bottom: face.bottom - fh * 14 / 100,
                };
                let (back_fill, back_edge) = if dark { (0x00242424, 0x00363636) } else { (0x00E6E6E6, 0x00C8C8C8) };
                logo::fill_round(mem, &back, back_fill, Some(back_edge), radius);
                // A 1 px gap in the bar colour splits the two cards.
                let gap = RECT {
                    left: front.right,
                    right: front.right + sc(&s, 1).max(1),
                    top: back.top - 1,
                    bottom: back.bottom + 1,
                };
                fill(mem, &gap, bg);
                // Keep the icon centred on the front face.
                r.right -= face.right - front.right;
            }
            // Faces carry a faint lighter border, like the default taskbar.
            if is_active {
                logo::fill_round(mem, &front, active_bg.0, Some(face_edge.0), radius);
            } else if hovered {
                logo::fill_round(mem, &front, hover_bg.0, Some(face_edge.0), radius);
            }
            // Running indicator: short dim pill, long accent pill when active.
            let rr = r;
            let indicator = |running: bool, active: bool| {
                if !running {
                    return;
                }
                let len = if active { sc(&s, 16) } else { sc(&s, 6) };
                let (cx, cy) = ((rr.left + rr.right) / 2, (rr.top + rr.bottom) / 2);
                let ir = if horiz {
                    RECT {
                        left: cx - len / 2,
                        top: rr.bottom - pill - sc(&s, 4),
                        right: cx + len / 2,
                        bottom: rr.bottom - sc(&s, 4),
                    }
                } else {
                    RECT {
                        left: rr.left + sc(&s, 2),
                        top: cy - len / 2,
                        right: rr.left + sc(&s, 2) + pill,
                        bottom: cy + len / 2,
                    }
                };
                round_fill(mem, &ir, if active { lit } else { dim }, pill / 2);
            };
            match b.kind {
                Kind::Start => {
                    if let Some(l) = &s.start_logo {
                        logo::draw(mem, l, (face.left + face.right - l.px) / 2, (face.top + face.bottom - l.px) / 2);
                    }
                }
                Kind::Pin(i) => {
                    let p = &s.pins[i];
                    if let Some(img) = &p.img {
                        logo::draw(
                            mem,
                            img,
                            r.left + (r.right - r.left - img.px) / 2,
                            r.top + (r.bottom - r.top - img.px) / 2,
                        );
                    } else if p.icon.is_invalid() {
                        text(mem, &p.label, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    } else {
                        draw_icon(mem, p.icon, &r, px, None);
                    }
                    indicator(!pin_wins(&s, i).is_empty(), is_active);
                }
                Kind::Win(g) => {
                    let first = &s.wins[grp[g][0]];
                    match &first.img {
                        Some(img) => logo::draw(
                            mem,
                            img,
                            r.left + (r.right - r.left - img.px) / 2,
                            r.top + (r.bottom - r.top - img.px) / 2,
                        ),
                        None => draw_icon(mem, first.icon, &r, px, None),
                    }
                    indicator(true, is_active);
                }
                Kind::Clock => {
                    let t = GetLocalTime();
                    let s1 = format!("{:02}:{:02}\n{:02}.{:02}.{}", t.wHour, t.wMinute, t.wDay, t.wMonth, t.wYear);
                    let mut tr = RECT { right: r.right - sc(&s, 10), ..r };
                    text(mem, &s1, &mut tr, DT_RIGHT | DT_VCENTER);
                }
            }
        }
        SelectObject(mem, old_font);
    });

    let _ = BitBlt(hdc, 0, 0, cw, ch, Some(mem), 0, 0, SRCCOPY);
    SelectObject(mem, old_bmp);
    let _ = DeleteObject(bmp.into());
    let _ = DeleteDC(mem);
    let _ = EndPaint(hwnd, &ps);
}
