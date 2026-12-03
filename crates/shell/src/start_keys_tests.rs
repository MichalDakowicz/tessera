//! Start keyboard movement tests: the footer, result rows and the home view.

use super::*;

#[test]
fn starts_without_a_tile_selection() {
    assert_eq!(navigate(None, 0, 5, VK_DOWN), None);
    assert_eq!(navigate(None, 12, 5, VK_DOWN), Some(0));
}

#[test]
fn moves_and_clamps_in_tile_grid() {
    assert_eq!(navigate(Some(4), 12, 5, VK_RIGHT), Some(5));
    assert_eq!(navigate(Some(5), 12, 5, VK_LEFT), Some(4));
    assert_eq!(navigate(Some(4), 12, 5, VK_DOWN), Some(9));
    assert_eq!(navigate(Some(9), 12, 5, VK_UP), Some(4));
    assert_eq!(navigate(Some(9), 12, 5, VK_DOWN), Some(11));
    assert_eq!(navigate(Some(4), 12, 5, VK_UP), Some(0));
}

/// The footer with the account shown, and without it.
const WITH: &[Foot] = &[Foot::Account, Foot::Settings, Foot::Power];
const WITHOUT: &[Foot] = &[Foot::Settings, Foot::Power];

#[test]
fn tab_cycles_content_account_settings_power() {
    use Foot::*;
    let tab = |f, shift| foot_step(f, VK_TAB, shift, false, WITH);
    assert_eq!(tab(None, false), Some(Some(Account)));
    assert_eq!(tab(Some(Account), false), Some(Some(Settings)));
    assert_eq!(tab(Some(Settings), false), Some(Some(Power)));
    assert_eq!(tab(Some(Power), false), Some(None));
    assert_eq!(tab(None, true), Some(Some(Power)));
    assert_eq!(tab(Some(Power), true), Some(Some(Settings)));
    assert_eq!(tab(Some(Settings), true), Some(Some(Account)));
    assert_eq!(tab(Some(Account), true), Some(None));
}

#[test]
fn tab_skips_a_hidden_account() {
    use Foot::*;
    let tab = |f, shift| foot_step(f, VK_TAB, shift, false, WITHOUT);
    assert_eq!(tab(None, false), Some(Some(Settings)));
    assert_eq!(tab(Some(Power), false), Some(None));
    assert_eq!(tab(Some(Settings), true), Some(None));
    assert_eq!(foot_step(Some(Settings), VK_LEFT, false, false, WITHOUT), Some(Some(Settings)));
    // An account selection left over from a config change leaves the footer on Tab.
    assert_eq!(tab(Some(Account), false), Some(None));
}

#[test]
fn keys_on_a_hidden_account_start_from_the_gear() {
    use Foot::*;
    let from = shown(Some(Account), WITHOUT);
    assert_eq!(from, Some(Settings));
    assert_eq!(foot_step(from, VK_RIGHT, false, false, WITHOUT), Some(Some(Power)));
    assert_eq!(foot_step(from, VK_LEFT, false, false, WITHOUT), Some(Some(Settings)));
    assert_eq!(foot_step(from, VK_TAB, false, false, WITHOUT), Some(Some(Power)));
}

#[test]
fn down_past_last_row_enters_footer_and_up_leaves() {
    use Foot::*;
    let step = |f, key, bottom| foot_step(f, key, false, bottom, WITH);
    assert_eq!(step(None, VK_DOWN, true), Some(Some(Account)));
    assert_eq!(foot_step(None, VK_DOWN, false, true, WITHOUT), Some(Some(Settings)));
    assert_eq!(step(None, VK_DOWN, false), None);
    assert_eq!(step(None, VK_RIGHT, true), None);
    assert_eq!(step(Some(Account), VK_RIGHT, false), Some(Some(Settings)));
    assert_eq!(step(Some(Settings), VK_RIGHT, false), Some(Some(Power)));
    assert_eq!(step(Some(Power), VK_RIGHT, false), Some(Some(Power)));
    assert_eq!(step(Some(Power), VK_LEFT, false), Some(Some(Settings)));
    assert_eq!(step(Some(Account), VK_LEFT, false), Some(Some(Account)));
    assert_eq!(step(Some(Power), VK_DOWN, false), Some(Some(Power)));
    assert_eq!(step(Some(Power), VK_UP, false), Some(None));
}

#[test]
fn last_row_of_grid_and_list() {
    assert!(on_last_row(None, 0, 5));
    assert!(!on_last_row(None, 12, 5));
    assert!(!on_last_row(Some(9), 12, 5));
    assert!(on_last_row(Some(10), 12, 5));
    assert!(on_last_row(Some(11), 12, 5));
    assert!(!on_last_row(Some(1), 3, 1));
    assert!(on_last_row(Some(2), 3, 1));
}

#[test]
fn moves_and_clamps_in_search_rows() {
    assert_eq!(navigate(Some(0), 3, 1, VK_UP), Some(0));
    assert_eq!(navigate(Some(0), 3, 1, VK_DOWN), Some(1));
    assert_eq!(navigate(Some(2), 3, 1, VK_DOWN), Some(2));
    assert_eq!(navigate(Some(2), 3, 1, VK_UP), Some(1));
}

fn home() -> Home {
    use super::super::start_home::Counts;
    use super::super::start_layout::tests::{sample, CLIENT};
    Home::new(&CLIENT, &sample(), Counts { pins: 20, expanded: false, recent: 6, lines: 30, more_w: 80, rec_on: true })
}

#[test]
fn up_from_the_footer_returns_to_the_selection_in_view() {
    let h = home();
    let lines = vec![start_home::Line::App(0); 30];
    let last = h.len() - 1;
    let to = home_target(Some(Foot::Settings), Some(last), &h, VK_UP, false, WITH, &lines);
    assert_eq!(to, Target::Content(Some(last)));
    // Scrolled to the top, the last All line is under the footer until revealed.
    assert!(!h.visible(0).contains(&last));
    let scroll = reveal_scroll(&h, 0, Some(last), &lines);
    assert!(h.visible(scroll).contains(&last));
    let r = h.rect(h.slot(last).unwrap(), scroll);
    assert!(r.top >= h.view_top && r.bottom <= h.view_bottom);
}

#[test]
fn tab_from_the_footer_enters_the_first_section() {
    let h = home();
    let lines = vec![start_home::Line::App(0); 30];
    assert_eq!(home_target(Some(Foot::Power), None, &h, VK_TAB, false, WITH, &lines), Target::Content(Some(0)));
    assert_eq!(
        home_target(Some(Foot::Power), None, &h, VK_LEFT, false, WITH, &lines),
        Target::Foot(Some(Foot::Settings))
    );
}

#[test]
fn boundary_and_page_keys_clamp_results() {
    assert_eq!(navigate(None, 0, 1, VK_PRIOR), None);
    assert_eq!(navigate(None, 0, 1, VK_NEXT), None);
    assert_eq!(navigate(Some(2), 5, 1, VK_PRIOR), Some(0));
    assert_eq!(navigate(Some(2), 5, 1, VK_NEXT), Some(4));
    assert_eq!(navigate(Some(0), 5, 1, VK_PRIOR), Some(0));
    assert_eq!(navigate(Some(4), 5, 1, VK_NEXT), Some(4));
}

#[test]
fn search_keeps_home_and_end_in_edit() {
    assert!(!home_end_to_menu(true));
    assert!(home_end_to_menu(false));
}

#[test]
fn page_up_to_first_tile_scrolls_to_zero() {
    let h = home();
    let lines = vec![start_home::Line::App(0); 30];
    let first = h.page_target(None, VK_HOME, &lines);
    assert_eq!(first, Some(1));
    // reveal_scroll alone stops short of 0 (at pin_head - view_top); page_scroll reaches 0.
    assert!(reveal_scroll(&h, 200, first, &lines) > 0);
    assert_eq!(page_scroll(&h, 200, first, VK_PRIOR, &lines), 0);
    assert_eq!(page_scroll(&h, 200, first, VK_HOME, &lines), 0);
}
