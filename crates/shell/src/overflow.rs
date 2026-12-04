//! Fitting bar buttons into the space between Start and the clock: titled buttons shrink
//! first, then the buttons that still do not fit move into an overflow slot.

/// How the buttons fit, from `fit`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Fit {
    /// Longest a button may be along the bar; each is the shorter of this and its own length.
    /// Equal to the icon length when titles are dropped.
    pub cap: i32,
    /// Buttons shown, counted from the first; the rest are hidden.
    pub shown: usize,
    /// The last visible slot is the overflow button that lists the hidden ones.
    pub overflow: bool,
}

pub(crate) fn icon_slots(avail: i32, bw: i32, gap: i32) -> usize {
    if avail < bw {
        0
    } else {
        ((avail + gap) / (bw + gap)) as usize
    }
}

/// More already fits in the middle. Count the icons that can precede it.
pub(crate) fn fit_reserved(n: usize, bw: i32, gap: i32, avail: i32) -> Fit {
    let shown = n.min(icon_slots(avail - bw - gap, bw, gap));
    Fit { cap: bw, shown, overflow: true }
}

/// Fit `n` buttons into `avail` px. `len(j)` is the length button `j` wants: `bw` for an
/// icon-only button, more for a titled one (at most its preferred length).
///
/// Titled buttons shrink equally: all are cut to one common cap, as long as it fits and is at
/// least `min_label`, the shortest length still worth a title. Below that every title drops and
/// buttons are `bw`. If icon-only buttons still do not fit, as many slots as fit are used and
/// the last one becomes the overflow button.
pub(crate) fn fit(n: usize, len: impl Fn(usize) -> i32, bw: i32, min_label: i32, gap: i32, avail: i32) -> Fit {
    if n == 0 {
        return Fit { cap: bw, shown: 0, overflow: false };
    }
    let gaps = (n as i32 - 1) * gap;
    let need = |cap: i32| (0..n).map(|j| len(j).clamp(bw, cap)).sum::<i32>() + gaps;
    let top = (0..n).map(&len).max().unwrap_or(bw).max(bw);
    if need(top) <= avail {
        return Fit { cap: top, shown: n, overflow: false };
    }
    let lo = min_label.max(bw + 1);
    if lo < top && need(lo) <= avail {
        // The longest cap that fits: `lo` does, `hi` does not.
        let (mut lo, mut hi) = (lo, top);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if need(mid) <= avail {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        return Fit { cap: lo, shown: n, overflow: false };
    }
    if need(bw) <= avail {
        return Fit { cap: bw, shown: n, overflow: false };
    }
    if avail < bw {
        Fit { cap: bw, shown: 0, overflow: false }
    } else {
        fit_reserved(n, bw, gap, avail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lengths: two icons, then three titles at 160 px.
    fn three(j: usize) -> i32 {
        if j < 2 {
            44
        } else {
            160
        }
    }

    #[test]
    fn everything_fits_at_full_length() {
        // 2 icon + 3 labelled: 2*44 + 3*160 + 4*4 = 584.
        assert_eq!(fit(5, three, 44, 74, 4, 584), Fit { cap: 160, shown: 5, overflow: false });
    }

    #[test]
    fn labels_shrink_equally_before_overflow() {
        // 400 px: (400 - 88 - 16) / 3 = 98 each.
        assert_eq!(fit(5, three, 44, 74, 4, 400), Fit { cap: 98, shown: 5, overflow: false });
        // Too little for a title: icon-only, still no overflow (5*44 + 16 = 236).
        assert_eq!(fit(5, three, 44, 74, 4, 300), Fit { cap: 44, shown: 5, overflow: false });
        assert_eq!(fit(5, three, 44, 74, 4, 236), Fit { cap: 44, shown: 5, overflow: false });
    }

    #[test]
    fn short_titles_keep_their_length_while_long_ones_shrink() {
        // Buttons of 104, 144 and 184 px in 300 px (292 after gaps): all three cut to 97.
        let len = |j: usize| [104, 144, 184][j];
        assert_eq!(fit(3, len, 44, 74, 4, 300), Fit { cap: 97, shown: 3, overflow: false });
        // Room for the two shorter ones whole: only the longest is cut, to 160.
        assert_eq!(fit(3, len, 44, 74, 4, 104 + 144 + 160 + 8), Fit { cap: 160, shown: 3, overflow: false });
        // Below the minimum every title drops at once.
        assert_eq!(fit(3, len, 44, 74, 4, 3 * 73 + 8), Fit { cap: 44, shown: 3, overflow: false });
    }

    #[test]
    fn overflow_exactly_when_icons_do_not_fit() {
        // 235 px: one short of five icons. Slots = (235 + 4) / 48 = 4, so 3 shown + overflow.
        assert_eq!(fit(5, three, 44, 74, 4, 235), Fit { cap: 44, shown: 3, overflow: true });
        assert_eq!(fit(5, |_| 44, 44, 44, 4, 235), Fit { cap: 44, shown: 3, overflow: true });
        // Less than one icon: nothing at all.
        assert_eq!(fit(5, |_| 44, 44, 44, 4, 43), Fit { cap: 44, shown: 0, overflow: false });
        assert_eq!(fit(0, |_| 44, 44, 44, 4, 10), Fit { cap: 44, shown: 0, overflow: false });
    }
}

#[cfg(test)]
#[path = "overflow_tests.rs"]
mod bar_tests;
