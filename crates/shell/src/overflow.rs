//! Fitting bar buttons into the space between the bar start and the clock: labelled
//! buttons shrink first, then the buttons that still do not fit move into an overflow slot.

/// How the buttons fit, from `fit`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Fit {
    /// Length of a labelled button along the bar; equal to the icon length when titles are dropped.
    pub lw: i32,
    /// Buttons shown, counted from the first; the rest are hidden.
    pub shown: usize,
    /// The last visible slot is the overflow button that lists the hidden ones.
    pub overflow: bool,
}

/// Fit `n` buttons, `k` of them labelled, into `avail` px.
///
/// `bw` is an icon-only button, `full` a labelled one at its preferred length and `min_label`
/// the shortest length still worth a title. Labelled buttons shrink equally down to
/// `min_label`; below that they drop to `bw`. If icon-only buttons still do not fit, as many
/// slots as fit are used and the last one becomes the overflow button.
pub(crate) fn fit(n: usize, k: usize, bw: i32, full: i32, min_label: i32, gap: i32, avail: i32) -> Fit {
    let gaps = (n as i32 - 1).max(0) * gap;
    let need = |lw: i32| (n - k) as i32 * bw + k as i32 * lw + gaps;
    if n == 0 {
        return Fit { lw: bw, shown: 0, overflow: false };
    }
    if k > 0 && full > bw {
        if need(full) <= avail {
            return Fit { lw: full, shown: n, overflow: false };
        }
        let lw = (avail - (n - k) as i32 * bw - gaps) / k as i32;
        if lw >= min_label.max(bw + 1) {
            return Fit { lw: lw.min(full), shown: n, overflow: false };
        }
    }
    if need(bw) <= avail {
        return Fit { lw: bw, shown: n, overflow: false };
    }
    let slots = if avail < bw { 0 } else { ((avail + gap) / (bw + gap)) as usize };
    Fit { lw: bw, shown: slots.saturating_sub(1), overflow: slots > 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_fits_at_full_length() {
        // 2 icon + 3 labelled: 2*44 + 3*160 + 4*4 = 584.
        assert_eq!(fit(5, 3, 44, 160, 74, 4, 584), Fit { lw: 160, shown: 5, overflow: false });
    }

    #[test]
    fn labels_shrink_equally_before_overflow() {
        // 400 px: (400 - 88 - 16) / 3 = 98 each.
        assert_eq!(fit(5, 3, 44, 160, 74, 4, 400), Fit { lw: 98, shown: 5, overflow: false });
        // Too little for a title: icon-only, still no overflow (5*44 + 16 = 236).
        assert_eq!(fit(5, 3, 44, 160, 74, 4, 300), Fit { lw: 44, shown: 5, overflow: false });
        assert_eq!(fit(5, 3, 44, 160, 74, 4, 236), Fit { lw: 44, shown: 5, overflow: false });
    }

    #[test]
    fn overflow_exactly_when_icons_do_not_fit() {
        // 235 px: one short of five icons. Slots = (235 + 4) / 48 = 4, so 3 shown + overflow.
        assert_eq!(fit(5, 3, 44, 160, 74, 4, 235), Fit { lw: 44, shown: 3, overflow: true });
        assert_eq!(fit(5, 0, 44, 44, 44, 4, 235), Fit { lw: 44, shown: 3, overflow: true });
        // Less than one icon: nothing at all.
        assert_eq!(fit(5, 0, 44, 44, 44, 4, 43), Fit { lw: 44, shown: 0, overflow: false });
        assert_eq!(fit(0, 0, 44, 44, 44, 4, 10), Fit { lw: 44, shown: 0, overflow: false });
    }

    #[test]
    fn all_or_nothing_labels() {
        // Vertical bars: min_label == full, so a title is either whole or dropped.
        assert_eq!(fit(3, 2, 44, 58, 58, 4, 168), Fit { lw: 58, shown: 3, overflow: false });
        assert_eq!(fit(3, 2, 44, 58, 58, 4, 167), Fit { lw: 44, shown: 3, overflow: false });
    }

    // Whole-bar layouts through `layout::compute`.
    use crate::layout::tests::{base, rects};
    use crate::layout::{compute, LayoutIn};
    use crate::{Anchor, Edge, Kind};

    fn titled(w: i32) -> LayoutIn {
        LayoutIn { w, labels: true, pins: 2, pin_running: vec![false, true], wins: 2, ..base() }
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
                            pin_running: vec![true, false, true],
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
    fn vertical_titles_go_below_and_keep_the_bar_thin() {
        let v = compute(&LayoutIn { edge: Edge::Left, w: 48, h: 800, ..titled(48) });
        // Windows and the running pin grow 14 px taller; nothing gets wider than the bar.
        assert_eq!(
            rects(&v)[..5],
            [(0, 12, 48, 56), (0, 60, 48, 104), (0, 108, 48, 166), (0, 170, 48, 228), (0, 232, 48, 290)]
        );
        assert!(v[2].label && !v[1].label);
        assert!(v.iter().all(|b| b.r.left == 0 && b.r.right == 48));
        // Titles that do not fit are dropped whole, not squeezed.
        let v = compute(&LayoutIn { edge: Edge::Right, w: 48, h: 320, ..titled(48) });
        assert!(v.iter().all(|b| b.kind != Kind::Overflow) && v.len() == 6);
        assert!(v.iter().all(|b| !b.label));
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
}
