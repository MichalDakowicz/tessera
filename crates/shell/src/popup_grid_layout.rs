//! Geometry of a labeled tile flyout in client pixels.

use std::ops::Range;

use windows::Win32::Foundation::{POINT, RECT};

use crate::{popover::Px, popup_rows, popup_rows::View};

/// A row-major view of the original slots, including holes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Layout {
    pub cols: usize,
    pub size: (i32, i32),
    pub viewport: RECT,
    /// Height of the action row above the tiles (a page's Back), or zero.
    pub header: i32,
    /// Width of the client the tiles are shown in: `size.0` until fitted to the window's
    /// (`fit_width`), which reflow and a scroll gutter may leave wider than the tiles take.
    width: i32,
    slots: usize,
    rows: usize,
    cell_w: i32,
    cell_h: i32,
    view: View,
}

pub(crate) struct Tile {
    /// Clip icon, label and focus ring to the cell.
    pub cell: RECT,
    pub face: RECT,
    pub icon: RECT,
    pub label: RECT,
}

impl Layout {
    /// `slots` is one past the last filled slot, or zero. Internal holes count
    /// toward it. This keeps retained slots and omits trailing empty rows.
    /// `available` is the maximum client size after allowing for the placement gap.
    #[cfg(test)]
    pub fn new(px: &Px, columns: u8, slots: usize, available: (i32, i32)) -> Self {
        Self::paged(px, columns, slots, available, 0)
    }

    /// As `new`, with an action row `header` px tall above the tiles. The row keeps at least a
    /// pixel of the client for the tiles; it never scrolls.
    pub fn paged(px: &Px, columns: u8, slots: usize, available: (i32, i32), header: i32) -> Self {
        let (w, h) = (available.0.max(0), available.1.max(0));
        let pad_x = px.flyout_pad.min(w.saturating_sub(1).max(0) / 2);
        let pad_y = px.flyout_pad.min(h.saturating_sub(1).max(0) / 2);
        let header = header.clamp(0, (h - 2 * pad_y - 1).max(0));
        let (inner_w, inner_h) = (w - 2 * pad_x, h - 2 * pad_y - header);
        let (tile_w, tile_h) = (px.tile_w.max(1), px.tile_h.max(1));
        let fit_cols = |width: i32| usize::from(columns.max(1)).min((width / tile_w).max(1) as usize);
        let cell_h = tile_h.min(inner_h);
        let cols = fit_cols(inner_w);
        let fit_rows = (inner_h / tile_h).max(1) as usize;
        // The pad already covers part or all of the thumb's inset.
        let gutter = if slots.div_ceil(cols) > fit_rows && inner_h > 0 {
            // Room for a gap inside an outline the client may carry (`thumb`).
            let inset = px.thumb_inset.max(popup_rows::OUTLINE_CLEAR);
            (px.thumb_w + (inset - pad_x).max(0)).min((inner_w - 1).max(0))
        } else {
            0
        };
        let cols = fit_cols(inner_w - gutter);
        let rows = slots.div_ceil(cols);
        let cell_w = tile_w.min(inner_w - gutter);
        let view = View::new(rows, inner_h, cell_h);
        let viewport = RECT {
            left: pad_x,
            top: pad_y + header,
            right: pad_x + cols as i32 * cell_w,
            bottom: pad_y + header + view.shown.min(rows) as i32 * cell_h,
        };
        let size = (viewport.right + pad_x + gutter, viewport.bottom + pad_y);
        Self { cols, size, viewport, header, width: size.0, slots, rows, cell_w, cell_h, view }
    }

    /// Span the client `width` px wide the tiles were laid out again for (the action row runs
    /// across it), never narrower than the tiles.
    pub fn fit_width(&mut self, width: i32) {
        self.width = width.max(self.size.0);
    }

    /// Visible original slot indices, including holes. The final row can be partial.
    pub fn visible_slots(&self) -> Range<usize> {
        if self.cell_w == 0 || self.cell_h == 0 {
            return 0..0;
        }
        let rows = self.view.rows(self.rows);
        rows.start * self.cols..rows.end.saturating_mul(self.cols).min(self.slots)
    }

    /// The zero-based index of the first visible row.
    pub fn top(&self) -> usize {
        self.view.top
    }

    /// Restore the first visible row within the current scroll range.
    pub fn set_top(&mut self, row: usize) {
        self.view.top = row.min(self.rows.saturating_sub(self.view.shown));
    }

    /// The first visible slot, at the start of the top row.
    pub fn first(&self) -> usize {
        self.view.top * self.cols
    }

    /// Scroll so the row of `slot` comes first, as far as the scroll range goes.
    pub fn show_from(&mut self, slot: usize) {
        self.set_top(slot / self.cols);
    }

    pub fn wheel(&mut self, delta: i16) {
        self.view = self.view.wheel(i32::from(delta), self.rows);
    }

    /// Bring the slot's row into view with the smallest scroll.
    pub fn reveal(&mut self, index: usize) {
        if index < self.slots {
            let row = index / self.cols;
            self.view.top = self.view.top.clamp(row.saturating_sub(self.view.shown - 1), row);
        }
    }

    fn cell(&self, index: usize) -> RECT {
        let left = self.viewport.left + (index % self.cols) as i32 * self.cell_w;
        let top = self.viewport.top + (index / self.cols - self.view.top) as i32 * self.cell_h;
        RECT { left, top, right: left + self.cell_w, bottom: top + self.cell_h }
    }

    pub fn tile(&self, px: &Px, index: usize) -> Option<Tile> {
        if !self.visible_slots().contains(&index) {
            return None;
        }
        let cell = self.cell(index);
        let face = face(px, cell);
        let left = cell.left + (self.cell_w - px.tile_icon) / 2;
        let top = cell.top + px.tile_icon_top;
        let icon = RECT { left, top, right: left + px.tile_icon, bottom: top + px.tile_icon };
        let label_inset = px.item_pad.min((self.cell_w - 1) / 2);
        let label = RECT {
            left: cell.left + label_inset,
            top: (icon.bottom + px.tile_label_gap).min(cell.bottom),
            right: cell.right - label_inset,
            bottom: cell.bottom,
        };
        Some(Tile { cell, face, icon, label })
    }

    /// The action row and its face, across the client inside the pad, when there is one.
    pub fn back(&self, px: &Px) -> Option<(RECT, RECT)> {
        let pad = self.viewport.left;
        let top = self.viewport.top - self.header;
        let row = RECT { left: pad, top, right: self.width - pad, bottom: self.viewport.top };
        (self.header > 0 && row.right > row.left).then(|| (row, face(px, row)))
    }

    /// Whether `p` is on the action row's face.
    pub fn hit_back(&self, px: &Px, p: POINT) -> bool {
        self.back(px).is_some_and(|(_, face)| contains(face, p))
    }

    /// The caller supplies occupancy from the page model in original slot order.
    pub fn hit(&self, px: &Px, p: POINT, occupied: impl FnOnce(usize) -> bool) -> Option<usize> {
        if !contains(self.viewport, p) {
            return None;
        }
        let col = ((p.x - self.viewport.left) / self.cell_w) as usize;
        let row = self.view.top + ((p.y - self.viewport.top) / self.cell_h) as usize;
        let index = row.checked_mul(self.cols)?.checked_add(col)?;
        (index < self.slots && contains(face(px, self.cell(index)), p) && occupied(index)).then_some(index)
    }

    /// The scroll thumb, with a gap inside an outline covering `line` px of the client's edge.
    pub fn thumb(&self, px: &Px, line: i32) -> Option<RECT> {
        let clear = popup_rows::outline_clear(line);
        let lo = self.viewport.top.max(clear);
        let track = self.viewport.bottom.min(self.size.1 - clear) - lo;
        let gutter = self.size.0 - self.viewport.right - self.viewport.left;
        let width = px.thumb_w.min(gutter);
        if self.rows <= self.view.shown || track <= 0 || width == 0 {
            return None;
        }
        // Off the tiles and clear of the outline: a gutter too narrow for both narrows the
        // thumb, and one with no column left between them shows none.
        let right = (self.size.0 - px.thumb_inset.max(clear)).max(self.viewport.right + width).min(self.size.0 - clear);
        let width = width.min(right - self.viewport.right);
        if width <= 0 {
            return None;
        }
        let fraction = |span: i32, part: usize, total: usize| (i64::from(span) * part as i64 / total as i64) as i32;
        let height = fraction(track, self.view.shown, self.rows).clamp((px.thumb_w * 4).min(track), track);
        let top = lo + fraction(track - height, self.view.top, self.rows - self.view.shown);
        Some(RECT { left: right - width, top, right, bottom: top + height })
    }
}

fn face(px: &Px, cell: RECT) -> RECT {
    inset(cell, px.focus_outer + px.focus_inner)
}

fn inset(r: RECT, by: i32) -> RECT {
    let x = by.min((r.right - r.left - 1) / 2);
    let y = by.min((r.bottom - r.top - 1) / 2);
    RECT { left: r.left + x, top: r.top + y, right: r.right - x, bottom: r.bottom - y }
}

fn contains(r: RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

#[cfg(test)]
#[path = "popup_grid_layout_tests.rs"]
mod tests;
