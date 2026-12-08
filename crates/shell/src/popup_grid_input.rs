//! Input to the open grid popup: the pointer's hover and press, the tile tooltip, the keys and
//! what a tile does. State changes are methods on `GridPopup` (no window needed); the handlers
//! below take no STATE borrow across a call that can pump messages: closing the popup, the
//! tooltip and launching all happen after it ends.

use super::*;
use popup_grid::BACK;
use popup_grid_state::{key_move, launch_path};

/// The tile under client point `p` that can be activated, or `BACK` on the Back row. A folder
/// page opened from the bar names its folder in that row, which does nothing.
fn hit_in(s: &State, p: POINT) -> Option<usize> {
    let (g, l) = (s.popup_grid.as_ref()?, s.popup_look.as_ref()?);
    if g.layout.hit_back(&l.st.m, p) {
        if !g.model.has_back() {
            return None;
        }
        return Some(BACK);
    }
    g.layout.hit(&l.st.m, p, |i| g.items.get(i).and_then(Option::as_ref).is_some_and(|t| t.enabled))
}

/// The cell of tile `i` (the Back row for `BACK`) in client pixels, if it is on screen.
fn cell(s: &State, i: Option<usize>) -> Option<RECT> {
    let (g, l) = (s.popup_grid.as_ref()?, s.popup_look.as_ref()?);
    match i? {
        BACK => g.layout.back(&l.st.m).map(|(row, _)| row),
        i => g.layout.tile(&l.st.m, i).map(|t| t.cell),
    }
}

/// Activate tile `i` (or Back) of the open grid popup: see `GridPopup::act`.
fn act(s: &mut State, i: usize) -> (Option<Slot>, bool) {
    let m = s.popup_look.as_ref().map(|l| l.st.m);
    s.popup_grid.as_mut().zip(m).map_or((None, false), |(g, m)| g.act(&m, i))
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
        WM_MOUSEHOVER => popup_grid_tip::hovered(hwnd),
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
    let (done, cells) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let (hit, old) = (hit_in(&s, p), s.popup_grid.as_ref().and_then(|g| g.down));
        let cells = [cell(&s, old), cell(&s, hit)];
        let chosen = s.popup_grid.as_mut().and_then(|g| g.release(hit));
        let done = chosen.map(|i| act(&mut s, i));
        (done.unwrap_or_default(), cells)
    });
    // Releasing the capture sends WM_CAPTURECHANGED: no borrow.
    popup::release_capture(hwnd);
    finish(hwnd, done, cells, false);
}

/// Repaint after input, then fit the window to a new page or start what was launched. Call
/// with no STATE borrow held.
unsafe fn finish(hwnd: HWND, (slot, page): (Option<Slot>, bool), cells: [Option<RECT>; 2], all: bool) {
    if page {
        popup_grid_page::changed(hwnd);
        return;
    }
    repaint(hwnd, cells, all);
    if all {
        popup_grid_load::request(hwnd);
    }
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
        let (old, new) = nav.as_ref().map_or((None, None), |n| (n.old, n.new));
        let cells = [cell(&s, old), cell(&s, new)];
        let g = s.popup_grid.as_ref()?;
        // Only Back or a tile on screen: the wheel moves focus along, this is the backstop.
        let shown = g.at().filter(|&i| i == BACK || g.layout.visible_slots().contains(&i));
        let done = match shown.filter(|_| activate) {
            Some(i) => act(&mut s, i),
            None => (None, false),
        };
        Some((nav.is_some_and(|n| n.scrolled), cells, done))
    });
    let (scrolled, cells, done) = out?;
    finish(hwnd, done, cells, scrolled);
    Some(LRESULT(0))
}
