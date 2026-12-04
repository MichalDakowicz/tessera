//! Start button click decision unit tests.

use super::*;

/// A left release on the button without Shift.
fn up(c: &mut Click, open: bool, now: u64) -> Act {
    c.up(true, false, open, now)
}

/// A left press takes activation from the menu before the bar sees the button message.
fn lost_to_left_press(c: &mut Click, now: u64) {
    c.mouse_activate(true, now);
    c.lost_activation(now, true);
}

/// The bar is not activated: the menu stays open through the press, down and up 0 ms apart.
#[test]
fn instant_click_on_open_menu_closes() {
    let mut c = Click::default();
    c.down(true, true, 1_000);
    assert_eq!(up(&mut c, true, 1_000), Act::Close);
}

/// The press reaches the bar first and the activation loss closes the menu before the up.
#[test]
fn close_between_down_and_up_never_reopens() {
    let mut c = Click::default();
    c.down(true, true, 1_000);
    c.lost_activation(1_002, true);
    assert_eq!(up(&mut c, false, 1_000), Act::Close);
    // Nothing was armed by it: a click after the debounce opens the menu.
    c.down(true, false, 1_300);
    assert_eq!(up(&mut c, false, 1_300), Act::Open);
}

/// The activation loss is delivered a few ms before the bar sees the press.
#[test]
fn close_just_before_down_counts_as_this_press() {
    let mut c = Click::default();
    lost_to_left_press(&mut c, 1_000);
    c.down(true, false, 1_003);
    assert_eq!(up(&mut c, false, 1_003), Act::Close);
    // A close stamped a tick after the press still counts.
    lost_to_left_press(&mut c, 2_016);
    c.down(true, false, 2_000);
    assert_eq!(up(&mut c, false, 2_000), Act::Close);
}

#[test]
fn queued_start_press_closes_even_if_the_cursor_has_moved() {
    let mut c = Click::default();
    lost_to_left_press(&mut c, 1_000);
    assert_eq!(c.closed, None, "the press point is still unknown at activation");
    // The cursor has moved off Start, but the queued down still hit it.
    c.down(true, false, 1_003);
    assert_eq!(up(&mut c, false, 1_010), Act::Close);
    assert_eq!(c.closed, Some(1_000));
}

#[test]
fn alt_tab_then_quick_click_opens() {
    let mut c = Click::default();
    c.lost_activation(1_000, false);
    c.down(true, false, 1_050);
    assert_eq!(up(&mut c, false, 1_050), Act::Open);
}

#[test]
fn old_close_does_not_swallow_a_later_press() {
    let mut c = Click::default();
    lost_to_left_press(&mut c, 1_000);
    c.down(true, false, 1_250);
    assert_eq!(up(&mut c, false, 1_250), Act::Open);
}

#[test]
fn closed_menu_opens_and_open_menu_closes() {
    let mut c = Click::default();
    c.down(true, false, 0);
    assert_eq!(up(&mut c, false, 0), Act::Open);
    c.down(true, true, 500);
    assert_eq!(up(&mut c, true, 500), Act::Close);
}

#[test]
fn release_off_the_button_or_without_its_press_does_nothing() {
    let mut c = Click::default();
    c.down(true, true, 0);
    assert_eq!(c.up(false, false, true, 0), Act::Nothing);
    // A drag from a pin released on Start.
    c.down(false, false, 10);
    assert_eq!(up(&mut c, false, 10), Act::Nothing);
    assert_eq!(up(&mut c, false, 10), Act::Nothing, "a stray release has no press");
}

/// A press elsewhere consumes an armed close, so it cannot leak into a later Start press.
#[test]
fn press_elsewhere_clears_the_armed_close() {
    let mut c = Click::default();
    lost_to_left_press(&mut c, 1_000);
    c.down(false, false, 1_010);
    assert_eq!(c.up(false, false, false, 1_010), Act::Nothing);
    c.down(true, false, 1_100);
    assert_eq!(up(&mut c, false, 1_100), Act::Open);
}

/// A press released outside the bar ends with the capture; a later stray release over
/// Start must not act on it.
#[test]
fn cancelled_press_does_not_act_on_a_stray_release() {
    let mut c = Click::default();
    c.down(true, false, 0);
    c.cancel();
    assert_eq!(up(&mut c, false, 0), Act::Nothing);
    c.down(true, true, 100);
    c.cancel();
    assert_eq!(up(&mut c, true, 100), Act::Nothing);
}

/// A press-close needs both: a left press on Start the bar recorded, and the bar activated.
#[test]
fn only_a_recorded_start_press_that_activates_the_bar_is_a_press_close() {
    let next = |c: &mut Click| {
        c.down(true, false, 1_050);
        up(c, false, 1_050)
    };
    // Focus lost with the pointer and a held button over Start, but no press the bar saw.
    let mut c = Click::default();
    c.lost_activation(1_000, true);
    assert_eq!(next(&mut c), Act::Open, "no record");
    // A recorded press, but the activation went elsewhere.
    let mut c = Click::default();
    c.mouse_activate(true, 990);
    c.lost_activation(1_000, false);
    assert_eq!(next(&mut c), Act::Open, "not the bar");
    // A stale record does not count.
    let mut c = Click::default();
    c.mouse_activate(true, 700);
    c.lost_activation(1_000, true);
    assert_eq!(next(&mut c), Act::Open, "stale record");
    let mut c = Click::default();
    lost_to_left_press(&mut c, 1_000);
    assert_eq!(next(&mut c), Act::Close);
}

#[test]
fn shift_hands_start_to_windows() {
    let mut c = Click::default();
    c.down(true, false, 0);
    assert_eq!(c.up(true, true, false, 0), Act::System);
    c.down(true, true, 500);
    assert_eq!(c.up(true, true, true, 500), Act::System);
    // Off the button, Shift changes nothing.
    c.down(true, false, 900);
    assert_eq!(c.up(false, true, false, 900), Act::Nothing);
}

#[path = "start_click_debounce_tests.rs"]
mod debounce;
