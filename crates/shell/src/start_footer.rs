//! The Start menu footer, as on the Windows 11 Start menu: a separator, the account (picture
//! and name) on the left, the tessera settings gear and the power button on the right.
//! Hit testing, hover and press state, keyboard order and the actions. Geometry lives in
//! `start_footer_layout`, painting in `start_footer_paint`.

use super::*;

#[path = "start_footer_paint.rs"]
mod start_footer_paint;
pub(super) use start_footer_paint::{fills, paint};

/// The account button's width in the open menu `st`, 0 when it is hidden by config
/// (`start.show_account`) or was not loaded.
pub(super) fn acct(s: &State, st: &Start, m: &Metrics) -> i32 {
    let shown = st.account.as_ref().filter(|_| s.cfg.start.show_account);
    account_w(shown.map(|a| a.name_w), m)
}

/// The footer buttons shown in the open menu `st`, in keyboard order, with `show_account` the
/// current `start.show_account`.
pub(super) fn order(show_account: bool, st: &Start) -> &'static [Foot] {
    feet(i32::from(show_account && st.account.is_some()))
}

/// After a config reload, which may hide the account: a keyboard selection on it moves to the
/// next shown button (the gear), and a hover or press on it is dropped. The caller repaints.
/// Holds no borrow past its own reads.
pub(crate) fn sync() {
    let show = STATE.with(|s| s.borrow().cfg.start.show_account);
    START.with(|st| {
        let mut st = st.borrow_mut();
        let Some(st) = st.as_mut() else { return };
        let order = order(show, st);
        st.foot_sel = shown(st.foot_sel, order);
        st.foot_hover = st.foot_hover.filter(|f| order.contains(f));
        if let Some(Press::Foot(Some(f))) = st.press {
            if !order.contains(&f) {
                st.press = Some(Press::Foot(None));
            }
        }
    });
}

/// The footer button under `lparam` in the open menu `hwnd`, in client coordinates.
pub(super) unsafe fn at(hwnd: HWND, lparam: LPARAM) -> Option<Foot> {
    let c = client_rect(hwnd);
    let (m, acct) = geometry();
    foot_at(point(lparam), &c, &m, acct)
}

/// The metrics and the account button's width in the open menu (0 when none is open).
pub(super) fn geometry() -> (Metrics, i32) {
    STATE.with(|s| {
        let s = s.borrow();
        let m = metrics(&s);
        let acct = START.with(|st| st.borrow().as_ref().map_or(0, |st| acct(&s, st, &m)));
        (m, acct)
    })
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

/// Mouse move: the button under the pointer gets the hover fill, and its tooltip on a rest.
pub(super) unsafe fn on_move(hwnd: HWND, lparam: LPARAM) {
    let now = at(hwnd, lparam);
    let before = START.with(|st| st.borrow().as_ref().and_then(|st| st.foot_hover));
    set(hwnd, |st| &mut st.foot_hover, now);
    start_tip::moved(hwnd, before, now);
}

/// Mouse press: record the zone it started in and capture the mouse until the release.
pub(super) unsafe fn on_down(hwnd: HWND, lparam: LPARAM) {
    let c = client_rect(hwnd);
    let (m, acct) = geometry();
    let v = Some(press_at(point(lparam), &c, &m, acct));
    let (active, changed) = START.with(|st| {
        let mut st = st.borrow_mut();
        let Some(st) = st.as_mut().filter(|st| st.win == hwnd && !st.closing) else { return (false, false) };
        (true, std::mem::replace(&mut st.press, v) != v)
    });
    if changed {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
    if active {
        // No borrow is held: capture changes send messages to the windows involved.
        SetCapture(hwnd);
    }
}

/// Mouse release: take the recorded press and release the capture. The caller decides with
/// `release` what, if anything, the release acts on.
pub(super) unsafe fn end_press(hwnd: HWND) -> Option<Press> {
    let press = START.with(|st| st.borrow_mut().as_mut().filter(|st| st.win == hwnd).and_then(|st| st.press.take()));
    let _ = InvalidateRect(Some(hwnd), None, false);
    // Sends WM_CAPTURECHANGED to this window; the press is already taken and no borrow is held.
    if GetCapture() == hwnd {
        let _ = ReleaseCapture();
    }
    press
}

/// Capture lost or mode cancelled: forget the press so no later release acts on it.
pub(super) unsafe fn cancel_press(hwnd: HWND) {
    set(hwnd, |st| &mut st.press, None);
}

/// Run footer button `f`: the account menu (lock, sign out), tessera settings, or the power
/// menu. No borrow is held.
pub(super) unsafe fn activate(hwnd: HWND, f: Foot) {
    let c = client_rect(hwnd);
    let (m, acct) = geometry();
    let r = foot_rect(f, &c, &m, acct);
    match f {
        // A hidden account has no menu; `sync` and the key handlers keep the selection off it.
        Foot::Account if acct == 0 => {}
        Foot::Account => start_power::menu(hwnd, r, &start_power::ACCOUNT, false),
        // Something already launched from this menu.
        Foot::Settings if !start_enter::claim(hwnd) => {}
        Foot::Settings => {
            // Launch while Start is still foreground, so the new window may take the
            // foreground, then close Start.
            let owner = GetWindow(hwnd, GW_OWNER).ok();
            open_settings(owner);
            dismiss(hwnd, focus::Close::Launch);
        }
        Foot::Power => start_power::menu(hwnd, r, start_power::power_items(acct > 0), true),
    }
}
