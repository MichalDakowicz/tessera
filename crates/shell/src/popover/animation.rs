//! Sample motion using a normalised progress value. The window owns any timer (see `motion`).

use tessera_core::Edge;
use windows::Win32::Foundation::POINT;

/// Open: slide from the bar and fade in, as Windows 11 flyouts do.
pub(crate) const OPEN_MS: u64 = 167;
/// Close: a quicker fade in place.
pub(crate) const CLOSE_MS: u64 = 100;
/// How far an opening popover travels from the bar, in DIP.
const TRAVEL_DIP: u32 = 40;

/// The slide distance in pixels at `dpi`.
pub(crate) fn travel_px(dpi: u32) -> i32 {
    ((TRAVEL_DIP * dpi + 48) / 96) as i32
}

/// Offset from the placed position and opacity at `progress` (0 hidden, 1 shown).
/// Sample from 0 to 1 to open, or 1 to 0 to close. `travel` is in pixels.
pub(crate) fn anim(edge: Edge, travel: i32, progress: f64) -> (POINT, u8) {
    let progress = progress.clamp(0.0, 1.0);
    // Fluent's cubic-bezier(0, 0, 0, 1) has x = t³ and y = 3t² - 2t³.
    let t = progress.cbrt();
    let remaining = 1.0 - t * t * (3.0 - 2.0 * t);
    let offset = (f64::from(travel.max(0)) * remaining).round() as i32;
    let offset = match edge {
        Edge::Top => POINT { x: 0, y: -offset },
        Edge::Bottom => POINT { x: 0, y: offset },
        Edge::Left => POINT { x: -offset, y: 0 },
        Edge::Right => POINT { x: offset, y: 0 },
    };
    (offset, (progress * 255.0).round() as u8)
}

/// Which way a popover is animating.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    /// Slide from the bar on `edge` over `travel` px and fade in.
    Open { edge: Edge, travel: i32 },
    /// Fade out in place from opacity `from` (lower when an open is cut short).
    Close { from: u8 },
}

/// One animation step: where the window goes relative to its placed position, its opacity,
/// and whether this is the last step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    pub offset: POINT,
    pub alpha: u8,
    pub done: bool,
}

/// Linear progress through `dur_ms` after `elapsed_ms`, clamped to 0..=1.
pub(crate) fn progress(elapsed_ms: u64, dur_ms: u64) -> f64 {
    if dur_ms == 0 {
        return 1.0;
    }
    (elapsed_ms as f64 / dur_ms as f64).min(1.0)
}

/// The frame of `phase` at `elapsed_ms` since its first frame.
pub(crate) fn frame(phase: Phase, elapsed_ms: u64) -> Frame {
    match phase {
        Phase::Open { edge, travel } => {
            let p = progress(elapsed_ms, OPEN_MS);
            let (offset, alpha) = anim(edge, travel, p);
            Frame { offset, alpha, done: p >= 1.0 }
        }
        Phase::Close { from } => {
            let p = progress(elapsed_ms, CLOSE_MS);
            let alpha = (f64::from(from) * (1.0 - p)).round() as u8;
            Frame { offset: POINT::default(), alpha, done: p >= 1.0 }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn begins_toward_the_bar_and_ends_at_the_placed_position() {
        let cases = [
            (Edge::Top, POINT { x: 0, y: -50 }),
            (Edge::Bottom, POINT { x: 0, y: 50 }),
            (Edge::Left, POINT { x: -50, y: 0 }),
            (Edge::Right, POINT { x: 50, y: 0 }),
        ];
        for (edge, hidden) in cases {
            assert_eq!(anim(edge, 50, 0.0), (hidden, 0));
            assert_eq!(anim(edge, 50, 1.0), (POINT::default(), 255));
        }
    }

    #[test]
    fn decelerates_the_slide_and_fades_linearly() {
        // At x = 1/8, the curve parameter is 1/2 and the slide has covered half its distance.
        assert_eq!(anim(Edge::Bottom, 50, 0.125), (POINT { x: 0, y: 25 }, 32));
        assert_eq!(anim(Edge::Bottom, 50, 0.5), (POINT { x: 0, y: 6 }, 128));
    }

    #[test]
    fn clamps_progress_and_supports_fade_without_motion() {
        assert_eq!(anim(Edge::Right, 50, -1.0), anim(Edge::Right, 50, 0.0));
        assert_eq!(anim(Edge::Right, 50, 2.0), anim(Edge::Right, 50, 1.0));
        assert_eq!(anim(Edge::Right, 0, 0.5), (POINT::default(), 128));
    }

    #[test]
    fn travel_scales_with_dpi() {
        assert_eq!(travel_px(96), 40);
        assert_eq!(travel_px(120), 50);
        assert_eq!(travel_px(144), 60);
    }

    #[test]
    fn progress_clamps_and_handles_zero_duration() {
        assert_eq!(progress(0, 100), 0.0);
        assert_eq!(progress(50, 100), 0.5);
        assert_eq!(progress(250, 100), 1.0);
        assert_eq!(progress(0, 0), 1.0);
    }

    #[test]
    fn open_starts_hidden_at_the_bar_and_ends_placed_and_opaque() {
        let open = Phase::Open { edge: Edge::Bottom, travel: 40 };
        assert_eq!(frame(open, 0), Frame { offset: POINT { x: 0, y: 40 }, alpha: 0, done: false });
        let mid = frame(open, OPEN_MS / 2);
        assert!(!mid.done && mid.offset.y > 0 && mid.offset.y < 20 && mid.alpha > 100);
        let end = Frame { offset: POINT::default(), alpha: 255, done: true };
        assert_eq!(frame(open, OPEN_MS), end);
        // A late tick (the timer is coarse) lands exactly on the final frame.
        assert_eq!(frame(open, OPEN_MS * 3), end);
    }

    #[test]
    fn open_slides_away_from_the_bar_on_every_edge() {
        for (edge, sign) in [(Edge::Top, (0, -1)), (Edge::Bottom, (0, 1)), (Edge::Left, (-1, 0)), (Edge::Right, (1, 0))]
        {
            let mut last = 41;
            for ms in [0, 20, 60, 120, OPEN_MS] {
                let f = frame(Phase::Open { edge, travel: 40 }, ms);
                let dist = f.offset.x * sign.0 + f.offset.y * sign.1;
                assert!(dist >= 0 && dist <= last, "{edge:?} at {ms} ms: {dist} after {last}");
                assert_eq!(f.offset.x * sign.1 + f.offset.y * sign.0, 0, "moves along one axis only");
                last = dist;
            }
            assert_eq!(last, 0);
        }
    }

    #[test]
    fn close_fades_in_place_from_the_current_opacity() {
        let full = Phase::Close { from: 255 };
        assert_eq!(frame(full, 0), Frame { offset: POINT::default(), alpha: 255, done: false });
        assert_eq!(frame(full, CLOSE_MS / 2).alpha, 128);
        assert_eq!(frame(full, CLOSE_MS), Frame { offset: POINT::default(), alpha: 0, done: true });
        // Cut short while opening: the fade starts where the open left off.
        assert_eq!(frame(Phase::Close { from: 100 }, 0).alpha, 100);
        assert_eq!(frame(Phase::Close { from: 100 }, CLOSE_MS / 2).alpha, 50);
        assert!(frame(Phase::Close { from: 100 }, CLOSE_MS + 1).done);
        const { assert!(CLOSE_MS < OPEN_MS) };
    }
}
