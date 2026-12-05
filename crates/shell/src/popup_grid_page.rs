//! Group pages inside the open grid popup: a group tile shows its items as the popup's tiles, in
//! the same window anchored to the same button, under a Back row that brings the page before
//! back with its focused tile and first slot shown. `show_page` swaps the content (no window
//! needed); `changed` fits the window to it.

use super::*;
use popover::placement::{place, Kind as Place};
use popup_grid::{columns, next_epoch, page_items, GridPopup, LABEL_MAX};
use popup_grid_layout::Layout;
use popup_grid_state::Act;

impl GridPopup {
    /// Lay out the page the model now shows: its tiles, the Back row when there is a page to go
    /// back to, and no icons yet. A new epoch drops every icon lookup made for the page before.
    /// `back` restores the page's own focus and first slot shown; a new page focuses its first
    /// tile that acts.
    pub(crate) fn show_page(&mut self, m: &popover::Px, back: bool) {
        self.items = page_items(&self.model);
        let header = if self.model.has_back() { m.list_row } else { 0 };
        self.layout = Layout::paged(m, columns(&self.model), self.items.len(), self.available, header);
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

/// The Back row's text: a back arrow and the name of the page shown.
fn title(model: &popup_grid_model::Model) -> String {
    match model.page().filter(|_| model.has_back()) {
        Some(page) => {
            std::iter::once('\u{2190}').chain("  ".chars()).chain(page.label.chars().take(LABEL_MAX)).collect()
        }
        None => String::new(),
    }
}

/// The open grid popup `hwnd` shows another page: end its open slide, place it again at the
/// page's size, centred on its button as at open against the work area of the bar's monitor as
/// it is now, and repaint it, then load the page's icons.
///
/// # Safety
///
/// `hwnd` must be a live popup of this thread, with no STATE borrow held.
pub(crate) unsafe fn changed(hwnd: HWND) {
    tooltip::hide();
    // A running slide would move the window back to where it was placed for the page before.
    popover::motion::settle(hwnd);
    // The popup's owner is the bar. The work area may have changed since the popup opened (a
    // display, DPI or another app bar): one monitor query, and the area kept at open without it.
    let area = match GetWindow(hwnd, GW_OWNER) {
        Ok(bar) if !bar.0.is_null() => Some(popup_window::anchor_area(bar)),
        _ => None,
    };
    let at = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let s = &mut *s;
        let (g, l) = (s.popup_grid.as_mut()?, s.popup_look.as_ref()?);
        if s.popup_hwnd != hwnd {
            return None;
        }
        g.area = area.or(g.area);
        let (edge, work) = g.area?;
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
}

#[cfg(test)]
#[path = "popup_grid_page_tests.rs"]
mod tests;
