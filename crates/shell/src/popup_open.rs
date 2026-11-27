//! Opening the group, window-list and overflow popup: row icons, size and placement.

use super::*;

/// Open the popup for group pin `pin`, or for `wins` when that is non-empty,
/// anchored to the button's screen rect.
pub(crate) unsafe fn show_popup(bar: HWND, pin: usize, wins: Vec<HWND>, button: RECT) {
    open(bar, pin, vec![], wins, button);
}

/// Open the overflow popup: rows for the hidden `pins`, then the hidden windows.
pub(crate) unsafe fn show_list(bar: HWND, pins: Vec<usize>, wins: Vec<HWND>, button: RECT) {
    open(bar, 0, pins, wins, button);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        // Only if the popup opened: its window rows then stand for whole window groups.
        s.popup_overflow = !s.popup_hwnd.0.is_null();
    });
}

unsafe fn open(bar: HWND, pin: usize, pins: Vec<usize>, wins: Vec<HWND>, button: RECT) {
    // A popup that is still open would otherwise be orphaned by the new one. No borrow is held.
    close();
    // The tip sits above the topmost band; it would cover the popup.
    crate::pointer::hide_tip();
    let work = work_area(bar);
    let (w, h, edge, px, todo, border) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.popup_wins = wins;
        s.popup_pins = pins;
        // Scale the bar's pin and window images to the row icon size once, not on every paint.
        let px = popup_icon_px(&s);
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
        let (row, pad) = (popup_row(&s), sc(&s, 4));
        let avail = work.bottom - work.top - sc(&s, 16) - 2 * pad;
        s.popup_view = popup_rows::View::new(popup_len(&s, pin), avail, row);
        let h = s.popup_view.shown as i32 * row + 2 * pad;
        let width = if is_list(&s) { 300 } else { 240 };
        // Under glass the border is drawn into the frame instead (see `material::spec`).
        let border = if material::alpha_on(&s, false) { WINDOW_STYLE(0) } else { WS_BORDER };
        (sc(&s, width), h, s.cfg.taskbar.position, px, todo, border)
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
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let n = s.pins.get(pin).map_or(0, |p| p.items.len());
            let mut imgs: Vec<Option<logo::Img>> = (0..n).map(|_| None).collect();
            for (i, img) in made {
                if let Some(slot) = imgs.get_mut(i) {
                    *slot = Some(img);
                }
            }
            s.popup_imgs = imgs;
        });
    }
    let (x, y) = popup_rows::place(edge, button, w, h, work);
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
        return;
    };
    // A visible popup can activate during creation, so capture its Escape target first.
    let focus = focus::remember();
    STATE.with(|s| s.borrow_mut().popup_focus = focus);
    let Ok(p) = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        POPUP_CLASS,
        w!(""),
        WS_POPUP | WS_VISIBLE | border,
        x,
        y,
        w,
        h,
        Some(bar),
        None,
        Some(hinst.into()),
        None,
    ) else {
        clear_popup_state(HWND::default());
        return;
    };
    STATE.with(|s| s.borrow_mut().popup_hwnd = p);
    material::apply(p, false);
    let _ = SetForegroundWindow(p);
}

/// Work area of the bar's monitor, or the primary screen when that is unknown.
unsafe fn work_area(bar: HWND) -> RECT {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mon = MonitorFromWindow(bar, MONITOR_DEFAULTTOPRIMARY);
    if GetMonitorInfoW(mon, &mut mi).as_bool() {
        return mi.rcWork;
    }
    RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) }
}
