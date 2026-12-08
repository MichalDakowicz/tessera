//! Putting prepared popup content in a new window: create it hidden, publish its state, give it
//! the popover material and frame, then show it in place of the popup it replaces. Shared by the
//! row popups and the grid popup.

use super::*;
use popup_open::{is_popup_open, open_mode, publish, OpenMode, Publish};
use popup_swap::Retired;

/// Where a prepared popup goes and what it replaces.
pub(super) struct Placing {
    pub bar: HWND,
    /// The popup STATE named when this open began, and whether it was live then.
    pub previous: HWND,
    pub was_replacing: bool,
    /// The invoking button and its rect in screen coordinates.
    pub kind: Kind,
    pub button: RECT,
    pub edge: tessera_core::Edge,
    pub work: RECT,
    /// Client size.
    pub width: i32,
    pub height: i32,
    /// `State::pins_generation` the content was read at.
    pub generation: u64,
}

/// What one kind of popup keeps in STATE. The fields it does not use stay empty.
#[derive(Default)]
pub(super) struct Body {
    pub popup: Option<(usize, Option<usize>)>,
    pub wins: Vec<HWND>,
    pub pins: Vec<usize>,
    pub grids: popup_more::Grids,
    pub overflow: bool,
    pub view: popup_rows::View,
    pub images: popup_prepare::RowImages,
    pub grid: Option<Box<popup_grid::GridPopup>>,
}

/// The bar's edge and the work area measured from the bar on screen, which floats inside its
/// reservation.
///
/// # Safety
///
/// `bar` must be the live bar window, with no STATE borrow held.
pub(super) unsafe fn anchor_area(bar: HWND) -> (tessera_core::Edge, RECT) {
    let edge = STATE.with(|s| s.borrow().cfg.taskbar.position);
    let (work, mon) = work_area(bar);
    let mut bar_rect = RECT::default();
    let work = match GetWindowRect(bar, &mut bar_rect) {
        Ok(()) => popover::placement::to_visible_bar(edge, work, mon, bar_rect),
        Err(_) => work,
    };
    (edge, work)
}

/// Inherit the previous popup's remembered app and focus if `fg` is still that popup, so
/// destroying it in `close()` does not lose the window Escape should return focus to.
pub(super) fn inherit_focus(fg: HWND) -> Option<(HWND, focus::Saved)> {
    if fg.0.is_null() {
        return None;
    }
    STATE.with(|s| {
        let s = s.borrow();
        (s.popup_hwnd == fg).then_some((s.popup_prev, s.popup_focus))
    })
}

/// Create the popup window for `look` and `body` and put it on screen. Returns it only if it is
/// still the open popup. Content that is not published is dropped here.
///
/// # Safety
///
/// `at.bar` must be the live bar window on this thread, with no STATE borrow held.
pub(super) unsafe fn show(at: Placing, look: Look, body: Body) -> Option<HWND> {
    let Placing { bar, previous, was_replacing, kind, button, edge, work, width: w, height: h, generation } = at;
    let gap = look.st.m.gap;
    // Centred on its button along the bar, `gap` from the bar, inside the work area.
    let place = |w, h| popover::placement::place(popover::placement::Kind::Flyout, edge, work, button, w, h, gap);
    let r = place(w, h);
    let hinst = GetModuleHandleW(None).ok()?;
    let p = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        POPUP_CLASS,
        w!(""),
        // Hidden until the material and DWM frame below are on, so the first frame is already
        // rounded and outlined: DWM's own outline when it rounds the window, `WS_BORDER` on the
        // opaque path otherwise.
        WS_POPUP,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        Some(bar),
        None,
        Some(hinst.into()),
        None,
    )
    .ok()?;
    let mode = open_mode(was_replacing, is_popup_open(previous));
    if mode == OpenMode::Abort {
        let _ = DestroyWindow(p);
        return None;
    }
    // Copy the remembered app and focus while the old popup is still foreground and named by
    // STATE; both are gone once it is replaced below.
    let inherited = inherit_focus(GetForegroundWindow());
    // A fading popup goes now. An open one stays on screen until the new one is composed.
    if mode == OpenMode::Animate {
        close();
    }
    // Creating the window sends messages: the bar may have moved or laid out again, or the
    // content may have been reloaded.
    let anchor = input::button_screen_rect(bar, kind);
    let current = STATE.with(|s| s.borrow().pins_generation == generation);
    let end = publish(mode, anchor, button, current);
    if end != Publish::Go {
        let _ = DestroyWindow(p);
        if end == Publish::Cancel {
            popup::cancel(previous);
        }
        return None;
    }
    // The popup takes the foreground below; remember the app that had it, so a window row
    // minimises that app as its bar button would. Fall back to the last known active app when
    // tessera itself is in front (e.g. a popup reopened from the overflow list).
    let (prev, focus) = match inherited {
        Some(saved) => saved,
        None => {
            let fg = GetForegroundWindow();
            let prev = if fg.0.is_null() || own_window(fg) { STATE.with(|s| s.borrow().active) } else { fg };
            (prev, focus::remember())
        }
    };
    let style = look.st;
    // The replaced popup's icons and fonts leave STATE here and are freed after the borrow.
    let stale = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.popup = body.popup;
        s.popup_down = None;
        s.popup_prev = prev;
        s.popup_focus = focus;
        s.popup_hwnd = p;
        s.popup_anchor = button;
        s.popup_kind = Some(kind);
        s.popup_wins = body.wins;
        s.popup_pins = body.pins;
        s.popup_grids = body.grids;
        s.popup_overflow = body.overflow;
        s.popup_view = body.view;
        (
            std::mem::replace(&mut s.popup_imgs, body.images),
            std::mem::replace(&mut s.popup_grid, body.grid),
            s.popup_look.replace(look),
        )
    });
    drop(stale);
    // From here every return destroys the replaced popup.
    let retired = (mode == OpenMode::ReplaceNow).then(|| Retired::new(previous));
    let (outline, backdrop) = material::apply_popover(p, &style, style.c.flyout);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        // Only if this popup is still the open one (the frame change sends messages).
        if s.popup_hwnd == p {
            if let Some(l) = s.popup_look.as_mut() {
                l.outline = outline;
                l.backdrop = backdrop;
            }
        }
    });
    // The frame change sends messages; show only a popup that is still the open one.
    if popup::superseded(p) {
        return None;
    }
    // `WS_BORDER` on the opaque path takes its width from the client area: grow the window so
    // the client keeps the measured size, and place it again at that size.
    let (ow, oh) = outer_size(p, w, h);
    if (ow, oh) != (w, h) {
        // Placement clamps the outer size to the work area: keep a client pixel past the frame.
        let r = popup_open::keep_client(place(ow, oh), work, (ow - w, oh - h));
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(p, None, r.left, r.top, r.right - r.left, r.bottom - r.top, flags);
        if popup::superseded(p) {
            return None;
        }
        // The frame may have kept less than the measured client: lay the tiles out in it.
        popup_grid::fit_client(p, false);
    }
    // A fresh popup slides in; a replacement appears at full opacity over the old one.
    popup_swap::present(p, edge, retired);
    (!popup::superseded(p)).then_some(p)
}
