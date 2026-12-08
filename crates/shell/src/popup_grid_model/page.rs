//! The data of a grid popup page: its kind, folder contents, focus and activation result, and
//! the per-page rules for which slots can be acted on.

use tessera_core::Slot;

#[derive(Debug, Clone, PartialEq)]
pub enum FolderContents {
    Loading,
    Loaded { items: Vec<Slot>, limited: bool },
    Unavailable,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PageKind {
    Grid,
    Group,
    Folder { path: String, contents: FolderContents },
}

/// Holds raw slots; unit 7 builds label, target, kind and icon source at open.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub label: String,
    pub kind: PageKind,
    pub columns: usize,
    pub rows: usize,
    pub slots: Vec<Slot>,
    pub focus: Option<Focus>,
    /// The first slot shown when this page was left for another, for Back to show it again.
    pub scroll: usize,
    /// Names a folder page's listing, unique within its model; None on other pages.
    pub folder_token: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Back,
    Explorer,
    Tile(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Activation {
    None,
    Launch(Slot),
    OpenExplorer(String),
    PageChanged,
}

impl Page {
    pub fn actionable(&self, index: usize) -> bool {
        self.slots.get(index).is_some_and(|slot| actionable(slot, &self.kind))
    }

    pub fn extent(&self) -> usize {
        self.slots.iter().rposition(|slot| !matches!(slot, Slot::Empty)).map_or(0, |i| i + 1)
    }

    pub(super) fn first_focus(&self, has_back: bool) -> Option<Focus> {
        if has_back {
            Some(Focus::Back)
        } else if matches!(self.kind, PageKind::Folder { .. }) {
            Some(Focus::Explorer)
        } else {
            self.slots.iter().position(|s| actionable(s, &self.kind)).map(Focus::Tile)
        }
    }
}

pub(super) fn actionable(slot: &Slot, kind: &PageKind) -> bool {
    !matches!(slot, Slot::Empty) && !(matches!(kind, PageKind::Group) && matches!(slot, Slot::Group { .. }))
}
