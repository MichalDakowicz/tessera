//! Opening the group, window-list and overflow popup: style, row icons, size and placement.

use super::*;
use popup_prepare::prepare;
use popup_window::{Body, Placing};

thread_local! {
    static OPENING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Held while a popup is being opened; message-pumping setup must not start another.
pub(super) struct Opening;

impl Opening {
    /// None while another open is in progress.
    pub(super) fn begin() -> Option<Opening> {
        (!OPENING.replace(true)).then(|| Opening)
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        OPENING.set(false);
    }
}

/// Open the popup for group pin `pin`, or for `wins` when that is non-empty,
/// anchored to the screen rect of bar button `at`.
pub(crate) unsafe fn show_popup(bar: HWND, pin: usize, wins: Vec<HWND>, at: Kind, button: RECT) {
    open(bar, pin, Default::default(), vec![], wins, (at, button), false);
}

/// Open the overflow popup: rows for the hidden grids next to Start, the hidden `pins`, the
/// hidden windows, then the hidden grids next to the tray. `button` is More's screen rect.
pub(crate) unsafe fn show_list(bar: HWND, grids: popup_more::Grids, pins: Vec<usize>, wins: Vec<HWND>, button: RECT) {
    open(bar, 0, grids, pins, wins, (Kind::Overflow, button), true);
}

/// How `open` proceeds once `prepare()` has finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OpenMode {
    /// Fresh open (or the previous popup was already closing): run the open slide and fade.
    Animate,
    /// Replacing an open popup that stayed open through `prepare()`: show without animating.
    ReplaceNow,
    /// Started as a replacement, but the previous popup was dismissed or started closing meanwhile.
    Abort,
}

/// Decide whether to animate, replace without animation, or abort from the previous popup's state
/// before (`was_replacing`) and after (`still_open`) message-pumping setup calls.
pub(super) fn open_mode(was_replacing: bool, still_open: bool) -> OpenMode {
    match (was_replacing, still_open) {
        (false, _) => OpenMode::Animate,
        (true, true) => OpenMode::ReplaceNow,
        (true, false) => OpenMode::Abort,
    }
}

/// What becomes of a prepared popup once its hidden window exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Publish {
    Go,
    /// Destroy the new window; no open popup is waiting to be replaced by it.
    Drop,
    /// Destroy the new window and cancel the popup it was to replace, which hands focus back.
    Cancel,
}

/// Decide from the invoking button's rect now (`anchor`, None once it is off the bar) against
/// the one the popup was prepared for, and whether the content read is still `current`.
pub(super) fn publish(mode: OpenMode, anchor: Option<RECT>, button: RECT, current: bool) -> Publish {
    match mode {
        OpenMode::Abort => Publish::Drop,
        _ if current && anchor == Some(button) => Publish::Go,
        OpenMode::ReplaceNow => Publish::Cancel,
        OpenMode::Animate => Publish::Drop,
    }
}

/// Whether `hwnd` is still the current, visible, non-closing popup.
pub(super) unsafe fn is_popup_open(hwnd: HWND) -> bool {
    !hwnd.0.is_null()
        && STATE.with(|s| s.borrow().popup_hwnd == hwnd)
        && IsWindowVisible(hwnd).as_bool()
        && !popup::is_closing(hwnd)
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

unsafe fn open(
    bar: HWND,
    pin: usize,
    grids: popup_more::Grids,
    pins: Vec<usize>,
    wins: Vec<HWND>,
    (kind, button): (Kind, RECT),
    overflow: bool,
) {
    let Some(_opening) = Opening::begin() else { return };
    let previous = STATE.with(|s| s.borrow().popup_hwnd);
    let was_replacing = is_popup_open(previous);
    // The tip sits above the topmost band; it would cover the popup.
    crate::pointer::hide_tip();
    if was_replacing && !overflow && pins.is_empty() && wins.is_empty() && reset_group(previous, pin, button) {
        let _ = InvalidateRect(Some(previous), None, false);
        return;
    }
    let (edge, work) = popup_window::anchor_area(bar);
    // A replacement's icon lookups can take time. Prepare them with the old popup still visible.
    let content = prepare(pin, &grids, &pins, &wins, work.bottom - work.top);
    // `prepare` can pump messages during shell icon calls. If the previous popup was dismissed
    // meanwhile, abort and drop the prepared resources rather than taking focus with a new popup.
    if open_mode(was_replacing, is_popup_open(previous)) == OpenMode::Abort {
        return;
    }
    let (width, height, generation) = (content.width, content.height, content.generation);
    let at = Placing { bar, previous, was_replacing, kind, button, edge, work, width, height, generation };
    let popup = Some((pin, None));
    let (view, images) = (content.view, content.images);
    popup_window::show(at, content.look, Body { popup, wins, pins, grids, overflow, view, images, grid: None });
}

/// Work area and full rect of the bar's monitor, or the primary screen when that is unknown.
pub(crate) unsafe fn work_area(bar: HWND) -> (RECT, RECT) {
    monitor_area(bar).unwrap_or_else(|| {
        let screen =
            RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) };
        (screen, screen)
    })
}

/// Work area and full rect of the bar's monitor, or None when Windows cannot tell.
pub(crate) unsafe fn monitor_area(bar: HWND) -> Option<(RECT, RECT)> {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mon = MonitorFromWindow(bar, MONITOR_DEFAULTTOPRIMARY);
    GetMonitorInfoW(mon, &mut mi).as_bool().then_some((mi.rcWork, mi.rcMonitor))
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

/// `placed` grown so its client area, `frame` (width, height) smaller than the outer size, keeps at
/// least one pixel per axis. Placement clamps the outer size to the work area, so on a tiny one the
/// frame could take the whole axis; the window then reaches past `work` rather than lose its
/// content, but stays inside it where it can. An empty `placed` (no work area) is left alone.
pub(crate) fn keep_client(placed: RECT, work: RECT, frame: (i32, i32)) -> RECT {
    let (w, h) = rect_size(&placed);
    if w <= 0 || h <= 0 {
        return placed;
    }
    let grow = |lo: i32, size: i32, frame: i32, wlo: i32, whi: i32| {
        let need = frame.max(0) + 1;
        if size >= need {
            return (lo, size);
        }
        // Back inside the work area if it has the room, else at its start.
        (lo.min(whi - need).max(wlo), need)
    };
    let (left, w) = grow(placed.left, w, frame.0, work.left, work.right);
    let (top, h) = grow(placed.top, h, frame.1, work.top, work.bottom);
    RECT { left, top, right: left + w, bottom: top + h }
}

/// Width and height of `r`.
fn rect_size(r: &RECT) -> (i32, i32) {
    (r.right - r.left, r.bottom - r.top)
}

#[cfg(test)]
#[path = "popup_open_tests.rs"]
mod tests;
