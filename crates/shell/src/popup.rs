//! Group and window-list popup: sizing, show, paint and window procedure.

use super::*;

pub(crate) const POPUP_CLASS: PCWSTR = w!("TesseraPopup");

pub(crate) fn popup_row(s: &State) -> i32 {
    sc(s, 36)
}

/// Popup rows keep a fixed icon size whatever the bar icon size is.
pub(crate) fn popup_icon_px(s: &State) -> i32 {
    sc(s, 24)
}

/// Repaint the open popup, if any (after a colour change).
pub(crate) unsafe fn repaint() {
    let h = STATE.with(|s| s.borrow().popup_hwnd);
    if !h.0.is_null() {
        let _ = InvalidateRect(Some(h), None, false);
    }
}

/// Close the open popup, if any. `DestroyWindow` pumps messages, so call it with no STATE borrow held.
pub(crate) unsafe fn close() {
    let h = STATE.with(|s| s.borrow().popup_hwnd);
    if !h.0.is_null() {
        let _ = DestroyWindow(h);
    }
}

/// The popup lists pins and windows (window list or overflow) rather than a group's items.
pub(crate) fn is_list(s: &State) -> bool {
    !s.popup_wins.is_empty() || !s.popup_pins.is_empty()
}

/// Rows in the open popup: a group's items, or the listed pins and windows.
pub(crate) fn popup_len(s: &State, pin: usize) -> usize {
    if is_list(s) {
        s.popup_pins.len() + s.popup_wins.len()
    } else {
        s.pins.get(pin).map_or(0, |p| p.items.len())
    }
}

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

/// Set the hovered row from client `y`; true when it changed.
fn hover_at(s: &mut State, y: i32) -> bool {
    let Some((pin, old)) = s.popup else { return false };
    let new = s.popup_view.hit(y, sc(s, 4), popup_row(s), popup_len(s, pin));
    s.popup = Some((pin, new));
    old != new
}

/// Forget the open popup, but only if `hwnd` is it: a stale popup being destroyed must not
/// wipe the state of the one that replaced it. A null `hwnd` (the popup was never created)
/// always clears.
fn clear_popup_state(hwnd: HWND) {
    let imgs = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.popup_hwnd != hwnd && !hwnd.0.is_null() {
            return None;
        }
        s.popup = None;
        s.popup_hwnd = HWND::default();
        s.popup_prev = HWND::default();
        s.popup_view = Default::default();
        s.popup_wins.clear();
        s.popup_pins.clear();
        s.popup_overflow = false;
        Some(std::mem::take(&mut s.popup_imgs))
    });
    // Only the current popup owns the cached frame; a stale one must leave the new one's alone.
    if imgs.is_some() {
        surface::release(surface::Slot::Popup);
    }
    drop(imgs);
}

pub(crate) unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint_popup(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let y = point(lparam).y;
            if STATE.with(|s| hover_at(&mut s.borrow_mut(), y)) {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            // The wheel point is in screen coordinates.
            let mut p = point(lparam);
            let _ = ScreenToClient(hwnd, &mut p);
            let delta = (wparam.0 >> 16) as u16 as i16 as i32;
            let changed = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let Some((pin, _)) = s.popup else { return false };
                let (old, len) = (s.popup_view, popup_len(&s, pin));
                s.popup_view = old.wheel(delta, len);
                let moved = s.popup_view.top != old.top;
                hover_at(&mut s, p.y) || moved
            });
            if changed {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            // A window row does what its bar button does (focus, or minimise the foreground
            // window); in the overflow popup it stands for its group and opens it like the group
            // button. A group row launches its item; an overflow pin row does what clicking the
            // pin does. Both reopen anchored to the overflow button.
            let (win, target, pin_row, active, overflow) = STATE.with(|s| {
                let s = s.borrow();
                let (active, overflow) = (s.popup_prev, s.popup_overflow);
                let Some((pin, Some(i))) = s.popup else { return (None, None, None, active, overflow) };
                if !is_list(&s) {
                    let t = s.pins.get(pin).and_then(|p| p.items.get(i)).and_then(|it| it.target.clone());
                    (None, t, None, active, overflow)
                } else if i < s.popup_pins.len() {
                    (None, None, Some(s.popup_pins[i]), active, overflow)
                } else {
                    (s.popup_wins.get(i - s.popup_pins.len()).copied(), None, None, active, overflow)
                }
            });
            let bar = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
            let _ = DestroyWindow(hwnd);
            match win {
                Some(h) if overflow && !bar.0.is_null() => {
                    let ws = STATE.with(|s| group_hwnds(&s.borrow(), h));
                    click_windows(bar, Kind::Overflow, ws, active);
                }
                Some(h) => toggle(h, active),
                None => {}
            }
            if let Some(i) = pin_row.filter(|_| !bar.0.is_null()) {
                open_pin(bar, i, Kind::Overflow);
            }
            if let Some(t) = target {
                let t = wide(&t);
                ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        // Losing focus (click elsewhere) dismisses the popup.
        WM_ACTIVATE if (wparam.0 & 0xFFFF) == 0 => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            clear_popup_state(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
