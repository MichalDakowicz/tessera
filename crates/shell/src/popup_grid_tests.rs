//! Grid popup tiles, geometry from a configured grid and wheel scrolling.

use super::*;
use popup_grid_items::item;
use popup_grid_state::Act;
use tessera_core::WINDOWS;

fn app(path: &str, label: Option<&str>) -> Slot {
    Slot::App { path: path.into(), label: label.map(Into::into) }
}

fn grid(columns: u8, slots: Vec<Slot>) -> Grid {
    Grid { name: "Agents".into(), placement: Placement::NextToStart, columns, rows: 1, slots }
}

fn px() -> popover::Px {
    popover::Px::new(&WINDOWS.metrics, 96)
}

#[test]
fn tiles_take_their_label_and_icon_source_from_the_slot() {
    let of = |slot: &Slot| item(slot, true).map(|i| (i.label, i.source));
    assert_eq!(of(&Slot::Empty), None);
    assert_eq!(of(&app(r"C:\a\Editor.exe", None)), Some(("Editor".into(), Source::App(r"C:\a\Editor.exe".into()))));
    assert_eq!(of(&app("notepad.exe", Some(""))), Some(("notepad".into(), Source::App("notepad.exe".into()))));
    assert_eq!(of(&app("x.exe", Some("Mine"))), Some(("Mine".into(), Source::App("x.exe".into()))));
    let packaged = format!("{}Vendor.Pkg_1!Main", winpins::APPS_FOLDER);
    assert_eq!(of(&app(&packaged, None)), Some(("Main".into(), Source::Aumid("Vendor.Pkg_1!Main".into()))));
    let folder = Slot::Folder { path: r"C:\Work\Code".into(), label: None, open: Default::default() };
    assert_eq!(of(&folder), Some(("Code".into(), Source::Folder(r"C:\Work\Code".into()))));
    let group = Slot::Group { label: "More".into(), items: vec![] };
    assert_eq!(of(&group), Some(("More".into(), Source::Group)));
}

#[test]
fn long_labels_are_cut_on_a_character_boundary() {
    let label = "é".repeat(500);
    let kept = item(&app("x.exe", Some(&label)), true).unwrap().label;
    assert_eq!(kept.chars().count(), LABEL_MAX);
}

#[test]
fn holes_stay_trailing_empties_go_and_columns_set_the_width() {
    let g = grid(3, vec![app("a", None), Slot::Empty, Slot::Empty, app("b", None), Slot::Empty, Slot::Empty]);
    let popup = GridPopup::new(0, &g, &px(), (1000, 1000));
    let filled: Vec<bool> = popup.items.iter().map(Option::is_some).collect();
    assert_eq!(filled, [true, false, false, true]);
    // Two rows of three 96 x 84 tiles inside the 4 px pad.
    assert_eq!(popup.layout.size, (296, 176));
}

#[test]
fn the_wheel_scrolls_whole_rows_and_forgets_the_pointer() {
    let g = grid(1, (0..6).map(|i| app(&format!("{i}.exe"), None)).collect());
    let mut popup = GridPopup::new(0, &g, &px(), (200, 176));
    assert!(!popup.scroll(120), "already at the top");
    popup.hover = Some(1);
    assert!(popup.scroll(-120));
    assert_eq!((popup.layout.top(), popup.hover), (1, None));
    assert_eq!(popup.layout.visible_slots(), 1..3);
}

#[test]
fn the_wheel_keeps_focus_on_a_tile_on_screen() {
    let g = grid(2, (0..12).map(|i| app(&format!("{i}.exe"), None)).collect());
    // Two rows of two columns fit.
    let mut popup = GridPopup::new(0, &g, &px(), (300, 176));
    assert_eq!((popup.focused(), popup.layout.visible_slots()), (Some(0), 0..4));
    assert!(popup.scroll(-240));
    assert_eq!(popup.layout.visible_slots(), 4..8);
    assert_eq!(popup.focused(), Some(4), "the nearest tile on screen in its column");
    popup.navigate(popup_grid_nav::Move::Right);
    assert!(popup.scroll(-480), "to the bottom");
    assert_eq!((popup.layout.visible_slots(), popup.focused()), (8..12, Some(9)));
    assert_eq!(popup.activate(9), Some(Act::Launch(app("9.exe", None))), "Enter launches the tile on screen");
    assert!(popup.scroll(120));
    assert_eq!(popup.focused(), Some(9), "a tile still on screen keeps focus");
}

#[test]
fn a_frame_that_takes_the_padding_refits_the_tiles_to_the_client_left() {
    // 3 px across: a 1 px pad around a 1 px tile. A 2 px frame leaves a 1 px client.
    let g = grid(2, vec![app("a.exe", None), app("b.exe", None)]);
    let mut popup = GridPopup::new(0, &g, &px(), (3, 3));
    assert_eq!(popup.layout.tile(&px(), 0).map(|t| t.cell), Some(RECT { left: 1, top: 1, right: 2, bottom: 2 }));
    popup.hover = Some(0);
    assert!(popup.fit(&px(), (1, 1)));
    assert_eq!(popup.layout.size, (1, 1));
    let cell = popup.layout.tile(&px(), 0).map(|t| t.cell);
    assert_eq!(cell, Some(RECT { left: 0, top: 0, right: 1, bottom: 1 }), "the tile column is in the client");
    assert_eq!(popup.hover, None, "the tiles moved under the pointer");
    assert!(!popup.fit(&px(), (1, 1)), "the same client changes nothing");
}

#[test]
fn a_refit_keeps_the_focused_tile_in_view() {
    let g = grid(1, vec![Slot::Empty, Slot::Empty, Slot::Empty, app("d.exe", None)]);
    // Two rows fit; the focused tile is on the fourth.
    let mut popup = GridPopup::new(0, &g, &px(), (200, 176));
    assert_eq!(popup.layout.visible_slots(), 2..4);
    assert!(popup.fit(&px(), (200, 100)));
    assert_eq!(popup.layout.visible_slots(), 3..4);
}

/// One column with an empty second row, in a view of one row.
fn gapped() -> GridPopup {
    let slots = vec![app("a.exe", None), Slot::Empty, app("b.exe", None), app("c.exe", None)];
    GridPopup::new(0, &grid(1, slots), &px(), (200, 92))
}

#[test]
fn scrolling_past_an_empty_row_restores_focus_on_the_next_tile() {
    let mut popup = gapped();
    assert!(popup.scroll(-120));
    assert_eq!((popup.layout.visible_slots(), popup.focused()), (1..2, None), "nothing to act on");
    assert!(popup.scroll(-120));
    assert_eq!(popup.focused(), Some(2));
    assert!(!popup.ring, "the wheel shows no ring");
    assert_eq!(popup.activate(2), Some(Act::Launch(app("b.exe", None))));
    assert_eq!(popup.navigate(popup_grid_nav::Move::Down).new, Some(3), "on from b, not back to a");
    assert_eq!((popup.layout.visible_slots(), popup.ring), (3..4, true));
}

#[test]
fn an_arrow_on_an_empty_row_goes_on_from_the_view() {
    use popup_grid_nav::Move;
    for (mv, to) in [(Move::Down, 2), (Move::Right, 2), (Move::Up, 0), (Move::Left, 0)] {
        let mut popup = gapped();
        assert!(popup.scroll(-120));
        assert_eq!(popup.navigate(mv).new, Some(to), "{mv:?}");
        assert_eq!(popup.layout.visible_slots(), to..to + 1);
    }
}

#[test]
fn focus_comes_back_in_the_column_it_left() {
    let mut slots = vec![app("a", None), app("b", None), Slot::Empty, Slot::Empty];
    slots.extend([app("c", None), app("d", None)]);
    let mut popup = GridPopup::new(0, &grid(2, slots), &px(), (300, 92));
    popup.navigate(popup_grid_nav::Move::Right);
    assert!(popup.scroll(-120));
    assert_eq!(popup.focused(), None);
    assert!(popup.scroll(-120));
    assert_eq!((popup.focused(), popup.ring), (Some(5), true), "the ring a key showed stays");
}
