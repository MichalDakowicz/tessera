//! Pointer, focus and activation state of the open grid popup, as methods on `GridPopup`: they
//! need no window, so they are tested alone. `popup_grid_input.rs` feeds them from the window
//! procedure.

use super::*;
use popup_grid::GridPopup;
use popup_grid_model::{Activation, Focus};
use popup_grid_nav::{from_view, in_view, target, Move};

/// Where keyboard focus went.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Nav {
    pub old: Option<usize>,
    pub new: Option<usize>,
    /// The view scrolled to bring the new tile in; repaint it all.
    pub scrolled: bool,
}

impl GridPopup {
    /// The pointer is over `hit`; `held` is the left button. True when a tile's face changed.
    pub(crate) fn point(&mut self, hit: Option<usize>, held: bool) -> bool {
        // The press ended outside the popup: no tile stays pressed.
        let released = !held && self.down.take().is_some();
        let moved = self.hover != hit;
        self.hover = hit;
        moved || released
    }

    /// The left button went down over `hit`.
    pub(crate) fn press(&mut self, hit: Option<usize>) {
        (self.hover, self.down) = (hit, hit);
    }

    /// The left button came up over `hit`: the tile that press and release both hit.
    pub(crate) fn release(&mut self, hit: Option<usize>) -> Option<usize> {
        let pressed = self.down.take();
        self.hover = hit;
        popup_rows::release_row(pressed, hit)
    }

    /// The focused tile, when a tile has it.
    pub(crate) fn focused(&self) -> Option<usize> {
        match self.model.page()?.focus {
            Some(Focus::Tile(i)) => Some(i),
            _ => None,
        }
    }

    /// Move keyboard focus by `mv`, show the ring and scroll the tile into view. Rows a page key
    /// moves are those on screen.
    pub(crate) fn navigate(&mut self, mv: Move) -> Nav {
        let old = self.focused();
        self.ring = true;
        let rows = self.layout.visible_slots().len().div_ceil(self.layout.cols);
        let Some(page) = self.model.page() else { return Nav { old, new: old, scrolled: false } };
        let (cols, len, ok) = (self.layout.cols, self.items.len(), |i| page.actionable(i));
        let to = match (old, self.anchor) {
            // A scroll left nothing focused: go on from what is on screen.
            (None, Some(anchor)) => from_view(cols, len, self.layout.visible_slots(), anchor, mv, ok),
            _ => target(cols, len, old, mv, rows, ok),
        };
        let Some(to) = to else { return Nav { old, new: old, scrolled: false } };
        if let Some(page) = self.model.page_mut() {
            page.focus = Some(Focus::Tile(to));
        }
        let top = self.layout.top();
        self.layout.reveal(to);
        let scrolled = self.layout.top() != top;
        if scrolled {
            // The tiles moved under the pointer; its next move finds the new one.
            (self.hover, self.down) = (None, None);
            self.icons.evict(self.layout.visible_slots(), self.layout.cols);
        }
        Nav { old, new: Some(to), scrolled }
    }

    /// Whether Enter on tile `i` launches something: an app or folder with a path, not a hole
    /// and not a group, whose page comes with grid unit 12. The arrows still stop on a group, to
    /// show its name.
    fn launchable(&self, i: usize) -> bool {
        self.model.page().is_some_and(|p| p.actionable(i) && p.slots.get(i).and_then(launch_path).is_some())
    }

    /// Focus on open: the first tile that launches (the page's own pick when none does),
    /// scrolled into view so Enter never acts on a tile off screen.
    pub(crate) fn settle_focus(&mut self) {
        let first = (0..self.items.len()).find(|&i| self.launchable(i));
        if let (Some(i), Some(page)) = (first, self.model.page_mut()) {
            page.focus = Some(Focus::Tile(i));
        }
        self.reveal_focus();
    }

    /// After a scroll, move focus off a tile that left the view to the nearest one on screen in
    /// its column (else the first on screen, else none), so Enter and Space act only on a tile
    /// the user can see. A view with no tile keeps the anchor, so the next one gets focus back.
    pub(crate) fn keep_focus_in_view(&mut self) {
        self.anchor = self.focused().or(self.anchor);
        let (Some(from), Some(page)) = (self.anchor, self.model.page()) else { return };
        let to = in_view(self.layout.cols, self.layout.visible_slots(), from, |i| page.actionable(i));
        if let Some(page) = self.model.page_mut() {
            page.focus = to.map(Focus::Tile);
        }
    }

    /// Scroll the focused tile, if any, into view.
    pub(crate) fn reveal_focus(&mut self) {
        if let Some(i) = self.focused() {
            self.layout.reveal(i);
        }
    }

    /// The slot tile `i` launches, or None for a tile that only opens a page (groups, which
    /// the group pages of grid unit 12 will handle) or no tile.
    pub(crate) fn activate(&mut self, i: usize) -> Option<Slot> {
        if !self.launchable(i) {
            return None;
        }
        match self.model.activate(Focus::Tile(i)) {
            Activation::Launch(slot) => Some(slot),
            _ => None,
        }
    }
}

/// What launching `slot` opens: an app, or a folder in Explorer. None for a blank path, which
/// opens nothing. Contents pages come with the folder routing of grid unit 13.
pub(crate) fn launch_path(slot: &Slot) -> Option<&str> {
    match slot {
        Slot::App { path, .. } | Slot::Folder { path, .. } => Some(path.as_str()).filter(|p| !p.trim().is_empty()),
        _ => None,
    }
}

/// The navigation key for `vk`, with `shift` held.
pub(crate) fn key_move(vk: u16, shift: bool) -> Option<Move> {
    Some(match VIRTUAL_KEY(vk) {
        VK_LEFT => Move::Left,
        VK_RIGHT => Move::Right,
        VK_UP => Move::Up,
        VK_DOWN => Move::Down,
        VK_HOME => Move::First,
        VK_END => Move::Last,
        VK_PRIOR => Move::PageUp,
        VK_NEXT => Move::PageDown,
        VK_TAB if shift => Move::Prev,
        VK_TAB => Move::Next,
        _ => return None,
    })
}

#[cfg(test)]
#[path = "popup_grid_state_tests.rs"]
mod tests;
