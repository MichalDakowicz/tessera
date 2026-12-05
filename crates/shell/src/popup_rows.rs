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
mod tests {
    use super::*;
    use tessera_core::WINDOWS;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn shows_every_row_that_fits() {
        assert_eq!(View::new(5, 1000, 36).shown, 5);
        assert_eq!(View::new(100, 1000, 36).shown, 27);
        assert_eq!(View::new(0, 1000, 36).shown, 1);
        assert_eq!(View::new(10, 10, 36).shown, 1);
    }

    #[test]
    fn scrolling_stays_in_range() {
        let v = View::new(10, 4 * 36, 36);
        assert_eq!(v.scrolled(-3, 10).top, 0);
        assert_eq!(v.scrolled(4, 10).top, 4);
        assert_eq!(v.scrolled(99, 10).top, 6);
        // Everything fits: nothing to scroll.
        assert_eq!(View::new(3, 1000, 36).scrolled(5, 3).top, 0);
    }

    #[test]
    fn wheel_scrolls_a_row_per_notch() {
        let v = View::new(10, 4 * 36, 36);
        assert_eq!(v.wheel(-120, 10).top, 1);
        assert_eq!(v.wheel(-360, 10).top, 3);
        assert_eq!(v.wheel(-360, 10).wheel(120, 10).top, 2);
        // Half notches add up.
        let half = v.wheel(-60, 10);
        assert_eq!((half.top, half.wheel), (0, -60));
        assert_eq!(half.wheel(-60, 10).top, 1);
    }

    #[test]
    fn visible_rows_follow_the_offset() {
        let v = View::new(10, 4 * 36, 36);
        assert_eq!(v.rows(10), 0..4);
        assert_eq!(v.scrolled(5, 10).rows(10), 5..9);
        assert_eq!(v.scrolled(99, 10).rows(10), 6..10);
        assert_eq!(View::new(2, 1000, 36).rows(2), 0..2);
    }

    #[test]
    fn hit_counts_from_the_first_shown_row() {
        let v = View::new(10, 4 * 36, 36).scrolled(3, 10);
        assert_eq!(v.hit(4, 4, 36, 10), Some(3));
        assert_eq!(v.hit(4 + 36 * 3 + 35, 4, 36, 10), Some(6));
        assert_eq!(v.hit(3, 4, 36, 10), None);
        // Below the last shown row.
        assert_eq!(v.hit(4 + 36 * 4, 4, 36, 10), None);
        assert_eq!(View::new(2, 1000, 36).hit(4 + 36 * 2, 4, 36, 2), None);
        assert_eq!(v.y(3, 4, 36), 4);
        assert_eq!(v.y(5, 4, 36), 4 + 72);
    }

    #[test]
    fn rows_follow_the_windows_flyout_metrics() {
        let r = Rows::new(&Px::new(&WINDOWS.metrics, 96));
        assert_eq!((r.pad, r.row, r.icon, r.icon_x, r.text_x, r.radius), (4, 40, 24, 12, 48, 4));
        let r125 = Rows::new(&Px::new(&WINDOWS.metrics, 120));
        assert_eq!((r125.pad, r125.row, r125.icon, r125.icon_x, r125.text_x), (5, 50, 30, 15, 60));
        assert_eq!(r.height(3), 3 * 40 + 8);
        assert_eq!(r.avail(1032, 12), 1032 - 24 - 8);
        let v = View::new(10, 4 * r.row, r.row).scrolled(2, 10);
        assert_eq!(r.rect(v, 3, 240), rect(4, 44, 236, 84));
    }

    #[test]
    fn width_grows_to_fit_the_text_within_the_bounds() {
        let r = Rows::new(&Px::new(&WINDOWS.metrics, 96));
        assert_eq!((r.min_w, r.max_w), (240, 360));
        // Short labels keep the minimum.
        assert_eq!(r.width(0), 240);
        assert_eq!(r.width(100), 240);
        // 8 pad + 48 text x + 12 right margin around the text.
        assert_eq!(r.width(200), 268);
        // Past the maximum, text ends in an ellipsis.
        assert_eq!(r.width(1000), 360);
        // The empty text measured at 266 px no longer clips: 266 + 2 * (4 + 12).
        assert_eq!(r.empty_width(266), 298);
        assert_eq!(r.empty_width(10), 240);
        let r125 = Rows::new(&Px::new(&WINDOWS.metrics, 120));
        assert_eq!((r125.min_w, r125.max_w, r125.width(300)), (300, 450, 385));
    }

    #[test]
    fn thumb_shows_only_when_rows_scroll() {
        let r = Rows::new(&Px::new(&WINDOWS.metrics, 96));
        let v = View::new(3, 1000, r.row);
        assert_eq!(r.thumb(v, 3, 240, r.height(3), 0), None);
        // 4 of 8 rows shown: half the track, at the top, then at the bottom.
        let v = View::new(8, 4 * 40, 40);
        let h = r.height(4);
        assert_eq!(r.thumb(v, 8, 300, h, 0), Some(rect(294, 4, 296, 84)));
        assert_eq!(r.thumb(v.scrolled(4, 8), 8, 300, h, 0), Some(rect(294, 84, 296, 164)));
        // Very long lists keep a grabbable minimum and stay inside the track.
        let v = View::new(1000, 4 * 40, 40).scrolled(999, 1000);
        assert_eq!(r.thumb(v, 1000, 300, h, 0), Some(rect(294, 156, 296, 164)));
    }

    #[test]
    fn thumb_leaves_a_gap_inside_a_client_outline() {
        let r = Rows::new(&Px::new(&tessera_core::SQUARE.metrics, 96));
        let v = View::new(8, 4 * r.row, r.row);
        let (w, h) = (300, r.height(4));
        let flush = r.thumb(v, 8, w, h, 0).unwrap();
        assert_eq!(flush.right, w, "no outline: flush with the edge");
        let t = r.thumb(v, 8, w, h, 1).unwrap();
        assert_eq!(t.right, w - 2, "the outline column, then a 1 px gap");
        assert!(t.top >= 2 && t.bottom <= h - 2, "{t:?}");
        let r = Rows::new(&Px::new(&WINDOWS.metrics, 96));
        assert_eq!(r.thumb(v, 8, w, h, 1), r.thumb(v, 8, w, h, 0), "the inset already clears it");
    }

    #[test]
    fn a_cramped_thumb_keeps_the_gap_or_hides() {
        let r = Rows::new(&Px::new(&tessera_core::SQUARE.metrics, 96));
        let v = View::new(8, 4 * r.row, r.row);
        let lo = r.pad.max(2);
        // A track shorter than the grabbable minimum: the thumb fills it, gap and all.
        let h = 2 * lo + r.thumb_w * 2;
        let t = r.thumb(v, 8, 300, h, 1).unwrap();
        assert_eq!((t.top, t.bottom), (lo, h - lo), "{t:?}");
        assert_eq!(r.thumb(v.scrolled(4, 8), 8, 300, h, 1).map(|t| (t.top, t.bottom)), Some((lo, h - lo)));
        assert_eq!(r.thumb(v, 8, 300, 2 * lo, 1), None, "no track");
        assert_eq!(r.thumb(v, 8, 3, 200, 1), None, "no column clear of the outline");
    }

    #[test]
    fn flyout_sits_above_a_bottom_bar_centred_on_its_button() {
        use crate::popover::placement::{place, Kind};
        use tessera_core::Edge;
        let m = Px::new(&WINDOWS.metrics, 120);
        let r = Rows::new(&m);
        let work = rect(0, 0, 1920, 1032);
        let (w, h) = (300, r.height(3));
        let button = rect(900, 1040, 960, 1080);
        assert_eq!(place(Kind::Flyout, Edge::Bottom, work, button, w, h, m.gap), rect(780, 1017 - h, 1080, 1017));
    }

    #[test]
    fn row_hit_and_release_require_the_same_row_rect() {
        let r = Rows::new(&Px::new(&WINDOWS.metrics, 96));
        let v = View::new(6, 3 * r.row, r.row).scrolled(2, 6);
        let w = 240;
        let pt = |x, y| POINT { x, y };
        let row3 = r.rect(v, 3, w);
        assert_eq!(r.hit(v, pt(row3.left, row3.top), w, 6), Some(3));
        assert_eq!(r.hit(v, pt(row3.right - 1, row3.bottom - 1), w, 6), Some(3));
        // Left/right padding and outside the shown rows do not hit.
        assert_eq!(r.hit(v, pt(row3.left - 1, row3.top), w, 6), None);
        assert_eq!(r.hit(v, pt(row3.right, row3.top), w, 6), None);
        assert_eq!(r.hit(v, pt(100, r.pad - 1), w, 6), None);
        assert_eq!(r.hit(v, pt(100, r.pad + 3 * r.row), w, 6), None);
        // Same row activates; sliding onto another row or outside cancels.
        assert_eq!(release_row(Some(3), Some(3)), Some(3));
        assert_eq!(release_row(Some(3), Some(2)), None);
        assert_eq!(release_row(Some(3), None), None);
        assert_eq!(release_row(None, Some(3)), None);
    }
}
