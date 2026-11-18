//! The bar window: docking, the window procedure, config application and the clock timer.

use super::*;

pub(crate) unsafe fn dock(hwnd: HWND, register: bool) {
    let (edge, thick) = STATE.with(|s| {
        let s = s.borrow();
        (s.cfg.taskbar.position, cell_size(&s))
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
    match edge {
        Edge::Left => abd.rc.right = abd.rc.left + thick,
        Edge::Right => abd.rc.left = abd.rc.right - thick,
        Edge::Top => abd.rc.bottom = abd.rc.top + thick,
        Edge::Bottom => abd.rc.top = abd.rc.bottom - thick,
    }
    SHAppBarMessage(ABM_SETPOS, &mut abd);
    let r = abd.rc;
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
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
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
            // A reload cancelled the drag this press started: swallow its release once.
            if STATE.with(|s| std::mem::take(&mut s.borrow_mut().drag_cancelled)) {
                return LRESULT(0);
            }
            let dragging = STATE.with(|s| s.borrow_mut().drag.take());
            if dragging.is_some() {
                let _ = ReleaseCapture();
            }
            let up = hit(hwnd, lparam);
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
        WM_MBUTTONUP => {
            if let Some(h) = win_at(hit(hwnd, lparam)) {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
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
