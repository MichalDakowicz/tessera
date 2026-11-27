//! Popup geometry without a window: where it goes, how many rows fit, the scroll offset and
//! which row a point hits. Pure, so it is tested here.

use std::ops::Range;
use tessera_core::Edge;
use windows::Win32::Foundation::RECT;

/// One mouse wheel notch, as Windows reports it.
const NOTCH: i32 = 120;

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

/// Top left of a `w` x `h` popup beside `button` on a bar at `edge`, kept inside `work`.
pub(crate) fn place(edge: Edge, button: RECT, w: i32, h: i32, work: RECT) -> (i32, i32) {
    let (x, y) = match edge {
        Edge::Bottom => (button.left, button.top - h),
        Edge::Top => (button.left, button.bottom),
        Edge::Left => (button.right, button.top),
        Edge::Right => (button.left - w, button.top),
    };
    let x = x.clamp(work.left, (work.right - w).max(work.left));
    let y = y.clamp(work.top, (work.bottom - h).max(work.top));
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn placement_stays_in_the_work_area() {
        let work = rect(0, 0, 1920, 1032);
        let button = rect(1900, 1040, 1940, 1080);
        assert_eq!(place(Edge::Bottom, button, 300, 400, work), (1620, 632));
        // Taller than the work area: pinned to its top.
        assert_eq!(place(Edge::Bottom, button, 300, 2000, work), (1620, 0));
        let top = rect(10, 0, 50, 48);
        assert_eq!(place(Edge::Top, top, 300, 400, rect(0, 48, 1920, 1080)), (10, 48));
    }
}
