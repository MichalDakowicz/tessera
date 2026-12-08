//! Status cluster geometry: `place` on its own, then through the whole bar layout.

use super::*;
use crate::layout::tests::{base, rects};
use crate::layout::{compute, compute_adjacent, compute_with_overflow, LayoutIn};
use crate::state::{Btn, Kind};
use tessera_core::{Anchor, Edge};

use StatusItem::{Battery, Network, Notifications, Volume};

const ALL: StatusMask = StatusMask::EMPTY.with(Volume).with(Network).with(Battery).with(Notifications);

fn statuses(v: &[Btn]) -> Vec<StatusItem> {
    v.iter().filter_map(|b| if let Kind::Status(item) = b.kind { Some(item) } else { None }).collect()
}

#[test]
fn mask_keeps_cluster_order() {
    let m = StatusMask::EMPTY.with(Notifications).with(Volume).with(Battery);
    assert_eq!(m.items().collect::<Vec<_>>(), [Volume, Battery, Notifications]);
    assert_eq!((m.len(), m.has(Network)), (3, false));
    assert_eq!(m.last(2).items().collect::<Vec<_>>(), [Battery, Notifications]);
    assert_eq!(m.last(9), m);
    assert_eq!(StatusMask::EMPTY.len(), 0);
}

#[test]
fn packs_against_the_clock_or_the_trailing_pad() {
    // Four 32 px cells with 2 px gaps end 4 px before a clock at 900.
    let r = place(ALL, 1000, 900, true, 96);
    assert_eq!((r.begin, r.cell, r.gap, r.shown), (762, 32, 2, ALL));
    assert_eq!(r.cells().map(|(_, p)| p).collect::<Vec<_>>(), [762, 796, 830, 864]);
    // Without the clock the cluster ends at the 12 px pad.
    assert_eq!(place(ALL, 1000, 1000, false, 96).begin, 988 - 134);
    // One item: one cell, no gaps.
    let one = StatusMask::EMPTY.with(Network);
    assert_eq!(place(one, 1000, 900, true, 96), Run { begin: 864, cell: 32, gap: 2, shown: one });
    // Nothing wanted: the reservation starts at the clock (or bar end).
    assert_eq!(place(StatusMask::EMPTY, 1000, 900, true, 96).begin, 900);
    assert_eq!(place(StatusMask::EMPTY, 1000, 1000, false, 96).begin, 1000);
}

#[test]
fn scales_once_at_the_bar_dpi() {
    let r = place(ALL, 1500, 1350, true, 144);
    assert_eq!((r.cell, r.gap), (48, 3));
    assert_eq!(r.begin, 1350 - 6 - 4 * 48 - 3 * 3);
    let r = place(ALL, 1250, 1125, true, 120);
    assert_eq!((r.cell, r.gap, r.begin), (40, 2, 1125 - 5 - 4 * 40 - 3 * 2));
}

#[test]
fn short_bars_drop_gaps_then_shrink_then_omit_leading_cells() {
    // The budget is `total - 24` with the clock hidden.
    let at = |budget: i32| place(ALL, budget + 24, budget + 24, false, 96);
    assert_eq!((at(134).cell, at(134).gap), (32, 2));
    assert_eq!((at(133).cell, at(133).gap, at(133).shown), (32, 0, ALL));
    assert_eq!((at(100).cell, at(100).gap, at(100).shown), (25, 0, ALL));
    assert_eq!((at(96).cell, at(96).shown), (24, ALL));
    // Below four minimum cells the leading cell goes first; the rest grow back.
    let three = at(95);
    assert_eq!((three.cell, three.gap), (31, 0));
    assert_eq!(three.shown.items().collect::<Vec<_>>(), [Network, Battery, Notifications]);
    assert_eq!(at(24).shown.items().collect::<Vec<_>>(), [Notifications]);
    assert_eq!((at(23).shown, at(23).begin), (StatusMask::EMPTY, 23 + 24));
    // Cells stay inside the pads.
    for budget in 0..200 {
        let r = at(budget);
        let len = r.shown.len() as i32;
        if len > 0 {
            assert!(r.begin >= 12 && r.begin + len * r.cell + (len - 1) * r.gap == budget + 12, "{budget}");
        }
    }
}

#[test]
fn bar_layout_puts_status_between_the_middle_and_the_clock() {
    let v = compute(&LayoutIn { status: ALL, ..base() });
    assert_eq!(statuses(&v), [Volume, Network, Battery, Notifications]);
    let r = rects(&v);
    assert_eq!(
        &r[4..],
        [(762, 0, 794, 48), (796, 0, 828, 48), (830, 0, 862, 48), (864, 0, 896, 48), (900, 0, 1000, 48)]
    );
    // Empty mask: today's layout, unchanged.
    assert_eq!(compute(&LayoutIn { status: StatusMask::EMPTY, ..base() }), compute(&base()));
}

#[test]
fn side_bars_stack_status_above_the_clock() {
    for edge in [Edge::Left, Edge::Right] {
        let v = compute(&LayoutIn { edge, w: 48, h: 800, status: ALL, ..base() });
        let r = rects(&v);
        let n = r.len();
        assert_eq!(
            &r[n - 5..],
            [(0, 614, 48, 646), (0, 648, 48, 680), (0, 682, 48, 714), (0, 716, 48, 748), (0, 752, 48, 800)]
        );
    }
}

#[test]
fn centred_buttons_clamp_against_status() {
    let i = LayoutIn { anchor: Anchor::Center, w: 600, status: ALL, ..base() };
    let v = compute(&i);
    let last = v.iter().rfind(|b| matches!(b.kind, Kind::Win(_))).unwrap();
    assert_eq!(last.r.right, 362 - 12);
    // Without status the same bar centres freely.
    let free = compute(&LayoutIn { status: StatusMask::EMPTY, ..i });
    assert_eq!(free[0].r.left, (600 - 188) / 2);
}

#[test]
fn next_to_tray_grids_keep_the_pad_before_status() {
    let v = compute_adjacent(&LayoutIn { status: ALL, ..base() }, &[], &[5]);
    let grid = v.iter().find(|b| b.kind == Kind::Grid(5)).unwrap();
    assert_eq!(grid.r.right, 762 - 12);
}

/// Every length, edge and anchor: buttons stay in order without overlap, status cells are a
/// trailing run of the mask in cluster order, and More never lists a status item.
#[test]
fn status_never_overflows_into_more() {
    let half = StatusMask::EMPTY.with(Network).with(Notifications);
    for edge in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right] {
        let horiz = matches!(edge, Edge::Top | Edge::Bottom);
        for (anchor, show_clock, status) in
            [(Anchor::Left, true, ALL), (Anchor::Center, false, ALL), (Anchor::Left, false, half)]
        {
            for len in 0..900 {
                let (w, h) = if horiz { (len, 48) } else { (48, len) };
                let i = LayoutIn { edge, anchor, show_clock, status, w, h, pins: 3, wins: 4, ..base() };
                let (v, hidden) = compute_with_overflow(&i, &[0], &[1]);
                assert!(hidden.into_iter().all(|k| !matches!(k, Kind::Status(_))));
                let along = |b: &Btn| if horiz { (b.r.left, b.r.right) } else { (b.r.top, b.r.bottom) };
                assert!(v.windows(2).all(|p| along(&p[0]).1 <= along(&p[1]).0), "{edge:?} {len}");
                let shown = statuses(&v);
                let want: Vec<_> = status.items().collect();
                assert_eq!(&want[want.len() - shown.len()..], &shown[..], "{edge:?} {len}");
                if len >= 400 {
                    assert_eq!(shown, want, "{edge:?} {len}");
                }
            }
        }
    }
}
