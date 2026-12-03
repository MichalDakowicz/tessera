//! Opening the group, window-list and overflow popup: style, row icons, size and placement.

use super::*;

thread_local! {
    static OPENING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct Opening;

impl Drop for Opening {
    fn drop(&mut self) {
        OPENING.set(false);
    }
}

fn pins_unchanged(before: u64, after: u64) -> bool {
    before == after
}

/// Open the popup for group pin `pin`, or for `wins` when that is non-empty,
/// anchored to the button's screen rect.
pub(crate) unsafe fn show_popup(bar: HWND, pin: usize, wins: Vec<HWND>, button: RECT) {
    open(bar, pin, vec![], wins, button);
}

/// Open the overflow popup: rows for the hidden `pins`, then the hidden windows.
pub(crate) unsafe fn show_list(bar: HWND, pins: Vec<usize>, wins: Vec<HWND>, button: RECT) {
    if open(bar, 0, pins, wins, button) {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            // Only if this call opened the popup: its window rows then stand for whole window groups.
            s.popup_overflow = true;
        });
    }
}

unsafe fn open(bar: HWND, pin: usize, pins: Vec<usize>, wins: Vec<HWND>, button: RECT) -> bool {
    if OPENING.replace(true) {
        return false;
    }
    let _opening = Opening;
    // A popup that is still open would otherwise be orphaned by the new one. No borrow is held.
    close();
    // The tip sits above the topmost band; it would cover the popup.
    crate::pointer::hide_tip();
    let edge = STATE.with(|s| s.borrow().cfg.taskbar.position);
    // The gap is measured from the bar on screen, which floats inside its reservation.
    let (work, mon) = work_area(bar);
    let mut bar_rect = RECT::default();
    let work = match GetWindowRect(bar, &mut bar_rect) {
        Ok(()) => popover::placement::to_visible_bar(edge, work, mon, bar_rect),
        Err(_) => work,
    };
    let (w, h, px, todo, gap, generation, item_count) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.popup_wins = wins;
        s.popup_pins = pins;
        // The popover style is resolved once per open; paint only reads it.
        let look = Look::new(&s);
        let (rows, gap) = (look.rows, look.st.m.gap);
        // Wide enough for the widest row text, measured once with the style's fonts.
        let w = look.width(&s, pin);
        s.popup_look = Some(look);
        // Scale the bar's pin and window images to the row icon size once, not on every paint.
        let px = rows.icon;
        let pin_imgs = s.popup_pins.iter().map(|&i| s.pins.get(i).and_then(|p| p.img.as_ref()));
        let win_imgs = s.popup_wins.iter().map(|h| s.wins.iter().find(|w| w.hwnd == *h).and_then(|w| w.img.as_ref()));
        let imgs = pin_imgs.chain(win_imgs).map(|i| i.and_then(|i| logo::rescale(i, px))).collect();
        s.popup_imgs = imgs;
        // Group items whose file icon failed (App Execution Alias stubs): ask the shell instead.
        let todo: Vec<(usize, Option<String>, String)> = if !is_list(&s) {
            let items = s.pins.get(pin).map_or(&[][..], |p| &p.items[..]);
            let bad = items.iter().enumerate().filter(|(_, it)| it.icon.is_invalid());
            bad.map(|(i, it)| (i, it.aumid.clone(), it.target.clone().unwrap_or_default())).collect()
        } else {
            vec![]
        };
        // Rows past the monitor's work area scroll instead of running off the screen.
        let avail = rows.avail(work.bottom - work.top, gap);
        s.popup_view = popup_rows::View::new(popup_len(&s, pin), avail, rows.row);
        let h = rows.height(s.popup_view.shown);
        (w, h, px, todo, gap, s.pins_generation, s.pins.get(pin).map_or(0, |p| p.items.len()))
    });
    if !todo.is_empty() {
        // Shell calls run with no borrow held; the images live until the popup closes.
        let made: Vec<(usize, logo::Img)> = todo
            .iter()
            .filter_map(|(i, aumid, target)| {
                let img = aumid
                    .as_deref()
                    .and_then(|a| shellimg::from_aumid(a, px))
                    .or_else(|| shellimg::from_path(&resolve(target), px))?;
                Some((*i, img))
            })
            .collect();
        if !STATE.with(|s| pins_unchanged(generation, s.borrow().pins_generation)) {
            clear_popup_state(HWND::default());
            return false;
        }
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let mut imgs: Vec<Option<logo::Img>> = (0..item_count).map(|_| None).collect();
            for (i, img) in made {
                if let Some(slot) = imgs.get_mut(i) {
                    *slot = Some(img);
                }
            }
            s.popup_imgs = imgs;
        });
    }
    // Centred on its button along the bar, `gap` from the bar, inside the work area.
    let at = popover::placement::place(popover::placement::Kind::Flyout, edge, work, button, w, h, gap);
    // The popup takes the foreground below; remember the app that had it, so a window row
    // minimises that app as its bar button would. Fall back to the last known active app when
    // tessera itself is in front (e.g. a popup reopened from the overflow list).
    let fg = GetForegroundWindow();
    let prev = if fg.0.is_null() || own_window(fg) { STATE.with(|s| s.borrow().active) } else { fg };
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.popup = Some((pin, None));
        s.popup_prev = prev;
    });
    let Ok(hinst) = GetModuleHandleW(None) else {
        clear_popup_state(HWND::default());
        return false;
    };
    // Capture the Escape target before the popup is shown and takes the foreground.
    let focus = focus::remember();
    STATE.with(|s| s.borrow_mut().popup_focus = focus);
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
        clear_popup_state(HWND::default());
        return false;
    };
    STATE.with(|s| s.borrow_mut().popup_hwnd = p);
    let style = STATE.with(|s| s.borrow().popup_look.as_ref().map(|l| l.st));
    if let Some(st) = style {
        let framed = material::apply_popover(p, &st, st.c.flyout);
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            // Only if this popup is still the open one (the frame change sends messages).
            if s.popup_hwnd == p {
                if let Some(l) = s.popup_look.as_mut() {
                    l.framed = framed;
                }
            }
        });
    }
    // The frame change sends messages; show only a popup that is still the open one. Shown
    // activated as `WS_VISIBLE` did, then foreground for the wheel and Escape.
    if STATE.with(|s| s.borrow().popup_hwnd != p) {
        return false;
    }
    // `WS_BORDER` on the opaque path takes its width from the client area: grow the window so
    // the client keeps the measured size, and place it again at that size.
    let (ow, oh) = outer_size(p, w, h);
    if (ow, oh) != (w, h) {
        let at = popover::placement::place(popover::placement::Kind::Flyout, edge, work, button, ow, oh, gap);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(p, None, at.left, at.top, at.right - at.left, at.bottom - at.top, flags);
        if STATE.with(|s| s.borrow().popup_hwnd != p) {
            return false;
        }
    }
    // Slide and fade in from the bar, unless Windows animations are off. No borrow is held.
    let travel = STATE.with(|s| popover::animation::travel_px(s.borrow().dpi));
    popover::motion::open(p, edge, travel);
    let _ = ShowWindow(p, SW_SHOW);
    let _ = SetForegroundWindow(p);
    STATE.with(|s| s.borrow().popup_hwnd == p)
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
    fn rejects_a_rebuilt_pin_collection() {
        assert!(pins_unchanged(7, 7));
        assert!(!pins_unchanged(7, 8));
    }

    #[test]
    fn rect_size_counts_the_frame_on_both_sides() {
        // A client of 200 x 100 with a 1 px border adjusts to (-1, -1, 201, 101).
        assert_eq!(rect_size(&RECT { left: -1, top: -1, right: 201, bottom: 101 }), (202, 102));
        assert_eq!(rect_size(&RECT { left: 0, top: 0, right: 200, bottom: 100 }), (200, 100));
    }
}
