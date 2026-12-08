//! The classic bar button look (`taskbar.button_style: classic`): a full-width face, a stacked
//! card on the right for a group of windows and a long accent bar under the focused app.
//! Kept as an option; it needs work to match Windows.

use super::*;

/// Paint the face of one button. `face` is the button inset across the bar and `r` the button.
/// Returns the front face (where a title goes) and the rect the icon centres in: a stacked
/// group narrows it so the icon stays on the front card.
///
/// # Safety
///
/// `hdc` is the live paint DC with GDI+ started.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn plate(
    hdc: HDC,
    s: &State,
    face: RECT,
    mut r: RECT,
    horiz: bool,
    many: bool,
    active: bool,
    face_state: pointer::Face,
    bg: COLORREF,
) -> (RECT, RECT) {
    let p = s.pal;
    let radius = sc(s, s.cfg.theme.corner_radius as i32);
    let hovered = face_state != pointer::Face::Plain;
    // A selected or hovered group of several windows is drawn as a stack: the front face
    // takes 89% of the width and the full height, and a dimmer card 30% wide and 72% tall
    // peeks out behind it on the right.
    let mut front = face;
    if many && horiz && (active || hovered) {
        // A titled button keeps the peek of an icon button, not one scaled to its width.
        let fh = face.bottom - face.top;
        let fw = (face.right - face.left).min(sc(s, s.cfg.taskbar.icon_size as i32 + 20));
        front.right = face.right - (fw - fw * 89 / 100);
        let back = RECT {
            left: face.right - fw * 30 / 100,
            right: face.right,
            top: face.top + fh * 14 / 100,
            bottom: face.bottom - fh * 14 / 100,
        };
        logo::fill_round(hdc, &back, rgb(p.back_card).0, Some(rgb(p.back_card_edge).0), face_radius(radius, &back));
        // A 1 px gap in the bar colour splits the two cards.
        let gap = RECT {
            left: front.right,
            right: front.right + sc(s, 1).max(1),
            top: back.top - 1,
            bottom: back.bottom + 1,
        };
        fill(hdc, &gap, bg);
        // Keep the icon centred on the front face.
        r.right -= face.right - front.right;
    }
    // Faces carry a faint lighter border, like the default taskbar.
    // A held button shows pressed even when it is the active one.
    let fill_c = match face_state {
        pointer::Face::Pressed => Some(p.pressed),
        _ if active => Some(p.active),
        pointer::Face::Hover => Some(p.hover),
        pointer::Face::Plain => None,
    };
    if let Some(c) = fill_c {
        logo::fill_round(hdc, &front, rgb(c).0, Some(rgb(p.face_edge).0), face_radius(radius, &front));
    }
    (front, r)
}

/// Running indicator under the icon rect `ir`: short dim pill, long accent pill when active.
///
/// # Safety
///
/// `hdc` is the live paint DC with GDI+ started.
pub(crate) unsafe fn indicator(hdc: HDC, s: &State, ir: RECT, horiz: bool, running: bool, active: bool) {
    if !running {
        return;
    }
    let p = s.pal;
    let pill = sc(s, 4);
    let len = if active { sc(s, 24) } else { sc(s, 8) };
    let (cx, cy) = ((ir.left + ir.right) / 2, (ir.top + ir.bottom) / 2);
    let r = if horiz {
        RECT { left: cx - len / 2, top: ir.bottom - pill - sc(s, 6), right: cx + len / 2, bottom: ir.bottom - sc(s, 6) }
    } else {
        RECT { left: ir.left + sc(s, 6), top: cy - len / 2, right: ir.left + sc(s, 6) + pill, bottom: cy + len / 2 }
    };
    round_fill(hdc, &r, rgb(if active { p.indicator_active } else { p.indicator }), pill / 2);
}
