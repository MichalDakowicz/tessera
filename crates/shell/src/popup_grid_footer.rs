//! A folder page's own chrome: its status in the tile area while it has no entries to show, and
//! the Open in File Explorer row below the tiles, noting when the listing stopped at its cap. Like
//! `popup_grid_paint::chrome`, it draws over the tiles and loads nothing.

use super::*;
use crate::popover::corners;
use popup_grid::{GridPopup, EXPLORER};
use popup_grid_model::{Focus, FolderContents, PageKind};

pub(crate) const OPEN_IN_EXPLORER: &str = "Open in File Explorer";
pub(crate) const LOADING: &str = "Loading folder contents\u{2026}";
pub(crate) const EMPTY: &str = "Folder is empty";
pub(crate) const UNAVAILABLE: &str = "Folder contents unavailable";
/// The listing stopped at its cap: more entries may follow in File Explorer.
pub(crate) const LIMITED: &str = "Not all items shown";

/// What the folder page shown says: in its tile area while it has no entries, and beside its
/// Explorer action when the entries it shows are not all there are. Neither on other pages.
pub(crate) fn status(grid: &GridPopup) -> (Option<&'static str>, Option<&'static str>) {
    let Some(PageKind::Folder { contents, .. }) = grid.model.page().map(|p| &p.kind) else { return (None, None) };
    match contents {
        FolderContents::Loading => (Some(LOADING), None),
        FolderContents::Unavailable => (Some(UNAVAILABLE), None),
        FolderContents::Loaded { items, limited: false } if items.is_empty() => (Some(EMPTY), None),
        // Every entry read before the cap was hidden or left out: not empty, just not shown.
        FolderContents::Loaded { items, limited: true } if items.is_empty() => (Some(LIMITED), None),
        FolderContents::Loaded { limited, .. } => (None, limited.then_some(LIMITED)),
    }
}

/// The hover or pressed face and the focus ring of action row `i` (`BACK` or `EXPLORER`), whose
/// face is `face_r`, when it has either. `focus` is the page focus that puts the ring on it.
///
/// # Safety
///
/// `hdc` must be a live DC with its target selected, and GDI+ started.
pub(crate) unsafe fn action(hdc: HDC, grid: &GridPopup, st: &popover::Style, face_r: &RECT, i: usize, focus: Focus) {
    let (m, c) = (&st.m, &st.c);
    let ring = grid.ring && grid.model.page().is_some_and(|p| p.focus == Some(focus));
    let colour = popup_grid_paint::face(grid, st, i);
    if !ring && colour.is_none() {
        return;
    }
    if let Some(mut g) = logo::Round::new(hdc) {
        if ring {
            let by = m.focus_outer + m.focus_inner;
            let r = popup_grid_paint::grow(face_r, by);
            g.ring(&r, rgb(c.focus_outer).0, m.focus_outer, corners::ring(m.item_radius, by));
        }
        if let Some(colour) = colour {
            g.fill(face_r, rgb(colour).0, None, m.item_radius);
        }
    }
}

/// Draw the folder page's status and its Explorer row over the divider that starts it: `fonts`
/// are the body font for the action and the caption font for the status, `divider` the
/// divider's colour in this pass. Nothing on other pages.
///
/// # Safety
///
/// As `action`, with live fonts.
pub(crate) unsafe fn draw(hdc: HDC, grid: &GridPopup, st: &popover::Style, fonts: [HFONT; 2], divider: COLORREF) {
    let (m, c) = (&st.m, &st.c);
    let (area, note) = status(grid);
    let foot = grid.layout.foot(m);
    if area.is_none() && foot.is_none() {
        return;
    }
    let old = SelectObject(hdc, fonts[1].into());
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, rgb(c.text_secondary));
    if let Some(msg) = area {
        let mut r = grid.layout.viewport;
        text(hdc, msg, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    if let Some((row, face_r)) = foot {
        // Above the ring, which may reach the row's first pixel.
        fill(hdc, &RECT { bottom: row.top + 1, ..row }, divider);
        action(hdc, grid, st, &face_r, EXPLORER, Focus::Explorer);
        let inset = m.item_pad.min((face_r.right - face_r.left) / 2);
        let mut r = RECT { left: face_r.left + inset, right: face_r.right - inset, ..face_r };
        let flags = DT_VCENTER | DT_SINGLELINE;
        // The cap note takes the right end only when the action keeps its whole name.
        if let Some(note) = note {
            let note_w = width(hdc, note);
            SelectObject(hdc, fonts[0].into());
            let need = note_w + inset + width(hdc, OPEN_IN_EXPLORER);
            SelectObject(hdc, fonts[1].into());
            if need <= r.right - r.left {
                let mut right = r;
                text(hdc, note, &mut right, flags | DT_RIGHT);
            }
        }
        SelectObject(hdc, fonts[0].into());
        SetTextColor(hdc, rgb(c.text));
        text(hdc, OPEN_IN_EXPLORER, &mut r, flags | DT_END_ELLIPSIS);
    }
    SelectObject(hdc, old);
}

/// The width of `s` on one line in the font selected into `hdc`.
///
/// # Safety
///
/// `hdc` must be a live DC.
unsafe fn width(hdc: HDC, s: &str) -> i32 {
    let mut r = RECT::default();
    text(hdc, s, &mut r, DT_CALCRECT | DT_SINGLELINE);
    r.right - r.left
}

#[cfg(test)]
#[path = "popup_grid_footer_tests.rs"]
mod tests;
