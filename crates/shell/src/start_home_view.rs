//! What of the Start home view (see `start_home`) is on screen at a scroll offset: the visible
//! slots, the slot under the mouse, and what to scroll into view for a keyboard selection. Pure.

use std::ops::Range;

use super::start_home::{selectable, Home, Line, Slot, REC_COLS};
use super::*;

impl Home {
    /// The slots on screen with the content scrolled by `scroll`, in order.
    pub(super) fn visible(&self, scroll: i32) -> Range<usize> {
        let (lo, hi) = (self.view_top + scroll, self.view_bottom + scroll);
        let m = &self.m;
        let more = self.rect(Slot::More, 0);
        let parts = [
            if self.more && more.bottom > lo && more.top < hi { 0..1 } else { 0..0 },
            rows(self.grid, m.tile_h, self.tiles, self.cols, lo, hi),
            rows(self.rec, m.row, self.recent, REC_COLS, lo, hi),
            rows(self.all, m.list_row, self.lines, 1, lo, hi),
        ];
        let starts = self.starts();
        let base = [0, starts[0], starts[1], starts[2]];
        let mut shown = parts.iter().zip(base).filter(|(r, _)| !r.is_empty()).map(|(r, b)| r.start + b..r.end + b);
        let Some(first) = shown.next() else { return 0..0 };
        let end = shown.next_back().map_or(first.end, |r| r.end);
        first.start..end
    }

    /// The local indices (tile, recent or line numbers) of section `k` on screen.
    pub(super) fn shown_in(&self, scroll: i32, k: usize) -> Range<usize> {
        let (range, _) = self.sections()[k].clone();
        let v = self.visible(scroll);
        let (a, b) = (v.start.max(range.start), v.end.min(range.end));
        if a < b {
            a - range.start..b - range.start
        } else {
            0..0
        }
    }

    /// The slot under client point `p`, never a letter header nor anything outside the viewport
    /// or the client.
    pub(super) fn hit(&self, p: POINT, scroll: i32, lines: &[Line]) -> Option<usize> {
        if p.y < self.view_top || p.y >= self.view_bottom || p.x < 0 || p.x >= self.view_right() {
            return None;
        }
        self.visible(scroll).find(|&i| {
            let s = self.slot(i);
            s.is_some_and(|s| contains(&self.rect(s, scroll), p)) && selectable(s, lines)
        })
    }

    /// What has to be on screen for slot `s` to be seen in context, unscrolled: the item, its
    /// focus ring, and the header (or letter) above an item in its section's first row.
    pub(super) fn reveal(&self, s: Slot, lines: &[Line]) -> (i32, i32) {
        let r = self.rect(s, 0);
        let ring = self.m.ring + self.m.ring_gap;
        let top = match s {
            Slot::Tile(i) if i < self.cols => self.pin_head,
            Slot::Recent(i) if i < REC_COLS => self.rec_head,
            Slot::Line(0) => self.all_head,
            Slot::Line(i) if matches!(lines.get(i - 1), Some(Line::Letter(_))) => r.top - self.m.list_row,
            _ => r.top - ring,
        };
        (top, r.bottom + ring)
    }
}

/// Item indices in rows from `y0`, `pitch` apart, `cols` per row, that meet `lo..hi`.
fn rows(y0: i32, pitch: i32, n: usize, cols: usize, lo: i32, hi: i32) -> Range<usize> {
    let pitch = pitch.max(1);
    let n_rows = n.div_ceil(cols.max(1));
    let first = ((lo - y0).max(0) / pitch) as usize;
    let last = if hi <= y0 { 0 } else { (((hi - y0) + pitch - 1) / pitch) as usize }.min(n_rows);
    if first >= last {
        0..0
    } else {
        first * cols..(last * cols).min(n)
    }
}
