//! The mouse wheel over the Volume cell: signed deltas add up to whole detents, each detent moves
//! the master volume 2 points. The pure parts are unit tested below.

use std::cell::Cell;

use super::*;
use crate::status_layout::StatusItem;

/// One wheel detent.
const DETENT: i32 = WHEEL_DELTA as i32;
/// Volume scalar change per detent.
const STEP: f32 = 0.02;

thread_local! {
    /// The partial delta not yet worth a detent.
    static REST: Cell<i32> = const { Cell::new(0) };
}

/// Add `delta` to the partial `rest`: whole detents to apply (signed) and the new remainder,
/// which keeps the sign of the motion and stays within one detent.
pub(crate) fn detents(rest: i32, delta: i32) -> (i32, i32) {
    let sum = rest.saturating_add(delta);
    (sum / DETENT, sum % DETENT)
}

/// The scalar after `steps` detents from `scalar`, clamped to 0–1; NaN reads as 0.
pub(crate) fn nudged(scalar: f32, steps: i32) -> f32 {
    let now = if scalar.is_nan() { 0.0 } else { scalar };
    (now + STEP * steps as f32).clamp(0.0, 1.0)
}

/// Forget the partial delta: the pointer left, the cells changed or the endpoint changed.
pub(crate) fn reset() {
    REST.set(0);
}

/// Whether a hover change from `from` to `to` takes the pointer off the Volume cell.
pub(crate) fn leaves_volume(from: Option<Kind>, to: Option<Kind>) -> bool {
    let volume = Some(Kind::Status(StatusItem::Volume));
    from == volume && to != volume
}

/// The hovered button changed inside the bar: leaving the Volume cell drops the partial delta.
pub(crate) fn hovered(from: Option<Kind>, to: Option<Kind>) {
    if leaves_volume(from, to) {
        reset();
    }
}

/// `WM_MOUSEWHEEL` on the bar: over the Volume cell, apply whole detents to the volume.
///
/// # Safety
///
/// `bar` is the live bar on the UI thread with no `STATE` borrow held: setting the volume
/// reaches the audio service.
pub(crate) unsafe fn on_wheel(bar: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // The high word of `wparam` is the signed delta; `lparam` the signed screen point.
    let delta = i32::from((wparam.0 >> 16) as u16 as i16);
    let mut p = point(lparam);
    if !ScreenToClient(bar, &mut p).as_bool() {
        reset();
        return LRESULT(0);
    }
    let over =
        with_bar_layout(client_rect(bar), |_, l| l.buttons.iter().find(|b| pointer::inside(&b.r, p)).map(|b| b.kind));
    if over != Some(Kind::Status(StatusItem::Volume)) {
        reset();
        return LRESULT(0);
    }
    let (steps, rest) = detents(REST.get(), delta);
    REST.set(rest);
    if steps != 0 {
        crate::status::wheel(bar, steps);
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_deltas_add_up_to_a_detent() {
        assert_eq!(detents(0, 40), (0, 40));
        assert_eq!(detents(40, 40), (0, 80));
        assert_eq!(detents(80, 40), (1, 0));
        // A fast flick carries several detents and a remainder.
        assert_eq!(detents(0, 300), (2, 60));
    }

    #[test]
    fn negative_deltas_keep_their_sign() {
        assert_eq!(detents(0, -120), (-1, 0));
        assert_eq!(detents(-50, -80), (-1, -10));
        // Turning back cancels the partial motion first.
        assert_eq!(detents(100, -30), (0, 70));
        assert_eq!(detents(30, -150), (-1, 0));
    }

    #[test]
    fn extreme_deltas_do_not_overflow() {
        assert_eq!(detents(i32::MAX - 1, 120).0, i32::MAX / DETENT);
    }

    #[test]
    fn only_leaving_the_volume_cell_drops_the_partial_delta() {
        let volume = Some(Kind::Status(StatusItem::Volume));
        assert!(leaves_volume(volume, Some(Kind::Clock)));
        assert!(leaves_volume(volume, None));
        assert!(!leaves_volume(Some(Kind::Clock), volume));
        assert!(!leaves_volume(Some(Kind::Clock), Some(Kind::Status(StatusItem::Network))));
        assert!(!leaves_volume(volume, volume));
    }

    #[test]
    fn each_detent_moves_two_points_clamped() {
        assert!((nudged(0.45, 1) - 0.47).abs() < 1e-6);
        assert!((nudged(0.45, -2) - 0.41).abs() < 1e-6);
        assert_eq!(nudged(0.99, 1), 1.0);
        assert_eq!(nudged(0.01, -3), 0.0);
        assert_eq!(nudged(1.0, 5), 1.0);
        assert_eq!(nudged(f32::NAN, 1), STEP);
    }
}
