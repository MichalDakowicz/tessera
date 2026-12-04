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
    // (Grid unit 8: recheck the invoking button's rect here too, as the bar may have moved.)
    grid.icons.load_fallbacks(look.st.m.tile_icon);
    if open_mode(was_replacing, is_popup_open(previous)) == OpenMode::Abort {
        return;
    }
    let (width, height) = grid.layout.size;
    let at = Placing { bar, previous, was_replacing, button, edge, work, width, height, generation };
    let Some(p) = popup_window::show(at, look, Body { grid: Some(grid), ..Default::default() }) else { return };
    // Without a slide, get the fallback icons on screen before the shell loads start.
    let _ = UpdateWindow(p);
    popup_grid_load::request(p);
}

/// The largest client size: the work area less the placement gap on every side, by the same
/// clamp placement uses, so a nonempty work area always leaves at least a pixel to clip a tile to.
fn available(work: RECT, gap: i32) -> (i32, i32) {
    let span = |lo, hi| {
        let (lo, hi) = popover::placement::inset(lo, hi, gap);
        (hi - lo).max(0)
    };
    (span(work.left, work.right), span(work.top, work.bottom))
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn the_gap_never_takes_the_last_pixel_of_a_nonempty_work_area() {
        assert_eq!(available(rect(0, 0, 1000, 600), 12), (976, 576));
        // Within 2 * gap + 1 the gap shrinks so a pixel stays.
        assert_eq!(available(rect(0, 0, 25, 24), 12), (1, 2));
        assert_eq!(available(rect(4, 6, 5, 8), 12), (1, 2));
        // An empty work area leaves nothing.
        assert_eq!(available(rect(4, 6, 4, 8), 12), (0, 2));
    }
}
