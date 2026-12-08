use super::*;
use crate::layout::tests::base;
use crate::layout::{compute, LayoutIn};

#[test]
fn popup_press_routes_each_bar_target() {
    use PopupBarPress::*;
    assert_eq!(popup_bar_press_action(None, false, 0), CancelAndRestore);
    assert_eq!(popup_bar_press_action(Some(Kind::Clock), false, 0), CancelAndRestore);
    // A grid button stays out of the way of its popup: the press swaps or toggles on release.
    assert_eq!(popup_bar_press_action(Some(Kind::Grid(0)), false, 0), Swap);
    assert_eq!(popup_bar_press_action(Some(Kind::Pin(1)), true, 0), Swap);
    assert_eq!(popup_bar_press_action(Some(Kind::Start), false, 0), StartButton);
    assert_eq!(popup_bar_press_action(Some(Kind::Win(0)), false, 1), PassThrough);
    assert_eq!(popup_bar_press_action(Some(Kind::Overflow), false, 1), Swap);
    assert_eq!(popup_bar_press_action(Some(Kind::Overflow), false, 0), CancelAndRestore);
}

#[test]
fn button_opens_popup_matches_only_popup_opening_slots() {
    assert!(!button_opens_popup(Kind::Overflow, false, 0), "empty More opens nothing");
    assert!(button_opens_popup(Kind::Overflow, false, 1));
    assert!(button_opens_popup(Kind::Pin(0), true, 0), "group pin always opens a popup");
    assert!(!button_opens_popup(Kind::Pin(0), false, 0), "unopened app pin launches");
    assert!(!button_opens_popup(Kind::Pin(0), false, 1), "single-window pin toggles");
    assert!(button_opens_popup(Kind::Pin(0), false, 2), "multi-window pin opens a list");
    assert!(!button_opens_popup(Kind::Win(0), false, 0));
    assert!(!button_opens_popup(Kind::Win(0), false, 1), "single unpinned window toggles");
    assert!(button_opens_popup(Kind::Win(0), false, 2), "multi-window group opens a list");
    assert!(button_opens_popup(Kind::Grid(0), false, 0), "a grid cell always opens its tiles");
    assert!(!button_opens_popup(Kind::Start, true, 3));
    assert!(!button_opens_popup(Kind::Clock, true, 3));
}

#[test]
fn more_lists_adjacent_grids_that_overflow() {
    let grid = Grid {
        name: "Adjacent".into(),
        placement: Placement::NextToStart,
        columns: 1,
        rows: 1,
        slots: vec![Slot::App { path: "test.exe".into(), label: None }],
    };
    let cfg = Config { grids: vec![grid; 4], ..Default::default() };
    STATE.with(|s| reload::install_config(&mut s.borrow_mut(), &cfg, true));
    let client = RECT { right: 320, bottom: 48, ..Default::default() };
    with_bar_layout(client, |s, layout| {
        assert!(layout.buttons.iter().any(|b| b.kind == Kind::Overflow));
        let (grids, pins, wins) = hidden(s, layout).expect("hidden grids are More rows");
        assert!(pins.is_empty() && wins.is_empty());
        // Every grid is on the bar or listed, never both; the listed ones are in config order.
        for g in 0..4 {
            let listed = grids.lead.contains(&g);
            assert!(listed != layout.buttons.iter().any(|b| b.kind == Kind::Grid(g)), "grid {g}");
        }
        assert!(grids.lead.windows(2).all(|w| w[0] < w[1]) && grids.trail.is_empty());
        let count = popup_count(s, layout, Kind::Overflow);
        assert_eq!(count, grids.len());
        assert_eq!(popup_bar_press_action(Some(Kind::Overflow), false, count), PopupBarPress::Swap);
    });
}

#[test]
fn more_with_popup_rows_swaps_popups() {
    let pin = || Pin {
        label: String::new(),
        target: Some("test.exe".into()),
        exe: "test.exe".into(),
        icon: HICON::default(),
        img: None,
        aumid: None,
        local: None,
        synced: false,
        items: vec![],
        contents: false,
    };
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.pins = (0..12).map(|_| pin()).collect();
        s.invalidate_layout();
    });
    let client = RECT { right: 320, bottom: 48, ..Default::default() };
    with_bar_layout(client, |s, layout| {
        assert!(layout.buttons.iter().any(|b| b.kind == Kind::Overflow));
        let count = popup_count(s, layout, Kind::Overflow);
        assert!(count > 0);
        assert_eq!(popup_bar_press_action(Some(Kind::Overflow), false, count), PopupBarPress::Swap);
    });
}

#[test]
fn hidden_items_are_the_rest_in_bar_order() {
    // 3 pins and 4 groups on a bar with room for Start and four more slots.
    let i = LayoutIn { pins: 3, wins: 4, w: 100 + 24 + 5 * 48 - 4, ..base() };
    let shown = compute(&i);
    let kinds: Vec<Kind> = shown.iter().map(|b| b.kind).collect();
    assert_eq!(kinds, [Kind::Start, Kind::Pin(0), Kind::Pin(1), Kind::Pin(2), Kind::Overflow, Kind::Clock]);
    assert_eq!(hidden_items(&shown, 3, 4), (vec![], vec![0, 1, 2, 3]));
    // Fewer slots: the last pins join the hidden list, still in order.
    let shown = compute(&LayoutIn { w: 100 + 24 + 3 * 48 - 4, ..i });
    assert_eq!(hidden_items(&shown, 3, 4), (vec![1, 2], vec![0, 1, 2, 3]));
    // Every pin and group is either on the bar or in the list, never both.
    for w in 0..600 {
        let shown = compute(&LayoutIn { w, ..LayoutIn { pins: 3, wins: 4, ..base() } });
        let (hp, hg) = hidden_items(&shown, 3, 4);
        for p in 0..3 {
            assert!(hp.contains(&p) != shown.iter().any(|b| b.kind == Kind::Pin(p)), "{w} pin {p}");
        }
        for g in 0..4 {
            assert!(hg.contains(&g) != shown.iter().any(|b| b.kind == Kind::Win(g)), "{w} group {g}");
        }
    }
}
