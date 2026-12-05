//! Grid popup pointer, key and activation state, without a window.

use super::*;
use tessera_core::WINDOWS;

fn app(path: &str) -> Slot {
    Slot::App { path: path.into(), label: None }
}

fn popup(columns: u8, slots: Vec<Slot>, available: (i32, i32)) -> GridPopup {
    let grid = Grid { name: "Agents".into(), placement: Placement::NextToStart, columns, rows: 1, slots };
    GridPopup::new(0, &grid, &popover::Px::new(&WINDOWS.metrics, 96), available)
}

#[test]
fn a_press_and_release_on_the_same_tile_activates_it() {
    let mut p = popup(3, vec![app("a"), app("b"), app("c")], (1000, 1000));
    p.press(Some(1));
    assert_eq!((p.hover, p.down), (Some(1), Some(1)));
    assert_eq!(p.release(Some(1)), Some(1));
    assert_eq!(p.down, None);
    p.press(Some(0));
    assert_eq!(p.release(Some(2)), None, "released on another tile");
    p.press(Some(0));
    assert_eq!(p.release(None), None, "released off every tile");
    assert_eq!(p.release(Some(0)), None, "no press, no activation");
}

#[test]
fn moving_without_the_button_ends_a_press_that_never_came_back() {
    let mut p = popup(3, vec![app("a"), app("b")], (1000, 1000));
    p.press(Some(0));
    assert!(!p.point(Some(0), true), "still held over the same tile: nothing changed");
    assert!(p.point(Some(1), true), "the face moves with the pointer");
    assert_eq!(p.down, Some(0), "and the press stays with the tile it began on");
    assert!(p.point(Some(1), false), "the release was missed: the press ends");
    assert_eq!(p.down, None);
    assert!(!p.point(Some(1), false));
    assert!(p.point(None, false));
}

#[test]
fn keys_move_focus_show_the_ring_and_leave_the_pointer_alone() {
    let mut p = popup(2, vec![app("a"), Slot::Empty, app("c"), app("d")], (1000, 1000));
    assert_eq!((p.focused(), p.ring), (Some(0), false), "the first tile has focus on open");
    p.hover = Some(3);
    let nav = p.navigate(Move::Right);
    assert_eq!(nav, Nav { old: Some(0), new: Some(2), scrolled: false }, "the hole is skipped");
    assert!(p.ring);
    assert_eq!(p.hover, Some(3), "hover does not follow keys");
    assert_eq!(p.navigate(Move::Down).new, Some(2), "nothing below");
    assert_eq!(p.navigate(Move::Last).new, Some(3));
    assert_eq!(p.navigate(Move::Next).new, Some(0), "Tab wraps");
}

#[test]
fn focus_on_open_skips_groups_but_the_arrows_still_reach_them() {
    let group = || Slot::Group { label: "More".into(), items: vec![app("x")] };
    let mut p = popup(3, vec![group(), Slot::Empty, app("c")], (1000, 1000));
    assert_eq!(p.focused(), Some(2), "Enter on a group would do nothing");
    assert_eq!(p.navigate(Move::Left).new, Some(0), "a group still shows its name");
    let only = popup(2, vec![Slot::Empty, group()], (1000, 1000));
    assert_eq!(only.focused(), Some(1), "with nothing to launch the group keeps it");
}

#[test]
fn focus_on_open_skips_tiles_with_a_blank_path() {
    let blank = Slot::Folder { path: "  ".into(), label: Some("Work".into()), open: Default::default() };
    let mut p = popup(3, vec![app(""), blank.clone(), app("c.exe")], (1000, 1000));
    assert_eq!(p.focused(), Some(2), "Enter on a blank path would open nothing");
    assert_eq!((p.activate(0), p.activate(1)), (None, None));
    assert_eq!(launch_path(&blank), None);
}

#[test]
fn focus_on_open_is_scrolled_into_view_past_leading_empty_rows() {
    // One 84 px row fits under the 4 px pads; the first tile is on the third row.
    let mut p = popup(1, vec![Slot::Empty, Slot::Empty, app("c"), app("d")], (200, 92));
    assert_eq!(p.focused(), Some(2));
    assert_eq!((p.layout.top(), p.layout.visible_slots()), (2, 2..3));
    assert_eq!(p.activate(2), Some(app("c")), "Enter launches the tile on screen");
}

#[test]
fn a_key_with_no_move_still_shows_the_ring() {
    let mut p = popup(1, vec![app("a")], (1000, 1000));
    assert!(!p.ring);
    assert_eq!(p.navigate(Move::Down), Nav { old: Some(0), new: Some(0), scrolled: false });
    assert!(p.ring);
}

#[test]
fn moving_past_the_last_visible_row_scrolls_and_forgets_the_pointer() {
    let slots = (0..6).map(|i| app(&format!("{i}"))).collect();
    // Room for two rows of the single column.
    let mut p = popup(1, slots, (200, 176));
    assert_eq!(p.layout.visible_slots(), 0..2);
    p.hover = Some(1);
    assert!(!p.navigate(Move::Down).scrolled, "tile 1 is on screen");
    assert_eq!(p.hover, Some(1));
    let nav = p.navigate(Move::Down);
    assert_eq!((nav.new, nav.scrolled), (Some(2), true));
    assert_eq!((p.layout.top(), p.hover), (1, None));
    // A page key moves the rows on screen, and End reaches the bottom.
    assert_eq!(p.navigate(Move::PageDown).new, Some(4));
    assert_eq!(p.navigate(Move::Last).new, Some(5));
    assert_eq!(p.layout.visible_slots(), 4..6);
}

#[test]
fn only_apps_and_folders_launch_and_groups_wait_for_their_page() {
    let folder = Slot::Folder { path: r"C:\Work".into(), label: None, open: Default::default() };
    let group = Slot::Group { label: "More".into(), items: vec![app("x")] };
    let mut p = popup(4, vec![app("a.exe"), folder, group, Slot::Empty, app("e.exe")], (1000, 1000));
    assert_eq!(p.activate(0), Some(app("a.exe")));
    assert_eq!(launch_path(&p.activate(1).unwrap()), Some(r"C:\Work"));
    assert_eq!(p.activate(2), None, "a group opens a page, not a process");
    assert!(!p.model.has_back(), "and no page the popup cannot show is pushed");
    assert_eq!(p.activate(3), None, "a hole");
    assert_eq!(p.activate(9), None, "past the page");
    assert_eq!(launch_path(&Slot::Empty), None);
}

#[test]
fn navigation_keys_map_to_moves_and_shift_reverses_tab() {
    let vk = |k: VIRTUAL_KEY| k.0;
    assert_eq!(key_move(vk(VK_LEFT), false), Some(Move::Left));
    assert_eq!(key_move(vk(VK_RIGHT), false), Some(Move::Right));
    assert_eq!(key_move(vk(VK_UP), false), Some(Move::Up));
    assert_eq!(key_move(vk(VK_DOWN), false), Some(Move::Down));
    assert_eq!(key_move(vk(VK_HOME), false), Some(Move::First));
    assert_eq!(key_move(vk(VK_END), false), Some(Move::Last));
    assert_eq!(key_move(vk(VK_PRIOR), false), Some(Move::PageUp));
    assert_eq!(key_move(vk(VK_NEXT), false), Some(Move::PageDown));
    assert_eq!(key_move(vk(VK_TAB), false), Some(Move::Next));
    assert_eq!(key_move(vk(VK_TAB), true), Some(Move::Prev));
    assert_eq!(key_move(vk(VK_RETURN), false), None, "activation is not a move");
    assert_eq!(key_move(vk(VK_ESCAPE), false), None, "Escape is the popup procedure's");
}
