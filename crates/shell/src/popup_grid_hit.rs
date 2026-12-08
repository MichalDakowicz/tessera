//! Where input lands in the open grid popup: the tile or action row under a point, and the cell
//! to repaint for it.

use super::*;
use popup_grid::{BACK, EXPLORER};

/// The tile under client point `p` that can be activated, `BACK` on the Back row, or `EXPLORER`
/// on a folder page's Open in File Explorer row. A folder page opened from the bar names its
/// folder in the row where Back would be, which does nothing.
pub(crate) fn hit_in(s: &State, p: POINT) -> Option<usize> {
    let (g, l) = (s.popup_grid.as_ref()?, s.popup_look.as_ref()?);
    if g.layout.hit_back(&l.st.m, p) {
        if !g.model.has_back() {
            return None;
        }
        return Some(BACK);
    }
    if g.layout.hit_foot(&l.st.m, p) {
        return Some(EXPLORER);
    }
    g.layout.hit(&l.st.m, p, |i| g.items.get(i).and_then(Option::as_ref).is_some_and(|t| t.enabled))
}

/// The cell of tile `i` (the action rows for `BACK` and `EXPLORER`) in client pixels, if it is on screen.
pub(crate) fn cell(s: &State, i: Option<usize>) -> Option<RECT> {
    let (g, l) = (s.popup_grid.as_ref()?, s.popup_look.as_ref()?);
    match i? {
        BACK => g.layout.back(&l.st.m).map(|(row, _)| row),
        EXPLORER => g.layout.foot(&l.st.m).map(|(row, _)| row),
        i => g.layout.tile(&l.st.m, i).map(|t| t.cell),
    }
}
