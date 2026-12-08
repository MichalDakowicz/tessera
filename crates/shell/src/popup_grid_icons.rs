//! Tile icons of the open grid popup: stock fallbacks made at open, shell images stored for the
//! tiles on screen (`popup_grid_load.rs` fetches them), and at most two viewports of them kept.
//! Every image is scaled to the tile icon size when it is loaded, so paint creates nothing.

use super::*;
use popup_grid::Source;
use std::ops::Range;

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
    /// A file on a folder page.
    file: Option<logo::Img>,
}

impl Icons {
    pub(crate) fn new(len: usize) -> Icons {
        Icons {
            slots: std::iter::repeat_with(|| Icon::Pending).take(len).collect(),
            app: None,
            folder: None,
            file: None,
        }
    }

    /// Load the stock application, folder and document icons at `px`.
    ///
    /// # Safety
    ///
    /// COM and GDI+ must be initialized on this thread, with no STATE borrow held: the stock
    /// icon queries can dispatch messages.
    pub(crate) unsafe fn load_fallbacks(&mut self, px: i32) {
        self.app = owned(stock_icon(SIID_APPLICATION), px);
        self.folder = owned(stock_icon(SIID_FOLDER), px);
        self.file = owned(stock_icon(SIID_DOCNOASSOC), px);
    }

    /// The image to draw for slot `i`.
    pub(crate) fn get(&self, i: usize, source: &Source) -> Option<&logo::Img> {
        match self.slots.get(i) {
            Some(Icon::Loaded(img)) => Some(img),
            _ if matches!(source, Source::Folder(_) | Source::Group | Source::Entry { folder: true }) => {
                self.folder.as_ref()
            }
            _ if matches!(source, Source::Entry { folder: false }) => self.file.as_ref(),
            _ => self.app.as_ref(),
        }
    }

    /// Forget every shell icon, for a page of `len` slots; the fallbacks stay.
    pub(crate) fn reset(&mut self, len: usize) {
        self.slots = std::iter::repeat_with(|| Icon::Pending).take(len).collect();
    }

    pub(crate) fn pending(&self, i: usize) -> bool {
        matches!(self.slots.get(i), Some(Icon::Pending))
    }

    pub(crate) fn store(&mut self, i: usize, img: Option<logo::Img>) {
        if let Some(slot) = self.slots.get_mut(i) {
            *slot = img.map_or(Icon::Failed, Icon::Loaded);
        }
    }

    /// Drop loaded icons past two viewports' worth (a viewport being the whole rows of `visible`),
    /// farthest from it first. At most two viewports are loaded, so the scans stay short.
    pub(crate) fn evict(&mut self, visible: Range<usize>, cols: usize) {
        let cols = cols.max(1);
        let keep = 2 * visible.len().div_ceil(cols) * cols;
        // Distance from the viewport; zero inside it.
        let dist = |i: usize| visible.start.saturating_sub(i) + (i + 1).saturating_sub(visible.end);
        let loaded = |s: &Icon| matches!(s, Icon::Loaded(_));
        let mut over = self.slots.iter().filter(|s| loaded(s)).count().saturating_sub(keep);
        while over > 0 {
            let far = (0..self.slots.len()).filter(|&i| loaded(&self.slots[i])).max_by_key(|&i| dist(i));
            let Some(far) = far else { break };
            self.slots[far] = Icon::Pending;
            over -= 1;
        }
    }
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
pub(crate) unsafe fn load(source: &Source, px: i32) -> Option<logo::Img> {
    match source {
        Source::Group | Source::Entry { .. } => None,
        Source::Aumid(aumid) => shellimg::from_aumid(aumid, px),
        // Both shell calls refuse anything not on a local fixed drive.
        Source::App(path) | Source::Folder(path) => {
            let path = resolve(path);
            shellimg::from_path(&path, px).or_else(|| owned(file_icon(&path), px))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Icons with slots `loaded` holding an (empty) image.
    fn icons(len: usize, loaded: Range<usize>) -> Icons {
        let mut icons = Icons::new(len);
        for i in loaded {
            icons.store(i, Some(logo::Img { bmp: HBITMAP::default(), px: 1 }));
        }
        icons
    }

    fn loaded(icons: &Icons) -> Vec<usize> {
        (0..icons.slots.len()).filter(|&i| matches!(icons.slots[i], Icon::Loaded(_))).collect()
    }

    #[test]
    fn keeps_two_viewports_and_drops_the_farthest_icons() {
        // A 2 x 2 viewport keeps eight icons.
        let mut a = icons(12, 0..8);
        a.evict(4..8, 2);
        assert_eq!(loaded(&a), (0..8).collect::<Vec<_>>());
        let mut b = icons(12, 0..12);
        b.evict(8..12, 2);
        assert_eq!(loaded(&b), (4..12).collect::<Vec<_>>());
        // Scrolled back to the top: the far end goes.
        let mut c = icons(12, 0..12);
        c.evict(0..4, 2);
        assert_eq!(loaded(&c), (0..8).collect::<Vec<_>>());
        // A dropped icon is loaded again when it comes back on screen.
        assert!(c.pending(11));
    }

    #[test]
    fn a_partial_last_row_still_counts_as_a_whole_row() {
        let mut a = icons(11, 0..8);
        a.evict(8..11, 2);
        assert_eq!(loaded(&a), (0..8).collect::<Vec<_>>());
        let mut b = icons(11, 0..9);
        b.evict(8..11, 2);
        assert_eq!(loaded(&b), (1..9).collect::<Vec<_>>());
        icons(0, 0..0).evict(0..0, 0);
    }
}
