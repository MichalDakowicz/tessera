//! Tooltips for the Start footer's buttons ("Settings", "Power", the account's name), in the
//! bar's own tip window (`tooltip`). Shown after the system hover delay over a footer button,
//! hidden when the pointer moves to another button or leaves the menu, on a press or key, and
//! when the menu closes. No borrow is held across the tip's window calls.

use super::*;
use windows::Win32::UI::Controls::HOVER_DEFAULT;

/// The tip text for footer button `f`; `name` is the account's display name.
fn label(f: Foot, name: &str) -> &str {
    match f {
        Foot::Account => name,
        Foot::Settings => "Settings",
        Foot::Power => "Power",
    }
}

/// The footer button under the pointer moved from `before` to `now`: a new button hides the
/// tip, and asks for the hover (to show it) and the leave (to hide it) messages.
pub(super) unsafe fn moved(hwnd: HWND, before: Option<Foot>, now: Option<Foot>) {
    if before == now {
        return;
    }
    tooltip::hide();
    if now.is_some() {
        let mut tme = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_HOVER | TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: HOVER_DEFAULT,
        };
        let _ = TrackMouseEvent(&mut tme);
    }
}

/// WM_MOUSEHOVER: show the tip for the footer button under the pointer, unless a press is on.
pub(super) unsafe fn hovered(hwnd: HWND) {
    let c = client_rect(hwnd);
    let (m, acct) = start_footer::geometry();
    let tip = START.with(|st| {
        let st = st.borrow();
        let st = st.as_ref().filter(|st| st.win == hwnd && !st.closing && st.press.is_none())?;
        let f = st.foot_hover.filter(|f| feet(acct).contains(f))?;
        let name = st.account.as_ref().map_or("", |a| a.name.as_str());
        Some((foot_rect(f, &c, &m, acct), label(f, name).to_owned()))
    });
    let Some((r, text)) = tip.filter(|(_, t)| !t.trim().is_empty()) else { return };
    let mut pts = [POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom }];
    MapWindowPoints(Some(hwnd), None, &mut pts);
    let btn = RECT { left: pts[0].x, top: pts[0].y, right: pts[1].x, bottom: pts[1].y };
    // No borrow is held: showing the tip sends it window messages.
    tooltip::show_text(hwnd, btn, &text);
}

/// WM_MOUSELEAVE: the pointer left the menu, so nothing in the footer is under it.
pub(super) unsafe fn left(hwnd: HWND) {
    tooltip::hide();
    let changed = START.with(|st| {
        let mut st = st.borrow_mut();
        st.as_mut().filter(|st| st.win == hwnd).is_some_and(|st| st.foot_hover.take().is_some())
    });
    if changed {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn footer_tips_name_the_button_or_the_account() {
        assert_eq!(label(Foot::Settings, "Ada"), "Settings");
        assert_eq!(label(Foot::Power, "Ada"), "Power");
        assert_eq!(label(Foot::Account, "Ada Byron"), "Ada Byron");
    }
}
