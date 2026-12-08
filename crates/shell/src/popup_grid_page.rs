//! Group pages inside the open grid popup: a group tile shows its items as the popup's tiles, in
//! the same window anchored to the same button, under a Back row that brings the page before
//! back with its focused tile and first slot shown. `show_page` swaps the content (no window
//! needed); `changed` fits the window to it.

use super::*;
use popover::placement::{place, Kind as Place};
use popup_grid::{columns, next_epoch, page_items, GridPopup, LABEL_MAX};
use popup_grid_layout::Layout;
use popup_grid_model::{Model, PageKind};
use popup_grid_state::Act;

impl GridPopup {
    /// Lay out the page the model now shows: its tiles, the Back row when there is a page to go
    /// back to, and no icons yet. A new epoch drops every icon lookup made for the page before.
    /// `back` restores the page's own focus and first slot shown; a new page focuses its first
    /// tile that acts.
    pub(crate) fn show_page(&mut self, m: &popover::Px, back: bool) {
        // A folder listing still running was for the page left behind.
        self.scan = None;
        self.folder_key = false;
        self.items = page_items(&self.model);
        self.lay_out_page(m);
        self.icons.reset(self.items.len());
        self.epoch = next_epoch();
        (self.hover, self.down, self.anchor) = (None, None, None);
        self.title = title(&self.model);
        if back {
            self.layout.show_from(self.model.page().map_or(0, |p| p.scroll));
            self.reveal_focus();
        } else {
            self.settle_focus();
        }
    }

    /// Lay the page's tiles out in the largest client, under its action row when it has one.
    fn lay_out_page(&mut self, m: &popover::Px) {
        let bands = bands(&self.model, m);
        self.layout = Layout::paged(m, columns(&self.model), self.items.len(), self.available, bands);
    }

    /// Take the bar's edge and work area as they are now (`fresh`), or keep the ones from before
    /// when Windows could not tell, and lay the page just shown out again when its largest client
    /// changed with them. The area to place the page against, if one is known.
    pub(crate) fn rearea(&mut self, m: &popover::Px, fresh: Option<Area>) -> Option<Area> {
        self.area = fresh.or(self.area);
        let (edge, work) = self.area?;
        let available = popup_grid_open::available(work, m.gap);
        if available != self.available {
            self.available = available;
            self.lay_out_page(m);
            self.layout.show_from(self.model.page().map_or(0, |p| p.scroll));
            self.reveal_focus();
        }
        Some((edge, work))
    }

    /// Fit a page just shown to the client the window took for it. The columns may differ from
    /// the ones laid out in the largest client: a page Back brought shows the slot it kept first
    /// again (a new one keeps none), then its focused tile.
    pub(crate) fn fit_page(&mut self, m: &popover::Px, client: (i32, i32)) -> bool {
        let first = self.model.page().map_or(0, |p| p.scroll);
        self.fit_from(m, client, first)
    }

    /// Activate tile `i`, or Back for `BACK`. A launch is handed back, to start once no borrow
    /// is held; a page change is shown here, and true asks the caller to fit the window
    /// (`changed`).
    pub(crate) fn act(&mut self, m: &popover::Px, i: usize) -> (Option<Slot>, bool) {
        let back = match self.activate(i) {
            Some(Act::Launch(slot)) => return (Some(slot), false),
            None => return (None, false),
            Some(Act::Open) => false,
            Some(Act::Back) => true,
        };
        self.show_page(m, back);
        (None, true)
    }
}

/// The heights of the page's action rows. Above the tiles: Back on a page opened from another,
/// and a folder page's name on one opened from the bar. Below them: a folder page's Open in File
/// Explorer. Neither on a grid's own page.
pub(crate) fn bands(model: &Model, m: &popover::Px) -> (i32, i32) {
    let folder = is_folder(model);
    let row = |shown: bool| if shown { m.list_row } else { 0 };
    (row(model.has_back() || folder), row(folder))
}

/// Whether the page shown is a folder's.
fn is_folder(model: &Model) -> bool {
    model.page().is_some_and(|p| matches!(p.kind, PageKind::Folder { .. }))
}

/// The action row's text: a back arrow and the name of the page shown, or a folder page's name
/// alone when there is nothing to go back to.
pub(crate) fn title(model: &Model) -> String {
    let Some(page) = model.page() else { return String::new() };
    let label = page.label.chars().take(LABEL_MAX);
    if model.has_back() {
        std::iter::once('\u{2190}').chain("  ".chars()).chain(label).collect()
    } else if is_folder(model) {
        label.collect()
    } else {
        String::new()
    }
}

/// The bar's edge and work area, to place the popup against.
pub(crate) type Area = (tessera_core::Edge, RECT);

/// The edge and work area of the bar that owns popup `hwnd`, measured from the bar on screen as
/// at open (`popup_window::anchor_area`), or None when its monitor or rect cannot be read.
///
/// # Safety
///
/// `hwnd` must be a live popup of this thread, with no STATE borrow held.
unsafe fn current_area(hwnd: HWND) -> Option<Area> {
    let bar = GetWindow(hwnd, GW_OWNER).ok().filter(|b| !b.0.is_null())?;
    let (work, mon) = popup_open::monitor_area(bar)?;
    let mut r = RECT::default();
    GetWindowRect(bar, &mut r).ok()?;
    let edge = STATE.with(|s| s.borrow().cfg.taskbar.position);
    Some((edge, popover::placement::to_visible_bar(edge, work, mon, r)))
}

/// The open grid popup `hwnd` shows another page: end its open slide, place it again at the
/// page's size, centred on its button as at open against the work area of the bar's monitor as
/// it is now (the one kept from before when that cannot be read), and repaint it, then load the
/// page's icons.
///
/// # Safety
///
/// `hwnd` must be a live popup of this thread, with no STATE borrow held.
pub(crate) unsafe fn changed(hwnd: HWND) {
    tooltip::hide();
    // A running slide would move the window back to where it was placed for the page before.
    let settled = popover::motion::settle(hwnd);
    // The work area may have changed since the popup opened (a display, DPI or another app bar).
    let fresh = current_area(hwnd);
    let at = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let s = &mut *s;
        let (g, l) = (s.popup_grid.as_mut()?, s.popup_look.as_ref()?);
        if s.popup_hwnd != hwnd {
            return None;
        }
        let (edge, work) = g.rearea(&l.st.m, fresh)?;
        Some((edge, work, s.popup_anchor, l.st.m.gap, g.layout.size))
    });
    if let Some((edge, work, button, gap, (w, h))) = at {
        // The frame takes the outline from the client on the opaque path, as at open.
        let (ow, oh) = popup_open::outer_size(hwnd, w, h);
        let r = popup_open::keep_client(place(Place::Flyout, edge, work, button, ow, oh, gap), work, (ow - w, oh - h));
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        // Moving the window sends messages: no borrow is held.
        let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, flags);
        if popup::superseded(hwnd) {
            return;
        }
        popup_grid::fit_client(hwnd, true);
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
    popup_grid_load::request(hwnd);
    if settled {
        // The slide's end never comes now: a listing result it held back is shown here instead.
        popup_folder_page::listed(hwnd, None);
    }
    // A folder page just shown starts listing its folder.
    popup_folder_page::start(hwnd);
}

#[cfg(test)]
#[path = "popup_grid_page_tests.rs"]
mod tests;
