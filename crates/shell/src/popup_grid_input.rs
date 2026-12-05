//! Input to the open grid popup: the pointer's hover and press, the tile tooltip, the keys and
//! what a tile does. State changes are methods on `GridPopup` (no window needed); the handlers
//! below take no STATE borrow across a call that can pump messages: closing the popup, the
//! tooltip and launching all happen after it ends.

use super::*;
use popup_grid_state::{key_move, launch_path};

/// The tile under client point `p` that can be activated.
fn hit_in(s: &State, p: POINT) -> Option<usize> {
    let (g, l) = (s.popup_grid.as_ref()?, s.popup_look.as_ref()?);
    g.layout.hit(&l.st.m, p, |i| g.items.get(i).and_then(Option::as_ref).is_some_and(|t| t.enabled))
}

/// The cell of tile `i` in client pixels, if it is on screen.
fn cell(s: &State, i: Option<usize>) -> Option<RECT> {
    let (g, l) = (s.popup_grid.as_ref()?, s.popup_look.as_ref()?);
    g.layout.tile(&l.st.m, i?).map(|t| t.cell)
}

/// Repaint the cells of `a` and `b`, or everything.
unsafe fn repaint(hwnd: HWND, cells: [Option<RECT>; 2], all: bool) {
    if all {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
    for r in cells.iter().flatten() {
        let _ = InvalidateRect(Some(hwnd), Some(r), false);
    }
}

/// Handle `msg` for the open grid popup `hwnd`; None leaves it to the popup procedure.
///
/// # Safety
///
/// `hwnd` must be the popup window being dispatched on the UI thread, with no STATE borrow held.
pub(crate) unsafe fn handle(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if !matches!(msg, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_KEYDOWN | WM_MOUSEHOVER | WM_MOUSELEAVE)
        && msg != WM_CAPTURECHANGED
    {
        return None;
    }
    if !STATE.with(|s| s.borrow().popup_hwnd == hwnd && s.borrow().popup_grid.is_some()) {
        return None;
    }
    // A fading popup takes no hover: its tile tip must not appear or linger.
    if matches!(msg, WM_MOUSEHOVER | WM_MOUSELEAVE) && popover::motion::closing(hwnd) {
        return Some(LRESULT(0));
    }
    match msg {
        WM_MOUSEMOVE => moved(hwnd, point(lparam), wparam.0 & 1 != 0),
        WM_LBUTTONDOWN => pressed(hwnd, point(lparam)),
        WM_LBUTTONUP => released(hwnd, point(lparam)),
        WM_MOUSEHOVER => hovered(hwnd),
        WM_MOUSELEAVE => left(hwnd),
        WM_CAPTURECHANGED => {
            let cells = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let was = s.popup_grid.as_mut().and_then(|g| g.down.take());
                [cell(&s, was), None]
            });
            repaint(hwnd, cells, false);
        }
        _ => return key(hwnd, wparam),
    }
    Some(LRESULT(0))
}

unsafe fn moved(hwnd: HWND, p: POINT, held: bool) {
    let change = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let hit = hit_in(&s, p);
        let old = s.popup_grid.as_ref().and_then(|g| g.hover);
        let changed = s.popup_grid.as_mut()?.point(hit, held);
        changed.then(|| (hit, [cell(&s, old), cell(&s, hit)]))
    });
    let Some((hit, cells)) = change else { return };
    repaint(hwnd, cells, false);
    tooltip::hide();
    if hit.is_some() {
        // The hover shows the full label of a clipped tile; the leave hides it.
        let mut tme = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_HOVER | TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: windows::Win32::UI::Controls::HOVER_DEFAULT,
        };
        let _ = TrackMouseEvent(&mut tme);
    }
}

unsafe fn pressed(hwnd: HWND, p: POINT) {
    let cells = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let (hit, old) = (hit_in(&s, p), s.popup_grid.as_ref().and_then(|g| g.hover));
        if let Some(g) = s.popup_grid.as_mut() {
            g.press(hit);
        }
        [cell(&s, old), cell(&s, hit)]
    });
    tooltip::hide();
    if cells[1].is_some() {
        SetCapture(hwnd);
    }
    repaint(hwnd, cells, false);
}

unsafe fn released(hwnd: HWND, p: POINT) {
    let (slot, cells) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let (hit, old) = (hit_in(&s, p), s.popup_grid.as_ref().and_then(|g| g.down));
        let chosen = s.popup_grid.as_mut().and_then(|g| g.release(hit));
        let slot = chosen.and_then(|i| s.popup_grid.as_mut()?.activate(i));
        (slot, [cell(&s, old), cell(&s, hit)])
    });
    // Releasing the capture sends WM_CAPTURECHANGED: no borrow.
    popup::release_capture(hwnd);
    repaint(hwnd, cells, false);
    if let Some(slot) = slot {
        launch(hwnd, &slot);
    }
}

/// Close the popup, then start `slot`: the launched app takes the foreground, so nothing is
/// handed back. Call with no STATE borrow held.
unsafe fn launch(hwnd: HWND, slot: &Slot) {
    let Some(path) = launch_path(slot) else { return };
    // Closing hides the tile's tip before the fade starts.
    popup::close_once(hwnd);
    shell_open(None, path);
}

/// WM_MOUSEHOVER: the full label of the tile under the pointer, if its caption is clipped.
unsafe fn hovered(hwnd: HWND) {
    let tip = STATE.with(|s| {
        let s = s.borrow();
        let (g, l) = (s.popup_grid.as_ref()?, s.popup_look.as_ref()?);
        let i = g.hover.filter(|_| g.down.is_none())?;
        let (item, tile) = (g.items.get(i)?.as_ref()?, g.layout.tile(&l.st.m, i)?);
        let dc = GetDC(Some(hwnd));
        let old = SelectObject(dc, l.caption(s.font).into());
        let mut need = tile.label;
        let flags = DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_CALCRECT;
        text(dc, &item.label, &mut need, flags);
        SelectObject(dc, old);
        ReleaseDC(Some(hwnd), dc);
        let clipped = need.bottom - need.top > tile.label.bottom - tile.label.top;
        clipped.then(|| (tile.cell, item.label.clone()))
    });
    let Some((r, label)) = tip else { return };
    let mut pts = [POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom }];
    MapWindowPoints(Some(hwnd), None, &mut pts);
    let btn = RECT { left: pts[0].x, top: pts[0].y, right: pts[1].x, bottom: pts[1].y };
    // No borrow is held: showing the tip sends it window messages.
    tooltip::show_text(hwnd, btn, &label);
}

/// WM_MOUSELEAVE: nothing is under the pointer.
unsafe fn left(hwnd: HWND) {
    tooltip::hide();
    let cells = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let old = s.popup_grid.as_mut().and_then(|g| g.hover.take());
        [cell(&s, old), None]
    });
    repaint(hwnd, cells, false);
}

/// WM_KEYDOWN: movement, and Enter or Space on the focused tile. Escape is the procedure's.
unsafe fn key(hwnd: HWND, wparam: WPARAM) -> Option<LRESULT> {
    let vk = wparam.0 as u16;
    let activate = matches!(VIRTUAL_KEY(vk), VK_RETURN | VK_SPACE);
    let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
    let mv = key_move(vk, shift);
    if mv.is_none() && !activate {
        return None;
    }
    tooltip::hide();
    let out = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let nav = mv.and_then(|m| s.popup_grid.as_mut().map(|g| g.navigate(m)));
        let slot = if activate {
            let g = s.popup_grid.as_mut()?;
            // Only a tile on screen: the wheel moves focus along, this is the backstop.
            let shown = g.focused().filter(|i| g.layout.visible_slots().contains(i));
            shown.and_then(|i| g.activate(i))
        } else {
            None
        };
        let (old, new) = nav.as_ref().map_or((None, None), |n| (n.old, n.new));
        Some((nav.is_some_and(|n| n.scrolled), [cell(&s, old), cell(&s, new)], slot))
    });
    let (scrolled, cells, slot) = out?;
    repaint(hwnd, cells, scrolled);
    if scrolled {
        popup_grid_load::request(hwnd);
    }
    if let Some(slot) = slot {
        launch(hwnd, &slot);
    }
    Some(LRESULT(0))
}
