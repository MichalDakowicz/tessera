//! Space reservations along the visible bar's reading axis.

use super::{scale, LayoutIn};
use crate::overflow::icon_slots;

// The status cluster will reserve space here, immediately before the clock.
const STATUS_LEN: i32 = 0;

pub(super) struct Zones {
    pub start: bool,
    pub leading: usize,
    pub trailing: usize,
    pub more: bool,
    pub tray_pos: i32,
    pub middle_offset: i32,
    pub middle_avail: i32,
    pad: i32,
    gap: i32,
    region_gap: i32,
    leading_len: i32,
}

impl Zones {
    pub(super) fn new(i: &LayoutIn, clock_pos: i32, bw: i32, gap: i32, leading: usize, trailing: usize) -> Self {
        let pad = scale(12, i.dpi);
        let region_gap = gap.max(scale(8, i.dpi));
        let end = clock_pos - STATUS_LEN - pad;
        let start = i.show_start && end - pad >= bw;
        let start_len = if start { bw } else { 0 };
        let after_start = if start { gap } else { 0 };
        let cells = |n: usize| n as i32 * bw + n.saturating_sub(1) as i32 * gap;
        let front = |n| start_len + if n > 0 { after_start + cells(n) } else { 0 };
        let front_gap = |n| if n > 0 { region_gap } else { after_start };
        let back = |n| if n > 0 { region_gap + cells(n) } else { 0 };
        let avail = end - pad;
        let middle = |l, t| avail - front(l) - front_gap(l) - back(t);
        let middle_count = i.pins + i.wins;
        let all_fit = if middle_count > 0 {
            cells(middle_count) <= middle(leading, trailing)
        } else {
            // With an empty middle, the front touches the tray with just one gap.
            let tray = if trailing > 0 { front_gap(leading) + cells(trailing) } else { 0 };
            front(leading) + tray <= avail
        };
        let more = !all_fit && middle(0, 0) >= bw;
        let (leading, trailing) = if all_fit {
            (leading, trailing)
        } else if more {
            // Reserve More first. Each adjacent region adds its cells and one region gap.
            let trailing = trailing.min(icon_slots(middle(0, 0) - bw - region_gap, bw, gap));
            let leading = leading.min(icon_slots(middle(0, trailing) - bw - region_gap, bw, gap));
            (leading, trailing)
        } else {
            (0, 0)
        };

        Self {
            start,
            leading,
            trailing,
            more,
            tray_pos: end - cells(trailing),
            middle_offset: front(leading) + front_gap(leading),
            middle_avail: middle(leading, trailing),
            pad,
            gap,
            region_gap,
            leading_len: front(leading),
        }
    }

    pub(super) fn origin(&self, total: i32, middle_len: i32, centered: bool) -> i32 {
        if !centered {
            return self.pad;
        }
        let (len, gap) = if middle_len > 0 {
            (self.middle_offset + middle_len, self.region_gap)
        } else {
            (self.leading_len, if self.leading > 0 { self.region_gap } else { self.gap })
        };
        let limit = self.tray_pos - if self.trailing > 0 { gap } else { 0 };
        ((total - len) / 2).min(limit - len).max(self.pad)
    }
}
