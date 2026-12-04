//! Config grid identities and the shared icon for the two adjacent bar regions.

use super::*;

#[derive(Default)]
pub(crate) struct GridProjection {
    pub(crate) leading: Vec<usize>,
    pub(crate) trailing: Vec<usize>,
}

impl GridProjection {
    pub(crate) fn new(cfg: &Config) -> Self {
        let mut grids = Self::default();
        for (index, grid) in cfg.grids.iter().enumerate() {
            let region = match grid.placement {
                Placement::NextToStart => &mut grids.leading,
                Placement::NextToTray => &mut grids.trailing,
                Placement::InTaskbar | Placement::StartMenu => continue,
            };
            if grid.slots.iter().any(|slot| !matches!(slot, Slot::Empty)) {
                region.push(index);
            }
        }
        grids
    }

    fn is_empty(&self) -> bool {
        self.leading.is_empty() && self.trailing.is_empty()
    }
}

pub(crate) struct GridIcon(HICON);

impl GridIcon {
    /// Borrow the icon handle for drawing. The wrapper retains ownership.
    pub(crate) fn handle(&self) -> HICON {
        self.0
    }
}

impl Drop for GridIcon {
    fn drop(&mut self) {
        // SAFETY: The stock icon is owned by this wrapper and is destroyed once.
        unsafe {
            let _ = DestroyIcon(self.handle());
        }
    }
}

/// Keep one stock icon while any adjacent grid needs it.
///
/// # Safety
///
/// Call on the COM-initialized UI thread without a STATE borrow. The shell query can dispatch messages.
pub(crate) unsafe fn sync_icon() {
    let (wanted, loaded) = STATE.with(|s| {
        let s = s.borrow();
        (!s.adjacent_grids.is_empty(), s.grid_icon.is_some())
    });
    match (wanted, loaded) {
        (true, false) => {
            // SAFETY: SIID_FOLDER is a valid stock icon ID and no STATE borrow is held.
            let icon = unsafe { stock_icon(SIID_FOLDER) };
            if !icon.is_invalid() {
                let icon = GridIcon(icon);
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    if !s.adjacent_grids.is_empty() && s.grid_icon.is_none() {
                        s.grid_icon = Some(icon);
                    }
                });
            }
        }
        (false, true) => {
            let old = STATE.with(|s| s.borrow_mut().grid_icon.take());
            logo::clear_cache();
            drop(old);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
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

    fn install(cfg: &Config) -> reload::Diff {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let diff = reload::diff(&s.cfg, cfg);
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
    fn releases_the_shared_icon_when_the_last_grid_is_removed() {
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        let mut cfg = Config {
            grids: vec![grid(Placement::NextToStart, "First"), grid(Placement::NextToTray, "Second")],
            ..Default::default()
        };
        // SAFETY: This test owns its COM initialization and uses the icon only on this thread.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            install(&cfg);
            sync_icon();
            let icon = STATE.with(|s| s.borrow().grid_icon.as_ref().unwrap().handle());
            cfg.grids.pop();
            install(&cfg);
            sync_icon();
            assert_eq!(STATE.with(|s| s.borrow().grid_icon.as_ref().unwrap().handle()), icon);

            cfg.grids.clear();
            install(&cfg);
            sync_icon();
            assert!(STATE.with(|s| s.borrow().grid_icon.is_none()));
            let copied = CopyIcon(icon);
            if let Ok(copy) = copied {
                let _ = DestroyIcon(copy);
            }
            CoUninitialize();
            assert!(copied.is_err());
        }
    }
}
