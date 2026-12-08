//! Config reload: decide what a changed config needs, so a save that changes
//! nothing costs nothing and a colour tweak does not rebuild every pin.

use super::*;
#[cfg(test)]
use crate::reload_diff::Diff;
use crate::reload_diff::{diff, logo_op, LogoOp};

fn next_generation(generation: u64) -> u64 {
    generation.wrapping_add(1)
}

pub(super) fn install_config(s: &mut State, cfg: &Config, grids_changed: bool) {
    if grids_changed {
        s.adjacent_grids = grid_projection::GridProjection::new(cfg);
        s.pins_generation = next_generation(s.pins_generation);
    }
    s.cfg = cfg.clone();
    s.invalidate_layout();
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
    let (d, grids_changed) = STATE.with(|s| {
        let s = s.borrow();
        (diff(&s.cfg, &cfg), s.cfg.grids != cfg.grids)
    });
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
    if rebuild || grids_changed {
        // Popup references can go stale when pins are rebuilt or config grid indices change.
        popup::close();
    }
    // The new config goes in first: building pins and images reads the icon size from it.
    let pal = resolve_palette(&cfg);
    let mut dragging = false;
    let (px, logo_px, last_px) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        install_config(&mut s, &cfg, grids_changed);
        s.pal = pal;
        // Any applied change can move the buttons (Start alignment, edge, sizes), so the hover
        // is stale; the next mouse move sets it again.
        s.pointer = pointer::Pointer::default();
        if rebuild {
            dragging = s.drag.take().is_some();
            s.drag_cancelled |= dragging;
        }
        (icon_px(&s), logo_px(&s), s.img_px)
    });
    dark_menu::sync(pal.dark);
    if dragging {
        // Pin indexes changed under the drag. No borrow is held: this sends WM_CAPTURECHANGED.
        let _ = ReleaseCapture();
    }
    if rebuild {
        rebuild_pin_resources(&cfg);
    } else if grids_changed {
        // SAFETY: This is the COM-initialized UI thread, with no STATE borrow held.
        unsafe { grid_projection::sync_icon(false) };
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
    clock::sync_clock(hwnd);
    status::reconcile(hwnd);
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
    // SAFETY: This is the COM-initialized UI thread, with no STATE borrow held.
    unsafe { grid_projection::sync_icon(true) };
}

#[cfg(test)]
#[path = "reload_tests.rs"]
mod tests;
