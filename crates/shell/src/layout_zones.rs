//! Space reservations along the visible bar's reading axis.

use super::{scale, LayoutIn};

// The status cluster will reserve space here, immediately before the clock.
const STATUS_LEN: i32 = 0;

pub(super) struct Zones {
    pub start: bool,
    pub leading: usize,
    pub trailing: usize,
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
        let count = |n: usize, avail: i32| {
            if avail < bw {
                0
            } else {
                n.min(((avail + gap) / (bw + gap)) as usize)
            }
        };
        let len = |n: usize| n as i32 * bw + (n as i32 - 1).max(0) * gap;

        // Bound both regions for tiny bars. More's shared reservation is a separate fit step.
        let trailing = count(trailing, end - pad - start_len - after_start);
        let tray_pos = end - len(trailing);
        let middle_end = tray_pos - if trailing > 0 { region_gap } else { 0 };
        let leading = count(leading, middle_end - pad - start_len - after_start);
        let leading_len = start_len + if leading > 0 { after_start + len(leading) } else { 0 };
        let middle_offset = leading_len + if leading > 0 { region_gap } else { after_start };
        let middle_avail = middle_end - pad - middle_offset;

        Self { start, leading, trailing, tray_pos, middle_offset, middle_avail, pad, gap, region_gap, leading_len }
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
