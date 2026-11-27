//! The bar window: docking, the window procedure, config application and the clock timer.

use super::*;

/// The strip of `thick` px along `edge` of `rc`: what the app bar reserves.
pub(crate) fn reserve(edge: Edge, mut rc: RECT, thick: i32) -> RECT {
    match edge {
        Edge::Left => rc.right = rc.left + thick,
        Edge::Right => rc.left = rc.right - thick,
        Edge::Top => rc.bottom = rc.top + thick,
        Edge::Bottom => rc.top = rc.bottom - thick,
    }
    rc
}

/// `rc` shrunk by `m` on every side: a floating bar inside its reservation.
pub(crate) fn inset(rc: RECT, m: i32) -> RECT {
    RECT { left: rc.left + m, top: rc.top + m, right: rc.right - m, bottom: rc.bottom - m }
}

pub(crate) unsafe fn dock(hwnd: HWND, register: bool) {
    let (edge, thick, margin) = STATE.with(|s| {
        let s = s.borrow();
        let t = &s.cfg.taskbar;
        (t.position, cell_size(&s), if t.floating { sc(&s, t.margin as i32) } else { 0 })
    });
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let mut abd = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: WM_APPBAR,
        ..Default::default()
    };
    if register {
        SHAppBarMessage(ABM_NEW, &mut abd);
    }
    abd.uEdge = match edge {
        Edge::Left => ABE_LEFT,
        Edge::Top => ABE_TOP,
        Edge::Right => ABE_RIGHT,
        Edge::Bottom => ABE_BOTTOM,
    };
    abd.rc = RECT { left: 0, top: 0, right: sw, bottom: sh };
    SHAppBarMessage(ABM_QUERYPOS, &mut abd);
    abd.rc = reserve(edge, abd.rc, thick + 2 * margin);
    SHAppBarMessage(ABM_SETPOS, &mut abd);
    // The reservation keeps the margin on every side; the window sits inside it.
    let r = inset(abd.rc, margin);
    let _ = MoveWindow(hwnd, r.left, r.top, r.right - r.left, r.bottom - r.top, true);
}

pub(crate) unsafe fn arm_clock(hwnd: HWND) {
    let t = GetLocalTime();
    let ms = 60_000 - (t.wSecond as u32 * 1000 + t.wMilliseconds as u32) + 50;
    SetTimer(Some(hwnd), CLOCK_TIMER, ms, None);
}

/// Run the minute timer only while the clock is shown, so a hidden clock never wakes the shell.
pub(crate) unsafe fn sync_clock(hwnd: HWND) {
    if STATE.with(|s| s.borrow().cfg.taskbar.show_clock) {
        arm_clock(hwnd);
    } else {
        let _ = KillTimer(Some(hwnd), CLOCK_TIMER);
    }
}

/// The area name a `WM_SETTINGCHANGE` carries. `lparam` is null or points to a
/// NUL terminated UTF-16 string that lives for the duration of the message.
unsafe fn setting_name(lparam: LPARAM) -> Option<String> {
    if lparam.0 == 0 {
        return None;
    }
    PCWSTR(lparam.0 as *const u16).to_string().ok()
}

pub(crate) unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == SHELLHOOK.load(Ordering::Relaxed) && msg != 0 {
        match wparam.0 {
            HSHELL_WINDOWCREATED | HSHELL_WINDOWDESTROYED => rescan(hwnd),
            HSHELL_WINDOWACTIVATED | HSHELL_RUDEAPPACTIVATED => {
                STATE.with(|s| s.borrow_mut().active = HWND(lparam.0 as *mut c_void));
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            HSHELL_REDRAW => {
                let h = HWND(lparam.0 as *mut c_void);
                let known = STATE.with(|s| s.borrow().wins.iter().any(|w| w.hwnd == h));
                if known {
                    refresh_window(hwnd, h);
                } else {
                    rescan(hwnd);
                }
            }
            _ => {}
        }
        return LRESULT(0);
    }
    match msg {
        start::WM_START_FILES => {
            start::files_ready();
            LRESULT(0)
        }
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        // On the material path stay "active" to DWM so Mica and Acrylic do not fall back to their
        // inactive solid colour; the default keeps the normal activation.
        WM_NCACTIVATE if STATE.with(|s| material::alpha_on(&s.borrow(), true)) => {
            DefWindowProcW(hwnd, msg, WPARAM(1), LPARAM(-1))
        }
        WM_TIMER if wparam.0 == CLOCK_TIMER => {
            sync_clock(hwnd);
            if STATE.with(|s| s.borrow().cfg.taskbar.show_clock) {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        // Windows theme or accent changed.
        WM_DWMCOLORIZATIONCOLORCHANGED => {
            retheme(hwnd);
            LRESULT(0)
        }
        WM_SETTINGCHANGE if setting_name(lparam).as_deref() == Some("ImmersiveColorSet") => {
            retheme(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let h = hit(hwnd, lparam);
            let changed = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let c = s.hover != h;
                s.hover = h;
                c
            });
            if changed {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            STATE.with(|s| s.borrow_mut().hover = None);
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let on_start = matches!(hit(hwnd, lparam), Some(Kind::Start));
            start::start_press(on_start);
            if on_start {
                // A release anywhere comes back here and ends the press; one off the button
                // does nothing.
                SetCapture(hwnd);
            }
            // Pressing one of tessera's own pins may start a drag to reorder it.
            STATE.with(|s| s.borrow_mut().drag_cancelled = false);
            if let Some(Kind::Pin(i)) = hit(hwnd, lparam) {
                if STATE.with(|s| s.borrow().pins[i].local.is_some()) {
                    STATE.with(|s| s.borrow_mut().drag = Some(i));
                    SetCapture(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let up = hit(hwnd, lparam);
            // Decided from the menu as it was at the press (see `start_click`).
            let start_act = start::start_release(matches!(up, Some(Kind::Start)));
            if STATE.with(|s| s.borrow().drag.is_none()) && GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
            // A reload cancelled the drag this press started: swallow its release once.
            if STATE.with(|s| std::mem::take(&mut s.borrow_mut().drag_cancelled)) {
                return LRESULT(0);
            }
            let dragging = STATE.with(|s| s.borrow_mut().drag.take());
            if dragging.is_some() {
                let _ = ReleaseCapture();
            }
            if matches!(up, Some(Kind::Start)) {
                match start_act.with_shift(GetKeyState(VK_SHIFT.0 as i32) < 0) {
                    start::StartAct::Open => left_click(hwnd, Kind::Start),
                    start::StartAct::Close => start::close_menu(),
                    start::StartAct::System => {
                        start::close_menu();
                        open_start();
                    }
                    start::StartAct::Nothing => {}
                }
                return LRESULT(0);
            }
            if let (Some(from), Some(Kind::Pin(to))) = (dragging, up) {
                if from != to && reorder_pin(from, to) {
                    return LRESULT(0);
                }
            }
            if let Some(k) = up {
                left_click(hwnd, k);
            }
            LRESULT(0)
        }
        // The Start press lost its capture without a release here.
        WM_CAPTURECHANGED => {
            start::start_cancel();
            LRESULT(0)
        }
        WM_CANCELMODE => {
            start::start_cancel();
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MBUTTONUP => {
            if let Some(h) = win_at(hit(hwnd, lparam)) {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        // A right press that activates the bar opens its context menu, so an open Start menu
        // losing activation to it must not hand the focus back first (see `focus::Taker`).
        WM_MOUSEACTIVATE => {
            focus::bar_menu_press((lparam.0 as u32 >> 16) == WM_RBUTTONDOWN);
            start::start_mouse_activate((lparam.0 as u32 >> 16) == WM_LBUTTONDOWN);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_RBUTTONDOWN => {
            focus::bar_menu_press(false);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_RBUTTONUP => {
            focus::bar_menu_press(false);
            context_menu(hwnd, hit(hwnd, lparam));
            LRESULT(0)
        }
        WM_APPBAR if wparam.0 as u32 == ABN_POSCHANGED => {
            dock(hwnd, false);
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            dock(hwnd, false);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = DeregisterShellHookWindow(hwnd);
            let _ = KillTimer(Some(hwnd), CLOCK_TIMER);
            let mut abd =
                APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() };
            SHAppBarMessage(ABM_REMOVE, &mut abd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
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
}
