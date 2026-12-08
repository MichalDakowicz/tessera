//! Group pages of the grid popup, without a window: opening, Back, empty and nested groups.

use super::*;
use popup_grid::BACK;
use popup_grid_nav::Move;
use tessera_core::{Grid, Placement, WINDOWS};

fn px() -> popover::Px {
    popover::Px::new(&WINDOWS.metrics, 96)
}

fn app(path: &str) -> Slot {
    Slot::App { path: path.into(), label: None }
}

fn group(label: &str, items: Vec<Slot>) -> Slot {
    Slot::Group { label: label.into(), items }
}

fn popup(columns: u8, slots: Vec<Slot>, available: (i32, i32)) -> GridPopup {
    let grid = Grid { name: "Agents".into(), placement: Placement::NextToStart, columns, rows: 1, slots };
    GridPopup::new(0, &grid, &px(), available)
}

/// Activate `i` the way a click or Enter does.
fn press(p: &mut GridPopup, i: usize) -> (Option<Slot>, bool) {
    p.act(&px(), i)
}

#[test]
fn a_group_tile_opens_its_page_under_a_back_row() {
    let games = group("Games", vec![app("x"), Slot::Empty, group("Nested", vec![app("y")]), app("z")]);
    let mut p = popup(3, vec![app("a"), games], (1000, 1000));
    let epoch = p.epoch;
    p.hover = Some(1);
    assert_eq!(press(&mut p, 1), (None, true));
    let m = px();
    assert_eq!((p.layout.header, p.layout.viewport.top), (m.list_row, m.flyout_pad + m.list_row));
    assert_eq!(p.title, "\u{2190}  Games");
    assert_eq!(p.layout.cols, 4, "four items, four columns");
    assert_eq!(p.items.len(), 4);
    assert!(p.items[2].as_ref().is_some_and(|t| !t.enabled), "a nested group is disabled");
    assert_eq!(p.focused(), Some(0), "the first tile that acts");
    assert_ne!(p.epoch, epoch, "icon lookups for the grid page are dropped");
    assert!((0..4).all(|i| p.icons.pending(i)));
    assert_eq!(p.hover, None);
    // The nested group does nothing; an app launches.
    assert_eq!(press(&mut p, 2), (None, false));
    assert_eq!(press(&mut p, 3), (Some(app("z")), false));
}

#[test]
fn back_restores_the_focused_tile_and_first_row() {
    let mut slots: Vec<Slot> = (0..6).map(|i| app(&format!("{i}"))).collect();
    slots[4] = group("Tools", vec![app("t")]);
    // One column, room for two rows.
    let mut p = popup(1, slots, (200, 176));
    for _ in 0..4 {
        p.navigate(Move::Down);
    }
    assert_eq!((p.focused(), p.layout.top()), (Some(4), 3));
    assert_eq!(press(&mut p, 4), (None, true));
    assert_eq!((p.at(), p.layout.top()), (Some(0), 0));
    // Up from the only tile reaches Back, and Enter on it goes back.
    assert_eq!(p.navigate(Move::Up).new, Some(BACK));
    assert_eq!(press(&mut p, BACK), (None, true));
    assert_eq!((p.focused(), p.layout.top(), p.layout.header), (Some(4), 3, 0));
    assert!(p.title.is_empty());
    assert_eq!(press(&mut p, BACK), (None, false), "the grid page has nothing to go back to");
}

#[test]
fn an_empty_group_keeps_focus_on_back() {
    let mut p = popup(2, vec![group("Empty", vec![]), app("a")], (1000, 1000));
    assert_eq!(p.focused(), Some(0), "a group acts, so it takes focus on open");
    assert_eq!(press(&mut p, 0), (None, true));
    assert_eq!(p.items, vec![None], "one hole for the message");
    assert_eq!(p.layout.size.1, 2 * px().flyout_pad + px().list_row + px().tile_h);
    assert_eq!(p.at(), Some(BACK));
    for mv in [Move::Down, Move::Next, Move::Up, Move::Last] {
        assert_eq!(p.navigate(mv).new, Some(BACK), "{mv:?}");
    }
    assert_eq!(press(&mut p, 0), (None, false), "the hole is inert");
    // A wheel over the page leaves focus on Back.
    p.keep_focus_in_view();
    assert_eq!(p.at(), Some(BACK));
    assert_eq!(press(&mut p, BACK), (None, true));
    assert_eq!(p.focused(), Some(0));
}

#[test]
fn the_back_row_spans_the_popup_above_the_tiles() {
    let m = px();
    let layout = popup_grid_layout::Layout::paged(&m, 2, 2, (1000, 1000), (m.list_row, 0));
    let (row, face) = layout.back(&m).unwrap();
    assert_eq!(
        row,
        RECT {
            left: m.flyout_pad,
            top: m.flyout_pad,
            right: layout.size.0 - m.flyout_pad,
            bottom: layout.viewport.top
        }
    );
    assert_eq!(layout.size.1, 2 * m.flyout_pad + m.list_row + m.tile_h);
    assert!(layout.hit_back(&m, POINT { x: face.left, y: face.top }));
    assert!(!layout.hit_back(&m, POINT { x: row.left, y: row.top }), "the ring's margin is inert");
    let tile = layout.tile(&m, 0).unwrap();
    assert_eq!(tile.cell.top, row.bottom, "tiles start under the row");
    assert_eq!(layout.hit(&m, POINT { x: face.left, y: face.top }, |_| true), None);
    // No row on a grid page; a cramped popup keeps a pixel for its tiles.
    assert!(popup_grid_layout::Layout::new(&m, 2, 2, (1000, 1000)).back(&m).is_none());
    let tight = popup_grid_layout::Layout::paged(&m, 1, 1, (200, 30), (m.list_row, 0));
    assert_eq!((tight.header, tight.viewport.bottom - tight.viewport.top), (21, 1));
}

#[test]
fn a_click_on_a_group_leaves_the_keyboard_focus_for_back() {
    let mut p = popup(3, vec![app("a"), app("b"), group("Tools", vec![app("t")])], (1000, 1000));
    assert_eq!(p.focused(), Some(0));
    // A click, not a key: focus stays on the first tile.
    assert_eq!(press(&mut p, 2), (None, true));
    assert_eq!(press(&mut p, BACK), (None, true));
    assert_eq!(p.focused(), Some(0));
}

#[test]
fn back_shows_the_same_first_slot_once_the_frame_takes_a_column() {
    let m = px();
    let mut slots: Vec<Slot> = (0..30).map(|i| app(&format!("{i}"))).collect();
    slots[16] = group("Tools", vec![app("t")]);
    // Four columns and two rows in the largest client; the frame leaves room for three.
    let mut p = popup(4, slots, (1000, 2 * m.flyout_pad + 2 * m.tile_h));
    assert_eq!(p.layout.cols, 4);
    let client = (p.layout.size.0 - 1, p.layout.size.1);
    assert!(p.fit(&m, client));
    assert_eq!(p.layout.cols, 3);
    p.layout.set_top(5);
    p.keep_focus_in_view();
    assert_eq!((p.layout.first(), p.focused()), (15, Some(15)));
    assert_eq!(press(&mut p, 16), (None, true));
    p.fit_page(&m, client);
    assert_eq!(press(&mut p, BACK), (None, true));
    // Laid out in the largest client again, then fitted to the frame's client as `changed` does.
    p.fit_page(&m, client);
    assert_eq!((p.layout.cols, p.layout.top(), p.focused()), (3, 5, Some(15)));
}

#[test]
fn tab_from_a_view_of_no_tiles_on_a_group_page_reaches_back() {
    let m = px();
    let mut items = vec![app("a")];
    items.extend((0..6).map(|_| Slot::Empty));
    items.push(group("Nested", vec![]));
    // One row on screen under the Back row; the second row holds only a disabled group.
    let mut p = popup(1, vec![group("Games", items)], (1000, 2 * m.flyout_pad + m.list_row + m.tile_h));
    assert_eq!(press(&mut p, 0), (None, true));
    assert_eq!((p.layout.cols, p.focused()), (4, Some(0)));
    p.layout.set_top(1);
    p.keep_focus_in_view();
    assert_eq!(p.at(), None);
    assert_eq!(p.navigate(Move::Next).new, Some(BACK), "Tab wraps through Back");
    assert_eq!(p.navigate(Move::Next).new, Some(0));
}

fn work(right: i32, bottom: i32) -> popup_grid_page::Area {
    (tessera_core::Edge::Bottom, RECT { left: 0, top: 0, right, bottom })
}

#[test]
fn a_page_takes_the_current_work_area_or_keeps_the_last_one() {
    let m = px();
    let mut p = popup(1, vec![group("Games", (0..4).map(|i| app(&format!("{i}"))).collect())], (1000, 1000));
    let opened = work(1000 + 2 * m.gap, 1000 + 2 * m.gap);
    p.area = Some(opened);
    assert_eq!(press(&mut p, 0), (None, true));
    assert_eq!(p.layout.cols, 4);
    // Windows cannot read the monitor: the area and the page laid out in it stay.
    assert_eq!(p.rearea(&m, None), Some(opened));
    assert_eq!((p.available, p.layout.cols), ((1000, 1000), 4));
    // The work area shrank to two tiles across since the popup opened: the page fits in it.
    let narrow = work(2 * m.tile_w + 2 * m.flyout_pad + 2 * m.gap, 1000);
    assert_eq!(p.rearea(&m, Some(narrow)), Some(narrow));
    assert_eq!(p.area, Some(narrow));
    assert_eq!(p.available, (2 * m.tile_w + 2 * m.flyout_pad, 1000 - 2 * m.gap));
    assert_eq!(p.layout.cols, 2);
    assert!(p.layout.size.0 <= p.available.0);
    // A page Back brings is capped by it too.
    assert_eq!(press(&mut p, BACK), (None, true));
    assert!(p.layout.size.0 <= p.available.0);
}

#[test]
fn the_back_row_spans_the_client_after_a_reflow_with_a_scroll_gutter() {
    let m = px();
    let mut p = popup(1, vec![group("Games", (0..8).map(|i| app(&format!("{i}"))).collect())], (1000, 1000));
    assert_eq!(press(&mut p, 0), (None, true));
    assert_eq!(p.layout.cols, 4);
    // The frame leaves a pixel less across and a row less down: three columns and a thumb.
    let client = (p.layout.size.0 - 1, p.layout.size.1 - m.tile_h);
    assert!(p.fit_page(&m, client));
    assert_eq!(p.layout.cols, 3);
    assert!(p.layout.size.0 < client.0, "the tiles and gutter take less than the client");
    let (row, _) = p.layout.back(&m).unwrap();
    assert_eq!((row.left, row.right), (m.flyout_pad, client.0 - m.flyout_pad));
}

#[test]
fn a_contents_folder_tile_opens_a_folder_page_under_back() {
    let docs = Slot::Folder { path: r"C:\Docs".into(), label: None, open: tessera_core::FolderOpen::Contents };
    let mut p = popup(2, vec![app("a"), docs], (1000, 1000));
    assert_eq!(press(&mut p, 1), (None, true));
    assert_eq!(p.title, "\u{2190}  Docs");
    assert_eq!(p.layout.header, px().list_row);
    assert_eq!(p.items, vec![None], "one cell until the contents come");
    assert_eq!(p.at(), Some(BACK));
    assert_eq!(press(&mut p, BACK), (None, true));
    assert_eq!(p.items.len(), 2);
}

#[test]
fn a_folder_page_from_the_bar_names_its_folder_with_no_back() {
    let model = popup_grid_model::Model::open_root_folder("Docs".into(), r"C:\Docs".into());
    let mut p = GridPopup::open(Kind::Pin(3), model, &px(), (1000, 1000));
    assert_eq!((p.opener, p.title.as_str()), (Kind::Pin(3), "Docs"));
    assert_eq!(p.layout.header, px().list_row);
    assert!(p.layout.back(&px()).is_some(), "the name row");
    assert_eq!(p.at(), Some(popup_grid::EXPLORER), "the Explorer action, its only control");
    assert_eq!(press(&mut p, BACK), (None, false), "the name row does nothing");
    assert_eq!(p.items, vec![None]);
}
