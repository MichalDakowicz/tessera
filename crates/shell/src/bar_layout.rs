//! Shared window groups and client-space geometry for bar paint and input.

use super::*;
use std::cell::Ref;

pub(crate) struct BarLayout {
    client: RECT,
    pub(crate) groups: Groups,
    pub(crate) buttons: Vec<Btn>,
}

impl BarLayout {
    fn compute(client: RECT, s: &State) -> Self {
        let groups = Groups::of(s);
        let grids = &s.adjacent_grids;
        let buttons = compute_adjacent(&layout_input(&client, s, &groups), &grids.leading, &grids.trailing);
        Self { client, groups, buttons }
    }

    /// The callback may share the cached layout and must not pump window messages.
    pub(crate) fn with<T>(client: RECT, s: &State, f: impl FnOnce(&Self) -> T) -> T {
        let cache = &s.layout_cache;
        // Check the size here as well as in WM_SIZE, in case input or paint arrives during a move.
        if let Some(layout) = cache.try_borrow().ok().and_then(|cached| {
            Ref::filter_map(cached, |entry| entry.as_ref().filter(|layout| layout.client == client)).ok()
        }) {
            return f(&layout);
        }

        let fresh = Self::compute(client, s);
        let Ok(mut cached) = cache.try_borrow_mut() else {
            // A re-entrant lookup can see a new client rect while the old layout is in use.
            return f(&fresh);
        };
        *cached = Some(fresh);
        drop(cached);
        f(cache.borrow().as_ref().unwrap())
    }
}

impl State {
    /// Discard the index and rectangle snapshot when its inputs change.
    pub(crate) fn invalidate_layout(&mut self) {
        *self.layout_cache.get_mut() = None;
    }

    pub(crate) fn invalidate_layout_if_resized(&mut self, client: RECT) {
        if self.layout_cache.get_mut().as_ref().is_some_and(|layout| layout.client != client) {
            self.invalidate_layout();
        }
    }

    pub(crate) fn set_active_window(&mut self, active: HWND) {
        if self.active != active {
            self.active = active;
            self.invalidate_layout();
        }
    }
}

/// Read state and its current layout together. The callback must not pump window messages.
pub(crate) fn with_bar_layout<T>(client: RECT, f: impl FnOnce(&State, &BarLayout) -> T) -> T {
    STATE.with(|state| {
        let s = state.borrow();
        BarLayout::with(client, &s, |layout| f(&s, layout))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENT: RECT = RECT { left: 0, top: 0, right: 48, bottom: 600 };

    #[test]
    fn invalidates_on_resize_or_active_window_change() {
        with_bar_layout(CLIENT, |_, _| ());
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let active = s.active;
            s.set_active_window(active);
            s.invalidate_layout_if_resized(CLIENT);
            assert!(s.layout_cache.get_mut().is_some());

            s.set_active_window(HWND(std::ptr::dangling_mut()));
            assert!(s.layout_cache.get_mut().is_none());
            BarLayout::with(CLIENT, &s, |_| ());
            assert!(s.layout_cache.get_mut().is_some());

            s.invalidate_layout_if_resized(RECT { bottom: CLIENT.bottom - 1, ..CLIENT });
            assert!(s.layout_cache.get_mut().is_none());
        });
    }

    #[test]
    fn reentrant_resize_uses_fresh_layout_without_replacing_borrowed_cache() {
        let resized = RECT { right: 600, bottom: 48, ..CLIENT };
        with_bar_layout(CLIENT, |s, cached| {
            BarLayout::with(resized, s, |fresh| {
                assert_eq!(fresh.client, resized);
                assert_eq!(fresh.buttons, BarLayout::compute(resized, s).buttons);
            });
            BarLayout::with(CLIENT, s, |layout| assert!(std::ptr::eq(layout, cached)));
        });
        with_bar_layout(resized, |s, cached| {
            assert_eq!(cached.client, resized);
            assert_eq!(s.layout_cache.borrow().as_ref().unwrap().client, resized);
        });
    }

    #[test]
    fn cached_layout_matches_fresh_layout_after_activation_and_resize() {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let taskbar = &mut s.cfg.taskbar;
            taskbar.position = Edge::Left;
            taskbar.icon_size = 24;
            taskbar.show_start = true;
            taskbar.show_clock = false;
            taskbar.labels = Labels::Titles;
            taskbar.label_width = 200;
            s.pins.push(Pin {
                label: "Editor".into(),
                target: None,
                exe: "editor.exe".into(),
                icon: HICON::default(),
                img: None,
                aumid: None,
                local: None,
                synced: false,
                items: vec![],
                contents: false,
            });
            for (i, (exe, title, title_px)) in [
                ("editor.exe", "Short", 40),
                ("editor.exe", "Longer document title", 120),
                ("reader.exe", "Another window", 80),
            ]
            .into_iter()
            .enumerate()
            {
                s.wins.push(Win {
                    hwnd: HWND((i + 1) as *mut c_void),
                    title: title.into(),
                    exe: exe.into(),
                    icon: HICON::default(),
                    img: None,
                    aumid: None,
                    path: String::new(),
                    title_px,
                });
            }
        });
        let check = |client| {
            with_bar_layout(client, |s, cached| {
                let groups = Groups::of(s);
                assert_eq!(cached.groups.grp, groups.grp);
                assert_eq!(cached.groups.pins, groups.pins);
                assert_eq!(cached.buttons, BarLayout::compute(client, s).buttons);
                cached.buttons.iter().find(|b| b.kind == Kind::Pin(0)).map(|b| b.r)
            })
        };
        let before = check(CLIENT).unwrap();
        assert_eq!(check(CLIENT), Some(before));
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let active = s.wins[1].hwnd;
            s.set_active_window(active);
        });
        let after = check(CLIENT).unwrap();
        assert!(after.bottom - after.top > before.bottom - before.top);

        // The smaller client fits Start and Overflow. This exercises the size check on use,
        // without first calling the WM_SIZE handler.
        let narrow = RECT { bottom: 142, ..CLIENT };
        assert_eq!(check(narrow), None);
        with_bar_layout(narrow, |_, cached| {
            assert!(cached.buttons.iter().any(|b| b.kind == Kind::Overflow));
        });
    }
}
