//! The Windows 11 bar button look (`taskbar.button_style: windows`, the default): an outlined
//! rounded plate on the focused, hovered or held button, a stacked plate behind it for a
//! group of windows, and a pill on the screen-edge side. Geometry is in `face_geom`.

use super::*;
use crate::face_geom::{self, Fill, Metrics};
use tessera_core::{button_colours, ButtonColours};

/// Everything the look needs for one paint pass, resolved once per pass.
pub(crate) struct Look {
    pub m: Metrics,
    pub c: ButtonColours,
    pub radius: i32,
}

impl Look {
    pub(crate) fn new(s: &State) -> Look {
        Look {
            m: face_geom::metrics(s.dpi),
            c: button_colours(&s.pal),
            radius: sc(s, s.cfg.theme.corner_radius as i32),
        }
    }
}

/// Paint the plate of the button `button` (its full hit rect) and return the front plate,
/// where a title goes. `stacked` draws the group stack; `bg` is this pass's bar colour.
///
/// # Safety
///
/// `hdc` is the live paint DC with GDI+ started.
pub(crate) unsafe fn plate(
    hdc: HDC,
    look: &Look,
    button: RECT,
    horiz: bool,
    stacked: bool,
    fill: Option<Fill>,
    bg: COLORREF,
) -> RECT {
    let plate = face_geom::plate(button, &look.m, horiz);
    let Some(f) = fill else { return plate };
    let colour = match f {
        Fill::Active => look.c.active,
        Fill::Hover => look.c.hover,
        Fill::Pressed => look.c.pressed,
    };
    // One GDI+ graphics for every shape of this plate.
    let Some(mut round) = logo::Round::new(hdc) else { return plate };
    if !stacked {
        outlined(&mut round, look, &plate, colour);
        return plate;
    }
    let st = face_geom::stack(plate, &look.m, horiz);
    outlined(&mut round, look, &st.back, colour);
    // Edge to edge, so the gap is whole pixels wide.
    round.fill_exact(&st.cut, bg.0, face_radius(look.radius, &st.cut));
    outlined(&mut round, look, &st.front, colour);
    st.front
}

/// A plate with the Windows elevation outline: a 1 px `edge` border, and a straight top row
/// in `edge_top` between the corners, where the light catches it. Both go through `round`, so
/// they land in order on the DC while its GDI+ graphics is live.
///
/// # Safety
///
/// The DC `round` was made for is live, with this pass's bitmap selected.
unsafe fn outlined(round: &mut logo::Round, look: &Look, r: &RECT, colour: u32) {
    let radius = face_radius(look.radius, r);
    round.fill(r, rgb(colour).0, Some(rgb(look.c.edge).0), radius);
    let top = RECT { left: r.left + radius, right: r.right - radius, top: r.top, bottom: r.top + 1 };
    round.fill_exact(&top, rgb(look.c.edge_top).0, 0);
}

/// The running pill of a pin or window button on `plate`: accent and long when focused,
/// grey and short when only running, none for a pin with no windows.
///
/// # Safety
///
/// `hdc` is the live paint DC with GDI+ started.
pub(crate) unsafe fn pill(hdc: HDC, look: &Look, plate: RECT, edge: Edge, running: bool, active: bool) {
    let Some(len) = face_geom::pill_len(&look.m, running, active) else { return };
    let r = face_geom::pill(plate, &look.m, edge, len);
    let c = if active { look.c.pill_active } else { look.c.pill };
    // Edge to edge, so a 3 DIP pill covers whole pixel rows; half the thickness, rounded up,
    // makes the ends fully round.
    if let Some(mut round) = logo::Round::new(hdc) {
        round.fill_exact(&r, rgb(c).0, (look.m.pill + 1) / 2);
    }
}

#[cfg(test)]
#[path = "face_render_tests.rs"]
mod render_tests;
