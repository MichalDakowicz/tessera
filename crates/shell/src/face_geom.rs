//! Pure geometry and state rules of the Windows 11 button look: plate, stacked plate for a
//! group of windows, and the pill. Sizes are in tenths of a DIP, rounded to device pixels,
//! so 125 % gets the 4 px pill and 6 px stack peek the Windows taskbar shows.

use windows::Win32::Foundation::RECT;

use crate::pointer::Face;
use tessera_core::Edge;

/// Tenths of a DIP to device pixels at `dpi`, rounded to nearest.
pub(crate) fn dip10(tenths: i32, dpi: u32) -> i32 {
    (tenths * dpi as i32 + 480) / 960
}

/// Device-pixel metrics of the look at one DPI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Metrics {
    /// Plate inset from the button on each side across the bar (4 DIP of a 48 DIP bar).
    pub inset: i32,
    /// Plate shortening along the bar, split over both ends (4 DIP: a 44 DIP button gets the
    /// 40 x 40 DIP Windows plate).
    pub trim: i32,
    /// Length of the stacked plate visible past the front plate, gap included (5 DIP).
    pub peek: i32,
    /// Gap in the bar colour between the front plate and the one behind it (1.6 DIP).
    pub gap: i32,
    /// Pill thickness (3 DIP), fully rounded.
    pub pill: i32,
    /// Pill length on the focused app (16 DIP).
    pub pill_active: i32,
    /// Pill length on a running app that is not focused (6 DIP).
    pub pill_running: i32,
    /// Space between the pill and the plate edge it sits on (1 DIP).
    pub pill_margin: i32,
}

pub(crate) fn metrics(dpi: u32) -> Metrics {
    let d = |t| dip10(t, dpi);
    Metrics {
        inset: d(40),
        trim: d(40),
        peek: d(50),
        gap: d(16).max(1),
        pill: d(30).max(2),
        pill_active: d(160),
        pill_running: d(60),
        pill_margin: d(10),
    }
}

/// Which plate fill a button shows. A held button shows pressed even when focused, and the
/// pointer lightens a focused plate, as on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fill {
    Active,
    Hover,
    Pressed,
}

pub(crate) fn fill(face: Face, active: bool) -> Option<Fill> {
    match face {
        Face::Pressed => Some(Fill::Pressed),
        Face::Hover => Some(Fill::Hover),
        Face::Plain if active => Some(Fill::Active),
        Face::Plain => None,
    }
}

/// Pill length for a button: none for a pin with no windows.
pub(crate) fn pill_len(m: &Metrics, running: bool, active: bool) -> Option<i32> {
    match (running, active) {
        (_, true) => Some(m.pill_active),
        (true, false) => Some(m.pill_running),
        (false, false) => None,
    }
}

/// The plate: the button inset across the bar and trimmed along it.
pub(crate) fn plate(button: RECT, m: &Metrics, horiz: bool) -> RECT {
    let (a, b) = (m.trim / 2, m.trim - m.trim / 2);
    if horiz {
        RECT {
            left: button.left + a,
            top: button.top + m.inset,
            right: button.right - b,
            bottom: button.bottom - m.inset,
        }
    } else {
        RECT {
            left: button.left + m.inset,
            top: button.top + a,
            right: button.right - m.inset,
            bottom: button.bottom - b,
        }
    }
}

/// A group of windows with a plate is drawn as a stack: the plate behind keeps the whole
/// plate, a cut in the bar colour is the front plate grown by the gap, and the front plate
/// ends `peek` early, along the bar (right on top and bottom bars, down on side bars).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stack {
    pub back: RECT,
    pub cut: RECT,
    pub front: RECT,
}

pub(crate) fn stack(plate: RECT, m: &Metrics, horiz: bool) -> Stack {
    let (mut front, mut cut) = (plate, plate);
    if horiz {
        front.right -= m.peek;
        cut.right = front.right + m.gap;
    } else {
        front.bottom -= m.peek;
        cut.bottom = front.bottom + m.gap;
    }
    Stack { back: plate, cut, front }
}

/// Space a side-bar title leaves before the end of its button: `TITLE_END` DIP, or more when a
/// stacked group's front plate and its 1 px border end sooner, so a title that fits the plain
/// plate still fits once the plate stacks on focus or hover. Layout reserves the same.
pub(crate) fn title_end(dpi: u32) -> i32 {
    let m = metrics(dpi);
    (crate::layout::TITLE_END * dpi as i32 / 96).max(m.trim - m.trim / 2 + m.peek + 1)
}

/// The pill rectangle on the plate side facing the screen edge (the bottom of a bottom bar,
/// the left of a left bar), centred on the plate along the bar.
pub(crate) fn pill(plate: RECT, m: &Metrics, edge: Edge, len: i32) -> RECT {
    let (cx, cy) = ((plate.left + plate.right) / 2, (plate.top + plate.bottom) / 2);
    let (a, b) = (len / 2, len - len / 2);
    match edge {
        Edge::Bottom => {
            let bottom = plate.bottom - m.pill_margin;
            RECT { left: cx - a, right: cx + b, top: bottom - m.pill, bottom }
        }
        Edge::Top => {
            let top = plate.top + m.pill_margin;
            RECT { left: cx - a, right: cx + b, top, bottom: top + m.pill }
        }
        Edge::Left => {
            let left = plate.left + m.pill_margin;
            RECT { left, right: left + m.pill, top: cy - a, bottom: cy + b }
        }
        Edge::Right => {
            let right = plate.right - m.pill_margin;
            RECT { left: right - m.pill, right, top: cy - a, bottom: cy + b }
        }
    }
}

#[cfg(test)]
#[path = "face_geom_tests.rs"]
mod tests;
