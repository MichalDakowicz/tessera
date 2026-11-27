//! Sample motion using a normalised progress value. The window owns any timer.

use std::time::Duration;

use tessera_core::Edge;
use windows::Win32::Foundation::POINT;

#[expect(dead_code, reason = "wired in unit 7")]
pub(crate) const ANIM_DURATION: Duration = Duration::from_millis(167);

/// Offset from the placed position and opacity at `progress` (0 hidden, 1 shown).
/// Sample from 0 to 1 to open, or 1 to 0 to close. `travel` is in pixels.
#[cfg_attr(not(test), expect(dead_code, reason = "wired in unit 7"))]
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
}
