//! The Start menu's home view, shown while the search box is empty: "Pinned" (the first
//! `PINNED_ROWS` tile rows, all of them after "Show all"), "Recommended" (recent files in two
//! columns) and "All" (installed apps A to Z under letter headers), stacked in one column that
//! scrolls by pixels between the search band and the footer. Pure layout over flat slot numbers;
//! what is on screen and under the mouse is in `start_home_view`, keyboard movement in
//! `start_home_keys`, painting in `start_home_paint`.

use std::ops::Range;

use super::*;

/// Pinned tile rows shown until "Show all".
pub(super) const PINNED_ROWS: usize = 2;
/// Recommended columns.
pub(super) const REC_COLS: usize = 2;

/// A line of the All list: a letter header, or an app (an index into `Start::index`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    Letter(char),
    App(usize),
}

/// What a flat home slot number stands for: the "Show all" / "Show less" action, a pinned tile,
/// a recent file, or a line of the All list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    More,
    Tile(usize),
    Recent(usize),
    Line(usize),
}

/// What the home view holds: pins, whether they are expanded, recent files, All lines, and the
/// width of the "Show all" / "Show less" button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Counts {
    pub(super) pins: usize,
    pub(super) expanded: bool,
    pub(super) recent: usize,
    pub(super) lines: usize,
    pub(super) more_w: i32,
    /// Windows shows recent files in Start; when not, the Recommended section is left out.
    pub(super) rec_on: bool,
}

/// The home view laid out for one client size, in unscrolled client coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Home {
    pub(super) m: Metrics,
    pub(super) cols: usize,
    /// There are more pins than `PINNED_ROWS` rows, so the action is shown.
    pub(super) more: bool,
    pub(super) expanded: bool,
    pub(super) pins: usize,
    /// Tiles shown: all pins, or the first `PINNED_ROWS` rows.
    pub(super) tiles: usize,
    /// The Recommended section is shown (see `Counts::rec_on`).
    pub(super) rec_on: bool,
    pub(super) recent: usize,
    pub(super) lines: usize,
    /// Each section's header text box top, and its first item row.
    pub(super) pin_head: i32,
    pub(super) grid: i32,
    pub(super) rec_head: i32,
    pub(super) rec: i32,
    pub(super) all_head: i32,
    pub(super) all: i32,
    /// The content's bottom, and the viewport between the band and the footer.
    pub(super) bottom: i32,
    pub(super) view_top: i32,
    pub(super) view_bottom: i32,
    right: i32,
    more_w: i32,
}

impl Home {
    pub(super) fn new(c: &RECT, m: &Metrics, n: Counts) -> Home {
        let cols = tile_cols(c, m);
        let more = n.pins > PINNED_ROWS * cols;
        let tiles = if more && !n.expanded { PINNED_ROWS * cols } else { n.pins };
        // Header box top to its first item row, as for "Pinned".
        let gap = m.grid_top - m.header_y;
        let grid = m.grid_top;
        // An empty section keeps one row for its hint; a hidden Recommended takes no room.
        let recent = if n.rec_on { n.recent } else { 0 };
        let rec_head = grid + tiles.div_ceil(cols).max(1) as i32 * m.tile_h + m.section_gap;
        let rec = rec_head + gap;
        let all_head =
            if n.rec_on { rec + recent.div_ceil(REC_COLS).max(1) as i32 * m.row + m.section_gap } else { rec_head };
        let all = all_head + gap;
        Home {
            m: *m,
            cols,
            more,
            expanded: n.expanded,
            pins: n.pins,
            tiles,
            rec_on: n.rec_on,
            recent,
            lines: n.lines,
            pin_head: m.header_y,
            grid,
            rec_head,
            rec,
            all_head,
            all,
            bottom: all + n.lines as i32 * m.list_row + m.section_gap,
            view_top: m.band,
            view_bottom: footer_rect(c, m).top,
            right: c.right,
            more_w: n.more_w,
        }
    }

    /// First slot of each section, and the end of the last.
    pub(super) fn starts(&self) -> [usize; 4] {
        let t = usize::from(self.more);
        [t, t + self.tiles, t + self.tiles + self.recent, t + self.tiles + self.recent + self.lines]
    }

    /// The sections as slot ranges with their column counts: action, tiles, recent, All.
    pub(super) fn sections(&self) -> [(Range<usize>, usize); 4] {
        let [t, r, l, end] = self.starts();
        [(0..t, 1), (t..r, self.cols), (r..l, REC_COLS), (l..end, 1)]
    }

    pub(super) fn len(&self) -> usize {
        self.starts()[3]
    }

    pub(super) fn slot(&self, i: usize) -> Option<Slot> {
        let [t, r, l, end] = self.starts();
        Some(match i {
            _ if i < t => Slot::More,
            _ if i < r => Slot::Tile(i - t),
            _ if i < l => Slot::Recent(i - r),
            _ if i < end => Slot::Line(i - l),
            _ => return None,
        })
    }

    pub(super) fn index(&self, s: Slot) -> usize {
        let [t, r, l, _] = self.starts();
        match s {
            Slot::More => 0,
            Slot::Tile(i) => t + i,
            Slot::Recent(i) => r + i,
            Slot::Line(i) => l + i,
        }
    }

    /// The furthest the content scrolls: nothing when every row fits, the trailing gap aside.
    pub(super) fn max_scroll(&self) -> i32 {
        if start_scroll::needs_thumb(self.bottom, self.m.section_gap, self.view_bottom) {
            self.bottom - self.view_bottom
        } else {
            0
        }
    }

    /// The client's right edge.
    pub(super) fn view_right(&self) -> i32 {
        self.right
    }

    /// A Recommended column's width: the style's pitch, narrowed so both columns fit inside the
    /// content's insets on a narrow menu.
    fn rec_pitch(&self) -> i32 {
        let fit = (self.right - self.m.x * 2) / REC_COLS as i32;
        self.m.col_pitch.min(fit.max(0))
    }

    /// Where the action's label ends: in line with the content's right inset for headers.
    pub(super) fn more_text_right(&self) -> i32 {
        self.right - self.m.header_x
    }

    /// Slot `s` with the content scrolled up by `scroll`.
    pub(super) fn rect(&self, s: Slot, scroll: i32) -> RECT {
        let m = &self.m;
        let (left, top, w, h) = match s {
            Slot::More => {
                let right = self.more_text_right() + m.item_pad * 2;
                (right - self.more_w, self.pin_head - m.item_pad, self.more_w, m.header_h + m.item_pad * 2)
            }
            Slot::Tile(i) => {
                let (col, row) = ((i % self.cols) as i32, (i / self.cols) as i32);
                (m.x + col * m.tile_w, self.grid + row * m.tile_h, m.tile_w, m.tile_h)
            }
            Slot::Recent(i) => {
                let (col, row, pitch) = ((i % REC_COLS) as i32, (i / REC_COLS) as i32, self.rec_pitch());
                (m.x + col * pitch, self.rec + row * m.row, pitch, m.row)
            }
            Slot::Line(i) => (m.x, self.all + i as i32 * m.list_row, self.right - m.x * 2, m.list_row),
        };
        RECT { left, top: top - scroll, right: left + w, bottom: top - scroll + h }
    }

    /// A section header's text box: `head` is its unscrolled top.
    pub(super) fn header(&self, head: i32, scroll: i32) -> RECT {
        let top = head - scroll;
        RECT { left: self.m.header_x, top, right: self.right - self.m.header_x, bottom: top + self.m.header_h }
    }
}

/// The home view of the open menu `st` with `pins` pinned tiles.
pub(super) fn of(st: &Start, pins: usize, c: &RECT, m: &Metrics) -> Home {
    let n = Counts {
        pins,
        expanded: st.expanded,
        recent: st.recent.len(),
        lines: st.all.len(),
        more_w: st.look.more_w[usize::from(st.expanded)],
        rec_on: st.recent_on,
    };
    Home::new(c, m, n)
}

/// Whether slot `s` can hold the selection: anything but a letter header.
pub(super) fn selectable(s: Option<Slot>, lines: &[Line]) -> bool {
    match s {
        Some(Slot::Line(i)) => matches!(lines.get(i), Some(Line::App(_))),
        Some(_) => true,
        None => false,
    }
}

#[cfg(test)]
#[path = "start_home_tests.rs"]
mod tests;
