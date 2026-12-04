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

mod system;

use super::popover::corners::Outline;
use super::surface::Spec;
use super::*;
use std::cell::Cell;
use tessera_core::Backdrop;
use windows::core::s;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetProcAddress;
use windows::Win32::UI::Controls::MARGINS;

thread_local! {
    /// A non-default material was applied at least once, so windows must be reset when it is gone.
    static APPLIED: Cell<bool> = const { Cell::new(false) };
}

/// Fill alpha (0..=255) of the background for a backdrop at `opacity` percent. Solid uses the
/// opacity itself. With Acrylic or Mica the material shows through, so our fill is the opacity
/// minus 30: 100 % is a 70 % tint over the material, 30 % is the pure material.
pub(crate) fn bg_alpha(backdrop: Backdrop, opacity: u8) -> u8 {
    let pct = match backdrop {
        Backdrop::Solid => opacity,
        _ => opacity.saturating_sub(30),
    }
    .min(100);
    ((u32::from(pct) * 255 + 50) / 100) as u8
}

/// Alpha of the DIB background. Acrylic is tinted by the accent policy (see `set_accent`), so
/// the DIB leaves it clear to avoid tinting twice; the other modes tint with the DIB itself.
pub(crate) fn dib_alpha(backdrop: Backdrop, opacity: u8) -> u8 {
    if backdrop == Backdrop::Acrylic {
        0
    } else {
        bg_alpha(backdrop, opacity)
    }
}

/// The backdrop in force: the configured one, or Solid when the system could not apply it.
pub(crate) fn backdrop(s: &State) -> Backdrop {
    s.effective_backdrop.unwrap_or(s.cfg.theme.backdrop)
}

/// Whether a surface needs the alpha path. `shaped` is the floating bar's rounded outline.
pub(crate) fn needs_alpha(opacity: u8, backdrop: Backdrop, shaped: bool) -> bool {
    backdrop != Backdrop::Solid || opacity < 100 || shaped
}

/// Whether the bar (`bar`) or a popup / Start menu is on the alpha path right now.
pub(crate) fn alpha_on(s: &State, bar: bool) -> bool {
    needs_alpha(s.cfg.theme.opacity, backdrop(s), bar && s.cfg.taskbar.floating)
}

/// The alpha-path description for the bar (`bar`) or a popup / Start menu, or None for the
/// opaque path. Popups and Start get a 1 px outline here instead of `WS_BORDER`, which would
/// draw with alpha 0 under glass.
pub(crate) fn spec(s: &State, bar: bool) -> Option<Spec> {
    if !alpha_on(s, bar) {
        return None;
    }
    let shaped = bar && s.cfg.taskbar.floating;
    let (t, p) = (&s.cfg.theme, &s.pal);
    Some(Spec {
        bg: if bar { p.bar_bg } else { p.menu_bg },
        bg_a: dib_alpha(backdrop(s), t.opacity),
        border: p.face_edge,
        round: if shaped {
            Some(corner_px(s))
        } else if bar {
            None
        } else {
            Some(0)
        },
    })
}

/// The alpha-path description for a popover drawn in `st` whose window got backdrop `got`: its
/// fill `bg` (the flyout fill, or Start's surface) under the content, and the square 1 px
/// outline unless DWM rounds and outlines the window.
pub(crate) fn popover_spec(s: &State, st: &popover::Style, outline: Outline, bg: u32, got: Backdrop) -> Option<Spec> {
    popover_spec_for(s.cfg.theme.opacity, st, outline, bg, got)
}

/// `popover_spec` from plain values, so the choice is unit tested.
fn popover_spec_for(opacity: u8, st: &popover::Style, outline: Outline, bg: u32, got: Backdrop) -> Option<Spec> {
    needs_alpha(opacity, got, false).then(|| Spec {
        bg,
        bg_a: dib_alpha(got, opacity),
        border: st.c.border,
        round: outline.alpha_round(),
    })
}

/// Corner radius of the floating bar in px. With a backdrop the DWM clips the material to its
/// own rounding (see `apply`), so the outline follows that instead of the setting.
pub(crate) fn corner_px(s: &State) -> i32 {
    let r = s.cfg.theme.corner_radius as i32;
    if backdrop(s) == Backdrop::Solid {
        sc(s, r)
    } else {
        match dwm_corner(r) {
            DWMWCP_ROUND => sc(s, 8),
            DWMWCP_ROUNDSMALL => sc(s, 4),
            _ => 0,
        }
    }
}

/// The DWM rounding bucket for a corner radius setting (unscaled, so it does not depend on DPI).
fn dwm_corner(r: i32) -> DWM_WINDOW_CORNER_PREFERENCE {
    match r {
        0 => DWMWCP_DONOTROUND,
        1..=5 => DWMWCP_ROUNDSMALL,
        _ => DWMWCP_ROUND,
    }
}

/// `DwmSetWindowAttribute` with a `u32`-sized value; true when the system accepted it.
///
/// # Safety
///
/// `hwnd` must be a live window handle on this thread.
unsafe fn set_attr(hwnd: HWND, attr: DWMWINDOWATTRIBUTE, v: i32) -> bool {
    // SAFETY: `v` is a live 4 byte value of the size passed.
    DwmSetWindowAttribute(hwnd, attr, &v as *const i32 as *const c_void, 4).is_ok()
}

#[repr(C)]
struct AccentPolicy {
    state: u32,
    flags: u32,
    /// 0xAABBGGRR tint laid over the blur.
    gradient: u32,
    animation: u32,
}

#[repr(C)]
struct CompositionData {
    attrib: u32,
    data: *mut c_void,
    size: usize,
}

const ACCENT_DISABLED: u32 = 0;
const ACCENT_ACRYLIC: u32 = 4;
const WCA_ACCENT_POLICY: u32 = 19;

/// Set the undocumented accent policy of `hwnd` (user32 `SetWindowCompositionAttribute`, looked
/// up at run time so a Windows without it only loses the effect). `gradient` is 0xAABBGGRR.
/// This is the route that blurs a window which is never active, unlike the system backdrop.
/// Returns false when the call is missing or fails.
///
/// # Safety
///
/// `hwnd` must be a live window owned by this thread.
unsafe fn set_accent(hwnd: HWND, state: u32, gradient: u32) -> bool {
    type Swca = unsafe extern "system" fn(HWND, *mut CompositionData) -> BOOL;
    let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else { return false };
    let Some(f) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else { return false };
    // SAFETY: the export has exactly this signature (documented by common usage; the struct
    // layouts match winuser's WINDOWCOMPOSITIONATTRIBDATA and ACCENT_POLICY).
    let f: Swca = std::mem::transmute(f);
    let mut policy = AccentPolicy { state, flags: 2, gradient, animation: 0 };
    // SAFETY (the call below): `policy` outlives it and `size` is its byte size; `hwnd` is a
    // live window of this thread and the call copies the data.
    let mut d = CompositionData {
        attrib: WCA_ACCENT_POLICY,
        data: &mut policy as *mut AccentPolicy as *mut c_void,
        size: std::mem::size_of::<AccentPolicy>(),
    };
    f(hwnd, &mut d).as_bool()
}

/// Margins that extend the frame over the whole client area (-1) or not at all (0).
///
/// # Safety
///
/// `hwnd` must be a live window handle and `margins` is a live stack local.
unsafe fn extend(hwnd: HWND, m: i32) {
    let margins = MARGINS { cxLeftWidth: m, cxRightWidth: m, cyTopHeight: m, cyBottomHeight: m };
    let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
}

/// Undo the extended frame (the alpha DIB could not be made, so an opaque bitmap is going out).
///
/// # Safety
///
/// `hwnd` must be null or a live window handle.
pub(crate) unsafe fn unextend(hwnd: HWND) {
    if !hwnd.0.is_null() {
        extend(hwnd, 0);
    }
}

/// Extend the frame again after `unextend`, once the alpha DIBs can be made again.
///
/// # Safety
///
/// `hwnd` must be null or a live window handle.
pub(crate) unsafe fn reextend(hwnd: HWND) {
    if !hwnd.0.is_null() {
        extend(hwnd, -1);
    }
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

/// Set the window attributes for `kind` and report whether the system accepted all that the
/// backdrop needs. Solid needs nothing from the system, so it always succeeds.
///
/// # Safety
///
/// `hwnd` must be a live window owned by this thread.
unsafe fn set_backdrop(hwnd: HWND, kind: Backdrop, i: &Inputs) -> bool {
    // The accent tint is the bar colour at the opacity rule; an alpha of 0 misrenders on some
    // builds, so it is at least 1.
    let a = u32::from(bg_alpha(kind, i.opacity)).max(1);
    let tint = (a << 24) | ((i.color & 0xFF) << 16) | (i.color & 0xFF00) | ((i.color >> 16) & 0xFF);
    let acrylic = kind == Backdrop::Acrylic;
    let accent = set_accent(hwnd, if acrylic { ACCENT_ACRYLIC } else { ACCENT_DISABLED }, tint) || !acrylic;
    set_attr(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, i.dark as i32);
    let rounded = i.floating && kind != Backdrop::Solid;
    let corner = if rounded { dwm_corner(i.radius) } else { DWMWCP_DEFAULT };
    let corner_ok = set_attr(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, corner.0) || !rounded;
    let sbt = if kind == Backdrop::Mica { DWMSBT_MAINWINDOW } else { DWMSBT_NONE };
    let sbt_ok = set_attr(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, sbt.0) || kind != Backdrop::Mica;
    accent && corner_ok && sbt_ok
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
    if !bar {
        border(hwnd, !alpha);
    } else if alpha {
        // Make DWM draw the backdrop in its active state although the bar is never activated.
        let _ = SendMessageW(hwnd, WM_NCACTIVATE, Some(WPARAM(1)), Some(LPARAM(-1)));
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
    got
}

/// Give a popup / Start window its `WS_BORDER` on the opaque path, and take it off on the alpha
/// path, where the outline is drawn into the frame instead.
///
/// # Safety
///
/// `hwnd` must be a live popup or Start window owned by this thread.
unsafe fn border(hwnd: HWND, on: bool) {
    let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
    let new = if on { style | WS_BORDER.0 as isize } else { style & !(WS_BORDER.0 as isize) };
    if new != style {
        SetWindowLongPtrW(hwnd, GWL_STYLE, new);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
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
    fn alpha_per_backdrop() {
        assert_eq!(bg_alpha(Backdrop::Solid, 100), 255);
        assert_eq!(bg_alpha(Backdrop::Solid, 60), 153);
        assert_eq!(bg_alpha(Backdrop::Solid, 30), 77);
        assert_eq!(bg_alpha(Backdrop::Acrylic, 100), 179);
        assert_eq!(bg_alpha(Backdrop::Acrylic, 30), 0);
        assert_eq!(bg_alpha(Backdrop::Mica, 65), 89);
        assert_eq!(bg_alpha(Backdrop::Mica, 10), 0);
    }

    #[test]
    fn acrylic_dib_is_clear_for_the_accent_tint() {
        assert_eq!(dib_alpha(Backdrop::Acrylic, 100), 0);
        assert_eq!(dib_alpha(Backdrop::Mica, 100), 179);
        assert_eq!(dib_alpha(Backdrop::Solid, 60), 153);
    }

    #[test]
    fn default_stays_on_the_opaque_path() {
        assert!(!needs_alpha(100, Backdrop::Solid, false));
        assert!(needs_alpha(100, Backdrop::Solid, true));
        assert!(needs_alpha(99, Backdrop::Solid, false));
        assert!(needs_alpha(100, Backdrop::Mica, false));
    }

    #[test]
    fn a_popover_paints_for_the_backdrop_its_window_got() {
        let st = STATE.with(|s| popover::resolve(&s.borrow()));
        let spec = |got| popover_spec_for(70, &st, Outline::Dwm, 0x2C2C2C, got);
        // Acrylic is tinted by DWM, so the DIB is clear; a failed popover is Solid at 70 %.
        assert_eq!(spec(Backdrop::Acrylic).map(|s| s.bg_a), Some(0));
        assert_eq!(spec(Backdrop::Solid).map(|s| s.bg_a), Some(179));
        assert_eq!(spec(Backdrop::Mica).map(|s| (s.bg_a, s.round)), Some((102, None)));
        assert_eq!(popover_spec_for(100, &st, Outline::Own, 1, Backdrop::Solid), None);
        assert_eq!(popover_spec_for(100, &st, Outline::Own, 1, Backdrop::Mica).map(|s| s.round), Some(Some(0)));
    }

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

    #[test]
    fn corner_bucket_ignores_dpi() {
        assert_eq!(dwm_corner(0), DWMWCP_DONOTROUND);
        assert_eq!(dwm_corner(5), DWMWCP_ROUNDSMALL);
        assert_eq!(dwm_corner(6), DWMWCP_ROUND);
    }
}
