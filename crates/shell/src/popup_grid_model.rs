//! Grid popup pages, activation, and navigation state.

use tessera_core::{Grid, Slot};

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)] // Folder pages: grid units 13 and 14.
pub enum FolderContents {
    Loading,
    Loaded { items: Vec<Slot>, limited: bool },
    Unavailable,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PageKind {
    Grid,
    Group,
    #[allow(dead_code)] // Built by grid unit 13.
    Folder {
        path: String,
        contents: FolderContents,
    },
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
    folder_token: Option<u64>,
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

#[derive(Debug, Default)]
pub struct Model {
    pages: Vec<Page>,
    #[allow(dead_code)] // Counted by `open_folder` (grid unit 13).
    next_folder_token: u64,
}

impl Page {
    pub fn actionable(&self, index: usize) -> bool {
        self.slots.get(index).is_some_and(|slot| actionable(slot, &self.kind))
    }

    pub fn extent(&self) -> usize {
        self.slots.iter().rposition(|slot| !matches!(slot, Slot::Empty)).map_or(0, |i| i + 1)
    }

    fn first_focus(&self, has_back: bool) -> Option<Focus> {
        if has_back {
            Some(Focus::Back)
        } else if matches!(self.kind, PageKind::Folder { .. }) {
            Some(Focus::Explorer)
        } else {
            self.slots.iter().position(|s| actionable(s, &self.kind)).map(Focus::Tile)
        }
    }
}

fn actionable(slot: &Slot, kind: &PageKind) -> bool {
    !matches!(slot, Slot::Empty) && !(matches!(kind, PageKind::Group) && matches!(slot, Slot::Group { .. }))
}

impl Model {
    pub fn open_grid(grid: &Grid) -> Self {
        let mut page = Page {
            label: grid.name.clone(),
            kind: PageKind::Grid,
            columns: usize::from(grid.columns.max(1)),
            rows: usize::from(grid.rows.max(1)),
            slots: grid.slots.clone(),
            focus: None,
            scroll: 0,
            folder_token: None,
        };
        page.focus = page.first_focus(false);
        Self { pages: vec![page], next_folder_token: 0 }
    }

    pub fn page(&self) -> Option<&Page> {
        self.pages.last()
    }
    pub fn page_mut(&mut self) -> Option<&mut Page> {
        self.pages.last_mut()
    }
    pub fn has_back(&self) -> bool {
        self.pages.len() > 1
    }
    #[allow(dead_code)] // Folder routing (grid unit 13).
    pub fn close(&mut self) {
        self.pages.clear();
    }
    pub fn back(&mut self) -> bool {
        if self.has_back() {
            self.pages.pop();
            true
        } else {
            false
        }
    }

    /// Open a folder page either from the current page or as a new root.
    #[allow(dead_code)] // Folder routing (grid unit 13).
    pub fn open_folder(&mut self, label: String, path: String, with_back: bool, source_index: Option<usize>) -> u64 {
        self.next_folder_token = self.next_folder_token.checked_add(1).expect("folder token exhausted");
        let token = self.next_folder_token;
        if !with_back {
            self.close();
        } else if let (Some(parent), Some(index)) = (self.page_mut(), source_index) {
            parent.focus = Some(Focus::Tile(index));
        }
        let mut page = Page {
            label,
            kind: PageKind::Folder { path, contents: FolderContents::Loading },
            columns: 4,
            rows: 1,
            slots: Vec::new(),
            focus: None,
            scroll: 0,
            folder_token: Some(token),
        };
        page.focus = page.first_focus(self.page().is_some());
        self.pages.push(page);
        token
    }

    #[allow(dead_code)] // Folder pages (grid unit 14).
    pub fn set_folder_contents(&mut self, token: u64, contents: FolderContents) -> bool {
        let Some(page) = self.page_mut() else { return false };
        if page.folder_token != Some(token) {
            return false;
        }
        let PageKind::Folder { contents: current, .. } = &mut page.kind else { return false };
        page.slots = match &contents {
            FolderContents::Loaded { items, .. } => items.clone(),
            _ => Vec::new(),
        };
        *current = contents;
        if matches!(page.focus, Some(Focus::Tile(i)) if i >= page.slots.len() || !actionable(&page.slots[i], &page.kind))
        {
            page.focus = Some(Focus::Explorer);
        }
        true
    }

    pub fn activate(&mut self, focus: Focus) -> Activation {
        if focus == Focus::Back {
            return if self.back() { Activation::PageChanged } else { Activation::None };
        }
        let Some(page) = self.page() else { return Activation::None };
        if focus == Focus::Explorer {
            return match &page.kind {
                PageKind::Folder { path, .. } => Activation::OpenExplorer(path.clone()),
                _ => Activation::None,
            };
        }
        let Focus::Tile(index) = focus else { return Activation::None };
        let Some(slot) = page.slots.get(index).filter(|s| actionable(s, &page.kind)).cloned() else {
            return Activation::None;
        };
        if let Slot::Group { label, items } = slot {
            // Back brings this page back as it was: a click keeps the keyboard focus where it
            // is; only a page with none focuses the group it opened.
            let parent = self.page_mut().unwrap();
            parent.focus = parent.focus.or(Some(Focus::Tile(index)));
            let mut child = Page {
                label,
                kind: PageKind::Group,
                columns: items.len().clamp(1, 4),
                rows: 1,
                slots: items,
                focus: None,
                scroll: 0,
                folder_token: None,
            };
            child.focus = child.first_focus(true);
            self.pages.push(child);
            Activation::PageChanged
        } else {
            Activation::Launch(slot)
        }
    }
}

#[cfg(test)]
#[path = "popup_grid_model_tests.rs"]
mod tests;
