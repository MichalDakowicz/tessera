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
/// its start (left on horizontal bars) or above the title line (vertical bars).
pub(crate) fn icon_rect(s: &State, b: &Btn, horiz: bool) -> RECT {
    if !b.label {
        return b.r;
    }
    if horiz {
        RECT { right: b.r.left + icon_cell(s), ..b.r }
    } else {
        RECT { bottom: b.r.bottom - sc(s, LABEL_LINE + 6), ..b.r }
    }
}

/// Draw `title` beside the icon (horizontal) or in one small line under it (vertical),
/// cut with an ellipsis. `r` is the button rect, `face` its visible face; the text colour and
/// font are already selected.
pub(crate) unsafe fn draw_title(hdc: HDC, s: &State, r: &RECT, face: &RECT, horiz: bool, title: &str) {
    let mut tr = if horiz {
        RECT { left: r.left + icon_cell(s) - sc(s, 2), right: r.right - sc(s, 8), ..*face }
    } else {
        let line = sc(s, LABEL_LINE + 6);
        RECT {
            top: r.bottom - line - sc(s, 2),
            bottom: r.bottom - sc(s, 2),
            left: face.left + 1,
            right: face.right - 1,
        }
    };
    let align = if horiz { DT_LEFT } else { DT_CENTER };
    if tr.right > tr.left {
        text(hdc, title, &mut tr, align | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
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
