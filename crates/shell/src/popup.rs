//! Group and window-list popup: sizing, show, paint and window procedure.

use super::*;

pub(crate) const POPUP_CLASS: PCWSTR = w!("TesseraPopup");

thread_local! {
    /// The app that was foreground when the popup opened, for Escape to hand focus back to.
    static PREV: std::cell::Cell<focus::Saved> = const { std::cell::Cell::new(focus::Saved::NONE) };
    /// The popup already being closed, so a close path that reenters another (Escape's hand
    /// back sends WM_ACTIVATE) does not destroy it a second time.
    static CLOSING: std::cell::Cell<HWND> = const { std::cell::Cell::new(HWND(std::ptr::null_mut())) };
}

/// Claim the close of `hwnd`: true for the first caller only, until the window is destroyed.
fn claim_close(hwnd: HWND) -> bool {
    CLOSING.replace(hwnd) != hwnd
}

/// Close `hwnd` unless another path already does. `DestroyWindow` pumps messages, so call it
/// with no STATE borrow held.
unsafe fn close_once(hwnd: HWND) {
    if claim_close(hwnd) {
        let _ = DestroyWindow(hwnd);
    }
}

pub(crate) fn popup_row(s: &State) -> i32 {
    sc(s, 36)
}

/// Popup rows keep a fixed icon size whatever the bar icon size is.
fn popup_icon_px(s: &State) -> i32 {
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
        close_once(h);
    }
}

/// Rows in the open popup: a group's items, or the listed windows.
pub(crate) fn popup_len(s: &State, pin: usize) -> usize {
    if s.popup_wins.is_empty() {
        s.pins.get(pin).map_or(0, |p| p.items.len())
    } else {
        s.popup_wins.len()
    }
}

/// Open the popup for group pin `pin`, or for `wins` when that is non-empty,
/// anchored to the button's screen rect.
pub(crate) unsafe fn show_popup(bar: HWND, pin: usize, wins: Vec<HWND>, button: RECT) {
    // A popup that is still open would otherwise be orphaned by the new one. No borrow is held.
    close();
    let (w, h, edge, px, todo, border) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.popup_wins = wins;
        // Scale the bar's window images to the row icon size once, not on every paint.
        let px = popup_icon_px(&s);
        let imgs = s
            .popup_wins
            .iter()
            .map(|h| {
                s.wins.iter().find(|w| w.hwnd == *h).and_then(|w| w.img.as_ref()).and_then(|i| logo::rescale(i, px))
            })
            .collect();
        s.popup_imgs = imgs;
        // Group items whose file icon failed (App Execution Alias stubs): ask the shell instead.
        let todo: Vec<(usize, Option<String>, String)> = if s.popup_wins.is_empty() {
            let items = s.pins.get(pin).map_or(&[][..], |p| &p.items[..]);
            let bad = items.iter().enumerate().filter(|(_, it)| it.icon.is_invalid());
            bad.map(|(i, it)| (i, it.aumid.clone(), it.target.clone().unwrap_or_default())).collect()
        } else {
            vec![]
        };
        let n = popup_len(&s, pin).max(1) as i32;
        let width = if s.popup_wins.is_empty() { 240 } else { 300 };
        // Under glass the border is drawn into the frame instead (see `material::spec`).
        let border = if material::alpha_on(&s, false) { WINDOW_STYLE(0) } else { WS_BORDER };
        (sc(&s, width), n * popup_row(&s) + sc(&s, 8), s.cfg.taskbar.position, px, todo, border)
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
    let (x, y) = match edge {
        Edge::Bottom => (button.left, button.top - h),
        Edge::Top => (button.left, button.bottom),
        Edge::Left => (button.right, button.top),
        Edge::Right => (button.left - w, button.top),
    };
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let (x, y) = (x.clamp(0, (sw - w).max(0)), y.clamp(0, (sh - h).max(0)));
    STATE.with(|s| s.borrow_mut().popup = Some((pin, None)));
    let Ok(hinst) = GetModuleHandleW(None) else {
        clear_popup_state(HWND::default());
        return;
    };
    // Before the popup exists: WS_VISIBLE can activate it during creation, and Escape then
    // needs the app the user was in, not the popup.
    PREV.set(focus::remember());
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
        PREV.set(focus::Saved::NONE);
        clear_popup_state(HWND::default());
        return;
    };
    STATE.with(|s| s.borrow_mut().popup_hwnd = p);
    material::apply(p, false);
    let _ = SetForegroundWindow(p);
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
        s.popup_wins.clear();
        Some(std::mem::take(&mut s.popup_imgs))
    });
    // Only the current popup owns the cached frame; a stale one must leave the new one's alone.
    if imgs.is_some() {
        surface::release(surface::Slot::Popup);
    }
    drop(imgs);
}

pub(crate) unsafe fn paint_popup(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let c = client_rect(hwnd);
    let spec = STATE.with(|s| material::spec(&s.borrow(), false));
    let frame = surface::begin(surface::Slot::Popup, hdc, c.right, c.bottom, spec);
    let hdc_win = hdc;
    let hdc = frame.mem;
    // Nothing to draw (the popup state is already gone): leave the window as it is.
    if STATE.with(|s| s.borrow().popup.is_none()) {
        surface::cancel(frame);
        let _ = EndPaint(hwnd, &ps);
        return;
    }
    for pass in 0..frame.passes() {
        frame.select(pass);
        STATE.with(|s| {
            let s = s.borrow();
            let Some((pin, hover)) = s.popup else { return };
            let p = s.pal;
            let (bg, fg, hov) = (frame.bg(pass, rgb(p.menu_bg)), rgb(p.menu_text), rgb(p.menu_hover));
            fill(hdc, &c, bg);
            let old = SelectObject(hdc, if frame.alpha() { s.font_aa } else { s.font }.into());
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, fg);
            let row = popup_row(&s);
            let px = popup_icon_px(&s);
            let pad = sc(&s, 4);
            let text_x = sc(&s, 10) + px + sc(&s, 10);
            if popup_len(&s, pin) == 0 {
                let mut r = c;
                text(
                    hdc,
                    "Empty group. Add items in tessera settings.",
                    &mut r,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
            }
            let row_rect = |i: usize| RECT {
                left: pad,
                top: pad + i as i32 * row,
                right: c.right - pad,
                bottom: pad + (i as i32 + 1) * row,
            };
            if s.popup_wins.is_empty() {
                let items = s.pins.get(pin).map_or(&[][..], |p| &p.items[..]);
                for (i, it) in items.iter().enumerate() {
                    let r = row_rect(i);
                    if hover == Some(i) {
                        fill(hdc, &r, hov);
                    }
                    match s.popup_imgs.get(i).and_then(|x| x.as_ref()) {
                        Some(img) if it.icon.is_invalid() => {
                            logo::draw(hdc, img, r.left + sc(&s, 10), r.top + (r.bottom - r.top - px) / 2)
                        }
                        _ => draw_icon(hdc, it.icon, &r, px, Some(sc(&s, 10))),
                    }
                    let mut tr =
                        RECT { left: r.left + text_x, top: r.top, right: r.right - sc(&s, 8), bottom: r.bottom };
                    text(hdc, &it.label, &mut tr, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                }
            } else {
                for (i, h) in s.popup_wins.iter().enumerate() {
                    let Some(w) = s.wins.iter().find(|w| w.hwnd == *h) else { continue };
                    let r = row_rect(i);
                    if hover == Some(i) {
                        fill(hdc, &r, hov);
                    }
                    // The bar's image may be a different size; use the copy scaled when the popup opened.
                    match s.popup_imgs.get(i).and_then(|x| x.as_ref()).or(w.img.as_ref()) {
                        Some(img) => logo::draw(hdc, img, r.left + sc(&s, 10), r.top + (r.bottom - r.top - px) / 2),
                        None => draw_icon(hdc, w.icon, &r, px, Some(sc(&s, 10))),
                    }
                    let mut tr =
                        RECT { left: r.left + text_x, top: r.top, right: r.right - sc(&s, 8), bottom: r.bottom };
                    text(hdc, &w.title, &mut tr, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                }
            }
            SelectObject(hdc, old);
        });
    }
    surface::end(frame, hdc_win);
    let _ = EndPaint(hwnd, &ps);
}

pub(crate) unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint_popup(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let p = point(lparam);
            let row = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let r = popup_row(&s);
                let pad = sc(&s, 4);
                let Some((pin, old)) = s.popup else { return false };
                let i = ((p.y - pad) / r) as usize;
                let new = (p.y >= pad && i < popup_len(&s, pin)).then_some(i);
                s.popup = Some((pin, new));
                old != new
            });
            if row {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            // A window row focuses that window; a group row launches its item.
            let (win, target) = STATE.with(|s| {
                let s = s.borrow();
                let Some((pin, Some(i))) = s.popup else { return (None, None) };
                if s.popup_wins.is_empty() {
                    (None, s.pins.get(pin).and_then(|p| p.items.get(i)).and_then(|it| it.target.clone()))
                } else {
                    (s.popup_wins.get(i).copied(), None)
                }
            });
            close_once(hwnd);
            if let Some(h) = win {
                toggle(h, HWND::default());
            }
            if let Some(t) = target {
                let t = wide(&t);
                ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
            // Claimed first: the WM_ACTIVATE the hand back sends then leaves the popup to this path.
            if claim_close(hwnd) {
                // No borrow is held.
                focus::hand_back(PREV.take(), focus::Close::Cancel);
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        // Losing focus (click elsewhere) dismisses the popup.
        WM_ACTIVATE if (wparam.0 & 0xFFFF) == 0 => {
            close_once(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            if CLOSING.get() == hwnd {
                CLOSING.set(HWND::default());
            }
            clear_popup_state(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_close_path_claims_a_popup() {
        let a = HWND(0x10 as *mut c_void);
        let b = HWND(0x20 as *mut c_void);
        assert!(claim_close(a));
        assert!(!claim_close(a), "a reentrant path must not destroy it again");
        assert!(claim_close(b), "a newer popup is its own close");
        CLOSING.set(HWND::default());
    }
}
