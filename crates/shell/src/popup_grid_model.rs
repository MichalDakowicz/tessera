//! Grid popup pages, activation, and navigation state.

use std::path::Path;

use tessera_core::{FolderOpen, Grid, Slot};

#[derive(Debug, Clone, PartialEq)]
pub enum FolderContents {
    Loading,
    #[allow(dead_code)] // Folder pages (grid unit 14).
    Loaded {
        items: Vec<Slot>,
        limited: bool,
    },
    #[allow(dead_code)] // Folder pages (grid unit 14).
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

    /// A model whose only page is the contents of folder `path`, named `label`, with no Back:
    /// a bar pin, a group row or a More row opened it.
    pub fn open_root_folder(label: String, path: String) -> Self {
        let mut model = Self::default();
        model.open_folder(label, path, false, None);
        model
    }

    /// Open a folder page either from the current page or as a new root.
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
        // A folder set to show its contents opens its page under Back. Entries of a folder page
        // always open: a subfolder in Explorer, with no recursive scan.
        if let Some((label, path)) = contents_folder(&slot).filter(|_| !matches!(page.kind, PageKind::Folder { .. })) {
            let parent = self.page_mut().unwrap();
            parent.focus = parent.focus.or(Some(Focus::Tile(index)));
            self.open_folder(label, path, true, None);
            return Activation::PageChanged;
        }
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

/// The name and path of `slot` when it is a folder set to show its contents: its label, else its
/// path's last component, as its tile names it.
pub fn contents_folder(slot: &Slot) -> Option<(String, String)> {
    let Slot::Folder { path, label, open: FolderOpen::Contents } = slot else { return None };
    Some((folder_label(path, label.as_deref()), path.clone()))
}

/// What a folder's page and tile are called: its label, else its path's last component.
pub fn folder_label(path: &str, label: Option<&str>) -> String {
    let stem = || Path::new(path).file_stem().map_or_else(|| path.into(), |s| s.to_string_lossy().into_owned());
    label.filter(|l| !l.is_empty()).map_or_else(stem, str::to_owned)
}

#[cfg(test)]
#[path = "popup_grid_model_tests.rs"]
mod tests;
