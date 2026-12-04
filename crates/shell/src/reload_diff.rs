//! Pure decisions for applying a changed config.

use crate::pins::grids_at;
use tessera_core::{def, Config, Placement};

/// What differs between two configs, and so what applying the new one must redo.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Diff {
    /// Any difference at all; false means there is nothing to do.
    pub changed: bool,
    /// Pins and Start tiles must be rebuilt (bar and Start grids, Windows pin sync, icon size).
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
        rebuild_pins: a.sync_windows_pins != b.sync_windows_pins
            || a.icon_size != b.icon_size
            || [Placement::InTaskbar, Placement::StartMenu]
                .into_iter()
                .any(|placement| !grids_at(old, placement).eq(grids_at(new, placement))),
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
pub(crate) enum LogoOp {
    Keep,
    Drop,
    Render,
}

/// Decide whether the cached Start button DIB should be kept, dropped, or rendered.
pub(crate) fn logo_op(show_start: bool, has_logo: bool, resized: bool, relogo: bool) -> LogoOp {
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
