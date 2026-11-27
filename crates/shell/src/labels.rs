//! Window titles on bar buttons and the overflow glyph.

use super::*;

/// Index in `wins` of the window whose title a button shows: the foreground window of the
/// group if it has one, else its first window. `None` for buttons without windows.
pub(crate) fn title_win(wins: &[Win], active: HWND, kind: Kind, g: &Groups) -> Option<usize> {
    let ws = g.of_kind(kind);
    ws.iter().copied().find(|&j| wins[j].hwnd == active).or(ws.first().copied())
}

/// Length of an icon-only button in px.
fn icon_cell(s: &State) -> i32 {
    sc(s, s.cfg.taskbar.icon_size as i32 + 20)
}

/// Where the icon of a button goes: the whole button, or for a titled one the icon cell at
/// its start (left on horizontal bars, top on vertical bars).
pub(crate) fn icon_rect(s: &State, b: &Btn, horiz: bool) -> RECT {
    if !b.label {
        b.r
    } else if horiz {
        RECT { right: b.r.left + icon_cell(s), ..b.r }
    } else {
        RECT { bottom: b.r.top + icon_cell(s), ..b.r }
    }
}

/// Draw `title` after the icon, cut with an ellipsis: beside it on horizontal bars, and on
/// vertical bars written downwards in the rotated font, centred across the bar. `r` is the
/// button rect, `face` its visible face; the text colour and normal font are already selected.
/// `alpha` picks the fonts made for the alpha path.
pub(crate) unsafe fn draw_title(hdc: HDC, s: &State, r: &RECT, face: &RECT, horiz: bool, title: &str, alpha: bool) {
    if horiz {
        let mut tr = RECT { left: r.left + icon_cell(s) - sc(s, 2), right: r.right - sc(s, 8), ..*face };
        if tr.right > tr.left {
            text(hdc, title, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
        return;
    }
    let (top, bottom) = (r.top + icon_cell(s) - sc(s, TITLE_IN), r.bottom - sc(s, TITLE_END));
    let font = if alpha { s.font_v_aa } else { s.font_v };
    let old = SelectObject(hdc, font.into());
    text_down(hdc, (face.left + face.right) / 2, top, bottom, title);
    SelectObject(hdc, old);
}

/// Draw `title` in the selected 270 degree font from `top` down to at most `bottom`, centred
/// on `x`, ending in an ellipsis when it is longer. DrawText does not lay out rotated text, so
/// the text is cut by measuring. Titles up to 255 UTF-16 units go through a stack buffer.
unsafe fn text_down(hdc: HDC, x: i32, top: i32, bottom: i32, title: &str) {
    const ELLIPSIS: u16 = 0x2026;
    let room = bottom - top;
    if room <= 0 {
        return;
    }
    let mut buf = [0u16; 256];
    let mut n = 0;
    for u in title.encode_utf16().take(buf.len() - 1) {
        buf[n] = u;
        n += 1;
    }
    let mut size = SIZE::default();
    let _ = GetTextExtentPoint32W(hdc, &buf[..n], &mut size);
    if size.cx > room {
        let mut dots = SIZE::default();
        let _ = GetTextExtentPoint32W(hdc, &[ELLIPSIS], &mut dots);
        let mut fit = 0i32;
        let max = (room - dots.cx).max(0);
        let _ = GetTextExtentExPointW(hdc, PCWSTR(buf.as_ptr()), n as i32, max, Some(&mut fit), None, &mut size);
        n = (fit.max(0) as usize).min(n);
        // Never split a surrogate pair.
        if n > 0 && (0xD800..0xDC00).contains(&buf[n - 1]) {
            n -= 1;
        }
        buf[n] = ELLIPSIS;
        n += 1;
    }
    let mut tm = TEXTMETRICW::default();
    let _ = GetTextMetricsW(hdc, &mut tm);
    // At 270 degrees the glyph tops face right: the cell runs from the reference point leftwards.
    let h = tm.tmHeight;
    let clip = RECT { left: x - h, top, right: x + h, bottom };
    let _ = ExtTextOutW(hdc, x + h / 2, top, ETO_CLIPPED, Some(&clip), PCWSTR(buf.as_ptr()), n as u32, None);
}

/// The overflow button: an ellipsis glyph in the text colour, centred on the face.
pub(crate) unsafe fn draw_overflow(hdc: HDC, face: &RECT) {
    let mut r = *face;
    text(hdc, "\u{2026}", &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(h: usize) -> Win {
        Win {
            hwnd: HWND(h as *mut c_void),
            title: format!("w{h}"),
            exe: String::new(),
            icon: HICON::default(),
            img: None,
            aumid: None,
            path: String::new(),
            title_px: 0,
        }
    }

    #[test]
    fn title_win_prefers_the_foreground_window() {
        let wins: Vec<Win> = (1..=4).map(win).collect();
        let g = Groups { grp: vec![vec![0, 2], vec![3]], pins: vec![vec![], vec![1]] };
        let none = HWND::default();
        // No foreground window in the group: its first window.
        assert_eq!(title_win(&wins, none, Kind::Win(0), &g), Some(0));
        // The foreground window wins, for groups and pins alike.
        assert_eq!(title_win(&wins, wins[2].hwnd, Kind::Win(0), &g), Some(2));
        assert_eq!(title_win(&wins, wins[1].hwnd, Kind::Pin(1), &g), Some(1));
        // Idle pins, missing groups and other buttons have no title.
        assert_eq!(title_win(&wins, none, Kind::Pin(0), &g), None);
        assert_eq!(title_win(&wins, none, Kind::Win(5), &g), None);
        assert_eq!(title_win(&wins, none, Kind::Start, &g), None);
    }
}
