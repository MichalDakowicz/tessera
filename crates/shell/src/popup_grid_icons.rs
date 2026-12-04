//! Tile icons of the open grid popup: stock fallbacks made at open, shell icons loaded one per
//! posted message for the tiles on screen, and at most two viewports of them kept. Every image
//! is scaled to the tile icon size when it is loaded, so paint creates nothing.

use super::*;
use popup_grid::{GridPopup, Source};
use std::ops::Range;

/// Posted to the grid popup to load its next missing icon.
pub(crate) const WM_GRID_ICONS: u32 = WM_APP + 6;

thread_local! {
    /// Shell calls pump messages; a nested request leaves the work to the call in progress.
    static LOADING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

enum Icon {
    Pending,
    Loaded(logo::Img),
    /// The shell gave nothing; the fallback stays.
    Failed,
}

/// One entry per page slot, and the fallbacks drawn until (or instead of) a shell icon.
pub(crate) struct Icons {
    slots: Vec<Icon>,
    app: Option<logo::Img>,
    folder: Option<logo::Img>,
}

impl Icons {
    pub(crate) fn new(len: usize) -> Icons {
        Icons { slots: std::iter::repeat_with(|| Icon::Pending).take(len).collect(), app: None, folder: None }
    }

    /// Load the stock application and folder icons at `px`.
    ///
    /// # Safety
    ///
    /// COM and GDI+ must be initialized on this thread, with no STATE borrow held: the stock
    /// icon queries can dispatch messages.
    pub(crate) unsafe fn load_fallbacks(&mut self, px: i32) {
        self.app = owned(stock_icon(SIID_APPLICATION), px);
        self.folder = owned(stock_icon(SIID_FOLDER), px);
    }

    /// The image to draw for slot `i`.
    pub(crate) fn get(&self, i: usize, source: &Source) -> Option<&logo::Img> {
        match self.slots.get(i) {
            Some(Icon::Loaded(img)) => Some(img),
            _ if matches!(source, Source::Folder(_) | Source::Group) => self.folder.as_ref(),
            _ => self.app.as_ref(),
        }
    }

    fn pending(&self, i: usize) -> bool {
        matches!(self.slots.get(i), Some(Icon::Pending))
    }

    fn store(&mut self, i: usize, img: Option<logo::Img>) {
        if let Some(slot) = self.slots.get_mut(i) {
            *slot = img.map_or(Icon::Failed, Icon::Loaded);
        }
    }

    /// Drop loaded icons past two viewports' worth, farthest from `visible` first.
    pub(crate) fn evict(&mut self, visible: Range<usize>, cols: usize) {
        let loaded: Vec<usize> = (0..self.slots.len()).filter(|&i| matches!(self.slots[i], Icon::Loaded(_))).collect();
        for i in evictions(loaded, visible, cols) {
            self.slots[i] = Icon::Pending;
        }
    }
}

/// Which of the `loaded` slots to drop so that at most two viewports stay, a viewport being the
/// whole rows of `visible`.
fn evictions(mut loaded: Vec<usize>, visible: Range<usize>, cols: usize) -> Vec<usize> {
    let cols = cols.max(1);
    let keep = 2 * visible.len().div_ceil(cols) * cols;
    if loaded.len() <= keep {
        return vec![];
    }
    // Distance from the viewport; zero inside it.
    loaded.sort_by_key(|&i| visible.start.saturating_sub(i) + (i + 1).saturating_sub(visible.end));
    loaded.split_off(keep)
}

/// The next visible tile still waiting for a shell icon.
fn next_job(g: &GridPopup) -> Option<(usize, Source)> {
    g.layout.visible_slots().filter(|&i| g.icons.pending(i)).find_map(|i| {
        let source = &g.items.get(i)?.as_ref()?.source;
        (*source != Source::Group).then(|| (i, source.clone()))
    })
}

/// Scale an owned icon to `px` and destroy it.
///
/// # Safety
///
/// `icon` must be null or an `HICON` owned by the caller, and GDI+ started.
unsafe fn owned(icon: HICON, px: i32) -> Option<logo::Img> {
    if icon.is_invalid() {
        return None;
    }
    let img = logo::from_hicon(icon, px);
    let _ = DestroyIcon(icon);
    img
}

/// # Safety
///
/// COM and GDI+ must be initialized on this thread, with no STATE borrow held.
unsafe fn load(source: &Source, px: i32) -> Option<logo::Img> {
    match source {
        Source::Group => None,
        Source::Aumid(aumid) => shellimg::from_aumid(aumid, px),
        // Both shell calls refuse anything not on a local fixed drive.
        Source::App(path) | Source::Folder(path) => {
            let path = resolve(path);
            shellimg::from_path(&path, px).or_else(|| owned(file_icon(&path), px))
        }
    }
}

/// Ask `hwnd` to load its missing icons.
///
/// # Safety
///
/// `hwnd` must be a window of this thread.
pub(crate) unsafe fn request(hwnd: HWND) {
    let _ = PostMessageW(Some(hwnd), WM_GRID_ICONS, WPARAM(0), LPARAM(0));
}

/// Load one missing visible icon of the open grid popup `hwnd`, and post for the next. Waits out
/// the open slide, whose end asks again.
///
/// # Safety
///
/// `hwnd` must be a live popup of this thread, with COM and GDI+ initialized and no STATE borrow
/// held.
pub(crate) unsafe fn load_next(hwnd: HWND) {
    if popover::motion::running(hwnd) || popup::is_closing(hwnd) || LOADING.replace(true) {
        return;
    }
    let job = STATE.with(|s| {
        let s = s.borrow();
        let (grid, look) = (s.popup_grid.as_ref()?, s.popup_look.as_ref()?);
        let (i, source) = next_job(grid).filter(|_| s.popup_hwnd == hwnd)?;
        Some((i, source, look.st.m.tile_icon))
    });
    let Some((i, source, px)) = job else {
        LOADING.set(false);
        return;
    };
    let img = load(&source, px);
    LOADING.set(false);
    // The shell may have dispatched a close or a replacement; its image is dropped then.
    let (cell, open) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let m = s.popup_look.as_ref().map(|l| l.st.m);
        let current = s.popup_hwnd;
        let cell = s.popup_grid.as_mut().filter(|_| current == hwnd).zip(m).and_then(|(grid, m)| {
            grid.icons.store(i, img);
            grid.icons.evict(grid.layout.visible_slots(), grid.layout.cols);
            grid.layout.tile(&m, i).map(|t| t.cell)
        });
        (cell, s.popup_grid.is_some().then_some(current))
    });
    if let Some(r) = cell {
        let _ = InvalidateRect(Some(hwnd), Some(&r), false);
    }
    // Ask whichever grid popup is open now: one opened during the load was turned away.
    if let Some(h) = open {
        request(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_two_viewports_and_drops_the_farthest_icons() {
        // A 2 x 2 viewport keeps eight icons.
        assert!(evictions((0..8).collect(), 4..8, 2).is_empty());
        let mut dropped = evictions((0..12).collect(), 8..12, 2);
        dropped.sort();
        assert_eq!(dropped, [0, 1, 2, 3]);
        // Scrolled back to the top: the far end goes.
        let mut dropped = evictions((0..12).collect(), 0..4, 2);
        dropped.sort();
        assert_eq!(dropped, [8, 9, 10, 11]);
    }

    #[test]
    fn a_partial_last_row_still_counts_as_a_whole_row() {
        assert!(evictions((0..8).collect(), 8..11, 2).is_empty());
        assert_eq!(evictions((0..9).collect(), 8..11, 2), [0]);
        assert!(evictions(vec![], 0..0, 0).is_empty());
    }
}
