//! Bar input: hit testing and left clicks.

use super::*;

pub(crate) fn point(lparam: LPARAM) -> POINT {
    POINT { x: (lparam.0 & 0xFFFF) as i16 as i32, y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32 }
}

pub(crate) unsafe fn hit(hwnd: HWND, lparam: LPARAM) -> Option<Kind> {
    let p = point(lparam);
    let c = client_rect(hwnd);
    with_bar_layout(c, |_, layout| layout.buttons.iter().find(|b| pointer::inside(&b.r, p)).map(|b| b.kind))
}

/// Whether clicking bar button `kind` opens a popup (overflow, group pin, or multi-window slot).
pub(crate) fn button_opens_popup(kind: Kind, is_group_pin: bool, win_count: usize) -> bool {
    match kind {
        Kind::Overflow => true,
        Kind::Pin(_) => is_group_pin || win_count > 1,
        Kind::Win(_) => win_count > 1,
        Kind::Start | Kind::Clock => false,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PopupBarPress {
    CancelAndRestore,
    Swap,
    StartButton,
    PassThrough,
}

fn popup_bar_press_action(hit: Option<Kind>, is_group_pin: bool, win_count: usize) -> PopupBarPress {
    match hit {
        None | Some(Kind::Clock) => PopupBarPress::CancelAndRestore,
        Some(Kind::Start) => PopupBarPress::StartButton,
        Some(k) if button_opens_popup(k, is_group_pin, win_count) => PopupBarPress::Swap,
        Some(_) => PopupBarPress::PassThrough,
    }
}

/// Route a bar press while a popup has the foreground.
///
/// # Safety
/// `bar` must be a live bar window on this UI thread; no STATE borrow may be held.
pub(crate) unsafe fn popup_bar_press(bar: HWND) -> PopupBarPress {
    let popup = STATE.with(|s| s.borrow().popup_hwnd);
    if popup.0.is_null() || GetForegroundWindow() != popup {
        return PopupBarPress::PassThrough;
    }
    let mut p = POINT::default();
    if GetCursorPos(&mut p).is_err() || !ScreenToClient(bar, &mut p).as_bool() {
        return PopupBarPress::PassThrough;
    }
    with_bar_layout(client_rect(bar), |s, layout| {
        let hit = layout.buttons.iter().find(|b| pointer::inside(&b.r, p)).map(|b| b.kind);
        let is_group_pin = matches!(hit, Some(Kind::Pin(i)) if s.pins.get(i).is_some_and(|pin| pin.target.is_none()));
        let count = hit.map_or(0, |k| layout.groups.of_kind(k).len());
        popup_bar_press_action(hit, is_group_pin, count)
    })
}

pub(crate) unsafe fn open_start() {
    let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_LWIN, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    };
    SendInput(&[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)], std::mem::size_of::<INPUT>() as i32);
}

pub(crate) unsafe fn left_click(hwnd: HWND, kind: Kind) {
    match kind {
        Kind::Start => {
            if GetKeyState(VK_SHIFT.0 as i32) < 0 {
                open_start();
            } else if let Some(r) = button_screen_rect(hwnd, Kind::Start) {
                start::open_menu(hwnd, r);
            }
        }
        Kind::Win(_) => {
            let (wins, active) = with_bar_layout(client_rect(hwnd), |s, layout| {
                let ws = layout.groups.of_kind(kind).iter().map(|&j| s.wins[j].hwnd).collect();
                (ws, s.active)
            });
            click_windows(hwnd, kind, wins, active);
        }
        Kind::Pin(i) => open_pin(hwnd, i, kind),
        Kind::Overflow => {
            let (pins, wins) = with_bar_layout(client_rect(hwnd), hidden);
            if let Some(r) = button_screen_rect(hwnd, Kind::Overflow) {
                show_list(hwnd, pins, wins, r);
            }
        }
        Kind::Clock => {}
    }
}

/// Rows of the overflow popup: the pins with no button on the bar, then one window for each
/// window group with no button (its title window; clicking the row opens the whole group).
fn hidden(s: &State, layout: &bar_layout::BarLayout) -> (Vec<usize>, Vec<HWND>) {
    let g = &layout.groups;
    let (pins, grps) = hidden_items(&layout.buttons, s.pins.len(), g.grp.len());
    let wins = grps.into_iter().filter_map(|i| labels::title_win(&s.wins, s.active, Kind::Win(i), g));
    (pins, wins.map(|j| s.wins[j].hwnd).collect())
}

/// Pin and window-group indices without a button among `shown`, each in bar order.
fn hidden_items(shown: &[Btn], pins: usize, groups: usize) -> (Vec<usize>, Vec<usize>) {
    let vis = |k: Kind| shown.iter().any(|b| b.kind == k);
    ((0..pins).filter(|&i| !vis(Kind::Pin(i))).collect(), (0..groups).filter(|&g| !vis(Kind::Win(g))).collect())
}

/// Click on pin `i`: launch it, or show its running windows or its group items in a popup
/// anchored to the button `at` (the pin itself, or the overflow button when it is hidden).
pub(crate) unsafe fn open_pin(hwnd: HWND, i: usize, at: Kind) {
    let Some((target, wins, active)) = with_bar_layout(client_rect(hwnd), |s, layout| {
        let ws: Vec<HWND> = layout.groups.of_kind(Kind::Pin(i)).iter().map(|&j| s.wins[j].hwnd).collect();
        s.pins.get(i).map(|p| (p.target.clone(), ws, s.active))
    }) else {
        return;
    };
    if button_opens_popup(Kind::Pin(i), target.is_none(), wins.len()) {
        if let Some(r) = button_screen_rect(hwnd, at) {
            let (pin, list) = if target.is_none() { (i, vec![]) } else { (0, wins) };
            show_popup(hwnd, pin, list, r);
        }
    } else if let Some(w) = wins.first().copied() {
        toggle(w, active);
    } else if let Some(t) = target {
        let t = wide(&t);
        ShellExecuteW(Some(hwnd), w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

/// One window: restore, focus or minimize it. Several: list them in a flyout.
pub(crate) unsafe fn click_windows(bar: HWND, kind: Kind, wins: Vec<HWND>, active: HWND) {
    if button_opens_popup(Kind::Win(0), false, wins.len()) {
        if let Some(r) = button_screen_rect(bar, kind) {
            show_popup(bar, 0, wins, r);
        }
    } else if let Some(w) = wins.first().copied() {
        toggle(w, active);
    }
}

/// Screen-space rectangle of a bar button, for anchoring popups.
pub(crate) unsafe fn button_screen_rect(hwnd: HWND, kind: Kind) -> Option<RECT> {
    let c = client_rect(hwnd);
    let r = with_bar_layout(c, |_, layout| layout.buttons.iter().find(|b| b.kind == kind).map(|b| b.r))?;
    let mut tl = POINT { x: r.left, y: r.top };
    let mut br = POINT { x: r.right, y: r.bottom };
    let _ = ClientToScreen(hwnd, &mut tl);
    let _ = ClientToScreen(hwnd, &mut br);
    Some(RECT { left: tl.x, top: tl.y, right: br.x, bottom: br.y })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::tests::base;
    use crate::layout::{compute, LayoutIn};

    #[test]
    fn popup_press_routes_each_bar_target() {
        use PopupBarPress::*;
        assert_eq!(popup_bar_press_action(None, false, 0), CancelAndRestore);
        assert_eq!(popup_bar_press_action(Some(Kind::Clock), false, 0), CancelAndRestore);
        assert_eq!(popup_bar_press_action(Some(Kind::Pin(1)), true, 0), Swap);
        assert_eq!(popup_bar_press_action(Some(Kind::Start), false, 0), StartButton);
        assert_eq!(popup_bar_press_action(Some(Kind::Win(0)), false, 1), PassThrough);
    }

    #[test]
    fn button_opens_popup_matches_only_popup_opening_slots() {
        assert!(button_opens_popup(Kind::Overflow, false, 0));
        assert!(button_opens_popup(Kind::Pin(0), true, 0), "group pin always opens a popup");
        assert!(!button_opens_popup(Kind::Pin(0), false, 0), "unopened app pin launches");
        assert!(!button_opens_popup(Kind::Pin(0), false, 1), "single-window pin toggles");
        assert!(button_opens_popup(Kind::Pin(0), false, 2), "multi-window pin opens a list");
        assert!(!button_opens_popup(Kind::Win(0), false, 0));
        assert!(!button_opens_popup(Kind::Win(0), false, 1), "single unpinned window toggles");
        assert!(button_opens_popup(Kind::Win(0), false, 2), "multi-window group opens a list");
        assert!(!button_opens_popup(Kind::Start, true, 3));
        assert!(!button_opens_popup(Kind::Clock, true, 3));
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
}
