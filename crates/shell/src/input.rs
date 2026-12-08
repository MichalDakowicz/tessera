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

/// Whether clicking bar button `kind` opens a popup (More with rows, a group pin or a folder pin
/// showing its contents (`pin_opens`, `Pin::opens_popup`), or a multi-window slot). `win_count`
/// is the button's `popup_count`.
pub(crate) fn button_opens_popup(kind: Kind, pin_opens: bool, win_count: usize) -> bool {
    match kind {
        Kind::Overflow => win_count > 0,
        Kind::Pin(_) => pin_opens || win_count > 1,
        Kind::Win(_) => win_count > 1,
        // Windows keeps the popup open on a press of its button and closes it on the release.
        Kind::Grid(_) => true,
        Kind::Start | Kind::Clock | Kind::Status(_) => false,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PopupBarPress {
    CancelAndRestore,
    Swap,
    StartButton,
    PassThrough,
}

fn popup_bar_press_action(hit: Option<Kind>, pin_opens: bool, win_count: usize) -> PopupBarPress {
    match hit {
        None | Some(Kind::Clock) => PopupBarPress::CancelAndRestore,
        // An empty More has nothing to list, so it counts as blank bar.
        Some(Kind::Overflow) if win_count == 0 => PopupBarPress::CancelAndRestore,
        Some(Kind::Start) => PopupBarPress::StartButton,
        Some(k) if button_opens_popup(k, pin_opens, win_count) => PopupBarPress::Swap,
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
        let pin_opens = matches!(hit, Some(Kind::Pin(i)) if s.pins.get(i).is_some_and(Pin::opens_popup));
        let count = hit.map_or(0, |k| popup_count(s, layout, k));
        popup_bar_press_action(hit, pin_opens, count)
    })
}

/// Windows behind bar button `kind`; for More, the rows its popup would list.
fn popup_count(s: &State, layout: &bar_layout::BarLayout, kind: Kind) -> usize {
    match kind {
        Kind::Overflow => hidden(s, layout).map_or(0, |(grids, pins, wins)| grids.len() + pins.len() + wins.len()),
        _ => layout.groups.of_kind(kind).len(),
    }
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
            let Some((grids, pins, wins)) = with_bar_layout(client_rect(hwnd), hidden) else { return };
            if let Some(r) = button_screen_rect(hwnd, Kind::Overflow) {
                show_list(hwnd, grids, pins, wins, r);
            }
        }
        Kind::Grid(i) => {
            if let Some(r) = button_screen_rect(hwnd, kind) {
                popup_grid_open::show_grid(hwnd, i, kind, r);
            }
        }
        Kind::Status(item) => status_actions::activate(hwnd, item),
        Kind::Clock => {}
    }
}

/// Rows of the overflow popup: the adjacent grids, pins and window groups with no button on the
/// bar. A window group lists its title window; clicking the row opens the whole group.
fn hidden(s: &State, layout: &bar_layout::BarLayout) -> Option<(popup_more::Grids, Vec<usize>, Vec<HWND>)> {
    let g = &layout.groups;
    let (pins, grps) = hidden_items(&layout.buttons, s.pins.len(), g.grp.len());
    let wins = grps.into_iter().filter_map(|i| labels::title_win(&s.wins, s.active, Kind::Win(i), g));
    let wins: Vec<_> = wins.map(|j| s.wins[j].hwnd).collect();
    let grids = popup_more::Grids::hidden(&layout.buttons, &s.adjacent_grids);
    (!grids.is_empty() || !pins.is_empty() || !wins.is_empty()).then_some((grids, pins, wins))
}

/// Pin and window-group indices without a button among `shown`, each in bar order.
fn hidden_items(shown: &[Btn], pins: usize, groups: usize) -> (Vec<usize>, Vec<usize>) {
    let vis = |k: Kind| shown.iter().any(|b| b.kind == k);
    ((0..pins).filter(|&i| !vis(Kind::Pin(i))).collect(), (0..groups).filter(|&g| !vis(Kind::Win(g))).collect())
}

/// Click on pin `i`: launch it, or show its running windows, its group items or a folder's
/// contents in a popup anchored to the button `at` (the pin itself, or the overflow button when
/// it is hidden).
pub(crate) unsafe fn open_pin(hwnd: HWND, i: usize, at: Kind) {
    let Some((target, wins, active, folder)) = with_bar_layout(client_rect(hwnd), |s, layout| {
        let ws: Vec<HWND> = layout.groups.of_kind(Kind::Pin(i)).iter().map(|&j| s.wins[j].hwnd).collect();
        s.pins.get(i).map(|p| (p.target.clone(), ws, s.active, popup_folder::pin_folder(s, i)))
    }) else {
        return;
    };
    if let Some(folder) = folder {
        if let Some(r) = button_screen_rect(hwnd, at) {
            popup_grid_open::show_folder(hwnd, Kind::Pin(i), (at, r), folder);
        }
    } else if button_opens_popup(Kind::Pin(i), target.is_none(), wins.len()) {
        if let Some(r) = button_screen_rect(hwnd, at) {
            let (pin, list) = if target.is_none() { (i, vec![]) } else { (0, wins) };
            show_popup(hwnd, pin, list, at, r);
        }
    } else if let Some(w) = wins.first().copied() {
        toggle(w, active);
    } else if let Some(t) = target {
        shell_open(Some(hwnd), &t);
    }
}

/// One window: restore, focus or minimize it. Several: list them in a flyout.
pub(crate) unsafe fn click_windows(bar: HWND, kind: Kind, wins: Vec<HWND>, active: HWND) {
    if button_opens_popup(Kind::Win(0), false, wins.len()) {
        if let Some(r) = button_screen_rect(bar, kind) {
            show_popup(bar, 0, wins, kind, r);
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
#[path = "input_tests.rs"]
pub(crate) mod tests;
