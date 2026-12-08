//! The open grid popup: its page model, tile geometry and tiles, made when it opens and dropped
//! when it closes. `popup_grid_open.rs` opens it, `popup_grid_paint.rs` paints it and
//! `popup_grid_icons.rs` keeps its icons and `popup_grid_load.rs` loads them.

use super::*;
use popup_grid_icons::Icons;
use popup_grid_layout::Layout;
use popup_grid_model::{Model, PageKind};

/// Where a tile's icon comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Source {
    /// A packaged app, by AppUserModelID.
    Aumid(String),
    App(String),
    Folder(String),
    /// A group draws the stock folder icon; there is nothing to look up.
    Group,
}

/// One filled tile, in the page's slot order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub label: String,
    pub source: Source,
    pub enabled: bool,
}

/// Longest label kept, in chars: two tile lines show far fewer, and `paint::text` draws this
/// many without allocating.
pub(crate) const LABEL_MAX: usize = 120;

/// The tile for `slot`, or None for a hole. Labels follow the bar pins: the saved label, else
/// the file stem, or the application part of an AppUserModelID.
fn item(slot: &Slot, enabled: bool) -> Option<Item> {
    let named = |label: &Option<String>| label.clone().filter(|l| !l.is_empty());
    let stem =
        |path: &str| Path::new(path).file_stem().map_or_else(|| path.into(), |s| s.to_string_lossy().into_owned());
    let (label, source) = match slot {
        Slot::Empty => return None,
        Slot::App { path, label } => match path.strip_prefix(winpins::APPS_FOLDER) {
            Some(aumid) => {
                let app = aumid.rsplit('!').next().unwrap_or(aumid);
                (named(label).unwrap_or_else(|| app.into()), Source::Aumid(aumid.into()))
            }
            None => (named(label).unwrap_or_else(|| stem(path)), Source::App(path.clone())),
        },
        Slot::Folder { path, label, .. } => (named(label).unwrap_or_else(|| stem(path)), Source::Folder(path.clone())),
        Slot::Group { label, .. } => (label.clone(), Source::Group),
    };
    Some(Item { label: label.chars().take(LABEL_MAX).collect(), source, enabled })
}

/// The page's tiles up to its last filled slot; None is a hole. A group or folder page with none
/// keeps one hole, so its message has a cell to show in.
pub(crate) fn page_items(model: &Model) -> Vec<Option<Item>> {
    let Some(page) = model.page() else { return vec![] };
    let slots = &page.slots[..page.extent()];
    let mut items: Vec<_> = slots.iter().enumerate().map(|(i, s)| item(s, page.actionable(i))).collect();
    if items.is_empty() && matches!(page.kind, PageKind::Group | PageKind::Folder { .. }) {
        items.push(None);
    }
    items
}

/// Stands for the action row (Back) where a tile index goes: hover, press, focus and repaints.
pub(crate) const BACK: usize = usize::MAX;

thread_local! {
    static EPOCH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub(crate) struct GridPopup {
    /// The bar button this popup stands for: `Kind::Grid` for a configured grid, `Kind::Pin` for a
    /// folder pin's contents or a group's folder row. A click on a grid or folder pin whose popup
    /// is open at the same anchor closes it.
    pub opener: Kind,
    /// Names this popup's content: an icon lookup made for another one is dropped. Unique per
    /// popup; a page change must take a new one (`next_epoch`).
    pub epoch: u64,
    pub model: Model,
    pub layout: Layout,
    /// Parallel to the page's slots up to the last filled one; None is a hole.
    pub items: Vec<Option<Item>>,
    pub icons: Icons,
    /// Tile under the pointer, and the one the button went down on.
    pub hover: Option<usize>,
    pub down: Option<usize>,
    /// Draw the focus ring on the page's focused tile (after keyboard use).
    pub ring: bool,
    /// The tile focus was on at the last wheel scroll, kept while a scroll leaves none focused.
    pub anchor: Option<usize>,
    /// The largest client the popup may take, for the pages it opens.
    pub available: (i32, i32),
    /// The bar's edge and work area it was placed against, to place it again for a new page.
    pub area: Option<popup_grid_page::Area>,
    /// The action row's text: a back arrow and the page's name. Empty without the row.
    pub title: String,
}

/// A new epoch, never used before on this thread.
pub(crate) fn next_epoch() -> u64 {
    EPOCH.replace(EPOCH.get() + 1) + 1
}

impl GridPopup {
    /// The popup for configured grid `index` in a client area of at most `available`, with no
    /// icons loaded.
    #[cfg(test)]
    pub(crate) fn new(index: usize, grid: &Grid, m: &popover::Px, available: (i32, i32)) -> GridPopup {
        Self::open(Kind::Grid(index), Model::open_grid(grid), m, available)
    }

    /// The popup for `opener` showing the page `model` opened on, with no icons loaded: a grid's
    /// tiles, or a folder's page under its name.
    pub(crate) fn open(opener: Kind, model: Model, m: &popover::Px, available: (i32, i32)) -> GridPopup {
        let items = page_items(&model);
        let extent = items.len();
        let layout = Layout::paged(m, columns(&model), extent, available, popup_grid_page::header(&model, m));
        let title = popup_grid_page::title(&model);
        let mut popup = GridPopup {
            opener,
            epoch: next_epoch(),
            model,
            layout,
            items,
            icons: Icons::new(extent),
            hover: None,
            down: None,
            ring: false,
            anchor: None,
            available,
            area: None,
            title,
        };
        popup.settle_focus();
        popup
    }

    /// Lay the tiles out again for the client the window ended up with, when its frame took
    /// pixels from the measured size, keeping the first slot shown and the focused tile in view.
    /// True when the geometry changed.
    pub(crate) fn fit(&mut self, m: &popover::Px, client: (i32, i32)) -> bool {
        self.fit_from(m, client, self.layout.first())
    }

    /// As `fit`, showing the row of slot `first` first: the columns may change with the client.
    pub(crate) fn fit_from(&mut self, m: &popover::Px, client: (i32, i32), first: usize) -> bool {
        if client == self.layout.size {
            return false;
        }
        self.layout = Layout::paged(m, columns(&self.model), self.items.len(), client, self.layout.header);
        self.layout.fit_width(client.0);
        self.layout.show_from(first);
        self.reveal_focus();
        (self.hover, self.down) = (None, None);
        self.icons.evict(self.layout.visible_slots(), self.layout.cols);
        true
    }

    /// Scroll by a wheel delta; true when the first row changed.
    fn scroll(&mut self, delta: i16) -> bool {
        let top = self.layout.top();
        self.layout.wheel(delta);
        let moved = self.layout.top() != top;
        if moved {
            // The tiles moved under the pointer; its next move finds the new one.
            (self.hover, self.down) = (None, None);
            self.icons.evict(self.layout.visible_slots(), self.layout.cols);
            self.keep_focus_in_view();
        }
        moved
    }
}

/// The configured columns of the open page.
pub(crate) fn columns(model: &Model) -> u8 {
    model.page().map_or(1, |page| u8::try_from(page.columns).unwrap_or(u8::MAX))
}

/// Fit the open grid popup `hwnd`'s tiles to its client area, once its frame is final. `page`
/// after a page change: show the slot the page itself keeps first (`GridPopup::fit_page`).
///
/// # Safety
///
/// `hwnd` must be a live popup of this thread, with no STATE borrow held.
pub(crate) unsafe fn fit_client(hwnd: HWND, page: bool) {
    let mut r = RECT::default();
    if GetClientRect(hwnd, &mut r).is_err() {
        return;
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let s = &mut *s;
        if let (true, Some(g), Some(l)) = (s.popup_hwnd == hwnd, s.popup_grid.as_mut(), s.popup_look.as_ref()) {
            let client = (r.right - r.left, r.bottom - r.top);
            if page {
                g.fit_page(&l.st.m, client);
            } else {
                g.fit(&l.st.m, client);
            }
        }
    });
}

/// Scroll the open grid popup `hwnd`. The newly shown icons are posted for loading ahead of the
/// repaint, which Windows delivers after posted messages.
///
/// # Safety
///
/// `hwnd` must be a live popup of this thread, with no STATE borrow held.
pub(crate) unsafe fn wheel(hwnd: HWND, delta: i16) {
    let moved = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.popup_hwnd == hwnd && s.popup_grid.as_mut().is_some_and(|g| g.scroll(delta))
    });
    if moved {
        tooltip::hide();
        let _ = InvalidateRect(Some(hwnd), None, false);
        popup_grid_load::request(hwnd);
    }
}

#[cfg(test)]
#[path = "popup_grid_tests.rs"]
mod tests;
