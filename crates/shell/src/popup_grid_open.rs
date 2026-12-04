//! Opening the grid popup: style, tiles and geometry, fallback icons, then the shared popup
//! window. The shell icons follow once it is on screen.

use super::*;
use popup_grid::GridPopup;
use popup_open::{is_popup_open, open_mode, OpenMode, Opening};
use popup_window::{Body, Placing};

/// Open the popup for the configured grid `index`, anchored to the button's screen rect.
///
/// # Safety
///
/// `bar` must be the live bar window on the COM/GDI+-initialized UI thread, with no STATE borrow
/// held.
#[allow(dead_code)] // Bar cells call this once they activate (grid unit 8).
pub(crate) unsafe fn show_grid(bar: HWND, index: usize, button: RECT) {
    let Some(_opening) = Opening::begin() else { return };
    let previous = STATE.with(|s| s.borrow().popup_hwnd);
    let was_replacing = is_popup_open(previous);
    crate::pointer::hide_tip();
    let (edge, work) = popup_window::anchor_area(bar);
    let Some((look, mut grid, generation)) = STATE.with(|s| {
        let s = s.borrow();
        let grid = s.cfg.grids.get(index)?;
        let look = Look::new(&s);
        let grid = GridPopup::new(grid, &look.st.m, available(work, look.st.m.gap));
        Some((look, Box::new(grid), s.pins_generation))
    }) else {
        return;
    };
    // The stock icon queries can pump messages: no borrow, and recheck the old popup after.
    grid.icons.load_fallbacks(look.st.m.tile_icon);
    if open_mode(was_replacing, is_popup_open(previous)) == OpenMode::Abort {
        return;
    }
    let (width, height) = grid.layout.size;
    let at = Placing { bar, previous, was_replacing, button, edge, work, width, height, generation };
    let Some(p) = popup_window::show(at, look, Body { grid: Some(grid), ..Default::default() }) else { return };
    // Without a slide, get the fallback icons on screen before the shell loads start.
    let _ = UpdateWindow(p);
    popup_grid_icons::request(p);
}

/// The largest client size: the work area less the placement gap on every side.
fn available(work: RECT, gap: i32) -> (i32, i32) {
    ((work.right - work.left - 2 * gap).max(0), (work.bottom - work.top - 2 * gap).max(0))
}
