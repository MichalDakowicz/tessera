//! Bar input: hit testing and left clicks.

use super::*;

pub(crate) fn point(lparam: LPARAM) -> POINT {
    POINT { x: (lparam.0 & 0xFFFF) as i16 as i32, y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32 }
}

pub(crate) unsafe fn hit(hwnd: HWND, lparam: LPARAM) -> Option<Kind> {
    let p = point(lparam);
    let c = client_rect(hwnd);
    STATE.with(|s| {
        layout(&c, &s.borrow())
            .into_iter()
            .find(|b| p.x >= b.r.left && p.x < b.r.right && p.y >= b.r.top && p.y < b.r.bottom)
            .map(|b| b.kind)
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
                start::show(hwnd, r);
            }
        }
        Kind::Win(g) => {
            let (wins, active) = STATE.with(|s| {
                let s = s.borrow();
                let ws: Vec<HWND> =
                    groups(&s).get(g).map(|ws| ws.iter().map(|&j| s.wins[j].hwnd).collect()).unwrap_or_default();
                (ws, s.active)
            });
            click_windows(hwnd, kind, wins, active);
        }
        Kind::Pin(i) => open_pin(hwnd, i, kind),
        Kind::Overflow => {
            let (pins, wins) = STATE.with(|s| hidden(hwnd, &s.borrow()));
            if let Some(r) = button_screen_rect(hwnd, Kind::Overflow) {
                show_list(hwnd, pins, wins, r);
            }
        }
        Kind::Clock => {}
    }
}

/// Pins and windows of the window groups that have no button on the bar, in bar order.
fn hidden(hwnd: HWND, s: &State) -> (Vec<usize>, Vec<HWND>) {
    // SAFETY: GetClientRect only reads the bar window; it pumps no messages.
    let shown = layout(&unsafe { client_rect(hwnd) }, s);
    let vis = |k: Kind| shown.iter().any(|b| b.kind == k);
    let pins = (0..s.pins.len()).filter(|&i| !vis(Kind::Pin(i))).collect();
    let grp = groups(s);
    let wins =
        grp.iter().enumerate().filter(|(g, _)| !vis(Kind::Win(*g))).flat_map(|(_, ws)| ws).map(|&j| s.wins[j].hwnd);
    (pins, wins.collect())
}

/// Click on pin `i`: launch it, or show its running windows or its group items in a popup
/// anchored to the button `at` (the pin itself, or the overflow button when it is hidden).
pub(crate) unsafe fn open_pin(hwnd: HWND, i: usize, at: Kind) {
    let Some((target, wins, active)) = STATE.with(|s| {
        let s = s.borrow();
        let ws: Vec<HWND> = pin_wins(&s, i).iter().map(|&j| s.wins[j].hwnd).collect();
        s.pins.get(i).map(|p| (p.target.clone(), ws, s.active))
    }) else {
        return;
    };
    match target {
        None => {
            if let Some(r) = button_screen_rect(hwnd, at) {
                show_popup(hwnd, i, vec![], r);
            }
        }
        Some(t) if wins.is_empty() => {
            let t = wide(&t);
            ShellExecuteW(Some(hwnd), w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
        }
        Some(_) => click_windows(hwnd, at, wins, active),
    }
}

/// One window: restore, focus or minimize it. Several: list them in a flyout.
pub(crate) unsafe fn click_windows(bar: HWND, kind: Kind, wins: Vec<HWND>, active: HWND) {
    match wins.len() {
        0 => {}
        1 => toggle(wins[0], active),
        _ => {
            if let Some(r) = button_screen_rect(bar, kind) {
                show_popup(bar, 0, wins, r);
            }
        }
    }
}

/// Screen-space rectangle of a bar button, for anchoring popups.
pub(crate) unsafe fn button_screen_rect(hwnd: HWND, kind: Kind) -> Option<RECT> {
    let c = client_rect(hwnd);
    let r = STATE.with(|s| layout(&c, &s.borrow()).into_iter().find(|b| b.kind == kind).map(|b| b.r))?;
    let mut tl = POINT { x: r.left, y: r.top };
    let mut br = POINT { x: r.right, y: r.bottom };
    let _ = ClientToScreen(hwnd, &mut tl);
    let _ = ClientToScreen(hwnd, &mut br);
    Some(RECT { left: tl.x, top: tl.y, right: br.x, bottom: br.y })
}
