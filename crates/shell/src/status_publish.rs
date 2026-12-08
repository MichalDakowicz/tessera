//! Putting status reads on the bar: compare each read with its snapshot and repaint only what
//! changed (one cell and its visible tooltip), and apply a new effective item mask (layout,
//! press and hover, tooltip, the shared glyph font), with the pure rules for which sources are
//! watched and which items get a cell.

use super::*;
use crate::status::{live, stopped};
use crate::status_font::GlyphFont;
use crate::status_layout::StatusItem;
use crate::status_signal::Source;
use crate::status_watch::Reading;

/// Which status items have a live source; Notifications needs none.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Live {
    pub volume: bool,
    pub network: bool,
    /// Watched, and the last read found a system battery.
    pub battery: bool,
}

/// The items that get a cell: enabled in config and, except Notifications, with a live source.
pub(crate) fn effective(cfg: &tessera_core::Status, live: Live) -> StatusMask {
    use crate::status_layout::StatusItem as I;
    [(I::Volume, cfg.volume && live.volume), (I::Network, cfg.network && live.network)]
        .into_iter()
        .chain([(I::Battery, cfg.battery && live.battery), (I::Notifications, cfg.notifications)])
        .filter(|&(_, on)| on)
        .fold(StatusMask::EMPTY, |m, (item, _)| m.with(item))
}

/// Whether each source should be watched. Audio and network need the UI thread's STA; power
/// arrives as window messages and does not.
pub(crate) fn wanted(cfg: &tessera_core::Status, sta: bool) -> [bool; 3] {
    [cfg.volume && sta, cfg.network && sta, cfg.battery]
}

/// What the shared glyph font needs for a new mask.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FontOp {
    Keep,
    Make,
    Free,
}

/// The glyph font exists exactly while some cell is shown.
pub(crate) fn font_op(any_cell: bool, has_font: bool) -> FontOp {
    match (any_cell, has_font) {
        (true, false) => FontOp::Make,
        (false, true) => FontOp::Free,
        _ => FontOp::Keep,
    }
}

/// Store `reading` in its snapshot. Returns the item it belongs to when the snapshot changed.
pub(crate) fn store(status: &mut status_glyph::Status, reading: Reading) -> Option<StatusItem> {
    fn set<T: PartialEq>(slot: &mut T, v: T) -> bool {
        let changed = *slot != v;
        *slot = v;
        changed
    }
    let (item, changed) = match reading {
        Reading::Volume(v) => (StatusItem::Volume, set(&mut status.volume, v)),
        Reading::Network(n, name) => {
            let a = set(&mut status.network, n);
            (StatusItem::Network, set(&mut status.net_name, name) | a)
        }
        Reading::Battery(b) => (StatusItem::Battery, set(&mut status.battery, b.unwrap_or_default())),
    };
    changed.then_some(item)
}

/// A fresh read of a live source: the mask follows a battery coming or going, otherwise only
/// a changed cell repaints.
///
/// # Safety
///
/// `bar` is the live bar on the UI thread with no `STATE` borrow held.
pub(crate) unsafe fn publish(bar: HWND, reading: Reading) {
    let changed = STATE.with(|s| store(&mut s.borrow_mut().status, reading));
    if sync_mask(bar) {
        return;
    }
    if let Some(item) = changed {
        repaint(bar, item);
    }
}

/// Drop a removed source's snapshot, so a later registration starts from unknown.
pub(crate) fn forget(source: Source) {
    STATE.with(|s| {
        let st = &mut s.borrow_mut().status;
        match source {
            Source::Volume => st.volume = Default::default(),
            Source::Network => {
                st.network = Default::default();
                st.net_name = String::new();
            }
            Source::Power => st.battery = Default::default(),
        }
    });
}

/// Recompute the effective mask from the config and the live sources and apply it. Returns
/// whether it changed (the whole bar then repaints).
///
/// # Safety
///
/// `bar` is the bar on the UI thread with no `STATE` borrow held: hiding the tip sends
/// messages. After `status::stop` it does nothing.
pub(crate) unsafe fn sync_mask(bar: HWND) -> bool {
    if stopped() {
        return false;
    }
    let live = live();
    let Some((dpi, op)) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let mask = effective(&s.cfg.taskbar.status, live);
        if s.status.mask == mask {
            return None;
        }
        s.status.mask = mask;
        s.invalidate_layout();
        // The cells moved, so a press, hover or partial wheel names the old geometry.
        s.pointer = pointer::Pointer::default();
        crate::status_wheel::reset();
        Some((s.dpi, font_op(mask != StatusMask::EMPTY, !s.status_font.font.is_invalid())))
    }) else {
        return false;
    };
    pointer::hide_tip();
    if stopped() {
        return true; // The bar went while the tip hid: no font for it, nothing to invalidate.
    }
    let old = match op {
        FontOp::Keep => GlyphFont::default(),
        FontOp::Make => {
            let f = status_font::create(dpi);
            STATE.with(|s| std::mem::replace(&mut s.borrow_mut().status_font, f))
        }
        FontOp::Free => STATE.with(|s| std::mem::take(&mut s.borrow_mut().status_font)),
    };
    // No paint is running: the font is selected only inside one.
    status_font::free(old);
    let _ = InvalidateRect(Some(bar), None, false);
    true
}

/// Repaint `item`'s cell, and refresh its tooltip if that is the one showing.
unsafe fn repaint(bar: HWND, item: StatusItem) {
    let kind = Kind::Status(item);
    let r = with_bar_layout(client_rect(bar), |_, l| l.buttons.iter().find(|b| b.kind == kind).map(|b| b.r));
    // An omitted cell on a short bar has nothing to repaint.
    let Some(r) = r else { return };
    let _ = InvalidateRect(Some(bar), Some(&r), false);
    if tooltip::shown() && STATE.with(|s| s.borrow().pointer.hover == Some(kind)) {
        // No borrow is held: showing measures and moves the tip window.
        if !tooltip::show(bar, WPARAM(0)) {
            pointer::hide_tip();
        }
    }
}
