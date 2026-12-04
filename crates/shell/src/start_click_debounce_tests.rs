//! Start button press-close debounce tests.

use super::*;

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
    lost_to_left_press(&mut before, 1_000);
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
    lost_to_left_press(&mut c, 1_000);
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
    let activate_off_start = |c: &mut Click| {
        lost_to_left_press(c, 1_050);
        c.down(false, false, 1_050);
    };
    assert_eq!(click_after(activate_off_start), Act::Open, "press activating the bar off Start");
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
