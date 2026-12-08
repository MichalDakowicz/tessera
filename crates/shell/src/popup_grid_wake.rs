//! The grid popup's own wakes: the next icon lookup (a posted message or its one-shot timer) and
//! a folder listing's posted result, and what the end of the open slide lets through.

use super::*;

/// The token a `WM_FOLDER_LIST` notice carries: the low 32 bits in WPARAM, the high in LPARAM.
fn token(wparam: WPARAM, lparam: LPARAM) -> u64 {
    u64::from(wparam.0 as u32) | (u64::from(lparam.0 as u32) << 32)
}

/// Handle `msg` if it is one of the grid popup's wakes; None leaves it to the popup procedure.
///
/// # Safety
///
/// `hwnd` must be the popup window being dispatched on the UI thread, with COM and GDI+
/// initialized and no STATE borrow held.
pub(crate) unsafe fn handle(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    match msg {
        // The next icon lookup, once input and paints have been handled.
        WM_TIMER if wparam.0 == popup_grid_load::TIMER => {
            let _ = KillTimer(Some(hwnd), popup_grid_load::TIMER);
            popup_grid_load::load_next(hwnd);
        }
        popup_grid_load::WM_GRID_ICONS => popup_grid_load::load_next(hwnd),
        folder_list::WM_FOLDER_LIST => popup_folder_page::listed(hwnd, Some(token(wparam, lparam))),
        _ => return None,
    }
    Some(LRESULT(0))
}

/// The open slide of popup `hwnd` ended: load the icons and show a folder listing that came
/// during it.
///
/// # Safety
///
/// As `handle`.
pub(crate) unsafe fn opened(hwnd: HWND) {
    popup_grid_load::load_next(hwnd);
    popup_folder_page::listed(hwnd, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notice_carries_the_whole_token_as_the_worker_splits_it() {
        for t in [0, 1, u64::from(u32::MAX), 1 << 32, u64::MAX, 0x1234_5678_9abc_def0] {
            assert_eq!(token(WPARAM(t as u32 as usize), LPARAM((t >> 32) as isize)), t);
        }
    }
}
