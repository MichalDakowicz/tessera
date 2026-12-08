//! Start home view scroll thumb: its rectangle and fill.

use super::start_home::Home;
use super::start_tiles::rfill;
use super::*;
use crate::popover::corners;

/// The scroll thumb's rectangle, when the content scrolls. It keeps clear of an outline
/// covering `line` px of the client's edge.
pub(super) fn thumb_rect(h: &Home, scroll: i32, line: i32) -> Option<RECT> {
    let m = &h.m;
    let track = (h.view_top + m.thumb_inset, h.view_bottom - m.thumb_inset);
    let (top, bottom) = start_scroll::thumb(
        scroll,
        h.max_scroll(),
        h.view_bottom - h.view_top,
        h.bottom - h.view_top,
        track,
        m.tile_h / 4,
    )?;
    let right = h.view_right() - m.thumb_inset.max(line);
    Some(RECT { left: right - m.thumb_w, top, right, bottom })
}

/// Whether a thumb of corner `radius` is filled in exact pixels. GDI+ insets every fill by half
/// a pixel, which leaves a square thumb as a thin core between faint columns and a gap to the
/// outline it should sit flush against; round thumbs keep the anti-aliased fill.
pub(super) fn exact_fill(radius: i32) -> bool {
    radius == 0
}

/// Fills the thumb in `colour` (a theme colour), inside the `line` px outline, when it shows.
pub(super) unsafe fn paint(g: &mut Option<logo::Round>, mem: HDC, h: &Home, scroll: i32, colour: u32, line: i32) {
    if let Some(r) = thumb_rect(h, scroll, line) {
        let radius = corners::cap(h.m.radius, h.m.thumb_w);
        if exact_fill(radius) {
            fill(mem, &r, rgb(colour));
        } else {
            rfill(g, mem, &r, rgb(colour), None, radius);
        }
    }
}
