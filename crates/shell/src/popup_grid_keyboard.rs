//! Keyboard focus in the open grid popup: which key moves where, and moving the focus over the
//! page's tiles and action row as a method on `GridPopup` (no window needed).

use super::*;
use popup_grid::{GridPopup, BACK, EXPLORER};
use popup_grid_model::{Focus, FolderContents, PageKind};
use popup_grid_nav::{from_view, from_view_back, target, with_back, Move, Spot};
use popup_grid_nav_foot::{foot_view, with_foot};

/// Where keyboard focus went.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Nav {
    pub old: Option<usize>,
    pub new: Option<usize>,
    /// The view scrolled to bring the new tile in; repaint it all.
    pub scrolled: bool,
}

impl GridPopup {
    /// Move keyboard focus by `mv`, show the ring and scroll the tile into view. Rows a page key
    /// moves are those on screen.
    pub(crate) fn navigate(&mut self, mv: Move) -> Nav {
        let old = self.at();
        self.ring = true;
        // A folder page still waiting for its listing keeps the focus this key gives it.
        let loading = |k: &PageKind| matches!(k, PageKind::Folder { contents: FolderContents::Loading, .. });
        self.folder_key |= self.model.page().is_some_and(|p| loading(&p.kind));
        let rows = self.layout.visible_slots().len().div_ceil(self.layout.cols);
        let back = self.model.has_back();
        let Some(page) = self.model.page() else { return Nav { old, new: old, scrolled: false } };
        let (cols, len, ok) = (self.layout.cols, self.items.len(), |i| page.actionable(i));
        // A folder page's Explorer row below the tiles, when it is on screen.
        let foot = self.layout.footer > 0;
        let spot = |i| match i {
            BACK => Spot::Back,
            EXPLORER => Spot::Explorer,
            i => Spot::Tile(i),
        };
        let visible = self.layout.visible_slots();
        let to = match (old, self.anchor) {
            (Some(i), _) if foot => with_foot(cols, len, spot(i), mv, rows, back, ok),
            (None, Some(anchor)) if foot => foot_view(cols, len, visible, anchor, mv, back, ok),
            (None, None) if foot => target(cols, len, None, mv, rows, ok).map(Spot::Tile).or(Some(Spot::Explorer)),
            (Some(BACK), _) => with_back(cols, len, Spot::Back, mv, rows, ok),
            (Some(i), _) if back => with_back(cols, len, Spot::Tile(i), mv, rows, ok),
            // A scroll left nothing focused: go on from what is on screen, past Back on a page
            // that has it.
            (None, Some(anchor)) if back => from_view_back(cols, len, visible, anchor, mv, ok),
            (None, Some(anchor)) => from_view(cols, len, visible, anchor, mv, ok).map(Spot::Tile),
            _ => target(cols, len, old, mv, rows, ok).map(Spot::Tile),
        };
        let Some(to) = to else { return Nav { old, new: old, scrolled: false } };
        let focus = match to {
            Spot::Back => Focus::Back,
            Spot::Explorer => Focus::Explorer,
            Spot::Tile(i) => Focus::Tile(i),
        };
        if let Some(page) = self.model.page_mut() {
            page.focus = Some(focus);
        }
        let Spot::Tile(to) = to else {
            let new = if to == Spot::Back { BACK } else { EXPLORER };
            return Nav { old, new: Some(new), scrolled: false };
        };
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
