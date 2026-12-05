//! Grid popup painting: labeled tiles in the popover style, with rounded hover and pressed faces,
//! the focus ring and the scroll thumb. One pass at a time over an already filled background; it
//! loads nothing and creates one source DC per pass, none per tile.

use super::*;
use crate::popover::corners;
use popup_grid::GridPopup;
use popup_grid_layout::Tile;

/// The face colour of tile `i`, if it has one: pressed while the button that went down on it is
/// still over it, else hover.
fn face(grid: &GridPopup, st: &popover::Style, i: usize) -> Option<u32> {
    let down = grid.down == Some(i);
    (grid.hover == Some(i)).then_some(if down { st.c.flyout_pressed } else { st.c.flyout_hover })
}

fn grow(r: &RECT, by: i32) -> RECT {
    RECT { left: r.left - by, top: r.top - by, right: r.right + by, bottom: r.bottom + by }
}

/// Draw the open page into `hdc`, `client` wide, with `font` for the labels. `line` is the width of
/// the window outline the client carries on each edge (0 when it lies outside the client).
///
/// # Safety
///
/// `hdc` must be a live DC with its target bitmap selected, `font` a live font and GDI+ started.
pub(crate) unsafe fn pass(hdc: HDC, client: &RECT, grid: &GridPopup, st: &popover::Style, font: HFONT, line: i32) {
    let (m, c, layout) = (&st.m, &st.c, &grid.layout);
    let focus = grid.model.page().and_then(|p| match p.focus {
        Some(popup_grid_model::Focus::Tile(i)) if grid.ring => Some(i),
        _ => None,
    });
    let shown = layout.visible_slots();
    let thumb = layout.thumb(m, line);
    // The rounded fills first, through one GDI+ graphics deleted before any GDI drawing.
    let filled = |i: &usize| grid.items.get(*i).is_some_and(|item| item.is_some());
    let lit = |i: &usize| face(grid, st, *i).is_some() || focus == Some(*i);
    if thumb.is_some() || shown.clone().filter(filled).any(|i| lit(&i)) {
        if let Some(mut g) = logo::Round::new(hdc) {
            for i in shown.clone().filter(filled).filter(lit) {
                let Some(tile) = layout.tile(m, i) else { continue };
                if focus == Some(i) {
                    // The ring lies outside the face, within the cell. Only its outline is drawn,
                    // so the backdrop shows through the gap and the face stays as it is.
                    let ring = m.focus_outer + m.focus_inner;
                    g.ring(
                        &grow(&tile.face, ring),
                        rgb(c.focus_outer).0,
                        m.focus_outer,
                        corners::ring(m.item_radius, ring),
                    );
                }
                if let Some(colour) = face(grid, st, i) {
                    g.fill(&tile.face, rgb(colour).0, None, m.item_radius);
                }
            }
            if let Some(t) = thumb {
                g.fill(&t, rgb(c.scroll_thumb).0, None, corners::cap(m.item_radius, m.thumb_w));
            }
        }
    }
    let old = SelectObject(hdc, font.into());
    SetBkMode(hdc, TRANSPARENT);
    // One source DC for every icon of the pass.
    let src = logo::Src::new(hdc);
    for i in shown {
        let (Some(Some(item)), Some(tile)) = (grid.items.get(i), layout.tile(m, i)) else { continue };
        // A cell clamped to a tiny work area clips its icon; others need no clip region.
        let clip = needs_clip(&tile, client);
        let saved = if clip { SaveDC(hdc) } else { 0 };
        if clip {
            IntersectClipRect(hdc, tile.cell.left, tile.cell.top, tile.cell.right.min(client.right), tile.cell.bottom);
        }
        if let Some(img) = grid.icons.get(i, &item.source) {
            src.draw(hdc, img, tile.icon.left, tile.icon.top);
        }
        SetTextColor(hdc, rgb(if item.enabled { c.text } else { c.text_disabled }));
        let mut label = tile.label;
        text(hdc, &item.label, &mut label, DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS);
        if clip {
            let _ = RestoreDC(hdc, saved);
        }
    }
    SelectObject(hdc, old);
}

/// Whether the icon of `tile` reaches past its cell or the client area. The label rectangle is
/// inside the cell by construction, and `DrawText` clips to it.
fn needs_clip(tile: &Tile, client: &RECT) -> bool {
    let (c, i) = (&tile.cell, &tile.icon);
    i.left < c.left || i.right > c.right.min(client.right) || i.bottom > c.bottom || i.top < c.top
}

#[cfg(test)]
#[path = "popup_grid_paint_tests.rs"]
mod tests;
