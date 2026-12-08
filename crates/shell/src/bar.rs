//! The bar window procedure, input and the clock timer.

use super::*;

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

/// Whether `msg` means the palette and material must be rechecked (see `theme::changed`).
/// `lparam` is read only for `WM_SETTINGCHANGE`, where `setting_name`'s contract holds.
unsafe fn theme_message(msg: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    let name = if msg == WM_SETTINGCHANGE { setting_name(lparam) } else { None };
    theme::changed(msg, wparam.0, name.as_deref())
}

pub(crate) unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if events::handle_message(hwnd, msg, wparam, lparam) {
        return LRESULT(0);
    }
    if msg == SHELLHOOK.load(Ordering::Relaxed) && msg != 0 {
        match wparam.0 {
            HSHELL_WINDOWCREATED | HSHELL_WINDOWDESTROYED => rescan(hwnd),
            HSHELL_WINDOWACTIVATED | HSHELL_RUDEAPPACTIVATED => {
                events::window_activated(hwnd, HWND(lparam.0 as *mut c_void));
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
        WM_SIZE => {
            let client = client_rect(hwnd);
            // A resize moves the buttons, so a press in progress no longer names what it began on.
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.invalidate_layout_if_resized(client);
                s.pointer.pressed = None;
            });
            surface::release_if_resized(surface::Slot::Bar, client.right, client.bottom);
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
        // Theme, accent, transparency effects, system colours or high contrast changed: the bar
        // rechecks its palette and material first, then the open popup and Start follow it.
        m if theme_message(m, wparam, lparam) => {
            retheme(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            pointer::moved(hwnd, hit(hwnd, lparam), point(lparam), wparam);
            LRESULT(0)
        }
        WM_MOUSEHOVER => {
            pointer::hovered(hwnd, wparam);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            pointer::left(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let down = hit(hwnd, lparam);
            pointer::pressed(hwnd, down);
            let on_start = matches!(down, Some(Kind::Start));
            start::start_press(on_start);
            if on_start {
                // A release anywhere comes back here and ends the press; one off the button
                // does nothing.
                SetCapture(hwnd);
            }
            // Pressing one of tessera's own pins may start a drag to reorder it.
            STATE.with(|s| s.borrow_mut().drag_cancelled = false);
            if let Some(Kind::Pin(i)) = down {
                if STATE.with(|s| s.borrow().pins[i].local.is_some()) {
                    STATE.with(|s| s.borrow_mut().drag = Some(i));
                    SetCapture(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let up = hit(hwnd, lparam);
            let pressed = STATE.with(|s| s.borrow().pointer.pressed);
            pointer::released(hwnd);
            // Decided from the menu as it was at the press (see `start_click`).
            let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
            let start_act = start::start_release(matches!(up, Some(Kind::Start)), shift);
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
                match start_act {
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
            if let Some(k) = status_actions::release_target(pressed, up) {
                left_click(hwnd, k);
            }
            LRESULT(0)
        }
        // The Start press lost its capture without a release here.
        WM_CAPTURECHANGED => {
            start::start_cancel();
            pointer::capture_ended(hwnd);
            LRESULT(0)
        }
        WM_CANCELMODE => {
            start::start_cancel();
            pointer::capture_ended(hwnd);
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
            let left = (lparam.0 as u32 >> 16) == WM_LBUTTONDOWN;
            start::start_mouse_activate(left);
            if left {
                match input::popup_bar_press(hwnd) {
                    input::PopupBarPress::CancelAndRestore => {
                        let popup = STATE.with(|s| s.borrow().popup_hwnd);
                        popup::cancel(popup);
                        return LRESULT(MA_NOACTIVATE as isize);
                    }
                    input::PopupBarPress::Swap => return LRESULT(MA_NOACTIVATE as isize),
                    input::PopupBarPress::StartButton | input::PopupBarPress::PassThrough => {}
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        // A right or middle press comes between two Start clicks (see `start_click`).
        WM_MBUTTONDOWN => {
            start::start_reset();
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_RBUTTONDOWN => {
            start::start_reset();
            pointer::hide_tip();
            focus::bar_menu_press(false);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_RBUTTONUP => {
            focus::bar_menu_press(false);
            let target = hit(hwnd, lparam);
            if !status_actions::context_menu(hwnd, target) {
                context_menu(hwnd, target);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), CLOCK_TIMER);
            tooltip::destroy();
            events::stop(hwnd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
