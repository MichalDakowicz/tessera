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

/// Where a title may draw on a button `r` whose visible front plate is `face`: from `lead` px
/// past the button start to `end` px before its end, along the bar, and never past the 1 px
/// border of the front plate on any side, so a long title stops inside a stacked group's
/// front plate instead of running into the gap.
pub(crate) fn title_rect(r: &RECT, face: &RECT, horiz: bool, lead: i32, end: i32) -> RECT {
    let inner = RECT { left: face.left + 1, top: face.top + 1, right: face.right - 1, bottom: face.bottom - 1 };
    if horiz {
        RECT { left: (r.left + lead).max(inner.left), right: (r.right - end).min(inner.right), ..inner }
    } else {
        RECT { top: (r.top + lead).max(inner.top), bottom: (r.bottom - end).min(inner.bottom), ..inner }
    }
}

/// Draw `title` after the icon, cut with an ellipsis: beside it on horizontal bars, and on
/// vertical bars written downwards in the rotated font, centred across the bar. `r` is the
/// button rect, `face` its front plate; the text colour and normal font are already selected.
/// `alpha` picks the fonts made for the alpha path.
pub(crate) unsafe fn draw_title(hdc: HDC, s: &State, r: &RECT, face: &RECT, horiz: bool, title: &str, alpha: bool) {
    if horiz {
        let mut tr = title_rect(r, face, true, icon_cell(s) - sc(s, 2), sc(s, 8));
        if tr.right > tr.left {
            text(hdc, title, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
        return;
    }
    let clip = title_rect(r, face, false, icon_cell(s) - sc(s, TITLE_IN), face_geom::title_end(s.dpi));
    let font = if alpha { s.font_v_aa } else { s.font_v };
    let old = SelectObject(hdc, font.into());
    text_down(hdc, &clip, title);
    SelectObject(hdc, old);
}

/// Draw `title` in the selected 270 degree font down `clip`, centred across it, ending in an
/// ellipsis when it is longer. DrawText does not lay out rotated text, so the text is cut by
/// measuring. Titles up to 255 UTF-16 units go through a stack buffer.
unsafe fn text_down(hdc: HDC, clip: &RECT, title: &str) {
    const ELLIPSIS: u16 = 0x2026;
    let (x, top) = ((clip.left + clip.right) / 2, clip.top);
    let room = clip.bottom - top;
    if room <= 0 || clip.right <= clip.left {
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
    let _ = ExtTextOutW(hdc, x + h / 2, top, ETO_CLIPPED, Some(clip), PCWSTR(buf.as_ptr()), n as u32, None);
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

    /// Every title rect stays inside the front plate's border, on every edge and DPI, for a
    /// plain plate and for a stacked group's shorter front plate.
    #[test]
    fn title_rect_stays_inside_the_front_plate() {
        let inside = |t: &RECT, f: &RECT| t.left > f.left && t.top > f.top && t.right < f.right && t.bottom < f.bottom;
        for dpi in [96u32, 120, 144, 168, 192, 288] {
            let px = |v: i32| v * dpi as i32 / 96;
            let m = face_geom::metrics(dpi);
            let (bar, len) = (px(48), px(240));
            for horiz in [true, false] {
                let r = if horiz {
                    RECT { left: px(10), top: 0, right: px(10) + len, bottom: bar }
                } else {
                    RECT { left: 0, top: px(10), right: bar, bottom: px(10) + len }
                };
                let plate = face_geom::plate(r, &m, horiz);
                for front in [plate, face_geom::stack(plate, &m, horiz).front] {
                    let (lead, end) = if horiz { (px(42), px(8)) } else { (px(40), px(TITLE_END)) };
                    let t = title_rect(&r, &front, horiz, lead, end);
                    assert!(inside(&t, &front), "dpi {dpi} horiz {horiz}: {t:?} in {front:?}");
                    // The start after the icon is kept, and the end only ever moves inwards.
                    if horiz {
                        assert_eq!((t.left, t.right.max(r.right - end)), (r.left + lead, r.right - end));
                    } else {
                        assert_eq!((t.top, t.bottom.max(r.bottom - end)), (r.top + lead, r.bottom - end));
                    }
                }
            }
        }
        // At 200 % a stacked side-bar group's front plate ends 14 px before the button: the
        // title stops at its border, 1 px inside, not at the button's 12 px end margin.
        let m = face_geom::metrics(192);
        let r = RECT { left: 0, top: 0, right: 96, bottom: 400 };
        let front = face_geom::stack(face_geom::plate(r, &m, false), &m, false).front;
        assert_eq!(front.bottom, 386);
        assert_eq!(title_rect(&r, &front, false, 80, 12).bottom, 385);
    }
}
