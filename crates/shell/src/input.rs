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
                start::toggle_menu(hwnd, r);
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
        Kind::Pin(i) => {
            let (target, wins, active) = STATE.with(|s| {
                let s = s.borrow();
                let ws: Vec<HWND> = pin_wins(&s, i).iter().map(|&j| s.wins[j].hwnd).collect();
                (s.pins[i].target.clone(), ws, s.active)
            });
            if target.is_none() {
                let c = client_rect(hwnd);
                let r =
                    STATE.with(|s| layout(&c, &s.borrow()).into_iter().find(|b| b.kind == Kind::Pin(i)).map(|b| b.r));
                if let Some(r) = r {
                    let mut tl = POINT { x: r.left, y: r.top };
                    let mut br = POINT { x: r.right, y: r.bottom };
                    let _ = ClientToScreen(hwnd, &mut tl);
                    let _ = ClientToScreen(hwnd, &mut br);
                    show_popup(hwnd, i, vec![], RECT { left: tl.x, top: tl.y, right: br.x, bottom: br.y });
                }
                return;
            }
            if wins.is_empty() {
                if let Some(t) = target {
                    let t = wide(&t);
                    ShellExecuteW(Some(hwnd), w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
                }
            } else {
                click_windows(hwnd, kind, wins, active);
            }
        }
        Kind::Clock => {}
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
