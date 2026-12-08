//! Bar, popup and Start menu material: opacity, Acrylic and Mica backdrops, and the floating
//! shape. Nothing here runs for the default (Solid, 100 %, not floating) until a non-default
//! material has been applied once: that keeps the plain opaque GDI path and the window
//! attributes untouched. Going back to the default afterwards restores them (see `apply`).
//!
//! Present choice: the frame goes into a window with its frame extended over the whole client
//! area (`DwmExtendFrameIntoClientArea`), by BitBlt of a premultiplied DIB (see `surface.rs`).
//! DWM then composes that bitmap with its alpha over the system backdrop, which is the only way
//! the DWM Acrylic and Mica backdrops can sit under our own drawing. `UpdateLayeredWindow`
//! would give alpha too, but a layered window cannot take a system backdrop.
//!
//! Acrylic does not use the system backdrop: DWM keeps that in its solid inactive fallback for a
//! window that is never active, like the bar. The accent policy (`set_accent`) blurs anyway.
//! When the system cannot apply the chosen backdrop, or Windows would only draw its opaque
//! fallback (transparency effects off or high contrast; see `system.rs`), `apply`
//! falls back to Solid at the configured opacity and records that in `State::effective_backdrop`.
//! Each popover paints with the backdrop its own window got.

mod paint;
mod system;
mod window;

pub(crate) use paint::{alpha_on, backdrop, needs_alpha, popover_spec, spec};
pub(crate) use window::{reextend, unextend};

use super::popover::corners::Outline;
use super::*;
use std::cell::Cell;
use tessera_core::Backdrop;
use window::{border, extend, set_attr, set_backdrop};
use windows::Win32::Graphics::Dwm::*;

thread_local! {
    /// A non-default material was applied at least once, so windows must be reset when it is gone.
    static APPLIED: Cell<bool> = const { Cell::new(false) };
}

/// Everything `apply` needs from STATE, copied out so no borrow is held across DWM calls.
struct Inputs {
    /// The backdrop this window asks for.
    want: Backdrop,
    alpha: bool,
    dark: bool,
    radius: i32,
    floating: bool,
    opacity: u8,
    color: u32,
}

/// # Safety
///
/// Reads the Windows settings that decide whether DWM blurs (see `system::allowed`); nothing
/// is pumped, so holding the STATE borrow is fine.
unsafe fn inputs(s: &State, bar: bool) -> Inputs {
    // The bar asks Windows afresh; popovers follow what the bar got.
    let want = if bar { system::allowed(s.cfg.theme.backdrop) } else { backdrop(s) };
    inputs_for(s, bar, want)
}

/// `inputs` for a window that asks for `want`.
fn inputs_for(s: &State, bar: bool, want: Backdrop) -> Inputs {
    Inputs {
        want,
        alpha: needs_alpha(s.cfg.theme.opacity, want, bar && s.cfg.taskbar.floating),
        dark: s.pal.dark,
        radius: s.cfg.theme.corner_radius as i32,
        floating: bar && s.cfg.taskbar.floating,
        opacity: s.cfg.theme.opacity,
        color: if bar { s.pal.bar_bg } else { s.pal.menu_bg },
    }
}

/// The backdrop a window left at the default keeps, or None when its attributes must be set:
/// the default (opaque path) is left alone until a non-default material was `applied` once.
fn untouched(i: &Inputs, applied: bool) -> Option<Backdrop> {
    (!i.alpha && !applied).then_some(i.want)
}

/// The bar records the backdrop it got, which its paint and the popovers follow.
fn record(s: &mut State, bar: bool, got: Backdrop) {
    if bar {
        s.effective_backdrop = Some(got);
    }
}

/// Bring `hwnd`'s DWM attributes in line with the config and return the backdrop that took
/// effect. `bar` is the taskbar itself; popups and the Start menu pass false and follow what the
/// bar found. When the system cannot apply the backdrop this falls back to Solid at the
/// configured opacity, and the bar records that in STATE. Until a non-default material has been
/// applied once the default is left completely alone. Back to Solid 100 % (and not floating)
/// afterwards this restores the defaults. No STATE borrow is held across the DWM calls.
///
/// # Safety
///
/// `hwnd` must be a live window owned by this thread, with no `STATE` borrow held across DWM or `SendMessageW`.
pub(crate) unsafe fn apply(hwnd: HWND, bar: bool) -> Backdrop {
    apply_tinted(hwnd, bar, None)
}

/// A popover window: the material tinted with `tint` (the style's flyout fill, or Start's
/// surface), then the style's DWM corners. A window DWM rounds gets its outline from DWM, so
/// `WS_BORDER` comes off (it would draw square inside the rounded clip); a square style draws
/// its own outline when painting; when DWM refuses the corner preference the opaque path keeps
/// `WS_BORDER`.
/// Returns who outlines the window and the backdrop it got, which its paint must follow
/// (`popover_spec`). No STATE borrow is held across the DWM calls.
///
/// # Safety
///
/// `hwnd` must be a live popup owned by this thread, with no `STATE` borrow held.
pub(crate) unsafe fn apply_popover(hwnd: HWND, st: &popover::Style, tint: u32) -> (Outline, Backdrop) {
    let got = apply_tinted(hwnd, false, Some(tint));
    // After `apply`, which resets the corner preference of a window that is not floating.
    let outline = popover::corners::apply(hwnd, st);
    let alpha = STATE.with(|s| needs_alpha(s.borrow().cfg.theme.opacity, got, false));
    border(hwnd, outline.ws_border(alpha));
    (outline, got)
}

/// `apply`, with `tint` (0xRRGGBB) in place of the palette's background for the Acrylic tint.
///
/// # Safety
///
/// The same window and borrow requirements as `apply` hold.
unsafe fn apply_tinted(hwnd: HWND, bar: bool, tint: Option<u32>) -> Backdrop {
    let mut i = STATE.with(|s| inputs(&s.borrow(), bar));
    if let Some(t) = tint {
        i.color = t;
    }
    // Even untouched, the bar records a Solid fallback (Acrylic at 100 % with transparency
    // effects off), so nothing paints or asks for the material it could not have.
    if let Some(got) = untouched(&i, APPLIED.get()) {
        STATE.with(|s| record(&mut s.borrow_mut(), bar, got));
        return got;
    }
    let want = i.want;
    let mut got = want;
    if i.alpha {
        APPLIED.set(true);
        if !set_backdrop(hwnd, want, &i) {
            got = Backdrop::Solid;
            set_backdrop(hwnd, got, &i);
        }
    } else {
        got = Backdrop::Solid;
        set_backdrop(hwnd, got, &i);
    }
    STATE.with(|s| record(&mut s.borrow_mut(), bar, got));
    // A fallback to Solid at 100 % ends up on the opaque path after all.
    let alpha = needs_alpha(i.opacity, got, i.floating);
    if !alpha {
        if bar {
            surface::release(surface::Slot::Bar);
        }
        // Restore the default the alpha path changed: automatic backdrop.
        set_attr(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_AUTO.0);
    }
    // Alpha path: extend the frame over the client area so DWM honours the DIB's alpha.
    extend(hwnd, if alpha { -1 } else { 0 });
    // A popover's `WS_BORDER` is decided by who outlines it: `apply_popover` sets it.
    if bar && alpha {
        // Make DWM draw the backdrop in its active state although the bar is never activated.
        let _ = SendMessageW(hwnd, WM_NCACTIVATE, Some(WPARAM(1)), Some(LPARAM(-1)));
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
    got
}

/// Re-apply to every tessera window (config or theme changed). The bar goes first: it decides
/// which backdrop the popup and Start menu follow.
///
/// # Safety
///
/// `bar` must be the live bar window on this thread, with no `STATE` borrow held.
pub(crate) unsafe fn apply_all(bar: HWND) {
    apply(bar, true);
    popup_look::reapply();
    start::apply_material();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_untouched_bar_records_its_solid_fallback() {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.cfg.theme.backdrop = Backdrop::Acrylic;
            s.cfg.theme.opacity = 100;
            s.cfg.taskbar.floating = false;
            s.effective_backdrop = None;
            // Windows will not blur, so the bar asks for Solid at 100 %: the opaque default.
            let i = inputs_for(&s, true, Backdrop::Solid);
            let got = untouched(&i, false);
            assert_eq!(got, Some(Backdrop::Solid));
            record(&mut s, true, got.unwrap());
            assert_eq!(backdrop(&s), Backdrop::Solid);
            assert!(spec(&s, true).is_none());
            // Popovers follow the bar and stay on the opaque path too.
            let p = inputs_for(&s, false, backdrop(&s));
            assert_eq!((p.want, p.alpha), (Backdrop::Solid, false));
            assert_eq!(untouched(&p, false), Some(Backdrop::Solid));
            // A popover never records.
            record(&mut s, false, Backdrop::Mica);
            assert_eq!(backdrop(&s), Backdrop::Solid);
        });
    }
}
