//! Popover corners: who outlines the window, and the radii of the marks that stay square when
//! a style's items are square.

use std::mem::size_of_val;

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{FrameRect, GetStockObject, SetDCBrushColor, DC_BRUSH, HBRUSH, HDC};

use super::Style;
use crate::theme;

/// Who outlines a popover window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Outline {
    /// DWM refused the corner preference (Windows 10): `WS_BORDER` on the opaque path.
    #[default]
    System,
    /// DWM rounds the window and draws its outline.
    Dwm,
    /// The style's corners are square: tessera draws the 1 px outline.
    Own,
}

impl Outline {
    /// From the style's `dwm_round` flag and whether DWM accepted that corner preference.
    fn from(round: bool, accepted: bool) -> Outline {
        match (accepted, round) {
            (false, _) => Outline::System,
            (true, true) => Outline::Dwm,
            (true, false) => Outline::Own,
        }
    }

    /// Whether the window needs `WS_BORDER`, on the alpha path or not.
    pub(crate) fn ws_border(self, alpha: bool) -> bool {
        self == Outline::System && !alpha
    }

    /// The alpha path's rounding spec: a square outline in the frame, unless DWM draws one.
    pub(crate) fn alpha_round(self) -> Option<i32> {
        (self != Outline::Dwm).then_some(0)
    }

    /// Whether the opaque paint draws the outline itself.
    fn painted(self, alpha: bool) -> bool {
        self == Outline::Own && !alpha
    }

    /// Px of each client edge the 1 px outline covers: drawn by the opaque paint, or carried by
    /// the alpha frame. DWM's outline and `WS_BORDER` lie outside the client.
    pub(crate) fn width(self, alpha: bool) -> i32 {
        i32::from(self.painted(alpha) || (alpha && self.alpha_round().is_some()))
    }

    /// The opaque path's own 1 px outline just inside `r`; call it after everything else.
    /// Uses the stock DC brush, so it does not allocate.
    ///
    /// # Safety
    ///
    /// `hdc` must be a live DC.
    pub(crate) unsafe fn draw(self, hdc: HDC, r: &RECT, colour: COLORREF, alpha: bool) {
        if self.painted(alpha) {
            SetDCBrushColor(hdc, colour);
            FrameRect(hdc, r, HBRUSH(GetStockObject(DC_BRUSH).0));
        }
    }
}

/// Ask DWM for the style's corners and, if accepted, set its border: the palette's colour on a
/// rounded window, none on a square one, which paints its own. For the system shadow, register
/// the class with CS_DROPSHADOW when `st.f.dwm_shadow` is set. Windows then follows the user's
/// shadow preference.
///
/// # Safety
///
/// `hwnd` must be a live popover window. The attribute pointers remain valid for each call.
pub(crate) unsafe fn apply(hwnd: HWND, st: &Style) -> Outline {
    let corner = if st.f.dwm_round { DWMWCP_ROUND } else { DWMWCP_DONOTROUND };
    let accepted = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        std::ptr::from_ref(&corner).cast(),
        size_of_val(&corner) as u32,
    )
    .is_ok();
    let outline = Outline::from(st.f.dwm_round, accepted);
    if accepted {
        let border = if st.f.dwm_round { theme::rgb(st.c.border) } else { COLORREF(DWMWA_COLOR_NONE) };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            std::ptr::from_ref(&border).cast(),
            size_of_val(&border) as u32,
        );
    }
    outline
}

/// Corner radius of the focus ring `by` px outside an item of `radius`; square around a square one.
pub(crate) fn ring(radius: i32, by: i32) -> i32 {
    if radius == 0 {
        0
    } else {
        radius + by
    }
}

/// Corner radius of a thin mark (selection pill, scroll thumb) `width` wide: round ends, unless
/// the style's items (of `radius`) are square.
pub(crate) fn cap(radius: i32, width: i32) -> i32 {
    if radius == 0 {
        0
    } else {
        width / 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_square_only_with_square_items() {
        assert_eq!((ring(0, 3), cap(0, 3), cap(0, 2)), (0, 0, 0));
        assert_eq!((ring(4, 3), ring(4, 1), cap(4, 3), cap(4, 2)), (7, 5, 1, 1));
        assert_eq!((ring(12, 3), cap(12, 4)), (15, 2));
    }

    #[test]
    fn the_scroll_thumb_stays_inside_a_client_outline() {
        use crate::popup_rows::{Rows, View};
        use Outline::*;
        assert_eq!([System, Dwm, Own].map(|o| o.width(false)), [0, 0, 1]);
        assert_eq!([System, Dwm, Own].map(|o| o.width(true)), [1, 0, 1]);
        let windows = Rows::new(&super::super::Px::new(&tessera_core::WINDOWS.metrics, 96));
        let flush = Rows { thumb_inset: 0, ..windows };
        let view = View::new(8, 4 * flush.row, flush.row);
        let right = |r: Rows, line| r.thumb(view, 8, 300, r.height(4), line).map(|t| (t.left, t.right));
        // A flush thumb gives up the outline's column and a 1 px gap, and keeps its width.
        assert_eq!((right(flush, 0), right(flush, 1)), (Some((298, 300)), Some((296, 298))));
        // An inset that already clears the outline does not move.
        assert_eq!(right(windows, 1), right(windows, 0));
    }

    #[test]
    fn each_corner_answer_has_one_outline() {
        use Outline::*;
        assert_eq!(Outline::from(true, true), Dwm);
        assert_eq!(Outline::from(false, true), Own);
        assert_eq!((Outline::from(true, false), Outline::from(false, false)), (System, System));
        // Opaque: exactly one of DWM, tessera's paint and WS_BORDER draws the line.
        assert_eq!([System, Dwm, Own].map(|o| o.ws_border(false)), [true, false, false]);
        assert_eq!([System, Dwm, Own].map(|o| o.painted(false)), [false, false, true]);
        // Alpha: the frame carries the outline unless DWM does; nothing else draws.
        assert_eq!([System, Dwm, Own].map(Outline::alpha_round), [Some(0), None, Some(0)]);
        assert_eq!([System, Dwm, Own].map(|o| o.ws_border(true) || o.painted(true)), [false; 3]);
    }
}
