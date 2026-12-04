//! What a pinned tile shows as its icon. Shell images load only once the open slide has ended
//! (see `start_icon_load`), so a tile not looked up yet shows a neutral placeholder rather
//! than another picture of the app that would visibly swap for the shell image.

use super::start_home::{Home, Slot};
use super::start_icons::{tile_icon, Icon};
use super::start_tiles::rfill;
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// The cached image.
    Shell,
    /// The pin's own icon: final, as there is no shell image to wait for.
    Pin,
    /// A shell image is still to be looked up.
    Placeholder,
}

/// `has_target` when the tile has something to ask the shell about; `drawable` is `None` until
/// that lookup is cached at the drawn size, then whether it gave an image.
fn kind(has_target: bool, drawable: Option<bool>) -> Kind {
    match drawable {
        _ if !has_target => Kind::Pin,
        None => Kind::Placeholder,
        Some(true) => Kind::Shell,
        Some(false) => Kind::Pin,
    }
}

pub(super) enum Face<'a> {
    Shell(&'a Icon),
    Pin,
    Placeholder,
}

/// The face of tile `t` at `px` in the open menu.
pub(super) fn of<'a>(st: &'a Start, t: &Pin, px: i32) -> Face<'a> {
    let icon = tile_icon(st, t, px);
    match (kind(t.target.is_some(), icon.map(Icon::is_drawable)), icon) {
        (Kind::Shell, Some(icon)) => Face::Shell(icon),
        (Kind::Placeholder, _) => Face::Placeholder,
        _ => Face::Pin,
    }
}

/// The placeholders of the tiles on screen, with the pass's other rounded fills.
pub(super) unsafe fn placeholders(g: &mut Option<logo::Round>, mem: HDC, h: &Home, scroll: i32, s: &State, st: &Start) {
    let m = &h.m;
    let shown = h.shown_in(scroll, 1);
    for (i, t) in shown.clone().zip(s.start_tiles.get(shown).unwrap_or_default()) {
        if matches!(of(st, t, m.tile_icon), Face::Placeholder) {
            let r = tile_icon_rect(&h.rect(Slot::Tile(i), scroll), m);
            rfill(g, mem, &r, rgb(st.look.st.c.divider), None, m.radius);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_never_shows_the_pin_icon_while_its_shell_image_is_pending() {
        assert_eq!(kind(true, None), Kind::Placeholder);
    }

    #[test]
    fn a_cached_shell_image_shows_at_once() {
        assert_eq!(kind(true, Some(true)), Kind::Shell);
    }

    #[test]
    fn the_pin_icon_is_final_without_a_shell_image() {
        assert_eq!(kind(true, Some(false)), Kind::Pin);
        assert_eq!(kind(false, None), Kind::Pin, "a group tile has nothing to look up");
    }
}
