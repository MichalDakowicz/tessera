//! The Start menu footer, as on the Windows 11 Start menu: a separator, the tessera settings
//! entry on the left and the power button on the right. Glyph font, painting, mouse and actions.
//! Geometry lives in `start_footer_layout` (`footer_rect`, `foot_rect`, `foot_at`).

use super::*;

const GEAR: &str = "\u{E713}";
const POWER: &str = "\u{E7E8}";

/// The icon font for the footer glyphs, `px` tall: Segoe Fluent Icons (Windows 11), else Segoe
/// MDL2 Assets (Windows 10). Owned by the open menu and deleted with it.
pub(super) unsafe fn glyph_font(px: i32) -> HFONT {
    let make = |face: PCWSTR| {
        CreateFontW(
            -px,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            FONT_QUALITY(CLEARTYPE_NATURAL_QUALITY as u8),
            0,
            face,
        )
    };
    let fluent = make(w!("Segoe Fluent Icons"));
    if face_is(fluent, "Segoe Fluent Icons") {
        return fluent;
    }
    let _ = DeleteObject(fluent.into());
    make(w!("Segoe MDL2 Assets"))
}

/// Whether GDI realised `font` with the face `name` rather than a substitute.
unsafe fn face_is(font: HFONT, name: &str) -> bool {
    // SAFETY: a screen DC, released below; the font is selected out before the release.
    let dc = GetDC(None);
    let old = SelectObject(dc, font.into());
    let mut buf = [0u16; 64];
    let n = GetTextFaceW(dc, Some(&mut buf)).max(0) as usize;
    SelectObject(dc, old);
    ReleaseDC(None, dc);
    String::from_utf16_lossy(&buf[..n.min(buf.len())]).trim_end_matches('\0') == name
}

/// Paint the footer into `mem` for one pass: strip fill `bg`, a separator, then both buttons with
/// their hover, keyboard and pressed states. `font` is the label font for this pass.
pub(super) unsafe fn paint(mem: HDC, c: &RECT, s: &State, st: &Start, bg: COLORREF, font: HFONT) {
    let m = metrics(s);
    let p = s.pal;
    let strip = footer_rect(c, &m);
    fill(mem, &strip, bg);
    fill(mem, &RECT { bottom: strip.top + 1, ..strip }, rgb(p.face_edge));
    SetTextColor(mem, rgb(p.menu_text));
    for f in [Foot::Settings, Foot::Power] {
        let r = foot_rect(f, c, &m);
        if st.press == Some(Press::Foot(Some(f))) {
            fill(mem, &r, rgb(p.menu_hover));
        } else if st.foot_sel == Some(f) || st.foot_hover == Some(f) {
            fill(mem, &r, rgb(p.menu_sel));
        }
        if st.foot_sel == Some(f) {
            let mark = RECT { top: r.bottom - sc(s, 3), ..r };
            fill(mem, &mark, rgb(p.accent));
        }
        let mut gr = RECT { right: r.left + m.foot_btn, ..r };
        SelectObject(mem, st.glyph.into());
        text(mem, if f == Foot::Power { POWER } else { GEAR }, &mut gr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        if f == Foot::Settings {
            let mut lr = RECT { left: gr.right, right: r.right - sc(s, 8), ..r };
            SelectObject(mem, font.into());
            text(mem, "Settings", &mut lr, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
    }
    SelectObject(mem, font.into());
}

/// The footer button under `lparam`, in client coordinates.
pub(super) unsafe fn at(hwnd: HWND, lparam: LPARAM) -> Option<Foot> {
    let c = client_rect(hwnd);
    STATE.with(|s| foot_at(point(lparam), &c, &metrics(&s.borrow())))
}

/// Update one mouse field of the open menu `hwnd` and repaint when it changed.
unsafe fn set<T: Copy + PartialEq>(hwnd: HWND, pick: impl FnOnce(&mut Start) -> &mut Option<T>, v: Option<T>) {
    let changed = START.with(|st| {
        let mut st = st.borrow_mut();
        let Some(st) = st.as_mut().filter(|st| st.win == hwnd && !st.closing) else { return false };
        std::mem::replace(pick(st), v) != v
    });
    if changed {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub(super) unsafe fn on_move(hwnd: HWND, lparam: LPARAM) {
    set(hwnd, |st| &mut st.foot_hover, at(hwnd, lparam));
}

/// Mouse press: record the zone it started in and capture the mouse until the release.
pub(super) unsafe fn on_down(hwnd: HWND, lparam: LPARAM) {
    let c = client_rect(hwnd);
    let press = STATE.with(|s| press_at(point(lparam), &c, &metrics(&s.borrow())));
    set(hwnd, |st| &mut st.press, Some(press));
    // No borrow is held: capture changes send messages to the windows involved.
    SetCapture(hwnd);
}

/// Mouse release: take the recorded press and release the capture. The caller decides with
/// `release` what, if anything, the release acts on.
pub(super) unsafe fn end_press(hwnd: HWND) -> Option<Press> {
    let press = START.with(|st| st.borrow_mut().as_mut().filter(|st| st.win == hwnd).and_then(|st| st.press.take()));
    let _ = InvalidateRect(Some(hwnd), None, false);
    // Sends WM_CAPTURECHANGED to this window; the press is already taken and no borrow is held.
    let _ = ReleaseCapture();
    press
}

/// Capture lost or mode cancelled: forget the press so no later release acts on it.
pub(super) unsafe fn cancel_press(hwnd: HWND) {
    set(hwnd, |st| &mut st.press, None);
}

/// Run footer button `f`: open tessera settings, or the power menu. No borrow is held.
pub(super) unsafe fn activate(hwnd: HWND, f: Foot) {
    match f {
        Foot::Settings => {
            // Launch while Start is still foreground, so the new window may take the
            // foreground, then close Start.
            let owner = GetWindow(hwnd, GW_OWNER).ok();
            open_settings(owner);
            dismiss(hwnd, focus::Close::Launch);
        }
        Foot::Power => {
            let c = client_rect(hwnd);
            let r = STATE.with(|s| foot_rect(Foot::Power, &c, &metrics(&s.borrow())));
            start_power::menu(hwnd, r);
        }
    }
}
