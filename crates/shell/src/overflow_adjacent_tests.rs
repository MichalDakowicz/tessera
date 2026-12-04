//! More reservation and row order when the bar has adjacent grids.

use super::base;
use crate::layout::{compute_with_overflow, is_horizontal, thickness, LayoutIn};
use crate::{Anchor, Edge, Kind};

const LEADING: [usize; 3] = [9, 2, 7];
const TRAILING: [usize; 3] = [8, 1, 5];
const MIDDLE: [Kind; 4] = [Kind::Pin(0), Kind::Pin(1), Kind::Win(0), Kind::Win(1)];

#[test]
fn adjacent_overflow_fits_on_every_edge_and_at_each_dpi() {
    for edge in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right] {
        for anchor in [Anchor::Left, Anchor::Center] {
            for dpi in [96, 120, 144] {
                for (show_start, show_clock, spacing) in [(true, true, 4), (false, false, 0), (true, false, 16)] {
                    let mut i = LayoutIn {
                        edge,
                        anchor,
                        dpi,
                        show_start,
                        show_clock,
                        spacing,
                        pins: 2,
                        wins: 2,
                        labels: true,
                        titles: vec![0, 60, 300, 30],
                        ..base()
                    };
                    for len in 0..1200 {
                        let breadth = thickness(i.icon, dpi);
                        (i.w, i.h) = if is_horizontal(edge) { (len, breadth) } else { (breadth, len) };
                        for leading in [0, 1, 3] {
                            for trailing in [0, 1, 3] {
                                check(&i, len, &LEADING[..leading], &TRAILING[..trailing]);
                            }
                        }
                    }
                }
            }
        }
    }
}

fn check(i: &LayoutIn, len: i32, leading: &[usize], trailing: &[usize]) {
    let px = |dip: i32| dip * i.dpi as i32 / 96;
    let horiz = is_horizontal(i.edge);
    let clock_len = if i.show_clock { px(if horiz { 100 } else { 48 }).min(len) } else { 0 };
    let pad = px(12);
    let cell = px(44);
    let gap = px(i.spacing);
    let region_gap = gap.max(px(8));
    let avail = len - clock_len - 2 * pad;
    let start = usize::from(i.show_start && avail >= cell);
    let fits = |l, m, t| minimum([start, l, m, t], cell, gap, region_gap) <= avail;
    let all_fit = fits(leading.len(), MIDDLE.len(), trailing.len());
    let more = !all_fit && fits(0, 1, 0);
    let (l, m, t) = if all_fit {
        (leading.len(), MIDDLE.len(), trailing.len())
    } else if more {
        let t = (0..=trailing.len()).rev().find(|&t| fits(0, 1, t)).unwrap();
        let l = (0..=leading.len()).rev().find(|&l| fits(l, 1, t)).unwrap();
        let m = (0..=MIDDLE.len()).rev().find(|&m| fits(l, m + 1, t)).unwrap();
        (l, m, t)
    } else {
        (0, 0, 0)
    };
    let (buttons, hidden) = compute_with_overflow(i, leading, trailing);
    let split = trailing.len() - t;
    let expected = (start > 0)
        .then_some(Kind::Start)
        .into_iter()
        .chain(grids(&leading[..l]))
        .chain(MIDDLE[..m].iter().copied())
        .chain(more.then_some(Kind::Overflow))
        .chain(grids(&trailing[split..]))
        .chain(i.show_clock.then_some(Kind::Clock));
    let rows = grids(&leading[l..]).chain(MIDDLE[m..].iter().copied()).chain(grids(&trailing[..split]));
    let context = (i.edge, i.anchor, i.dpi, len, leading, trailing);
    assert!(buttons.iter().map(|b| b.kind).eq(expected), "{context:?}");
    assert!(hidden.eq(rows), "{context:?}");

    let mut end = pad;
    for b in &buttons[..buttons.len() - usize::from(i.show_clock)] {
        let (lo, hi) = if horiz { (b.r.left, b.r.right) } else { (b.r.top, b.r.bottom) };
        assert!(end <= lo && hi >= lo + cell && hi <= len - clock_len - pad, "{context:?}: {b:?}");
        assert!(!more || hi - lo == cell, "{context:?}: {b:?}");
        end = hi;
    }
    if i.show_clock {
        let r = buttons.last().unwrap().r;
        assert_eq!(if horiz { (r.left, r.right) } else { (r.top, r.bottom) }, (len - clock_len, len));
    }
}

fn grids(indices: &[usize]) -> impl Iterator<Item = Kind> + '_ {
    indices.iter().copied().map(Kind::Grid)
}

fn minimum(regions: [usize; 4], cell: i32, gap: i32, region_gap: i32) -> i32 {
    let mut len = 0;
    let mut previous = 0;
    for (region, count) in regions.into_iter().enumerate().filter(|&(_, count)| count > 0) {
        if len > 0 {
            len += if previous == 0 { gap } else { region_gap };
        }
        len += count as i32 * cell + (count as i32 - 1) * gap;
        previous = region;
    }
    len
}

#[test]
fn a_bar_with_only_grids_charges_no_middle_gap_until_more_appears() {
    // At 120 px both grids fit with one region gap. One pixel less reserves More,
    // but neither grid fits beside it, so both move into the list.
    let mut i = LayoutIn { show_start: false, show_clock: false, pins: 0, wins: 0, w: 120, ..base() };
    let leading = [9];
    let trailing = [8];
    let (buttons, hidden) = compute_with_overflow(&i, &leading, &trailing);
    assert!(buttons.iter().map(|b| b.kind).eq([Kind::Grid(9), Kind::Grid(8)]));
    assert_eq!(hidden.count(), 0);

    i.w -= 1;
    let (buttons, hidden) = compute_with_overflow(&i, &leading, &trailing);
    assert!(buttons.iter().map(|b| b.kind).eq([Kind::Overflow]));
    assert!(hidden.eq([Kind::Grid(9), Kind::Grid(8)]));
}
