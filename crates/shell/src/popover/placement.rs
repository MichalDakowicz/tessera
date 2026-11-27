//! Placement in screen coordinates, with the app bar already reserved in the work area.

use tessera_core::{Anchor, Edge};
use windows::Win32::Foundation::RECT;

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    #[cfg_attr(not(test), expect(dead_code, reason = "wired in unit 4"))]
    Start(Anchor),
    #[cfg_attr(not(test), expect(dead_code, reason = "wired in unit 3"))]
    Flyout,
}

/// The 12 DIP gap is passed in pixels. The work-area edge on the bar side is
/// the inner edge of the app bar. The button only anchors flyouts along the bar.
/// An empty work area yields a zero-size rectangle at its origin.
#[cfg_attr(not(test), expect(dead_code, reason = "wired in unit 3"))]
pub(crate) fn place(kind: Kind, edge: Edge, work: RECT, button: RECT, w: i32, h: i32, gap: i32) -> RECT {
    if work.left >= work.right || work.top >= work.bottom {
        return RECT { right: work.left, bottom: work.top, ..work };
    }
    let (left, right) = inset(work.left, work.right, gap);
    let (top, bottom) = inset(work.top, work.bottom, gap);
    let w = w.clamp(0, right - left);
    let h = h.clamp(0, bottom - top);
    let along_bar = |lo, hi, button_lo, button_hi, size| match kind {
        Kind::Start(Anchor::Left) => lo,
        Kind::Start(Anchor::Center) => centred(lo, hi, size),
        Kind::Flyout => centred(button_lo, button_hi, size),
    };
    let (x, y) = match edge {
        Edge::Top => (along_bar(left, right, button.left, button.right, w), top),
        Edge::Bottom => (along_bar(left, right, button.left, button.right, w), bottom - h),
        Edge::Left => (left, along_bar(top, bottom, button.top, button.bottom, h)),
        Edge::Right => (right - w, along_bar(top, bottom, button.top, button.bottom, h)),
    };
    let left = x.clamp(left, right - w);
    let top = y.clamp(top, bottom - h);
    RECT { left, top, right: left + w, bottom: top + h }
}

fn inset(lo: i32, hi: i32, gap: i32) -> (i32, i32) {
    // On a cramped axis, leave at least one pixel if the work area has any room.
    let gap = gap.clamp(0, ((hi - lo).saturating_sub(1).max(0)) / 2);
    (lo + gap, hi - gap)
}

fn centred(lo: i32, hi: i32, size: i32) -> i32 {
    lo + (hi - lo - size).div_euclid(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::popover::Px;
    use tessera_core::WINDOWS;

    const WORK: RECT = rect(-500, 100, 500, 700);
    const BUTTON: RECT = rect(120, 160, 160, 200);

    const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn start_alignments_on_all_four_edges() {
        let cases = [
            (Edge::Top, Anchor::Left, rect(-488, 112, -288, 212)),
            (Edge::Top, Anchor::Center, rect(-100, 112, 100, 212)),
            (Edge::Bottom, Anchor::Left, rect(-488, 588, -288, 688)),
            (Edge::Bottom, Anchor::Center, rect(-100, 588, 100, 688)),
            (Edge::Left, Anchor::Left, rect(-488, 112, -288, 212)),
            (Edge::Left, Anchor::Center, rect(-488, 350, -288, 450)),
            (Edge::Right, Anchor::Left, rect(288, 112, 488, 212)),
            (Edge::Right, Anchor::Center, rect(288, 350, 488, 450)),
        ];
        for (edge, anchor, want) in cases {
            assert_eq!(place(Kind::Start(anchor), edge, WORK, BUTTON, 200, 100, 12), want, "{edge:?} {anchor:?}");
        }
    }

    #[test]
    fn flyouts_centre_on_the_button_along_the_bar() {
        let cases = [
            (Edge::Top, rect(40, 112, 240, 212)),
            (Edge::Bottom, rect(40, 588, 240, 688)),
            (Edge::Left, rect(-488, 130, -288, 230)),
            (Edge::Right, rect(288, 130, 488, 230)),
        ];
        for (edge, want) in cases {
            assert_eq!(place(Kind::Flyout, edge, WORK, BUTTON, 200, 100, 12), want, "{edge:?}");
        }
    }

    #[test]
    fn clamps_oversized_windows_and_buttons_near_either_end() {
        let oversized = place(Kind::Start(Anchor::Center), Edge::Bottom, WORK, BUTTON, 1600, 900, 12);
        assert_eq!(oversized, rect(-488, 112, 488, 688));

        let at_start = rect(-500, 700, -460, 740);
        let at_end = rect(460, 700, 500, 740);
        assert_eq!(place(Kind::Flyout, Edge::Bottom, WORK, at_start, 200, 100, 12), rect(-488, 588, -288, 688));
        assert_eq!(place(Kind::Flyout, Edge::Bottom, WORK, at_end, 200, 100, 12), rect(288, 588, 488, 688));
    }

    #[test]
    fn keeps_a_nonempty_window_inside_a_tiny_work_area() {
        let work = rect(4, 6, 5, 8);
        assert_eq!(place(Kind::Flyout, Edge::Right, work, BUTTON, 200, 100, 12), work);
    }

    #[test]
    fn places_no_window_in_an_empty_or_inverted_work_area() {
        for work in [rect(4, 6, 4, 8), rect(4, 6, 3, 8), rect(4, 6, 5, 6), rect(4, 6, 5, 4)] {
            assert_eq!(place(Kind::Flyout, Edge::Right, work, BUTTON, 200, 100, 12), rect(4, 6, 4, 6));
        }
    }

    #[test]
    fn applies_the_scaled_gap_and_size() {
        let scaled = Px::new(&WINDOWS.metrics, 120);
        assert_eq!(
            place(
                Kind::Start(Anchor::Center),
                Edge::Bottom,
                rect(0, 0, 1920, 1040),
                BUTTON,
                scaled.start_w,
                scaled.start_h,
                scaled.gap
            ),
            rect(558, 117, 1361, 1025)
        );
    }
}
