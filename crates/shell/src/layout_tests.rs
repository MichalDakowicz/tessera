//! Bar geometry tests for `layout::compute`.

use super::*;

pub(crate) fn base() -> LayoutIn {
    LayoutIn {
        edge: Edge::Bottom,
        w: 1000,
        h: 48,
        dpi: 96,
        icon: 24,
        spacing: 4,
        show_start: true,
        show_clock: true,
        anchor: Anchor::Left,
        pins: 2,
        wins: 1,
        labels: false,
        label_width: 160,
        // Idle pins; the window title is 60 px wide.
        titles: vec![0, 0, 60],
        status: StatusMask::EMPTY,
    }
}

/// (left, top, right, bottom) of each button.
pub(crate) fn rects(v: &[Btn]) -> Vec<(i32, i32, i32, i32)> {
    v.iter().map(|b| (b.r.left, b.r.top, b.r.right, b.r.bottom)).collect()
}

#[test]
fn defaults_geometry() {
    assert_eq!(thickness(24, 96), 48);
    let v = compute(&base());
    assert_eq!(
        rects(&v),
        [(12, 0, 56, 48), (60, 0, 104, 48), (108, 0, 152, 48), (156, 0, 200, 48), (900, 0, 1000, 48)]
    );
    assert!(v[0].kind == Kind::Start && v[1].kind == Kind::Pin(0) && v[3].kind == Kind::Win(0));
    assert!(v[4].kind == Kind::Clock);
}

#[test]
fn dpi_scales() {
    let v = compute(&LayoutIn { dpi: 144, h: 72, ..base() });
    assert_eq!(rects(&v)[0], (18, 0, 84, 72));
    assert_eq!(thickness(24, 144), 72);
    assert_eq!(rects(&v)[4].2 - rects(&v)[4].0, 150);
}

#[test]
fn hide_start() {
    let v = compute(&LayoutIn { show_start: false, ..base() });
    assert!(v.iter().all(|b| b.kind != Kind::Start));
    assert_eq!(rects(&v)[0], (12, 0, 56, 48));
    assert!(v[0].kind == Kind::Pin(0));
}

#[test]
fn hide_clock_frees_space() {
    let v = compute(&LayoutIn { show_clock: false, anchor: Anchor::Center, wins: 0, pins: 3, ..base() });
    assert!(v.iter().all(|b| b.kind != Kind::Clock));
    // 4 buttons: 4*44+3*4 = 188, centred in the full 1000 px.
    assert_eq!(v[0].r.left, (1000 - 188) / 2);
    let nothing = compute(&LayoutIn { show_start: false, show_clock: false, pins: 0, wins: 0, ..base() });
    assert!(nothing.is_empty());
}

#[test]
fn centred_anchor() {
    let v = compute(&LayoutIn { anchor: Anchor::Center, ..base() });
    // 4 buttons: 188 px, centred in 1000.
    assert_eq!(v[0].r.left, 406);
    // Narrow bar: pushed left so it never runs under the clock.
    let n = compute(&LayoutIn { anchor: Anchor::Center, w: 320, ..base() });
    assert_eq!(n[0].r.left, 320 - 100 - 188 - 12);
    // A bar the clock fills shows only the clock: no button is drawn under it.
    let tiny = compute(&LayoutIn { anchor: Anchor::Center, w: 100, ..base() });
    assert_eq!(rects(&tiny), [(0, 0, 100, 48)]);
}

#[test]
fn vertical_edges() {
    for edge in [Edge::Left, Edge::Right] {
        let v = compute(&LayoutIn { edge, w: 48, h: 800, anchor: Anchor::Center, ..base() });
        assert_eq!(
            rects(&v),
            [(0, 12, 48, 56), (0, 60, 48, 104), (0, 108, 48, 152), (0, 156, 48, 200), (0, 752, 48, 800)]
        );
    }
}

#[test]
fn spacing_zero_and_sixteen() {
    let v = compute(&LayoutIn { spacing: 0, ..base() });
    assert_eq!(rects(&v)[..4], [(12, 0, 56, 48), (56, 0, 100, 48), (100, 0, 144, 48), (144, 0, 188, 48)]);
    let v = compute(&LayoutIn { spacing: 16, ..base() });
    assert_eq!(rects(&v)[..3], [(12, 0, 56, 48), (72, 0, 116, 48), (132, 0, 176, 48)]);
}

#[test]
fn icon_16_and_64() {
    assert_eq!(thickness(16, 96), 40);
    let v = compute(&LayoutIn { icon: 16, h: 40, ..base() });
    assert_eq!(rects(&v)[..2], [(12, 0, 48, 40), (52, 0, 88, 40)]);
    assert_eq!(thickness(64, 96), 88);
    let v = compute(&LayoutIn { icon: 64, h: 88, ..base() });
    assert_eq!(rects(&v)[..2], [(12, 0, 96, 88), (100, 0, 184, 88)]);
    let v = compute(&LayoutIn { icon: 64, edge: Edge::Right, w: 88, h: 800, ..base() });
    assert_eq!(rects(&v)[4], (0, 712, 88, 800));
}

fn each_layout(mut check: impl FnMut(LayoutIn)) {
    for edge in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right] {
        for anchor in [Anchor::Left, Anchor::Center] {
            for (show_start, show_clock) in [(true, true), (true, false), (false, true), (false, false)] {
                for dpi in [96, 120, 144] {
                    check(LayoutIn { edge, anchor, show_start, show_clock, dpi, ..base() });
                }
            }
        }
    }
}

fn client(i: &mut LayoutIn, len: i32) {
    let breadth = thickness(i.icon, i.dpi);
    (i.w, i.h) = if is_horizontal(i.edge) { (len, breadth) } else { (breadth, len) };
}

fn axis(i: &LayoutIn, b: &Btn) -> (i32, i32) {
    if is_horizontal(i.edge) {
        (b.r.left, b.r.right)
    } else {
        (b.r.top, b.r.bottom)
    }
}

#[test]
fn adjacent_regions_on_every_edge_and_anchor() {
    each_layout(|mut i| {
        client(&mut i, 1000);
        let px = |dip| scale(dip, i.dpi);
        let clock_start = 1000 - if i.show_clock { px(if is_horizontal(i.edge) { 100 } else { 48 }) } else { 0 };
        for n in [0, 1, 3] {
            for m in [0, 1, 3] {
                let leading = &[3, 5, 6][..n];
                let trailing = &[1, 4, 8][..m];
                let v = compute_adjacent(&i, leading, trailing);
                let front = i.show_start as usize + n;
                let mid_end = front + 3;
                let kinds = i
                    .show_start
                    .then_some(Kind::Start)
                    .into_iter()
                    .chain(leading.iter().copied().map(Kind::Grid))
                    .chain([Kind::Pin(0), Kind::Pin(1), Kind::Win(0)])
                    .chain(trailing.iter().copied().map(Kind::Grid))
                    .chain(i.show_clock.then_some(Kind::Clock));
                assert!(v.iter().map(|b| b.kind).eq(kinds));

                let (tray, clock) = v[mid_end..].split_at(m);
                let tray_start = clock_start - px(12) - m as i32 * px(44) - m.saturating_sub(1) as i32 * px(4);
                let block_len =
                    mid_end as i32 * px(44) + (mid_end as i32 - 1) * px(4) + if n > 0 { px(8) - px(4) } else { 0 };
                let middle_limit = tray_start - if m > 0 { px(8) } else { 0 };
                let mut pos = if is_horizontal(i.edge) && i.anchor == Anchor::Center {
                    ((1000 - block_len) / 2).min(middle_limit - block_len)
                } else {
                    px(12)
                };
                for (j, b) in v[..mid_end].iter().enumerate() {
                    assert_eq!(axis(&i, b), (pos, pos + px(44)));
                    pos += px(44) + if n > 0 && j + 1 == front { px(8) } else { px(4) };
                }
                for (j, b) in tray.iter().enumerate() {
                    let pos = tray_start + j as i32 * (px(44) + px(4));
                    assert_eq!(axis(&i, b), (pos, pos + px(44)));
                }
                if let [b] = clock {
                    assert_eq!(axis(&i, b), (clock_start, 1000));
                }
            }
        }
    });
}

#[test]
fn omitted_middle_leaves_one_gap_between_neighbors() {
    let i = LayoutIn { w: 130, anchor: Anchor::Center, show_clock: false, pins: 0, wins: 0, ..base() };
    let v = compute_adjacent(&i, &[], &[2]);
    assert_eq!(rects(&v), [(26, 0, 70, 48), (74, 0, 118, 48)]);

    let i = LayoutIn { w: 120, show_start: false, ..i };
    let v = compute_adjacent(&i, &[1], &[2]);
    assert_eq!(rects(&v), [(12, 0, 56, 48), (64, 0, 108, 48)]);
}

#[test]
fn tray_grid_stays_aligned_as_middle_changes() {
    let i = LayoutIn { spacing: 16, anchor: Anchor::Center, ..base() };
    let a = compute_adjacent(&i, &[7], &[4]);
    assert_eq!(a[2].r.left - a[1].r.right, 16);
    let b = compute_adjacent(&LayoutIn { wins: 0, ..i }, &[7], &[4]);
    assert_eq!(a[a.len() - 2].r, b[b.len() - 2].r);
    assert!(a[0].r.left < b[0].r.left);
}

#[test]
fn tiny_client_keeps_cells_disjoint_and_inside() {
    each_layout(|mut i| {
        i.labels = true;
        for len in 0..400 {
            client(&mut i, len);
            for grids in [0, 3] {
                let v = compute_adjacent(&i, &[0, 1, 2][..grids], &[3, 4, 5][..grids]);
                let mut end = 0;
                for b in &v {
                    let (lo, hi) = axis(&i, b);
                    assert!(end <= lo && lo <= hi && hi <= len, "{:?} {} {len}: {b:?}", i.edge, i.dpi);
                    end = hi;
                }
            }
        }
    });
}
