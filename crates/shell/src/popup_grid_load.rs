//! Fetching the shell icons of the open grid popup's visible tiles, one lookup per wake. A wake
//! is a posted message when nothing waits in the queue, and a one-shot timer when input or a
//! paint does: `WM_TIMER` is delivered only once everything else has been, so a slow lookup
//! never starves scrolling or repainting the tile just stored.

use super::*;
use popup_grid::{GridPopup, Source};
use popup_grid_icons::load;

/// Posted to the grid popup to load its next missing icon. Not `WM_APP + 6`: that is
/// `folder_list::WM_FOLDER_LIST`, which is posted to this window too.
pub(crate) const WM_GRID_ICONS: u32 = WM_APP + 7;
/// One-shot timer id on the grid popup (the animation uses `popover::motion::TIMER`).
pub(crate) const TIMER: usize = 0x7E56;

thread_local! {
    /// Shell calls pump messages; a nested request leaves the work to the call in progress.
    static LOADING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a `GetQueueStatus` result says input or a paint waits (the high word holds the types
/// of message in the queue; the low word only those added since the last call).
fn queue_busy(status: u32) -> bool {
    (status >> 16) & (QS_INPUT.0 | QS_PAINT.0) != 0
}

/// Whether a lookup made for `epoch` in popup `hwnd` may still be stored: the same window is
/// still the open popup, showing the same content, and has not started to close.
fn accepts(epoch: u64, now: u64, open: HWND, hwnd: HWND, closing: bool) -> bool {
    epoch == now && open == hwnd && !closing
}

/// Whether a wake is worth arming: only an open, unclosed grid popup with an icon still missing.
fn wake_wanted(open: bool, closing: bool, pending: bool) -> bool {
    open && !closing && pending
}

/// The next visible tile still waiting for a shell icon.
fn next_job(g: &GridPopup) -> Option<(usize, Source)> {
    g.layout.visible_slots().filter(|&i| g.icons.pending(i)).find_map(|i| {
        let source = &g.items.get(i)?.as_ref()?.source;
        let stock = matches!(source, Source::Group | Source::Entry { .. });
        (!stock).then(|| (i, source.clone()))
    })
}

/// Ask `hwnd` to load its missing icons after whatever waits in its queue.
///
/// # Safety
///
/// `hwnd` must be a window of this thread.
pub(crate) unsafe fn request(hwnd: HWND) {
    let closing = popup::is_closing(hwnd);
    let (open, pending) = STATE.with(|s| {
        let s = s.borrow();
        (s.popup_hwnd == hwnd, s.popup_grid.as_ref().is_some_and(|g| next_job(g).is_some()))
    });
    if !wake_wanted(open, closing, pending) {
        return;
    }
    if queue_busy(GetQueueStatus(QS_INPUT | QS_PAINT)) {
        // Setting the same timer again only restarts it.
        SetTimer(Some(hwnd), TIMER, USER_TIMER_MINIMUM, None);
    } else {
        let _ = PostMessageW(Some(hwnd), WM_GRID_ICONS, WPARAM(0), LPARAM(0));
    }
}

/// Drop a pending wake timer of `hwnd`: its popup is closing.
///
/// # Safety
///
/// `hwnd` must be a window of this thread (or already gone: the call then does nothing).
pub(crate) unsafe fn stop(hwnd: HWND) {
    let _ = KillTimer(Some(hwnd), TIMER);
}

/// Load one missing visible icon of the open grid popup `hwnd`, and ask for the next. Waits out
/// the open slide, whose end asks again.
///
/// # Safety
///
/// `hwnd` must be a live popup of this thread, with COM and GDI+ initialized and no STATE borrow
/// held.
pub(crate) unsafe fn load_next(hwnd: HWND) {
    if popover::motion::running(hwnd) || popup::is_closing(hwnd) || LOADING.replace(true) {
        return;
    }
    let job = STATE.with(|s| {
        let s = s.borrow();
        let (grid, look) = (s.popup_grid.as_ref()?, s.popup_look.as_ref()?);
        let (i, source) = next_job(grid).filter(|_| s.popup_hwnd == hwnd)?;
        Some((i, source, grid.epoch, look.st.m.tile_icon))
    });
    let Some((i, source, epoch, px)) = job else {
        LOADING.set(false);
        return;
    };
    let img = load(&source, px);
    LOADING.set(false);
    // The shell may have dispatched a close, a page change or a replacement: its image is dropped.
    let (cell, open) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let (m, open) = (s.popup_look.as_ref().map(|l| l.st.m), s.popup_hwnd);
        let closing = popup::is_closing(hwnd);
        let cell = s.popup_grid.as_mut().zip(m).filter(|(g, _)| accepts(epoch, g.epoch, open, hwnd, closing));
        let cell = cell.and_then(|(grid, m)| {
            grid.icons.store(i, img);
            grid.icons.evict(grid.layout.visible_slots(), grid.layout.cols);
            grid.layout.tile(&m, i).map(|t| t.cell)
        });
        (cell, s.popup_grid.is_some().then_some(open))
    });
    if let Some(r) = cell {
        let _ = InvalidateRect(Some(hwnd), Some(&r), false);
    }
    // Ask whichever grid popup is open now: one opened during the load was turned away.
    if let Some(h) = open {
        request(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_waiting_input_or_paints_make_the_queue_busy() {
        let (input, paint) = (QS_INPUT.0, QS_PAINT.0);
        assert!(!queue_busy(0));
        assert!(queue_busy(paint << 16));
        assert!(queue_busy(input << 16));
        assert!(queue_busy(QS_MOUSEMOVE.0 << 16));
        // Posted messages and timers do not hold a lookup back, and the low word is history.
        assert!(!queue_busy((QS_POSTMESSAGE.0 | QS_TIMER.0) << 16));
        assert!(!queue_busy(input | paint));
    }

    #[test]
    fn a_wake_is_armed_only_for_an_open_unclosed_popup_with_work_left() {
        assert!(wake_wanted(true, false, true));
        assert!(!wake_wanted(true, true, true), "closing: the fade needs no icons");
        assert!(!wake_wanted(true, false, false), "the final lookup left nothing to load");
        assert!(!wake_wanted(false, false, true), "another popup is open, or none");
    }

    #[test]
    fn a_result_is_kept_only_for_the_open_unclosed_popup_and_page() {
        let (a, b) = (HWND(0x10 as *mut c_void), HWND(0x20 as *mut c_void));
        assert!(accepts(3, 3, a, a, false));
        assert!(!accepts(3, 4, a, a, false), "the page or popup changed under the lookup");
        assert!(!accepts(3, 3, b, a, false), "another popup is open");
        assert!(!accepts(3, 3, a, a, true), "the popup started to close");
    }
}
