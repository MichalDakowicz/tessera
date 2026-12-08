//! Pointer, focus and activation state of the open grid popup, as methods on `GridPopup`: they
//! need no window, so they are tested alone. `popup_grid_input.rs` feeds them from the window
//! procedure.

use super::*;
use popup_grid::{GridPopup, BACK};
use popup_grid_model::{Activation, Focus};
use popup_grid_nav::{from_view, from_view_back, in_view, target, with_back, Move, Spot};

/// What activating a tile or Back did.
#[derive(Debug, PartialEq)]
pub(crate) enum Act {
    Launch(Slot),
    /// A group's page replaced the tiles (`show_page` lays it out).
    Open,
    /// The page before came back.
    Back,
}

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

    /// The focused tile, or `BACK` on the action row.
    pub(crate) fn at(&self) -> Option<usize> {
        match self.model.page()?.focus {
            Some(Focus::Back) => Some(BACK),
            _ => self.focused(),
        }
    }

    /// Move keyboard focus by `mv`, show the ring and scroll the tile into view. Rows a page key
    /// moves are those on screen.
    pub(crate) fn navigate(&mut self, mv: Move) -> Nav {
        let old = self.at();
        self.ring = true;
        let rows = self.layout.visible_slots().len().div_ceil(self.layout.cols);
        let back = self.model.has_back();
        let Some(page) = self.model.page() else { return Nav { old, new: old, scrolled: false } };
        let (cols, len, ok) = (self.layout.cols, self.items.len(), |i| page.actionable(i));
        let to = match (old, self.anchor) {
            (Some(BACK), _) => with_back(cols, len, Spot::Back, mv, rows, ok),
            (Some(i), _) if back => with_back(cols, len, Spot::Tile(i), mv, rows, ok),
            // A scroll left nothing focused: go on from what is on screen, past Back on a page
            // that has it.
            (None, Some(anchor)) if back => from_view_back(cols, len, self.layout.visible_slots(), anchor, mv, ok),
            (None, Some(anchor)) => from_view(cols, len, self.layout.visible_slots(), anchor, mv, ok).map(Spot::Tile),
            _ => target(cols, len, old, mv, rows, ok).map(Spot::Tile),
        };
        let Some(to) = to else { return Nav { old, new: old, scrolled: false } };
        let focus = match to {
            Spot::Back => Focus::Back,
            Spot::Tile(i) => Focus::Tile(i),
        };
        if let Some(page) = self.model.page_mut() {
            page.focus = Some(focus);
        }
        let Spot::Tile(to) = to else { return Nav { old, new: Some(BACK), scrolled: false } };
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

    /// Whether Enter on tile `i` does something: an app or folder with a path, or a group that
    /// opens its page. Not a hole, and not a group nested in a group page, which is disabled.
    fn acts(&self, i: usize) -> bool {
        let does = |s: &Slot| matches!(s, Slot::Group { .. }) || launch_path(s).is_some();
        self.model.page().is_some_and(|p| p.actionable(i) && p.slots.get(i).is_some_and(does))
    }

    /// Focus on a page's first showing: the first tile that acts (the page's own pick, Back on a
    /// group page, when none does), scrolled into view so Enter never acts on a tile off screen.
    pub(crate) fn settle_focus(&mut self) {
        let first = (0..self.items.len()).find(|&i| self.acts(i));
        if let (Some(i), Some(page)) = (first, self.model.page_mut()) {
            page.focus = Some(Focus::Tile(i));
        }
        self.reveal_focus();
    }

    /// After a scroll, move focus off a tile that left the view to the nearest one on screen in
    /// its column (else the first on screen, else none), so Enter and Space act only on a tile
    /// the user can see. A view with no tile keeps the anchor, so the next one gets focus back.
    pub(crate) fn keep_focus_in_view(&mut self) {
        if self.at() == Some(BACK) {
            // The action row never scrolls.
            return;
        }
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

    /// Activate tile `i`, or Back for `BACK`. A group opens its page in the model, remembering
    /// this page's first slot shown for Back; the caller then shows the page (`show_page`).
    pub(crate) fn activate(&mut self, i: usize) -> Option<Act> {
        if i == BACK {
            return self.model.back().then_some(Act::Back);
        }
        if !self.acts(i) {
            return None;
        }
        let first = self.layout.first();
        if let Some(page) = self.model.page_mut() {
            page.scroll = first;
        }
        match self.model.activate(Focus::Tile(i)) {
            Activation::Launch(slot) => Some(Act::Launch(slot)),
            Activation::PageChanged => Some(Act::Open),
            _ => None,
        }
    }
}

/// What launching `slot` opens: an app, or a folder in Explorer. None for a blank path, which
/// opens nothing, and for a group, which opens a page instead. A folder set to show its contents
/// has its path here too: it opens its page instead (`Model::activate`) except on a folder page.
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
