//! The tile flyout's action row and scroll thumb, beside the tiles.

use windows::Win32::Foundation::{POINT, RECT};

use super::{contains, face, Layout};
use crate::{popover::Px, popup_rows};

impl Layout {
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

    /// The action row below the tiles and its face, across the client inside the pad, when
    /// there is one.
    pub fn foot(&self, px: &Px) -> Option<(RECT, RECT)> {
        let pad = self.viewport.left;
        let bottom = self.viewport.bottom + self.footer;
        let row = RECT { left: pad, top: self.viewport.bottom, right: self.width - pad, bottom };
        (self.footer > 0 && row.right > row.left).then(|| (row, face(px, row)))
    }

    /// Whether `p` is on the face of the action row below the tiles.
    pub fn hit_foot(&self, px: &Px, p: POINT) -> bool {
        self.foot(px).is_some_and(|(_, face)| contains(face, p))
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
