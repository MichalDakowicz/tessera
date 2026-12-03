//! Scrolling of the Start home view by pixels: the mouse wheel, keeping the keyboard selection
//! in view, and the overlay thumb. Pure, so it is tested here.

/// One mouse wheel notch, as Windows reports it.
const NOTCH: i32 = 120;

/// Apply a wheel `delta` to `scroll`, `step` px per notch, up for a positive delta, within
/// `0..=max`. `acc` carries what a touchpad's small deltas add up to below one pixel.
pub(super) fn wheel(scroll: i32, acc: i32, delta: i32, step: i32, max: i32) -> (i32, i32) {
    let total = acc.saturating_add(delta.saturating_mul(step));
    let px = total / NOTCH;
    ((scroll - px).clamp(0, max.max(0)), total % NOTCH)
}

/// The scroll that shows `top..bottom` (unscrolled) between `view_top` and `view_bottom`,
/// moving as little as possible; the top wins when it does not fit.
pub(super) fn follow(scroll: i32, (top, bottom): (i32, i32), view_top: i32, view_bottom: i32, max: i32) -> i32 {
    let s = if bottom - scroll > view_bottom { bottom - view_bottom } else { scroll };
    let s = if top - s < view_top { top - view_top } else { s };
    s.clamp(0, max.max(0))
}

/// Whether the content really overflows its viewport, so it scrolls and shows a thumb. The content
/// ends at `bottom`, `pad` px of which is empty room after the last row: that alone is not
/// something to scroll to, so a list that fits stays still and thumbless.
pub(super) fn needs_thumb(bottom: i32, pad: i32, view_bottom: i32) -> bool {
    bottom - pad > view_bottom
}

/// The thumb's top and bottom on a track `track_top..track_bottom`, for content scrolled by
/// `scroll` of `max` with the view `view` of `content` px tall; `None` when nothing scrolls.
pub(super) fn thumb(scroll: i32, max: i32, view: i32, content: i32, track: (i32, i32), min: i32) -> Option<(i32, i32)> {
    if max <= 0 || content <= 0 {
        return None;
    }
    let len = track.1 - track.0;
    let h = (i64::from(len) * i64::from(view) / i64::from(content)) as i32;
    let h = h.clamp(min.min(len), len);
    let top = track.0 + (i64::from(len - h) * i64::from(scroll.clamp(0, max)) / i64::from(max)) as i32;
    Some((top, top + h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_moves_a_step_per_notch_and_clamps() {
        assert_eq!(wheel(0, 0, -120, 84, 500), (84, 0));
        assert_eq!(wheel(84, 0, 120, 84, 500), (0, 0));
        assert_eq!(wheel(0, 0, 360, 84, 500), (0, 0));
        assert_eq!(wheel(450, 0, -240, 84, 500), (500, 0));
        assert_eq!(wheel(0, 0, -120, 84, 0), (0, 0));
    }

    #[test]
    fn touchpad_deltas_add_up() {
        let (s, acc) = wheel(0, 0, -1, 84, 500);
        assert_eq!((s, acc), (0, -84));
        let (s, acc) = wheel(s, acc, -1, 84, 500);
        assert_eq!((s, acc), (1, -48));
    }

    #[test]
    fn selection_is_kept_in_view() {
        // A 64..662 view.
        assert_eq!(follow(0, (100, 200), 64, 662, 900), 0);
        assert_eq!(follow(0, (600, 700), 64, 662, 900), 38);
        assert_eq!(follow(300, (100, 200), 64, 662, 900), 36);
        assert_eq!(follow(0, (2000, 2100), 64, 662, 900), 900);
        // Taller than the view: its top shows.
        assert_eq!(follow(0, (100, 1000), 64, 662, 900), 36);
    }

    #[test]
    fn thumb_needs_real_overflow() {
        // Rows end at 600 in a view ending at 640: the 40 px trailing gap overshoots it only.
        assert!(!needs_thumb(640, 40, 640));
        assert!(!needs_thumb(660, 40, 640));
        assert!(needs_thumb(681, 40, 640));
        assert!(!needs_thumb(0, 40, 640));
    }

    #[test]
    fn thumb_tracks_the_scroll() {
        assert_eq!(thumb(0, 0, 600, 600, (68, 658), 16), None);
        assert_eq!(thumb(0, 600, 600, 1200, (68, 658), 16), Some((68, 363)));
        assert_eq!(thumb(600, 600, 600, 1200, (68, 658), 16), Some((363, 658)));
        let (t, b) = thumb(5, 10_000, 600, 100_000, (68, 658), 16).unwrap();
        assert_eq!(b - t, 16);
    }
}
