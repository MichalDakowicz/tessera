use super::*;

const BAR: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 48 };

fn grid(placement: Placement, name: &str) -> Grid {
    Grid {
        name: name.into(),
        placement,
        columns: 1,
        rows: 1,
        slots: vec![
            Slot::Empty,
            Slot::App { path: "first.exe".into(), label: None },
            Slot::App { path: "second.exe".into(), label: None },
        ],
    }
}

fn install(cfg: &Config) -> reload_diff::Diff {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let diff = reload_diff::diff(&s.cfg, cfg);
        let grids_changed = s.cfg.grids != cfg.grids;
        reload::install_config(&mut s, cfg, grids_changed);
        diff
    })
}

fn visible_grids() -> Vec<(usize, String)> {
    with_bar_layout(BAR, |s, layout| {
        layout
            .buttons
            .iter()
            .filter_map(|b| match b.kind {
                Kind::Grid(index) => Some((index, s.cfg.grids[index].name.clone())),
                _ => None,
            })
            .collect()
    })
}

#[test]
fn projects_one_cell_per_nonempty_grid_in_each_regions_config_order() {
    let mut cfg = Config::default();
    cfg.grids.push(grid(Placement::InTaskbar, "Bar"));
    cfg.grids.push(grid(Placement::StartMenu, "Start"));
    let mut empty = grid(Placement::NextToTray, "Empty");
    empty.slots = vec![Slot::Empty, Slot::Empty];
    cfg.grids.push(empty);
    let base = cfg.grids.len();
    for n in [0, 1, 3] {
        cfg.grids.truncate(base);
        for _ in 0..n {
            cfg.grids.push(grid(Placement::NextToTray, "Shared"));
            cfg.grids.push(grid(Placement::NextToStart, "Shared"));
        }
        install(&cfg);
        let expected = (0..n).map(|i| base + 2 * i + 1).chain((0..n).map(|i| base + 2 * i));
        assert!(visible_grids().into_iter().map(|(i, _)| i).eq(expected));
        for (p, index) in [(Placement::InTaskbar, 0), (Placement::StartMenu, 1)] {
            assert!(grids_at(&cfg, p).eq([&cfg.grids[index]]));
        }
    }
}

#[test]
fn overflow_reuses_the_config_grid_indices() {
    use Placement::{NextToStart, NextToTray};
    let grids = [NextToTray, NextToStart, NextToTray, NextToStart];
    let cfg = Config { grids: grids.map(|placement| grid(placement, "Shared")).to_vec(), ..Default::default() };
    install(&cfg);
    let narrow = RECT { right: 320, ..BAR };
    with_bar_layout(narrow, |s, layout| {
        let grids = &s.adjacent_grids;
        let input = layout_input(&narrow, s, &layout.groups);
        let (_, hidden) = compute_with_overflow(&input, &grids.leading, &grids.trailing);
        let shown = [Kind::Start, Kind::Overflow, Kind::Grid(0), Kind::Grid(2), Kind::Clock];
        assert!(layout.buttons.iter().map(|b| b.kind).eq(shown));
        assert!(hidden.eq([Kind::Grid(1), Kind::Grid(3)]));
    });
}

#[test]
fn adjacent_reload_invalidates_cached_indices_without_rebuilding_pins() {
    let mut cfg = Config {
        grids: vec![grid(Placement::NextToStart, "First"), grid(Placement::NextToTray, "Second")],
        ..Default::default()
    };
    assert!(!install(&cfg).rebuild_pins);
    assert_eq!(visible_grids(), [(0, "First".into()), (1, "Second".into())]);
    let generation = STATE.with(|s| s.borrow().pins_generation);

    cfg.grids[1].name = "Renamed".into();
    assert!(!install(&cfg).rebuild_pins);
    assert_eq!(visible_grids(), [(0, "First".into()), (1, "Renamed".into())]);
    assert_ne!(STATE.with(|s| s.borrow().pins_generation), generation);

    cfg.grids.remove(0);
    assert!(!install(&cfg).rebuild_pins);
    assert_eq!(visible_grids(), [(0, "Renamed".into())]);
    cfg.grids.clear();
    assert!(!install(&cfg).rebuild_pins);
    assert!(visible_grids().is_empty());
}

#[test]
fn adjacent_reorder_updates_bar_order_without_rebuilding_pins() {
    let mut cfg = Config {
        grids: vec![grid(Placement::NextToStart, "First"), grid(Placement::NextToStart, "Second")],
        ..Default::default()
    };
    install(&cfg);
    assert_eq!(visible_grids(), [(0, "First".into()), (1, "Second".into())]);

    cfg.grids.swap(0, 1);
    assert!(!install(&cfg).rebuild_pins);
    assert_eq!(visible_grids(), [(0, "Second".into()), (1, "First".into())]);
}

#[test]
fn moving_between_pin_and_adjacent_placements_rebuilds_pins() {
    for from in [Placement::InTaskbar, Placement::StartMenu] {
        for to in [Placement::NextToStart, Placement::NextToTray] {
            let mut cfg = Config { grids: vec![grid(from, "Moving")], ..Default::default() };
            install(&cfg);
            assert!(visible_grids().is_empty());

            cfg.grids[0].placement = to;
            assert!(install(&cfg).rebuild_pins);
            assert_eq!(visible_grids(), [(0, "Moving".into())]);

            cfg.grids[0].placement = from;
            assert!(install(&cfg).rebuild_pins);
            assert!(visible_grids().is_empty());
        }
    }
}

#[test]
fn rebuilds_the_shared_icon_with_pins_and_releases_it_with_the_last_grid() {
    let mut cfg = Config {
        grids: vec![grid(Placement::NextToStart, "First"), grid(Placement::NextToTray, "Second")],
        ..Default::default()
    };
    // SAFETY: The test holds no STATE borrow and supplies owned icons on this thread.
    unsafe {
        install(&cfg);
        sync_icon_with(false, owned_test_icon);
        let icon = STATE.with(|s| s.borrow().grid_icon.as_ref().unwrap().handle());
        cfg.grids.pop();
        install(&cfg);
        sync_icon_with(false, || panic!("the icon query should not run"));
        assert_eq!(STATE.with(|s| s.borrow().grid_icon.as_ref().unwrap().handle()), icon);

        sync_icon_with(true, owned_test_icon);
        let rebuilt = STATE.with(|s| s.borrow().grid_icon.as_ref().unwrap().handle());
        assert_ne!(rebuilt, icon);
        assert_icon_destroyed(icon);

        cfg.grids.clear();
        install(&cfg);
        sync_icon_with(false, || panic!("the icon query should not run"));
        assert!(STATE.with(|s| s.borrow().grid_icon.is_none()));
        assert_icon_destroyed(rebuilt);
    }
}

fn owned_test_icon() -> HICON {
    // SAFETY: LoadIconW returns a shared system icon. CopyIcon returns an owned copy.
    unsafe { CopyIcon(LoadIconW(None, IDI_APPLICATION).unwrap()).unwrap() }
}

fn assert_icon_destroyed(icon: HICON) {
    // SAFETY: CopyIcon rejects a destroyed handle, and we own any copy it returns.
    unsafe {
        if let Ok(copy) = CopyIcon(icon) {
            let _ = DestroyIcon(copy);
            panic!("the original icon is still valid");
        }
    }
}
