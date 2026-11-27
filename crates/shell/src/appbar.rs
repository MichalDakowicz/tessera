//! Explorer app-bar registration and position negotiation.

use super::*;
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq)]
struct PlacementRequest {
    edge: u32,
    rect: RECT,
}

#[derive(Clone, Copy)]
struct Reservation {
    request: PlacementRequest,
    approved: RECT,
}

thread_local! {
    static RESERVATION: Cell<Option<Reservation>> = const { Cell::new(None) };
}

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: WM_APPBAR,
        ..Default::default()
    }
}

/// `hwnd` is the live bar on this thread. The message can reenter the bar's window procedure.
/// Returns false when the bar was already registered: ABM_NEW rejects a duplicate HWND, as on
/// the TaskbarCreated broadcast Explorer sends for a primary DPI change without restarting.
pub(crate) unsafe fn register(hwnd: HWND) -> bool {
    RESERVATION.set(None);
    SHAppBarMessage(ABM_NEW, &mut data(hwnd)) != 0
}

/// `hwnd` is the bar being destroyed. No state is borrowed during the shell call.
pub(crate) unsafe fn unregister(hwnd: HWND) {
    SHAppBarMessage(ABM_REMOVE, &mut data(hwnd));
}

/// The display the bar docks on. Popups and the Start menu use primary metrics, so the bar
/// stays on the primary display until multi-monitor bars exist.
pub(crate) unsafe fn primary() -> HMONITOR {
    MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
}

/// Read the bounds of the bar's display. Plain query, no messages dispatched.
pub(crate) unsafe fn monitor() -> Option<MONITORINFO> {
    let monitor = primary();
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    GetMonitorInfoW(monitor, &mut info).as_bool().then_some(info)
}

/// A queued ABN_POSCHANGED can be a response to our own SETPOS. Reuse the approved rect if
/// QUERYPOS produces the same request; SETPOS could otherwise generate another notification.
fn approved_position(last: Option<Reservation>, request: PlacementRequest, force: bool) -> Option<RECT> {
    last.filter(|last| !force && last.request == request).map(|last| last.approved)
}

/// The strip of `thick` px along `edge` of `rc`: what the app bar reserves.
fn reserve(edge: Edge, mut rc: RECT, thick: i32) -> RECT {
    match edge {
        Edge::Left => rc.right = rc.left + thick,
        Edge::Right => rc.left = rc.right - thick,
        Edge::Top => rc.bottom = rc.top + thick,
        Edge::Bottom => rc.top = rc.bottom - thick,
    }
    rc
}

/// A floating bar sits inside its reservation, with a gap on every side.
fn inset(rc: RECT, m: i32) -> RECT {
    RECT { left: rc.left + m, top: rc.top + m, right: rc.right - m, bottom: rc.bottom - m }
}

/// Negotiate with Explorer and move the live bar on this thread. No STATE borrow spans calls
/// that can dispatch messages. Returns true if the window moved or resized.
pub(crate) unsafe fn dock(hwnd: HWND, bounds: RECT, force: bool) -> bool {
    let (edge, thick, margin) = STATE.with(|s| {
        let s = s.borrow();
        let t = &s.cfg.taskbar;
        (t.position, cell_size(&s), if t.floating { sc(&s, t.margin as i32) } else { 0 })
    });
    let mut abd = data(hwnd);
    abd.uEdge = match edge {
        Edge::Left => ABE_LEFT,
        Edge::Top => ABE_TOP,
        Edge::Right => ABE_RIGHT,
        Edge::Bottom => ABE_BOTTOM,
    };
    abd.rc = bounds;
    SHAppBarMessage(ABM_QUERYPOS, &mut abd);
    abd.rc = reserve(edge, abd.rc, thick + 2 * margin);
    let request = PlacementRequest { edge: abd.uEdge, rect: abd.rc };
    let approved = approved_position(RESERVATION.get(), request, force).unwrap_or_else(|| {
        let ok = SHAppBarMessage(ABM_SETPOS, &mut abd) != 0;
        RESERVATION.set(ok.then_some(Reservation { request, approved: abd.rc }));
        abd.rc
    });
    move_to(hwnd, inset(approved, margin))
}

/// `hwnd` is the live bar. Keep its z-order (including fullscreen suppression) and activation.
unsafe fn move_to(hwnd: HWND, r: RECT) -> bool {
    let mut current = RECT::default();
    if GetWindowRect(hwnd, &mut current).is_ok() && current == r {
        return false;
    }
    SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_reserves_margin_on_both_sides() {
        let screen = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let band = reserve(Edge::Bottom, screen, 48 + 2 * 8);
        assert_eq!((band.top, band.bottom), (1080 - 64, 1080));
        let win = inset(band, 8);
        assert_eq!((win.left, win.top, win.right, win.bottom), (8, 1080 - 56, 1912, 1072));
        let side = inset(reserve(Edge::Left, screen, 48), 0);
        assert_eq!((side.left, side.right, side.bottom), (0, 48, 1080));
    }

    #[test]
    fn reserve_uses_monitor_origin() {
        let screen = RECT { left: -1280, top: -120, right: 0, bottom: 904 };
        assert_eq!(reserve(Edge::Left, screen, 48), RECT { right: -1232, ..screen });
        assert_eq!(reserve(Edge::Top, screen, 72), RECT { bottom: -48, ..screen });
    }

    #[test]
    fn repeated_position_notification_reuses_approved_rect() {
        let rect = RECT { left: 0, top: 1032, right: 1920, bottom: 1080 };
        let request = PlacementRequest { edge: ABE_BOTTOM, rect };
        let approved = RECT { right: 1800, ..rect };
        let last = Some(Reservation { request, approved });
        assert_eq!(approved_position(last, request, false), Some(approved));
        assert_eq!(approved_position(last, request, true), None);
        assert_eq!(approved_position(None, request, false), None);
        assert_eq!(approved_position(last, PlacementRequest { rect: approved, ..request }, false), None);
    }
}
