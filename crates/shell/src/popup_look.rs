//! The open popup's look: its resolved popover style, row metrics and fonts, the window class
//! with the system shadow, and reapplying the style when the theme or config changes.

use super::*;

/// How the open popup looks: its resolved popover style, the fonts made for it and whether DWM
/// rounds and outlines the window. Made at open, replaced on a theme change, dropped at close.
pub(crate) struct Look {
    pub st: popover::Style,
    pub rows: popup_rows::Rows,
    pub fonts: popover::fonts::Fonts,
    pub framed: bool,
}

impl Look {
    /// Resolve the style and make its fonts, with the alpha path's text quality when that path
    /// is on. Fonts are plain GDI objects: no messages are pumped.
    pub(crate) unsafe fn new(s: &State) -> Look {
        let st = popover::resolve(s);
        let fonts = popover::fonts::Fonts::new(&st.m, material::alpha_on(s, false));
        Look { st, rows: popup_rows::Rows::new(&st.m), fonts, framed: false }
    }
}

/// Register the popup window class. The class gets `CS_DROPSHADOW` when the default popover
/// style asks for the system shadow; with DWM rounding on, Windows 11 draws it as the soft
/// flyout shadow and follows the user's shadow setting.
pub(crate) unsafe fn register(hinst: HINSTANCE) -> Result<()> {
    let shadow = tessera_core::def(Default::default()).flags.dwm_shadow;
    let pc = WNDCLASSW {
        style: if shadow { CS_DROPSHADOW } else { WNDCLASS_STYLES(0) },
        lpfnWndProc: Some(popup_proc),
        hInstance: hinst,
        lpszClassName: POPUP_CLASS,
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        ..Default::default()
    };
    RegisterClassW(&pc);
    Ok(())
}

/// Resolve the open popup's style again and reapply its material and DWM frame (theme or
/// config changed). The DWM calls run with no STATE borrow held; the old fonts are freed after
/// the new look is in place, outside any paint.
pub(crate) unsafe fn reapply() {
    let Some((h, mut look)) = STATE.with(|s| {
        let s = s.borrow();
        (!s.popup_hwnd.0.is_null()).then(|| (s.popup_hwnd, Look::new(&s)))
    }) else {
        return;
    };
    look.framed = material::apply_popover(h, &look.st);
    // The frame change sends messages; a popup closed meanwhile drops the new look here.
    let old = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.popup_hwnd == h {
            s.popup_look.replace(look)
        } else {
            Some(look)
        }
    });
    drop(old);
    let _ = InvalidateRect(Some(h), None, false);
}
