//! The Windows 11 bar button look (`taskbar.button_style: windows`, the default): an outlined
//! rounded plate on the focused, hovered or held button, a stacked plate behind it for a
//! group of windows, and a pill on the screen-edge side. Geometry is in `face_geom`.

use super::*;
use crate::face_geom::{self, Fill, Metrics};
use tessera_core::{button_colours, ButtonColours};

/// Everything the look needs for one paint pass, resolved once per pass. Make it after the
/// pass's bitmap is selected and drop it before the next one is: it owns the pass's GDI+ state.
pub(crate) struct Look {
    pub m: Metrics,
    pub c: ButtonColours,
    pub radius: i32,
    gp: Gdip,
}

/// One GDI+ graphics, path, brush and pen for every plate and pill of a pass, made on the
/// first shape so a pass with none makes nothing.
struct Gdip {
    hdc: HDC,
    round: Option<logo::Round>,
    tried: bool,
}

impl Gdip {
    fn get(&mut self) -> Option<&mut logo::Round> {
        if !self.tried {
            self.tried = true;
            // SAFETY: `Look::new` requires `hdc` live with this pass's bitmap selected until
            // the `Look` is dropped, which drops this graphics with it.
            self.round = unsafe { logo::Round::new(self.hdc) };
        }
        self.round.as_mut()
    }
}

impl Look {
    /// # Safety
    ///
    /// `hdc` is the paint DC with GDI+ started and this pass's bitmap selected; it and the
    /// bitmap stay so until the value is dropped.
    pub(crate) unsafe fn new(s: &State, hdc: HDC) -> Look {
        Look {
            m: face_geom::metrics(s.dpi),
            c: button_colours(&s.pal),
            radius: sc(s, s.cfg.theme.corner_radius as i32),
            gp: Gdip { hdc, round: None, tried: false },
        }
    }

    /// Run GDI drawing `f` (icons, titles) on the pass DC. Once a plate or pill made the pass's
    /// GDI+ graphics, the DC is lent by that graphics for the call, so GDI never draws on a DC
    /// with a live graphics on it; before that, there is no graphics and `f` gets the DC itself.
    ///
    /// # Safety
    ///
    /// The DC this value was made for is live, with its pass bitmap selected. `f` restores
    /// anything it selects into the DC.
    pub(crate) unsafe fn gdi<R>(&mut self, f: impl FnOnce(HDC) -> R) -> R {
        match self.gp.round.as_mut() {
            Some(round) => round.gdi(f),
            None => f(self.gp.hdc),
        }
    }
}

/// Paint the plate of the button `button` (its full hit rect) and return the front plate,
/// where a title goes. `stacked` draws the group stack; `bg` is this pass's bar colour.
///
/// # Safety
///
/// The DC `look` was made for is live, with its pass bitmap selected.
pub(crate) unsafe fn plate(
    look: &mut Look,
    button: RECT,
    horiz: bool,
    stacked: bool,
    fill: Option<Fill>,
    bg: COLORREF,
) -> RECT {
    let plate = face_geom::plate(button, &look.m, horiz);
    let Some(f) = fill else { return plate };
    let (c, radius) = (look.c, look.radius);
    let colour = match f {
        Fill::Active => c.active,
        Fill::Hover => c.hover,
        Fill::Pressed => c.pressed,
    };
    let Some(round) = look.gp.get() else { return plate };
    if !stacked {
        outlined(round, &c, radius, &plate, colour);
        return plate;
    }
    let st = face_geom::stack(plate, &look.m, horiz);
    outlined(round, &c, radius, &st.back, colour);
    // Edge to edge, so the gap is whole pixels wide.
    round.fill_exact(&st.cut, bg.0, face_radius(radius, &st.cut));
    outlined(round, &c, radius, &st.front, colour);
    st.front
}

/// A plate with the Windows elevation outline: a 1 px `edge` border, and a straight top row
/// in `edge_top` between the corners, where the light catches it. Both go through `round`.
///
/// # Safety
///
/// The DC `round` was made for is live, with this pass's bitmap selected.
unsafe fn outlined(round: &mut logo::Round, c: &ButtonColours, radius: i32, r: &RECT, colour: u32) {
    let radius = face_radius(radius, r);
    round.fill(r, rgb(colour).0, Some(rgb(c.edge).0), radius);
    let top = RECT { left: r.left + radius, right: r.right - radius, top: r.top, bottom: r.top + 1 };
    round.fill_exact(&top, rgb(c.edge_top).0, 0);
}

/// The running pill of a pin or window button on `plate`: accent and long when focused,
/// grey and short when only running, none for a pin with no windows.
///
/// # Safety
///
/// The DC `look` was made for is live, with its pass bitmap selected.
pub(crate) unsafe fn pill(look: &mut Look, plate: RECT, edge: Edge, running: bool, active: bool) {
    let Some(len) = face_geom::pill_len(&look.m, running, active) else { return };
    let r = face_geom::pill(plate, &look.m, edge, len);
    let c = if active { look.c.pill_active } else { look.c.pill };
    let thick = look.m.pill;
    // Edge to edge, so a 3 DIP pill covers whole pixel rows; half the thickness, rounded up,
    // makes the ends fully round.
    if let Some(round) = look.gp.get() {
        round.fill_exact(&r, rgb(c).0, (thick + 1) / 2);
    }
}

#[cfg(test)]
#[path = "face_render_fixture.rs"]
mod render_fixture;

#[cfg(test)]
#[path = "face_render_tests.rs"]
mod render_tests;

#[cfg(test)]
#[path = "face_render_mode_tests.rs"]
mod render_mode_tests;
