//! Start button click decision unit tests.

use super::*;

/// The bar is not activated: the menu stays open through the press, down and up 0 ms apart.
#[test]
fn instant_click_on_open_menu_closes() {
    let mut c = Click::default();
    c.down(true, true, 1_000);
    assert_eq!(c.up(true, 1_000), Act::Close);
}

/// The press reaches the bar first and the activation loss closes the menu before the up.
#[test]
fn close_between_down_and_up_never_reopens() {
    let mut c = Click::default();
    c.down(true, true, 1_000);
    c.lost_activation(1_002, true, true);
    assert_eq!(c.up(true, 1_000), Act::Close);
    // Nothing was armed by it: a click after the debounce opens the menu.
    c.down(true, false, 1_300);
    assert_eq!(c.up(true, 1_300), Act::Open);
}

/// The activation loss is delivered a few ms before the bar sees the press.
#[test]
fn close_just_before_down_counts_as_this_press() {
    let mut c = Click::default();
    c.lost_activation(1_000, true, true);
    c.down(true, false, 1_003);
    assert_eq!(c.up(true, 1_003), Act::Close);
    // A close stamped a tick after the press still counts.
    c.lost_activation(2_016, true, true);
    c.down(true, false, 2_000);
    assert_eq!(c.up(true, 2_000), Act::Close);
}

#[test]
fn alt_tab_then_quick_click_opens() {
    let mut c = Click::default();
    c.lost_activation(1_000, false, false);
    c.down(true, false, 1_050);
    assert_eq!(c.up(true, 1_050), Act::Open);
}

#[test]
fn old_close_does_not_swallow_a_later_press() {
    let mut c = Click::default();
    c.lost_activation(1_000, true, true);
    c.down(true, false, 1_250);
    assert_eq!(c.up(true, 1_250), Act::Open);
}

#[test]
fn closed_menu_opens_and_open_menu_closes() {
    let mut c = Click::default();
    c.down(true, false, 0);
    assert_eq!(c.up(true, 0), Act::Open);
    c.down(true, true, 500);
    assert_eq!(c.up(true, 500), Act::Close);
}

#[test]
fn release_off_the_button_or_without_its_press_does_nothing() {
    let mut c = Click::default();
    c.down(true, true, 0);
    assert_eq!(c.up(false, 0), Act::Nothing);
    // A drag from a pin released on Start.
    c.down(false, false, 10);
    assert_eq!(c.up(true, 10), Act::Nothing);
    assert_eq!(c.up(true, 10), Act::Nothing, "a stray release has no press");
}

/// A press elsewhere consumes an armed close, so it cannot leak into a later Start press.
#[test]
fn press_elsewhere_clears_the_armed_close() {
    let mut c = Click::default();
    c.lost_activation(1_000, true, true);
    c.down(false, false, 1_010);
    assert_eq!(c.up(false, 1_010), Act::Nothing);
    c.down(true, false, 1_100);
    assert_eq!(c.up(true, 1_100), Act::Open);
}

/// A press released outside the bar ends with the capture; a later stray release over
/// Start must not act on it.
#[test]
fn cancelled_press_does_not_act_on_a_stray_release() {
    let mut c = Click::default();
    c.down(true, false, 0);
    c.cancel();
    assert_eq!(c.up(true, 0), Act::Nothing);
    c.down(true, true, 100);
    c.cancel();
    assert_eq!(c.up(true, 100), Act::Nothing);
}

/// Right-click activation or Alt+Tab with the pointer resting on Start arms nothing.
#[test]
fn only_a_left_press_arms_the_close() {
    let mut c = Click::default();
    c.mouse_activate(false, 990);
    c.lost_activation(1_000, true, false);
    c.down(true, false, 1_050);
    assert_eq!(c.up(true, 1_050), Act::Open, "right click");
    c.lost_activation(2_000, true, false);
    c.down(true, false, 2_050);
    assert_eq!(c.up(true, 2_050), Act::Open, "keyboard switch");
    // The bar's own record of a left press counts when the button is already up again.
    c.mouse_activate(true, 2_990);
    c.lost_activation(3_000, true, false);
    c.down(true, false, 3_003);
    assert_eq!(c.up(true, 3_003), Act::Close, "injected left click");
    // A stale left record does not count.
    c.mouse_activate(true, 4_000);
    c.lost_activation(4_300, true, false);
    c.down(true, false, 4_310);
    assert_eq!(c.up(true, 4_310), Act::Open, "stale record");
}

#[test]
fn shift_hands_start_to_windows() {
    assert_eq!(Act::Open.with_shift(true), Act::System);
    assert_eq!(Act::Close.with_shift(true), Act::System);
    assert_eq!(Act::Nothing.with_shift(true), Act::Nothing);
    assert_eq!(Act::Open.with_shift(false), Act::Open);
    assert_eq!(Act::Close.with_shift(false), Act::Close);
}

/// A click on the open menu closes it at `1_000`; the next click comes `after` ms later,
/// while the menu is fading out or gone.
fn click_after_press_close(after: u64) -> Act {
    let mut c = Click::default();
    c.down(true, true, 1_000);
    c.lost_activation(1_000, true, true);
    assert_eq!(c.up(true, 1_000), Act::Close);
    c.down(true, false, 1_000 + after);
    c.up(true, 1_000 + after)
}

#[test]
fn a_click_soon_after_a_press_close_does_not_reopen() {
    assert_eq!(click_after_press_close(50), Act::Nothing);
    assert_eq!(click_after_press_close(249), Act::Nothing);
    assert_eq!(click_after_press_close(251), Act::Open);
}

/// The bar is not activated, so the menu closes at the release: the debounce runs from there.
#[test]
fn a_close_at_the_release_is_debounced_from_the_release() {
    let mut c = Click::default();
    c.down(true, true, 1_000);
    assert_eq!(c.up(true, 1_400), Act::Close);
    c.down(true, false, 1_600);
    assert_eq!(c.up(true, 1_600), Act::Nothing);
    // The swallowed click did not extend it.
    c.down(true, false, 1_651);
    assert_eq!(c.up(true, 1_651), Act::Open);
}

/// The activation loss closed the menu before the bar saw the press, then more quick clicks.
#[test]
fn a_press_that_arrives_after_its_close_is_debounced_too() {
    let mut c = Click::default();
    c.lost_activation(1_000, true, true);
    c.down(true, false, 1_003);
    assert_eq!(c.up(true, 1_090), Act::Close);
    c.down(true, false, 1_120);
    assert_eq!(c.up(true, 1_150), Act::Nothing);
}

/// A second click while the menu is still opening closes it, and a third stays swallowed.
#[test]
fn a_double_click_while_opening_toggles_once_each() {
    let mut c = Click::default();
    c.down(true, false, 1_000);
    assert_eq!(c.up(true, 1_000), Act::Open);
    c.down(true, true, 1_080);
    assert_eq!(c.up(true, 1_080), Act::Close);
    c.down(true, false, 1_160);
    assert_eq!(c.up(true, 1_160), Act::Nothing);
}

/// Esc is no press-close: the next click opens at once.
#[test]
fn a_click_after_an_escape_close_opens() {
    let mut c = Click::default();
    c.down(true, false, 1_000);
    assert_eq!(c.up(true, 1_000), Act::Open);
    // Escape closes the menu here; the click state hears nothing of it.
    c.down(true, false, 1_050);
    assert_eq!(c.up(true, 1_050), Act::Open);
}

#[test]
fn press_decision() {
    assert_eq!(on_press(true, false, false), Press::Close);
    assert_eq!(on_press(true, false, true), Press::Close);
    assert_eq!(on_press(false, true, true), Press::Close);
    assert_eq!(on_press(false, false, true), Press::Swallow);
    assert_eq!(on_press(false, false, false), Press::Open);
}
