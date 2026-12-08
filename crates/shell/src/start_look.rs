//! The open Start menu's look: its resolved popover style, the fonts made for it, the edit
//! control's brush and the DWM frame, and reapplying them when the theme or config changes.

use super::*;
use crate::popover::{self, corners::Outline, fonts::Fonts, Style};

/// Made at open, refreshed on a theme or config change, dropped (fonts and brush freed) at
/// close.
pub(super) struct StartLook {
    pub(super) st: Style,
    pub(super) fonts: Fonts,
    /// Who outlines the window.
    pub(super) outline: Outline,
    /// The backdrop the menu window got, which its paint follows.
    pub(super) backdrop: tessera_core::Backdrop,
    /// Line height of the caption font, for the two stacked lines of a result row.
    pub(super) caption_h: i32,
    /// The edit control's background, in the style's field colour.
    pub(super) brush: HBRUSH,
    /// Widths of the "Show all" and "Show less" buttons: label, chevron and padding.
    pub(super) more_w: [i32; 2],
}

impl StartLook {
    /// Resolve the style and make its fonts and brush. Plain GDI objects: no messages are
    /// pumped.
    pub(super) unsafe fn new(s: &State) -> StartLook {
        let st = popover::resolve(s);
        // Text quality for the path the menu paints on now; a config change makes new fonts.
        let fonts = Fonts::new(&st.m, material::alpha_on(s, false));
        let caption_h = line_height(pick(fonts.caption, s.font));
        let more_w = start_home_paint::more_widths(&st.m, pick(fonts.caption, s.font), pick(fonts.chevron, s.font));
        StartLook {
            st,
            fonts,
            outline: Outline::default(),
            backdrop: material::backdrop(s),
            caption_h,
            brush: CreateSolidBrush(rgb(st.c.field)),
            more_w,
        }
    }

    /// The same look in new colours: a fresh brush, the same fonts and frame.
    unsafe fn recolour(&mut self, st: Style) {
        let old = std::mem::replace(&mut self.brush, CreateSolidBrush(rgb(st.c.field)));
        let _ = DeleteObject(old.into());
        self.st = st;
    }
}

impl Drop for StartLook {
    fn drop(&mut self) {
        // SAFETY: the menu owns the brush; the edit that used it is gone or no longer painting.
        let _ = unsafe { DeleteObject(self.brush.into()) };
    }
}

/// `font`, or `fallback` (the bar's font) when GDI could not make it.
pub(super) fn pick(font: HFONT, fallback: HFONT) -> HFONT {
    Some(font).filter(|f| !f.is_invalid()).unwrap_or(fallback)
}

/// The search field's fill and placeholder colours, from the open menu's look (or resolved
/// afresh when no menu is open).
pub(crate) fn field_colours() -> (u32, u32) {
    let open = START.with(|st| st.borrow().as_ref().map(|st| st.look.st.c));
    let c = open.unwrap_or_else(|| STATE.with(|s| popover::resolve(&s.borrow()).c));
    (c.field, c.field_text_tertiary)
}

/// The backdrop the open menu's window got (it can differ from the bar's after a fallback to
/// Solid), or None when no menu is open or the menu state is borrowed right now.
pub(crate) fn own_backdrop() -> Option<tessera_core::Backdrop> {
    START.with(|st| st.try_borrow().ok().and_then(|st| st.as_ref().map(|st| st.look.backdrop)))
}

/// Re-resolve the open menu's look and reapply its material and DWM frame (config or theme
/// changed). New fonts go to the edit control before the old ones are freed. No borrow is held
/// across the DWM calls or the messages.
pub(crate) unsafe fn apply_material() {
    let Some(win) = START.with(|st| st.borrow().as_ref().map(|st| st.win)) else { return };
    let mut look = STATE.with(|s| StartLook::new(&s.borrow()));
    (look.outline, look.backdrop) = material::apply_popover(win, &look.st, look.st.c.surface);
    let font = STATE.with(|s| pick(look.fonts.body, s.borrow().font));
    // The frame change sends messages; a menu closed meanwhile drops the new look here.
    let (edit, old) = START.with(|st| match st.borrow_mut().as_mut().filter(|st| st.win == win) {
        Some(st) => (Some(st.edit), Some(std::mem::replace(&mut st.look, look))),
        None => (None, Some(look)),
    });
    if let Some(edit) = edit {
        SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
    }
    drop(old);
    let _ = InvalidateRect(Some(win), None, false);
}

/// The palette changed: new colours and edit brush for the open menu, then repaint.
pub(crate) unsafe fn retheme() {
    let st = STATE.with(|s| popover::resolve(&s.borrow()));
    let edit = START.with(|m| {
        m.borrow_mut().as_mut().map(|m| {
            m.look.recolour(st);
            m.edit
        })
    });
    if let Some(edit) = edit {
        let _ = InvalidateRect(Some(edit), None, true);
        if let Ok(win) = GetParent(edit) {
            let _ = InvalidateRect(Some(win), None, false);
        }
    }
}
