//! Grid popup painting: labeled tiles in the popover style, with rounded hover and pressed faces,
//! the focus ring and the scroll thumb. One pass at a time over an already filled background; it
//! loads nothing and allocates nothing.

use super::*;
use popup_grid::GridPopup;

/// The face colour of tile `i`, if it has one: pressed while the button that went down on it is
/// still over it, else hover.
fn face(grid: &GridPopup, st: &popover::Style, i: usize) -> Option<u32> {
    let down = grid.down == Some(i);
    (grid.hover == Some(i)).then_some(if down { st.c.flyout_pressed } else { st.c.flyout_hover })
}

fn grow(r: &RECT, by: i32) -> RECT {
    RECT { left: r.left - by, top: r.top - by, right: r.right + by, bottom: r.bottom + by }
}

/// Draw the open page into `hdc`, `client` wide, with `font` for the labels.
///
/// # Safety
///
/// `hdc` must be a live DC with its target bitmap selected, `font` a live font and GDI+ started.
pub(crate) unsafe fn pass(hdc: HDC, client: &RECT, grid: &GridPopup, st: &popover::Style, font: HFONT) {
    let (m, c, layout) = (&st.m, &st.c, &grid.layout);
    let focus = grid.model.page().and_then(|p| match p.focus {
        Some(popup_grid_model::Focus::Tile(i)) if grid.ring => Some(i),
        _ => None,
    });
    let shown = layout.visible_slots();
    let thumb = layout.thumb(m);
    // The rounded fills first, through one GDI+ graphics deleted before any GDI drawing.
    let filled = |i: &usize| grid.items.get(*i).is_some_and(|item| item.is_some());
    let lit = |i: &usize| face(grid, st, *i).is_some() || focus == Some(*i);
    if thumb.is_some() || shown.clone().filter(filled).any(|i| lit(&i)) {
        if let Some(mut g) = logo::Round::new(hdc) {
            for i in shown.clone().filter(filled).filter(lit) {
                let Some(tile) = layout.tile(m, i) else { continue };
                if focus == Some(i) {
                    // The ring lies outside the face, within the cell.
                    let ring = m.focus_outer + m.focus_inner;
                    g.fill(&grow(&tile.face, ring), rgb(c.focus_outer).0, None, m.item_radius + ring);
                    let inner = m.item_radius + m.focus_inner;
                    g.fill(&grow(&tile.face, m.focus_inner), rgb(c.flyout).0, None, inner);
                }
                if let Some(colour) = face(grid, st, i) {
                    g.fill(&tile.face, rgb(colour).0, None, m.item_radius);
                }
            }
            if let Some(t) = thumb {
                g.fill(&t, rgb(c.scroll_thumb).0, None, m.thumb_w / 2);
            }
        }
    }
    let old = SelectObject(hdc, font.into());
    SetBkMode(hdc, TRANSPARENT);
    for i in shown {
        let (Some(Some(item)), Some(tile)) = (grid.items.get(i), layout.tile(m, i)) else { continue };
        // A cell clamped to a tiny work area clips its contents.
        let saved = SaveDC(hdc);
        IntersectClipRect(hdc, tile.cell.left, tile.cell.top, tile.cell.right.min(client.right), tile.cell.bottom);
        if let Some(img) = grid.icons.get(i, &item.source) {
            logo::draw(hdc, img, tile.icon.left, tile.icon.top);
        }
        SetTextColor(hdc, rgb(if item.enabled { c.text } else { c.text_disabled }));
        let mut label = tile.label;
        text(hdc, &item.label, &mut label, DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS);
        let _ = RestoreDC(hdc, saved);
    }
    SelectObject(hdc, old);
}

#[cfg(test)]
#[path = "popup_grid_paint_tests.rs"]
mod tests;
