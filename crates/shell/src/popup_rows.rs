//! Popup geometry without a window: row metrics, how many rows fit, the scroll offset, the
//! scroll thumb and which row a point hits. Pure, so it is tested here. Placement is
//! `popover::placement::place`.

use std::ops::Range;
use windows::Win32::Foundation::{POINT, RECT};

use crate::popover::Px;

/// One mouse wheel notch, as Windows reports it.
const NOTCH: i32 = 120;

/// The most px of a client edge a scroll thumb keeps clear of: the 1 px outline tessera draws
/// itself (square corners) and a 1 px gap inside it.
pub(crate) const OUTLINE_CLEAR: i32 = 2;

/// Px of each client edge a scroll thumb keeps clear of, for an outline covering `line` px of
/// it: none without one (DWM's outline and `WS_BORDER` lie outside the client), else the
/// outline and a 1 px gap, so the thumb never touches it.
pub(crate) fn outline_clear(line: i32) -> i32 {
    if line > 0 {
        line + 1
    } else {
        0
    }
}

/// Scroll state of the open popup, in whole rows.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(crate) struct View {
    /// First row shown.
    pub top: usize,
    /// Rows the popup has room for.
    pub shown: usize,
    /// Wheel delta below one notch, kept so touchpads scroll in steps too.
    pub wheel: i32,
}

impl View {
    /// A view of `len` rows of `row` px, at most as many as fit in `avail` px, at least one.
    pub fn new(len: usize, avail: i32, row: i32) -> View {
        let fit = if row > 0 { (avail / row).max(1) as usize } else { 1 };
        View { top: 0, shown: fit.min(len.max(1)), wheel: 0 }
    }

    /// Scroll by `by` rows, clamped so the last row never leaves a gap below it.
    pub fn scrolled(self, by: isize, len: usize) -> View {
        let max = len.saturating_sub(self.shown) as isize;
        View { top: (self.top as isize + by).clamp(0, max) as usize, ..self }
    }

    /// Apply a wheel delta: one row per notch, up for a positive delta.
    pub fn wheel(self, delta: i32, len: usize) -> View {
        let acc = self.wheel + delta;
        let v = View { wheel: acc % NOTCH, ..self };
        v.scrolled(-(acc / NOTCH) as isize, len)
    }

    /// Indices of the rows on screen.
    pub fn rows(self, len: usize) -> Range<usize> {
        self.top.min(len)..(self.top + self.shown).min(len)
    }

    /// The row under client `y`, with `pad` px above the first shown row.
    pub fn hit(self, y: i32, pad: i32, row: i32, len: usize) -> Option<usize> {
        if y < pad || row <= 0 {
            return None;
        }
        let i = ((y - pad) / row) as usize;
        (i < self.shown).then_some(self.top + i).filter(|&i| i < len)
    }

    /// Client y of the top of row `i`, which must be on screen.
    pub fn y(self, i: usize, pad: i32, row: i32) -> i32 {
        pad + (i as i32 - self.top as i32) * row
    }
}

/// Flyout row geometry in px, taken from the resolved popover style once per open.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Rows {
    /// Inset of the rows from every panel edge.
    pub pad: i32,
    /// Row height.
    pub row: i32,
    /// Row icon size and its x from the row's left.
    pub icon: i32,
    pub icon_x: i32,
    /// Text x from the row's left.
    pub text_x: i32,
    /// Corner radius of the hover and pressed fills.
    pub radius: i32,
    /// Scroll thumb width and its inset from the right edge.
    pub thumb_w: i32,
    pub thumb_inset: i32,
    /// Popup width bounds.
    pub min_w: i32,
    pub max_w: i32,
}

impl Rows {
    pub fn new(m: &Px) -> Rows {
        Rows {
            pad: m.flyout_pad,
            row: m.list_row,
            icon: m.list_icon,
            // The icon sits centred in the space before the text (12 DIP each side of a 24 icon).
            icon_x: (m.list_text_x - m.list_icon) / 2,
            text_x: m.list_text_x,
            radius: m.item_radius,
            thumb_w: m.thumb_w,
            thumb_inset: m.thumb_inset,
            min_w: m.flyout_min_w,
            max_w: m.flyout_max_w,
        }
    }

    /// Popup width for row text up to `text_w` px wide: the pad, the icon column, the text and
    /// a right margin as wide as the icon's left one, within the style's bounds.
    pub fn width(self, text_w: i32) -> i32 {
        self.bounded(2 * self.pad + self.text_x + text_w.max(0) + self.icon_x)
    }

    /// Popup width for the centred empty-state text `text_w` px wide, with the rows' margins.
    pub fn empty_width(self, text_w: i32) -> i32 {
        self.bounded(text_w.max(0) + 2 * self.empty_inset())
    }

    /// Inset of the empty-state text from each side of the popup.
    pub fn empty_inset(self) -> i32 {
        self.pad + self.icon_x
    }

    fn bounded(self, w: i32) -> i32 {
        w.clamp(self.min_w, self.max_w.max(self.min_w))
    }

    /// Popup height for `shown` rows.
    pub fn height(self, shown: usize) -> i32 {
        shown as i32 * self.row + 2 * self.pad
    }

    /// Room for rows in a work area `work_h` tall, leaving `gap` at each end.
    pub fn avail(self, work_h: i32, gap: i32) -> i32 {
        work_h - 2 * gap - 2 * self.pad
    }

    /// Rect of row `i`, which must be on screen, in a popup `w` wide.
    pub fn rect(self, view: View, i: usize, w: i32) -> RECT {
        let top = view.y(i, self.pad, self.row);
        RECT { left: self.pad, top, right: w - self.pad, bottom: top + self.row }
    }

    /// The row whose rect contains client point `p` in a popup `w` wide.
    pub fn hit(self, view: View, p: POINT, w: i32, len: usize) -> Option<usize> {
        if p.x < self.pad || p.x >= w - self.pad {
            return None;
        }
        view.hit(p.y, self.pad, self.row, len)
    }

    /// The overlay scroll thumb in a `w` x `h` popup, or None when every row fits. It keeps
    /// clear of an outline covering `line` px of the client's edge.
    pub fn thumb(self, view: View, len: usize, w: i32, h: i32, line: i32) -> Option<RECT> {
        if len <= view.shown || len == 0 {
            return None;
        }
        let clear = outline_clear(line);
        let (lo, hi) = (self.pad.max(clear), (h - self.pad).min(h - clear));
        let track = hi - lo;
        let right = w - self.thumb_inset.max(clear);
        // No room clear of the edges and their outline: no thumb, rather than one over it.
        if track <= 0 || right - self.thumb_w < clear {
            return None;
        }
        let len = len as i32;
        let top = lo + track * view.top as i32 / len;
        // The grabbable minimum gives way to a short track, so the gap holds at the top too.
        let size = (track * view.shown as i32 / len).max(self.thumb_w * 4).min(track);
        let bottom = (top + size).min(hi);
        Some(RECT { left: right - self.thumb_w, top: bottom - size, right, bottom })
    }
}

/// The row a left-button release activates: only when press and release hit the same row.
pub(crate) fn release_row(pressed: Option<usize>, released: Option<usize>) -> Option<usize> {
    pressed.filter(|&p| Some(p) == released)
}

#[cfg(test)]
#[path = "popup_rows_tests.rs"]
mod tests;
