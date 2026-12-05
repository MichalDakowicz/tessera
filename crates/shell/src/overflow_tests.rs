//! Whole-bar layouts through `layout::compute`: titles, shrinking and the overflow slot.

use crate::layout::tests::{base, rects};
use crate::layout::{compute, LayoutIn};
use crate::{Anchor, Edge, Kind};

#[path = "overflow_adjacent_tests.rs"]
mod adjacent;

fn titled(w: i32) -> LayoutIn {
    // The second pin runs; it and both windows have 60 px titles.
    LayoutIn { w, labels: true, pins: 2, titles: vec![0, 60, 60, 60], wins: 2, ..base() }
}

#[test]
fn labels_width_cap() {
    let v = compute(&titled(1000));
    // Start and the idle pin stay icons; the running pin and the windows get 160 px.
    assert_eq!(
        rects(&v),
        [
            (12, 0, 56, 48),
            (60, 0, 104, 48),
            (108, 0, 268, 48),
            (272, 0, 432, 48),
            (436, 0, 596, 48),
            (900, 0, 1000, 48)
        ]
    );
    assert_eq!(v.iter().map(|b| b.label).collect::<Vec<_>>(), [false, false, true, true, true, false]);
    // The cap is DPI scaled: 320 px at 144 dpi is 480 px.
    let v = compute(&LayoutIn { dpi: 144, h: 72, label_width: 320, ..titled(3000) });
    assert_eq!(v[3].r.right - v[3].r.left, 480);
    // Icons mode ignores the width.
    let v = compute(&LayoutIn { labels: false, ..titled(1000) });
    assert!(v.iter().all(|b| !b.label) && v[3].r.right - v[3].r.left == 44);
}

#[test]
fn shrink_to_icon_only_before_overflow() {
    // 500 px: 376 px free, the three titled buttons share it equally at 90 px.
    let v = compute(&titled(500));
    let widths: Vec<i32> = v.iter().map(|b| b.r.right - b.r.left).collect();
    assert_eq!(widths, [44, 44, 90, 90, 90, 100]);
    assert!(v.iter().all(|b| b.kind != Kind::Overflow));
    // 400 px: too narrow for titles, every button is an icon and all still fit.
    let v = compute(&titled(400));
    assert!(v.iter().all(|b| !b.label && b.kind != Kind::Overflow));
    assert_eq!(v.len(), 6);
}

#[test]
fn overflow_slot_exactly_when_icons_do_not_fit() {
    // Four icons need 188 px; the bar gives w - 100 (clock) - 24 (pads).
    let fits = compute(&LayoutIn { w: 312, ..base() });
    assert_eq!(
        fits.iter().map(|b| b.kind).collect::<Vec<_>>(),
        [Kind::Start, Kind::Pin(0), Kind::Pin(1), Kind::Win(0), Kind::Clock]
    );
    let over = compute(&LayoutIn { w: 311, ..base() });
    assert_eq!(
        over.iter().map(|b| b.kind).collect::<Vec<_>>(),
        [Kind::Start, Kind::Pin(0), Kind::Overflow, Kind::Clock]
    );
    assert_eq!(rects(&over)[2], (108, 0, 152, 48));
    // Titles alone never cause overflow: at 312 px they drop and the icons fit.
    let t = compute(&LayoutIn { w: 312, labels: true, ..base() });
    assert!(t.iter().all(|b| !b.label && b.kind != Kind::Overflow) && t.len() == 5);
}

#[test]
fn nothing_intersects_the_clock() {
    for edge in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right] {
        let horiz = matches!(edge, Edge::Bottom | Edge::Top);
        for anchor in [Anchor::Left, Anchor::Center] {
            for labels in [false, true] {
                for len in 0..1200 {
                    let (w, h) = if horiz { (len, 48) } else { (48, len) };
                    let i = LayoutIn {
                        edge,
                        anchor,
                        labels,
                        w,
                        h,
                        pins: 3,
                        titles: vec![50, 0, 50, 80, 120, 300, 10],
                        wins: 4,
                        ..base()
                    };
                    check(&i, len, horiz);
                }
            }
        }
    }
}

/// Buttons sit in order between the pad and one pad before the clock, are a prefix of the
/// full sequence, and an overflow slot is there exactly when something is hidden.
fn check(i: &LayoutIn, len: i32, horiz: bool) {
    let v = compute(i);
    let span = |r: &crate::RECT| if horiz { (r.left, r.right) } else { (r.top, r.bottom) };
    let clock = v.last().unwrap();
    assert!(clock.kind == Kind::Clock);
    let (c0, _) = span(&clock.r);
    let mut prev = 12;
    let mut kinds = vec![];
    for b in &v[..v.len() - 1] {
        let (a, z) = span(&b.r);
        assert!(a >= prev && z <= c0 - 12, "{len}: {:?} {a}..{z} clock {c0}", b.kind);
        prev = z;
        kinds.push(b.kind);
    }
    let all: Vec<Kind> =
        [Kind::Start].into_iter().chain((0..i.pins).map(Kind::Pin)).chain((0..i.wins).map(Kind::Win)).collect();
    let overflow = kinds.last() == Some(&Kind::Overflow);
    let shown = kinds.len() - overflow as usize;
    assert_eq!(kinds[..shown], all[..shown]);
    // Start stays whenever the space between the pads can hold it.
    let clock = if horiz { 100 } else { 48 };
    let start_fits = len - clock - 24 >= 44;
    assert_eq!(kinds.first() == Some(&Kind::Start), start_fits, "{len}");
    // Overflow exactly when something is hidden and a slot is left after Start for it.
    assert_eq!(overflow, shown < all.len() && kinds.len() > start_fits as usize, "{len}");
    assert!(!overflow || kinds.len() >= 2);
}

#[test]
fn start_never_overflows() {
    // Room for Start and one more slot: Start stays, the overflow slot takes the other.
    let v = compute(&LayoutIn { w: 100 + 24 + 44 + 4 + 44, ..base() });
    assert_eq!(v.iter().map(|b| b.kind).collect::<Vec<_>>(), [Kind::Start, Kind::Overflow, Kind::Clock]);
    // Room for Start alone: Start, nothing else.
    let v = compute(&LayoutIn { w: 100 + 24 + 44, ..base() });
    assert_eq!(v.iter().map(|b| b.kind).collect::<Vec<_>>(), [Kind::Start, Kind::Clock]);
}

#[test]
fn vertical_titles_run_down_the_bar_and_keep_it_thin() {
    let v = compute(&LayoutIn { edge: Edge::Left, w: 48, h: 800, ..titled(48) });
    // A 60 px title adds 60 - 4 + 8 px below the icon cell (the end keeps clear of a stacked
    // front plate); nothing gets wider than the bar.
    assert_eq!(
        rects(&v)[..5],
        [(0, 12, 48, 56), (0, 60, 48, 104), (0, 108, 48, 216), (0, 220, 48, 328), (0, 332, 48, 440)]
    );
    assert!(v[2].label && !v[1].label);
    assert!(v.iter().all(|b| b.r.left == 0 && b.r.right == 48));
    // Each button is as long as its own title, capped at the label width.
    let long = LayoutIn { edge: Edge::Right, w: 48, h: 2000, titles: vec![0, 500, 30, 500], ..titled(48) };
    let lens = |v: &[crate::Btn]| v.iter().map(|b| b.r.bottom - b.r.top).collect::<Vec<_>>();
    assert_eq!(lens(&compute(&long))[..5], [44, 44, 160, 78, 160]);
    // The cap and the padding scale with DPI; the measured title does not.
    let v = compute(&LayoutIn { dpi: 144, w: 72, h: 3000, ..long });
    assert_eq!(lens(&v)[..5], [66, 66, 240, 102, 240]);
}

#[test]
fn vertical_titles_shrink_then_drop_then_overflow() {
    // Three 100 px titles want 148 px each; after Start the rest needs 44 + 3 * 148 + 12.
    let at = |h: i32| {
        let v = compute(&LayoutIn { edge: Edge::Left, w: 48, h, titles: vec![0, 100, 100, 100], ..titled(48) });
        v.iter().map(|b| (b.kind, b.r.bottom - b.r.top, b.label)).collect::<Vec<_>>()
    };
    let lens = |h: i32| at(h).iter().map(|x| x.1).collect::<Vec<_>>();
    // h - 48 (clock) - 24 (pads) - 48 (Start) is left for the rest.
    assert_eq!(lens(620), [44, 44, 148, 148, 148, 48]);
    assert_eq!(lens(619)[2..5], [147, 147, 147]);
    // 100 px less: the three titles share the cut equally.
    assert_eq!(lens(520), [44, 44, 114, 114, 114, 48]);
    // Down to the 74 px minimum, then every title drops and the icons still fit.
    assert_eq!(lens(398), [44, 44, 74, 74, 74, 48]);
    assert_eq!(lens(397), [44, 44, 44, 44, 44, 48]);
    assert!(at(397).iter().all(|x| !x.2 && x.0 != Kind::Overflow));
    // Only when the icons do not fit does the overflow slot appear.
    assert!(at(308).iter().all(|x| x.0 != Kind::Overflow));
    assert!(at(307).iter().any(|x| x.0 == Kind::Overflow));
}

#[test]
fn centred_anchor_with_overflow() {
    // Two icons and the overflow slot (140 px) end exactly one pad before the clock.
    let v = compute(&LayoutIn { w: 311, anchor: Anchor::Center, ..base() });
    assert_eq!(v[0].r.left, 59);
    assert_eq!(v[2].kind, Kind::Overflow);
    assert_eq!(v[2].r.right, 311 - 100 - 12);
    // Titled and centred in a wide bar: 584 px centred in 1000.
    let v = compute(&LayoutIn { anchor: Anchor::Center, ..titled(1000) });
    assert_eq!(v[0].r.left, 208);
}
