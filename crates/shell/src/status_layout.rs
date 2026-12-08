//! The status cluster's reservation at the trailing end of the bar, immediately before the
//! clock (or the trailing pad when the clock is hidden). Pure geometry along the bar's reading
//! axis; `layout::compute_with_overflow` turns the cells into `Kind::Status` buttons.

use crate::layout::scale;

/// One status cell, declared in cluster reading order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StatusItem {
    Volume,
    Network,
    Battery,
    Notifications,
}

impl StatusItem {
    pub(crate) const ALL: [Self; 4] = [Self::Volume, Self::Network, Self::Battery, Self::Notifications];

    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// The status items that want a cell. Disabled or absent items are simply not in the mask.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct StatusMask(u8);

impl StatusMask {
    pub(crate) const EMPTY: Self = Self(0);

    pub(crate) const fn with(self, item: StatusItem) -> Self {
        Self(self.0 | item.bit())
    }

    pub(crate) const fn has(self, item: StatusItem) -> bool {
        self.0 & item.bit() != 0
    }

    pub(crate) const fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    /// The items in cluster order.
    pub(crate) fn items(self) -> impl Iterator<Item = StatusItem> {
        StatusItem::ALL.into_iter().filter(move |&item| self.has(item))
    }

    /// The trailing `k` items, the ones kept when the cluster cannot fit them all.
    fn last(self, k: usize) -> Self {
        self.items().skip(self.len().saturating_sub(k)).fold(Self::EMPTY, Self::with)
    }
}

/// Cell length along the bar, the gap between cells, the shortest a cell may shrink to and the
/// gap before the clock, DIP.
const CELL: i32 = 32;
const CELL_GAP: i32 = 2;
const CELL_MIN: i32 = 24;
const CLOCK_GAP: i32 = 4;
/// The bar's leading and trailing pad, DIP (the same pad `layout_zones` keeps).
const PAD: i32 = 12;

/// Where the status cells go along the bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Run {
    /// Start of the trailing reservation (status, then clock): the first cell, or the clock or
    /// bar end when no cell is shown. The buttons before it keep the bar pad from here.
    pub begin: i32,
    pub cell: i32,
    pub gap: i32,
    /// The items that got a cell; the trailing ones survive a short bar.
    pub shown: StatusMask,
}

impl Run {
    /// Each shown item with its position along the bar; every cell is `cell` long.
    pub(crate) fn cells(&self) -> impl Iterator<Item = (StatusItem, i32)> + '_ {
        let step = self.cell + self.gap;
        self.shown.items().enumerate().map(move |(n, item)| (item, self.begin + n as i32 * step))
    }
}

/// Pack the `want` cells against the clock at `clock_pos` (or against the trailing pad at
/// `total` when the clock is hidden). On a short bar the gaps go first, then the cells shrink
/// to `CELL_MIN`, then leading cells drop out. Status is reserved before Start and the middle,
/// so only the leading pad limits it.
pub(crate) fn place(want: StatusMask, total: i32, clock_pos: i32, show_clock: bool, dpi: u32) -> Run {
    let empty = Run { begin: clock_pos, cell: 0, gap: 0, shown: StatusMask::EMPTY };
    let end = if show_clock { clock_pos - scale(CLOCK_GAP, dpi) } else { total - scale(PAD, dpi) };
    let budget = end - scale(PAD, dpi);
    let (cell, gap, min) = (scale(CELL, dpi), scale(CELL_GAP, dpi), scale(CELL_MIN, dpi));
    for k in (1..=want.len() as i32).rev() {
        let (len, gap) = if k * cell + (k - 1) * gap <= budget {
            (cell, gap)
        } else if k * min <= budget {
            ((budget / k).min(cell), 0)
        } else {
            continue;
        };
        let begin = end - k * len - (k - 1) * gap;
        return Run { begin, cell: len, gap, shown: want.last(k as usize) };
    }
    empty
}

#[cfg(test)]
#[path = "status_layout_tests.rs"]
mod tests;
