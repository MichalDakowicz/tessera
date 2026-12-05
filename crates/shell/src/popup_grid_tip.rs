//! The grid popup's tile tooltip: the full label of a tile whose caption is clipped, in the bar's
//! tip window.

use super::*;

/// WM_MOUSEHOVER: the full label of the tile under the pointer, if its caption is clipped.
///
/// # Safety
///
/// `hwnd` must be the open grid popup on the UI thread, with no STATE borrow held.
pub(crate) unsafe fn hovered(hwnd: HWND) {
    let tip = STATE.with(|s| {
        let s = s.borrow();
        let (g, l) = (s.popup_grid.as_ref()?, s.popup_look.as_ref()?);
        let i = g.hover.filter(|_| g.down.is_none())?;
        let (item, tile) = (g.items.get(i)?.as_ref()?, g.layout.tile(&l.st.m, i)?);
        let dc = GetDC(Some(hwnd));
        let old = SelectObject(dc, l.caption(s.font).into());
        let mut need = tile.label;
        let flags = DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_CALCRECT;
        text(dc, &item.label, &mut need, flags);
        SelectObject(dc, old);
        ReleaseDC(Some(hwnd), dc);
        let clipped = need.bottom - need.top > tile.label.bottom - tile.label.top;
        clipped.then(|| (tile.cell, item.label.clone()))
    });
    let Some((r, label)) = tip else { return };
    let mut pts = [POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom }];
    MapWindowPoints(Some(hwnd), None, &mut pts);
    let btn = RECT { left: pts[0].x, top: pts[0].y, right: pts[1].x, bottom: pts[1].y };
    // No borrow is held: showing the tip sends it window messages.
    tooltip::show_text(hwnd, btn, &label);
}
