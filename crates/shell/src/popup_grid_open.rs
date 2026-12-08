//! Opening the grid popup: style, tiles and geometry, fallback icons, then the shared popup
//! window. The shell icons follow once it is on screen.

use super::*;
use popup_grid::GridPopup;
use popup_open::{is_popup_open, open_mode, OpenMode, Opening};
use popup_window::{Body, Placing};

/// Open the popup for the configured grid `index`, anchored to the screen rect of bar button `at`
/// (the grid's own, or More when it lists the grid), in place of any popup that is open (the new
/// one is shown before the old closes). A click on the button of the grid whose popup is open
/// closes it instead.
///
/// # Safety
///
/// `bar` must be the live bar window on the COM/GDI+-initialized UI thread, with no STATE borrow
/// held.
pub(crate) unsafe fn show_grid(bar: HWND, index: usize, at: Kind, button: RECT) {
    let Some(_opening) = Opening::begin() else { return };
    let previous = STATE.with(|s| s.borrow().popup_hwnd);
    let was_replacing = is_popup_open(previous);
    crate::pointer::hide_tip();
    let open = was_replacing
        .then(|| STATE.with(|s| s.borrow().popup_grid.as_ref().map(|g| (g.index, s.borrow().popup_anchor))))
        .flatten();
    if click(open, index, button) == Click::Close {
        // Escape's path: the app that had the focus gets it back.
        popup::cancel(previous);
        return;
    }
    let (edge, work) = popup_window::anchor_area(bar);
    let Some((look, mut grid, generation)) = STATE.with(|s| {
        let s = s.borrow();
        let grid = s.cfg.grids.get(index)?;
        let look = Look::new(&s);
        let grid = GridPopup::new(index, grid, &look.st.m, available(work, look.st.m.gap));
        Some((look, Box::new(grid), s.pins_generation))
    }) else {
        return;
    };
    // Its group pages are placed against the same edge and work area.
    grid.area = Some((edge, work));
    // The stock icon queries can pump messages: no borrow, and recheck the old popup after.
    grid.icons.load_fallbacks(look.st.m.tile_icon);
    if open_mode(was_replacing, is_popup_open(previous)) == OpenMode::Abort {
        return;
    }
    // The bar may have moved or laid its buttons out again meanwhile, or a reload changed the
    // grids. `popup_window::show` catches both, by the button and the generation, as for the row
    // popups: a swap that went stale cancels the old popup, which hands focus back.
    let (width, height) = grid.layout.size;
    let at = Placing { bar, previous, was_replacing, kind: at, button, edge, work, width, height, generation };
    let Some(p) = popup_window::show(at, look, Body { grid: Some(grid), ..Default::default() }) else { return };
    // Without a slide, get the fallback icons on screen before the shell loads start.
    let _ = UpdateWindow(p);
    popup_grid_load::request(p);
}

/// What a click on a grid button does about the popup that is open.
#[derive(Debug, PartialEq, Eq)]
enum Click {
    Open,
    Close,
}

/// `open` is the grid and anchor of the live popup, if it is a grid popup. The same button again
/// closes it; any other button, or another kind of popup, is replaced by the grid's own.
fn click(open: Option<(usize, RECT)>, index: usize, button: RECT) -> Click {
    if open == Some((index, button)) {
        Click::Close
    } else {
        Click::Open
    }
}

/// The largest client size: the work area less the placement gap on every side, by the same
/// clamp placement uses, so a nonempty work area always leaves at least a pixel to clip a tile to.
pub(crate) fn available(work: RECT, gap: i32) -> (i32, i32) {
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
    fn the_same_button_closes_and_any_other_replaces() {
        let at = rect(100, 600, 140, 640);
        assert_eq!(click(Some((2, at)), 2, at), Click::Close);
        assert_eq!(click(Some((2, at)), 3, rect(150, 600, 190, 640)), Click::Open, "another grid");
        assert_eq!(click(Some((2, at)), 2, rect(150, 600, 190, 640)), Click::Open, "the button moved");
        assert_eq!(click(None, 2, at), Click::Open, "a row popup or none is open");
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
