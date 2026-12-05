//! The open popup's look: its resolved popover style, row metrics and fonts, the window class
//! with the system shadow, and reapplying the style when the theme or config changes.

use super::*;
use crate::popover::corners::Outline;

/// How the open popup looks: its resolved popover style, the fonts made for it and who
/// outlines the window. Made at open, replaced on a theme change, dropped at close.
pub(crate) struct Look {
    pub st: popover::Style,
    pub rows: popup_rows::Rows,
    pub fonts: popover::fonts::Fonts,
    pub outline: Outline,
    /// The backdrop the popup window got, which its paint follows.
    pub backdrop: tessera_core::Backdrop,
}

impl Look {
    /// Resolve the style and make its fonts, with the alpha path's text quality when that path
    /// is on. Fonts are plain GDI objects: no messages are pumped.
    pub(crate) unsafe fn new(s: &State) -> Look {
        let st = popover::resolve(s);
        let fonts = popover::fonts::Fonts::flyout(&st.m, material::alpha_on(s, false));
        Look {
            st,
            rows: popup_rows::Rows::new(&st.m),
            fonts,
            outline: Outline::default(),
            backdrop: material::backdrop(s),
        }
    }

    /// Rows draw in `body`, the empty-state text in `caption`; the bar's font stands in for
    /// either when GDI could not make it.
    pub(crate) fn body(&self, fallback: HFONT) -> HFONT {
        Some(self.fonts.body).filter(|f| !f.is_invalid()).unwrap_or(fallback)
    }

    pub(crate) fn caption(&self, fallback: HFONT) -> HFONT {
        Some(self.fonts.caption).filter(|f| !f.is_invalid()).unwrap_or(fallback)
    }

    /// Popup width for group `pin`'s items, or for the listed pins and windows: wide enough
    /// for the widest row text, or for the empty-state text, within the style's bounds.
    /// Measured once per open in a private memory DC; nothing is pumped.
    pub(crate) unsafe fn width(&self, s: &State, pin: usize, pins: &[usize], wins: &[HWND], len: usize) -> i32 {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return self.rows.min_w;
        }
        let measure = |font: HFONT, texts: &mut dyn Iterator<Item = &str>| {
            let old = SelectObject(dc, font.into());
            let w = texts.map(|t| clock::text_width(dc, t)).max().unwrap_or(0);
            SelectObject(dc, old);
            w
        };
        let w = if len == 0 {
            self.rows.empty_width(measure(self.caption(s.font), &mut std::iter::once(EMPTY)))
        } else if !pins.is_empty() || !wins.is_empty() {
            let pins = pins.iter().filter_map(|&i| s.pins.get(i)).map(|p| p.label.as_str());
            let wins = wins.iter().filter_map(|h| s.wins.iter().find(|w| w.hwnd == *h));
            self.rows.width(measure(self.body(s.font), &mut pins.chain(wins.map(|w| w.title.as_str()))))
        } else {
            let items = s.pins.get(pin).map_or(&[][..], |p| &p.items[..]);
            self.rows.width(measure(self.body(s.font), &mut items.iter().map(|it| it.label.as_str())))
        };
        let _ = DeleteDC(dc);
        w
    }
}

/// Shown in a group popup with no items.
pub(crate) const EMPTY: &str = "Empty group. Add items in tessera settings.";

/// Register the popup window class. The class gets `CS_DROPSHADOW` when the default popover
/// style asks for the system shadow; with DWM rounding on, Windows 11 draws it as the soft
/// flyout shadow and follows the user's shadow setting.
pub(crate) unsafe fn register(hinst: HINSTANCE) -> Result<()> {
    let shadow = tessera_core::def(&Default::default()).flags.dwm_shadow;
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
    (look.outline, look.backdrop) = material::apply_popover(h, &look.st, look.st.c.flyout);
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
