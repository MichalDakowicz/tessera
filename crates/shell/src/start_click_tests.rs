//! Start button click decision unit tests.

use super::*;

/// A left release on the button without Shift.
fn up(c: &mut Click, open: bool, now: u64) -> Act {
    c.up(true, false, open, now)
}

/// A left press on the Start button takes the activation from the menu, before the bar has
/// seen the button message.
fn lost_to_start_press(c: &mut Click, now: u64) {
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
    lost_to_start_press(&mut c, 1_000);
    c.down(true, false, 1_003);
    assert_eq!(up(&mut c, false, 1_003), Act::Close);
    // A close stamped a tick after the press still counts.
    lost_to_start_press(&mut c, 2_016);
    c.down(true, false, 2_000);
    assert_eq!(up(&mut c, false, 2_000), Act::Close);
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
    lost_to_start_press(&mut c, 1_000);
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
    lost_to_start_press(&mut c, 1_000);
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
    lost_to_start_press(&mut c, 1_000);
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

/// A Shift+click right after a press-close is not swallowed.
#[test]
fn a_quick_shift_click_after_a_press_close_reaches_windows() {
    let mut c = Click::default();
    c.down(true, true, 1_000);
    assert_eq!(up(&mut c, true, 1_000), Act::Close);
    c.down(true, false, 1_050);
    assert_eq!(c.up(true, true, false, 1_050), Act::System);
    // The handoff ends the debounce.
    c.down(true, false, 1_100);
    assert_eq!(up(&mut c, false, 1_100), Act::Open);
}

/// A click on the open menu closes it at `1_000`; the next click comes `after` ms later,
/// while the menu is fading out or gone.
fn click_after_press_close(after: u64) -> Act {
    let mut c = Click::default();
    c.down(true, true, 1_000);
    c.lost_activation(1_000, true);
    assert_eq!(up(&mut c, false, 1_000), Act::Close);
    c.down(true, false, 1_000 + after);
    up(&mut c, false, 1_000 + after)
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
    assert_eq!(up(&mut c, true, 1_400), Act::Close);
    c.down(true, false, 1_600);
    assert_eq!(up(&mut c, false, 1_600), Act::Nothing);
    // The swallowed click did not extend it.
    c.down(true, false, 1_651);
    assert_eq!(up(&mut c, false, 1_651), Act::Open);
}

/// The menu closed at mouse-down and the button was held: the release does not restart the
/// debounce, whichever side of `WM_LBUTTONDOWN` the close landed on.
#[test]
fn a_held_press_keeps_the_time_of_its_close() {
    let mut before = Click::default();
    lost_to_start_press(&mut before, 1_000);
    before.down(true, false, 1_002);
    let mut after = Click::default();
    after.down(true, true, 1_000);
    after.lost_activation(1_002, true);
    for mut c in [before, after] {
        assert_eq!(up(&mut c, false, 1_400), Act::Close);
        c.down(true, false, 1_420);
        assert_eq!(up(&mut c, false, 1_420), Act::Open);
    }
}

/// The activation loss closed the menu before the bar saw the press, then more quick clicks.
#[test]
fn a_press_that_arrives_after_its_close_is_debounced_too() {
    let mut c = Click::default();
    lost_to_start_press(&mut c, 1_000);
    c.down(true, false, 1_003);
    assert_eq!(up(&mut c, false, 1_090), Act::Close);
    c.down(true, false, 1_120);
    assert_eq!(up(&mut c, false, 1_150), Act::Nothing);
}

/// A press-close at `1_000`, then `between`, then a Start click 100 ms after the close.
fn click_after(between: impl FnOnce(&mut Click)) -> Act {
    let mut c = Click::default();
    c.down(true, true, 1_000);
    assert_eq!(up(&mut c, true, 1_000), Act::Close);
    between(&mut c);
    c.mouse_activate(true, 1_100);
    c.down(true, false, 1_100);
    up(&mut c, false, 1_100)
}

#[test]
fn an_intervening_press_ends_the_debounce() {
    assert_eq!(click_after(|_| {}), Act::Nothing);
    assert_eq!(click_after(Click::reset), Act::Open, "right or middle press");
    assert_eq!(click_after(|c| c.mouse_activate(false, 1_050)), Act::Open, "press activating the bar off Start");
    assert_eq!(click_after(|c| c.down(false, false, 1_050)), Act::Open, "left press on another button");
    assert_eq!(click_after(|c| c.lost_activation(1_050, false)), Act::Open, "another app took the menu");
}

/// The menu goes to another app while Start is still held: the release stamps nothing.
#[test]
fn a_loss_to_another_app_during_the_press_leaves_no_debounce() {
    let mut c = Click::default();
    c.down(true, true, 1_000);
    c.lost_activation(1_020, false);
    assert_eq!(up(&mut c, false, 1_040), Act::Close);
    c.down(true, false, 1_080);
    assert_eq!(up(&mut c, false, 1_080), Act::Open);
}

/// A second click while the menu is still opening closes it, and a third stays swallowed.
#[test]
fn a_double_click_while_opening_toggles_once_each() {
    let mut c = Click::default();
    c.down(true, false, 1_000);
    assert_eq!(up(&mut c, false, 1_000), Act::Open);
    c.down(true, true, 1_080);
    assert_eq!(up(&mut c, true, 1_080), Act::Close);
    c.down(true, false, 1_160);
    assert_eq!(up(&mut c, false, 1_160), Act::Nothing);
}

/// Esc is no press-close: the next click opens at once.
#[test]
fn a_click_after_an_escape_close_opens() {
    let mut c = Click::default();
    c.down(true, false, 1_000);
    assert_eq!(up(&mut c, false, 1_000), Act::Open);
    // Escape closes the menu here; the click state hears nothing of it.
    c.down(true, false, 1_050);
    assert_eq!(up(&mut c, false, 1_050), Act::Open);
}

#[test]
fn press_decision() {
    assert_eq!(on_press(true, false, false), Press::Close);
    assert_eq!(on_press(true, false, true), Press::Close);
    assert_eq!(on_press(false, true, true), Press::Close);
    assert_eq!(on_press(false, false, true), Press::Swallow);
    assert_eq!(on_press(false, false, false), Press::Open);
}
