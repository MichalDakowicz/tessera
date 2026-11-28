//! The Start menu footer, as on the Windows 11 Start menu: a separator, the tessera settings
//! entry on the left and the power button on the right. Painting, mouse and actions.
//! Geometry lives in `start_footer_layout` (`footer_rect`, `foot_rect`, `foot_at`).

use super::*;

const GEAR: &str = "\u{E713}";
const POWER: &str = "\u{E7E8}";

/// The footer buttons' fills: pressed, or hover under the mouse and on the keyboard selection,
/// which also gets the focus ring. All over the footer band.
pub(super) unsafe fn fills(g: &mut Option<logo::Round>, mem: HDC, c: &RECT, m: &Metrics, st: &Start) {
    let k = &st.look.st.c;
    for f in [Foot::Settings, Foot::Power] {
        let colour = if st.press == Some(Press::Foot(Some(f))) {
            Some(k.band_pressed)
        } else if st.foot_sel == Some(f) || st.foot_hover == Some(f) {
            Some(k.band_hover)
        } else {
            None
        };
        let ring = (st.foot_sel == Some(f)).then(|| (rgb(k.focus_outer), rgb(k.band)));
        start_tiles::item(g, mem, &foot_rect(f, c, m), colour.map(rgb), ring, m);
    }
}

/// The footer buttons' glyphs and the settings label, over their fills. `fallback` is the bar's
/// font for this pass, used when the style's fonts could not be made.
pub(super) unsafe fn paint(mem: HDC, c: &RECT, m: &Metrics, st: &Start, fallback: HFONT) {
    let look = &st.look;
    SetTextColor(mem, rgb(look.st.c.text));
    for f in [Foot::Settings, Foot::Power] {
        let r = foot_rect(f, c, m);
        let mut gr = RECT { right: r.left + m.foot_btn, ..r };
        SelectObject(mem, pick(look.fonts.glyph, fallback).into());
        text(mem, if f == Foot::Power { POWER } else { GEAR }, &mut gr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        if f == Foot::Settings {
            let mut lr = RECT { left: gr.right, right: r.right - m.radius * 2, ..r };
            SelectObject(mem, pick(look.fonts.caption, fallback).into());
            text(mem, "Settings", &mut lr, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
    }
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
