//! Opening the group, window-list and overflow popup: style, row icons, size and placement.

use super::*;
use popup_prepare::prepare;

thread_local! {
    static OPENING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct Opening;

impl Drop for Opening {
    fn drop(&mut self) {
        OPENING.set(false);
    }
}

/// Open the popup for group pin `pin`, or for `wins` when that is non-empty,
/// anchored to the button's screen rect.
pub(crate) unsafe fn show_popup(bar: HWND, pin: usize, wins: Vec<HWND>, button: RECT) {
    open(bar, pin, vec![], wins, button, false);
}

/// Open the overflow popup: rows for the hidden `pins`, then the hidden windows.
pub(crate) unsafe fn show_list(bar: HWND, pins: Vec<usize>, wins: Vec<HWND>, button: RECT) {
    open(bar, 0, pins, wins, button, true);
}

/// How `open` proceeds once `prepare()` has finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpenMode {
    /// Fresh open (or the previous popup was already closing): run the open slide and fade.
    Animate,
    /// Replacing an open popup that stayed open through `prepare()`: show without animating.
    ReplaceNow,
    /// Started as a replacement, but the previous popup was dismissed or started closing meanwhile.
    Abort,
}

/// Decide whether to animate, replace without animation, or abort from the previous popup's state
/// before (`was_replacing`) and after (`still_open`) message-pumping setup calls.
fn open_mode(was_replacing: bool, still_open: bool) -> OpenMode {
    match (was_replacing, still_open) {
        (false, _) => OpenMode::Animate,
        (true, true) => OpenMode::ReplaceNow,
        (true, false) => OpenMode::Abort,
    }
}

/// Whether `hwnd` is still the current, visible, non-closing popup.
unsafe fn is_popup_open(hwnd: HWND) -> bool {
    !hwnd.0.is_null()
        && STATE.with(|s| s.borrow().popup_hwnd == hwnd)
        && IsWindowVisible(hwnd).as_bool()
        && !popup::is_closing(hwnd)
}

/// Inherit the previous popup's remembered app and focus if `fg` is still that popup, so
/// destroying it in `close()` does not lose the window Escape should return focus to.
fn inherit_focus(fg: HWND) -> Option<(HWND, focus::Saved)> {
    if fg.0.is_null() {
        return None;
    }
    STATE.with(|s| {
        let s = s.borrow();
        (s.popup_hwnd == fg).then_some((s.popup_prev, s.popup_focus))
    })
}

/// Reset the row view on a repeat click on the same settled group. Pin rebuilds close the
/// popup, so a group still open at the same anchor still has the same items.
fn reset_group(hwnd: HWND, pin: usize, button: RECT) -> bool {
    if popover::motion::running(hwnd) {
        return false;
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.popup_hwnd != hwnd
            || s.popup_anchor != button
            || s.popup_overflow
            || is_list(&s)
            || s.popup.map(|p| p.0) != Some(pin)
        {
            return false;
        }
        s.popup = Some((pin, None));
        s.popup_view.top = 0;
        s.popup_view.wheel = 0;
        s.popup_down = None;
        true
    })
}

unsafe fn open(bar: HWND, pin: usize, pins: Vec<usize>, wins: Vec<HWND>, button: RECT, overflow: bool) {
    if OPENING.replace(true) {
        return;
    }
    let _opening = Opening;
    let previous = STATE.with(|s| s.borrow().popup_hwnd);
    let was_replacing = is_popup_open(previous);
    // The tip sits above the topmost band; it would cover the popup.
    crate::pointer::hide_tip();
    if was_replacing && !overflow && pins.is_empty() && wins.is_empty() && reset_group(previous, pin, button) {
        let _ = InvalidateRect(Some(previous), None, false);
        return;
    }
    let edge = STATE.with(|s| s.borrow().cfg.taskbar.position);
    // The gap is measured from the bar on screen, which floats inside its reservation.
    let (work, mon) = work_area(bar);
    let mut bar_rect = RECT::default();
    let work = match GetWindowRect(bar, &mut bar_rect) {
        Ok(()) => popover::placement::to_visible_bar(edge, work, mon, bar_rect),
        Err(_) => work,
    };
    // A replacement's icon lookups can take time. Prepare them with the old popup still visible.
    let content = prepare(pin, &pins, &wins, work.bottom - work.top);
    // `prepare` can pump messages during shell icon calls. If the previous popup was dismissed
    // meanwhile, abort and drop the prepared resources rather than taking focus with a new popup.
    if open_mode(was_replacing, is_popup_open(previous)) == OpenMode::Abort {
        return;
    }
    let (w, h, gap) = (content.width, content.height, content.look.st.m.gap);
    // Centred on its button along the bar, `gap` from the bar, inside the work area.
    let at = popover::placement::place(popover::placement::Kind::Flyout, edge, work, button, w, h, gap);
    let Ok(hinst) = GetModuleHandleW(None) else { return };
    let Ok(p) = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        POPUP_CLASS,
        w!(""),
        // Hidden until the material and DWM frame below are on, so the first frame is already
        // rounded and outlined: DWM's own outline when it rounds the window, `WS_BORDER` on the
        // opaque path otherwise.
        WS_POPUP,
        at.left,
        at.top,
        at.right - at.left,
        at.bottom - at.top,
        Some(bar),
        None,
        Some(hinst.into()),
        None,
    ) else {
        return;
    };
    let mode = open_mode(was_replacing, is_popup_open(previous));
    if mode == OpenMode::Abort {
        let _ = DestroyWindow(p);
        return;
    }
    // Copy the remembered app and focus while the old popup is still foreground; `close()`
    // destroys it and clears its state before we read the foreground below.
    let inherited = inherit_focus(GetForegroundWindow());
    close();
    if STATE.with(|s| s.borrow().pins_generation != content.generation) {
        let _ = DestroyWindow(p);
        return;
    }
    // The popup takes the foreground below; remember the app that had it, so a window row
    // minimises that app as its bar button would. Fall back to the last known active app when
    // tessera itself is in front (e.g. a popup reopened from the overflow list).
    let (prev, focus) = match inherited {
        Some(saved) => saved,
        None => {
            let fg = GetForegroundWindow();
            let prev = if fg.0.is_null() || own_window(fg) { STATE.with(|s| s.borrow().active) } else { fg };
            (prev, focus::remember())
        }
    };
    let style = content.look.st;
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.popup = Some((pin, None));
        s.popup_prev = prev;
        s.popup_focus = focus;
        s.popup_hwnd = p;
        s.popup_anchor = button;
        s.popup_wins = wins;
        s.popup_pins = pins;
        s.popup_overflow = overflow;
        s.popup_view = content.view;
        s.popup_imgs = content.images;
        s.popup_look = Some(content.look);
    });
    let framed = material::apply_popover(p, &style, style.c.flyout);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        // Only if this popup is still the open one (the frame change sends messages).
        if s.popup_hwnd == p {
            if let Some(l) = s.popup_look.as_mut() {
                l.framed = framed;
            }
        }
    });
    // The frame change sends messages; show only a popup that is still the open one. Shown
    // activated as `WS_VISIBLE` did, then foreground for the wheel and Escape.
    if STATE.with(|s| s.borrow().popup_hwnd != p) {
        return;
    }
    // `WS_BORDER` on the opaque path takes its width from the client area: grow the window so
    // the client keeps the measured size, and place it again at that size.
    let (ow, oh) = outer_size(p, w, h);
    if (ow, oh) != (w, h) {
        let at = popover::placement::place(popover::placement::Kind::Flyout, edge, work, button, ow, oh, gap);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(p, None, at.left, at.top, at.right - at.left, at.bottom - at.top, flags);
        if STATE.with(|s| s.borrow().popup_hwnd != p) {
            return;
        }
    }
    // A replacement is shown at full opacity in its final position.
    if mode == OpenMode::Animate {
        let travel = STATE.with(|s| popover::animation::travel_px(s.borrow().dpi));
        popover::motion::open(p, edge, travel);
    }
    let _ = ShowWindow(p, SW_SHOW);
    let _ = SetForegroundWindow(p);
}

/// Work area and full rect of the bar's monitor, or the primary screen when that is unknown.
pub(crate) unsafe fn work_area(bar: HWND) -> (RECT, RECT) {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mon = MonitorFromWindow(bar, MONITOR_DEFAULTTOPRIMARY);
    if GetMonitorInfoW(mon, &mut mi).as_bool() {
        return (mi.rcWork, mi.rcMonitor);
    }
    let screen = RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) };
    (screen, screen)
}

/// Outer size of `hwnd` for a client area of `w` x `h`, with its current styles at its DPI.
pub(crate) unsafe fn outer_size(hwnd: HWND, w: i32, h: i32) -> (i32, i32) {
    let style = WINDOW_STYLE(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32);
    let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
    let mut r = RECT { left: 0, top: 0, right: w, bottom: h };
    if AdjustWindowRectExForDpi(&mut r, style, false, ex, GetDpiForWindow(hwnd)).is_err() {
        return (w, h);
    }
    rect_size(&r)
}

/// Width and height of `r`.
fn rect_size(r: &RECT) -> (i32, i32) {
    (r.right - r.left, r.bottom - r.top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeat_click_resets_only_the_same_group_at_the_same_anchor() {
        let popup = HWND(0x10 as *mut c_void);
        let anchor = RECT { right: 24, bottom: 24, ..Default::default() };
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.popup_hwnd = popup;
            s.popup_anchor = anchor;
            s.popup = Some((3, Some(2)));
            s.popup_view = popup_rows::View { top: 2, shown: 5, wheel: 20 };
        });

        assert!(!reset_group(popup, 4, anchor));
        assert!(!reset_group(popup, 3, RECT::default()));
        assert!(reset_group(popup, 3, anchor));
        STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(s.popup, Some((3, None)));
            assert_eq!(s.popup_view, popup_rows::View { top: 0, shown: 5, wheel: 0 });
        });
    }

    #[test]
    fn replacement_inherits_focus_only_when_previous_popup_is_foreground() {
        let popup = HWND(0x10 as *mut c_void);
        let app = HWND(0x20 as *mut c_void);
        let other = HWND(0x30 as *mut c_void);
        let saved = focus::Saved { hwnd: app, pid: 12, tid: 34 };
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.popup_hwnd = popup;
            s.popup_prev = app;
            s.popup_focus = saved;
        });

        assert_eq!(inherit_focus(popup), Some((app, saved)));
        assert_eq!(inherit_focus(other), None);
        assert_eq!(inherit_focus(HWND::default()), None);

        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.popup_hwnd = HWND::default();
            s.popup_prev = HWND::default();
            s.popup_focus = focus::Saved::NONE;
        });
        assert_eq!(inherit_focus(HWND::default()), None);
    }

    #[test]
    fn open_mode_animates_fresh_replaces_live_and_aborts_dismissed() {
        assert_eq!(open_mode(false, false), OpenMode::Animate);
        assert_eq!(open_mode(false, true), OpenMode::Animate);
        assert_eq!(open_mode(true, true), OpenMode::ReplaceNow);
        assert_eq!(open_mode(true, false), OpenMode::Abort);
    }

    #[test]
    fn rect_size_counts_the_frame_on_both_sides() {
        // A client of 200 x 100 with a 1 px border adjusts to (-1, -1, 201, 101).
        assert_eq!(rect_size(&RECT { left: -1, top: -1, right: 201, bottom: 101 }), (202, 102));
        assert_eq!(rect_size(&RECT { left: 0, top: 0, right: 200, bottom: 100 }), (200, 100));
    }
}
