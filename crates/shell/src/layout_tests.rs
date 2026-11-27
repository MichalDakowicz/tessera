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
