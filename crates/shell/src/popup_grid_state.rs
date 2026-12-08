//! Pointer, focus and activation state of the open grid popup, as methods on `GridPopup`: they
//! need no window, so they are tested alone. `popup_grid_input.rs` feeds them from the window
//! procedure.

use super::*;
use popup_grid::{GridPopup, BACK, EXPLORER};
use popup_grid_model::{Activation, Focus};
use popup_grid_nav::in_view;
use tessera_core::FolderOpen;

/// What activating a tile or Back did.
#[derive(Debug, PartialEq)]
pub(crate) enum Act {
    Launch(Slot),
    /// A group's page replaced the tiles (`show_page` lays it out).
    Open,
    /// The page before came back.
    Back,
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

    /// The focused tile, or `BACK` or `EXPLORER` on an action row.
    pub(crate) fn at(&self) -> Option<usize> {
        match self.model.page()?.focus {
            Some(Focus::Back) => Some(BACK),
            Some(Focus::Explorer) => Some(EXPLORER),
            _ => self.focused(),
        }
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
        if matches!(self.at(), Some(BACK | EXPLORER)) {
            // The action rows never scroll.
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

    /// Activate tile `i`, Back for `BACK`, or `EXPLORER`, which opens a folder page's folder in
    /// File Explorer. A group opens its page in the model, remembering this page's first slot
    /// shown for Back; the caller then shows the page (`show_page`).
    pub(crate) fn activate(&mut self, i: usize) -> Option<Act> {
        if i == BACK {
            return self.model.back().then_some(Act::Back);
        }
        if i == EXPLORER {
            let Activation::OpenExplorer(path) = self.model.activate(Focus::Explorer) else { return None };
            return Some(Act::Launch(Slot::Folder { path, label: None, open: FolderOpen::Explorer }));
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

#[cfg(test)]
#[path = "popup_grid_state_tests.rs"]
mod tests;
