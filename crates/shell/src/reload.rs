//! Config reload: decide what a changed config needs, so a save that changes
//! nothing costs nothing and a colour tweak does not rebuild every pin.

use super::*;
use tessera_core::def;

/// What differs between two configs, and so what applying the new one must redo.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Diff {
    /// Any difference at all; false means there is nothing to do.
    pub changed: bool,
    /// Pins and Start tiles must be rebuilt (grids, Windows pin sync, icon size).
    pub rebuild_pins: bool,
    /// The bar must be docked again (edge or thickness).
    pub redock: bool,
    /// Backdrop, opacity, colours, light/dark or the floating shape changed: the window
    /// attributes (and the Acrylic tint, which is the whole visible background) must be set again.
    pub material: bool,
    /// The Start button picture needs to be rendered (icon changed while visible, or Start shown).
    pub relogo: bool,
    /// The popover style resolves differently: open popovers keep their size, so they close.
    pub restyle: bool,
}

pub(crate) fn diff(old: &Config, new: &Config) -> Diff {
    if old == new {
        return Diff::default();
    }
    let (a, b) = (&old.taskbar, &new.taskbar);
    Diff {
        changed: true,
        rebuild_pins: old.grids != new.grids
            || a.sync_windows_pins != b.sync_windows_pins
            || a.icon_size != b.icon_size,
        redock: a.position != b.position
            || a.icon_size != b.icon_size
            || a.floating != b.floating
            || (b.floating && a.margin != b.margin),
        material: old.theme != new.theme || a.floating != b.floating,
        relogo: b.show_start && (!a.show_start || a.start_icon.resolved() != b.start_icon.resolved()),
        restyle: def(&old.theme.popover_style) != def(&new.theme.popover_style),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogoOp {
    Keep,
    Drop,
    Render,
}

/// Decide whether the cached Start button DIB should be kept, dropped, or rendered.
fn logo_op(show_start: bool, has_logo: bool, resized: bool, relogo: bool) -> LogoOp {
    if !show_start {
        if has_logo {
            LogoOp::Drop
        } else {
            LogoOp::Keep
        }
    } else if !has_logo || resized || relogo {
        LogoOp::Render
    } else {
        LogoOp::Keep
    }
}

/// The config file changed: apply it if it is different from the current one.
/// A file that exists but cannot be read keeps the current config.
///
/// # Safety
///
/// `hwnd` must be the live bar window on the COM/GDI+-initialized UI thread, with no `STATE` borrow held.
pub(crate) unsafe fn reload(hwnd: HWND) {
    if let Some(cfg) = load_config() {
        apply_config(hwnd, cfg, false);
    }
}

/// The Windows pins changed: with pin sync on they must be rebuilt even if config.json did
/// not; with it off they are not shown, so this is an ordinary reload.
///
/// # Safety
///
/// `hwnd` must be the live bar window on the COM/GDI+-initialized UI thread, with no `STATE` borrow held.
pub(crate) unsafe fn reload_pins(hwnd: HWND) {
    if let Some(cfg) = load_config() {
        let force = cfg.taskbar.sync_windows_pins;
        apply_config(hwnd, cfg, force);
    }
}

fn next_generation(generation: u64) -> u64 {
    generation.wrapping_add(1)
}

fn replace_pins(s: &mut State, pins: Vec<Pin>, tiles: Vec<Pin>) -> (Vec<Pin>, Vec<Pin>) {
    s.invalidate_layout();
    s.pins_generation = next_generation(s.pins_generation);
    (std::mem::replace(&mut s.pins, pins), std::mem::replace(&mut s.start_tiles, tiles))
}

/// Make `cfg` the current config, redoing only what changed. `force_pins`
/// rebuilds pins regardless (first run, Windows pin changes). No STATE borrow
/// is held across the popup close, which pumps messages.
///
/// # Safety
///
/// `hwnd` must be the live bar window on the COM/GDI+-initialized UI thread, with no `STATE` borrow
/// held across `popup::close`, `start::close_for_geometry`, `ReleaseCapture`,
/// `material::apply_all`, or `start::retheme`.
pub(crate) unsafe fn apply_config(hwnd: HWND, cfg: Config, force_pins: bool) {
    let d = STATE.with(|s| diff(&s.borrow().cfg, &cfg));
    if !d.changed && !force_pins {
        return;
    }
    // The buttons may move or change; the tip would point at the old one.
    tooltip::hide();
    if d.restyle {
        // Before the new config is in: nothing may lay out an old window with new metrics.
        popup::close();
        start::close_for_geometry();
    }
    let rebuild = force_pins || d.rebuild_pins;
    if rebuild {
        // Popup rows index the pin list that is about to be replaced.
        popup::close();
    }
    // The new config goes in first: building pins and images reads the icon size from it.
    let pal = resolve_palette(&cfg);
    let mut dragging = false;
    let (px, logo_px, last_px) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.cfg = cfg.clone();
        s.pal = pal;
        s.invalidate_layout();
        // Any applied change can move the buttons (Start alignment, edge, sizes), so the hover
        // is stale; the next mouse move sets it again.
        s.pointer = pointer::Pointer::default();
        if rebuild {
            dragging = s.drag.take().is_some();
            s.drag_cancelled |= dragging;
        }
        (icon_px(&s), logo_px(&s), s.img_px)
    });
    if dragging {
        // Pin indexes changed under the drag. No borrow is held: this sends WM_CAPTURECHANGED.
        let _ = ReleaseCapture();
    }
    if rebuild {
        rebuild_pin_resources(&cfg);
    }
    // Icon size changed (or first run): the logo and window images are stale.
    // While Start is hidden, drop any cached logo and skip decoding until it is shown again.
    let resized = px != last_px;
    let has_logo = STATE.with(|s| s.borrow().start_logo.is_some());
    match logo_op(cfg.taskbar.show_start, has_logo, resized, d.relogo) {
        LogoOp::Keep => {}
        LogoOp::Drop => {
            let old_logo = STATE.with(|s| s.borrow_mut().start_logo.take());
            drop(old_logo);
        }
        LogoOp::Render => {
            let new_logo = logo::render(&cfg.taskbar.start_icon, logo_px);
            let old_logo = STATE.with(|s| std::mem::replace(&mut s.borrow_mut().start_logo, new_logo));
            drop(old_logo);
        }
    }
    if resized {
        STATE.with(|s| s.borrow_mut().img_px = px);
        reimage_wins(px);
    }
    if d.redock {
        events::redock(hwnd);
    }
    if d.material {
        material::apply_all(hwnd);
    }
    sync_clock(hwnd);
    let _ = InvalidateRect(Some(hwnd), None, true);
    popup::repaint();
    start::sync_footer();
    start::retheme();
}

/// Rebuild pins and tiles for the config already installed in STATE.
///
/// # Safety
///
/// Call on the COM/GDI+-initialized UI thread, with no popup or STATE borrow held across shell queries.
pub(crate) unsafe fn rebuild_pin_resources(cfg: &Config) {
    let pins = build_pins(cfg);
    let tiles = build_start_tiles(cfg);
    let tile_count = tiles.len();
    let (old, old_tiles, tile_targets_changed) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let tile_targets_changed = !s.start_tiles.iter().map(|p| &p.target).eq(tiles.iter().map(|p| &p.target));
        let (old, old_tiles) = replace_pins(&mut s, pins, tiles);
        (old, old_tiles, tile_targets_changed)
    });
    // Shell queries above may dispatch a paint of the old pins. Clear scaled copies before
    // destroying their HICONs, whose handles can then be reused.
    logo::clear_cache();
    free_pins(old);
    free_pins(old_tiles);
    start::clamp_tiles(tile_count, tile_targets_changed);
}

#[cfg(test)]
#[path = "reload_tests.rs"]
mod tests;
