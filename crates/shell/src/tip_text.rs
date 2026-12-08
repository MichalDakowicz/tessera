//! What the bar tooltip says and where it goes: pure parts, unit tested.

use super::*;
use crate::status_glyph::Status;
use crate::status_layout::StatusItem;

/// The text source of one bar button.
pub(crate) enum Tip<'a> {
    Start,
    Overflow,
    /// An adjacent grid's cell: the grid's name.
    Grid(&'a str),
    /// A running group or a pin: the title of its foreground (or first) window and how many
    /// windows it has; `name` (the pin's label) when there is no usable title.
    Button {
        title: Option<&'a str>,
        count: usize,
        name: &'a str,
    },
    Text(&'a str),
    /// A status cell: its text from the cached snapshots.
    Status(StatusItem, &'a Status),
}

/// Write the tip's text into `out` as UTF-16 with a closing NUL. `out` is cleared first, so
/// a buffer kept between calls stops allocating once it is long enough.
pub(crate) fn write(out: &mut Vec<u16>, tip: Tip<'_>) {
    out.clear();
    match tip {
        Tip::Start => out.extend("Start".encode_utf16()),
        Tip::Overflow => out.extend("More".encode_utf16()),
        Tip::Text(t) => out.extend(t.encode_utf16()),
        Tip::Grid(name) => out.extend(name.trim().encode_utf16()),
        Tip::Status(item, s) => crate::status_tip::write(out, item, s),
        Tip::Button { title, count, name } => match title.map(str::trim).filter(|t| !t.is_empty()) {
            Some(t) => {
                out.extend(t.encode_utf16());
                if count > 1 {
                    // " (N)" without a formatting allocation.
                    out.extend(" (".encode_utf16());
                    let mut digits = [0u16; 20];
                    let (mut n, mut i) = (count, digits.len());
                    while n > 0 {
                        i -= 1;
                        digits[i] = b'0' as u16 + (n % 10) as u16;
                        n /= 10;
                    }
                    out.extend_from_slice(&digits[i..]);
                    out.push(b')' as u16);
                }
            }
            None => out.extend(name.trim().encode_utf16()),
        },
    }
    out.push(0);
}

/// Outer size of the tip window for text measuring `text` px: `pad` (x, y) on each side and a
/// 1 px edge around it, with the text cut at `max_w` (it is ellipsed when painted).
pub(crate) fn size(text: (i32, i32), pad: (i32, i32), max_w: i32) -> (i32, i32) {
    let w = text.0.clamp(0, max_w.max(0));
    (w + 2 * pad.0 + 2, text.1.max(0) + 2 * pad.1 + 2)
}

/// Top-left corner of a `size` tooltip for the button at `btn` (screen px) on a bar docked to
/// `edge`: `gap` px off the bar side that faces the screen, centred on the button, then kept
/// inside `work`.
pub(crate) fn place(edge: Edge, btn: RECT, size: (i32, i32), work: RECT, gap: i32) -> (i32, i32) {
    let (w, h) = size;
    let cx = (btn.left + btn.right) / 2 - w / 2;
    let cy = (btn.top + btn.bottom) / 2 - h / 2;
    let (x, y) = match edge {
        Edge::Bottom => (cx, btn.top - gap - h),
        Edge::Top => (cx, btn.bottom + gap),
        Edge::Left => (btn.right + gap, cy),
        Edge::Right => (btn.left - gap - w, cy),
    };
    // The leading edge wins when the tip is larger than the work area.
    (x.min(work.right - w).max(work.left), y.min(work.bottom - h).max(work.top))
}

/// What can keep the tip down when the pointer rests on a button.
#[derive(Clone, Copy, Default)]
pub(crate) struct Busy {
    pub button_down: bool,
    pub pressed: bool,
    pub dragging: bool,
    pub start_open: bool,
    pub popup_open: bool,
}

/// Whether the tip may show: not mid press or drag, and not over the open Start menu or a
/// popup, since the tip goes to the top of the topmost band.
pub(crate) fn may_show(b: Busy) -> bool {
    !(b.button_down || b.pressed || b.dragging || b.start_open || b.popup_open)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(tip: Tip<'_>) -> String {
        let mut b = vec![];
        write(&mut b, tip);
        assert_eq!(b.pop(), Some(0));
        String::from_utf16(&b).unwrap()
    }

    #[test]
    fn button_text() {
        let b = |title, count, name| Tip::Button { title, count, name };
        assert_eq!(text(b(Some("Inbox - Mail"), 1, "Mail")), "Inbox - Mail");
        assert_eq!(text(b(Some("Docs"), 3, "")), "Docs (3)");
        assert_eq!(text(b(Some("Docs"), 12, "")), "Docs (12)");
        // A pin with no windows, or windows with blank titles, says the pin's name.
        assert_eq!(text(b(None, 0, "Terminal")), "Terminal");
        assert_eq!(text(b(Some("  "), 2, "Terminal")), "Terminal");
        assert_eq!(text(b(None, 0, "")), "");
        assert_eq!(text(Tip::Start), "Start");
        assert_eq!(text(Tip::Overflow), "More");
        assert_eq!(text(Tip::Text("Friday")), "Friday");
        assert_eq!(text(Tip::Grid(" Agents ")), "Agents");
        // A grid without a name has no tip.
        assert_eq!(text(Tip::Grid("  ")), "");
    }

    #[test]
    fn buffer_is_reused() {
        let mut b = Vec::with_capacity(64);
        write(&mut b, Tip::Text("a long window title"));
        let cap = b.capacity();
        write(&mut b, Tip::Start);
        assert_eq!(b, "Start\0".encode_utf16().collect::<Vec<_>>());
        assert_eq!(b.capacity(), cap);
    }

    #[test]
    fn sized_to_the_text() {
        // 8x4 padding and a 1 px edge on each side.
        assert_eq!(size((120, 16), (8, 4), 360), (120 + 16 + 2, 16 + 8 + 2));
        // A long title stops at the maximum width; the rest is ellipsed.
        assert_eq!(size((900, 16), (8, 4), 360), (360 + 16 + 2, 26));
        // At 150% everything is scaled by the caller.
        assert_eq!(size((180, 24), (12, 6), 540), (180 + 24 + 2, 24 + 12 + 2));
        // Nothing measured still gives a well formed (if empty) box.
        assert_eq!(size((0, 0), (8, 4), 360), (18, 10));
        assert_eq!(size((-5, -5), (8, 4), 360), (18, 10));
    }

    const WORK: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };

    #[test]
    fn placed_off_each_edge() {
        let size = (100, 30);
        // Bottom bar at y 1032..1080: above it, centred on the button.
        let btn = RECT { left: 500, top: 1032, right: 548, bottom: 1080 };
        assert_eq!(place(Edge::Bottom, btn, size, WORK, 6), (474, 1032 - 6 - 30));
        let btn = RECT { left: 500, top: 0, right: 548, bottom: 48 };
        let work = RECT { top: 48, bottom: 1080, ..WORK };
        assert_eq!(place(Edge::Top, btn, size, work, 6), (474, 54));
        let btn = RECT { left: 0, top: 300, right: 48, bottom: 348 };
        let work = RECT { left: 48, ..WORK };
        assert_eq!(place(Edge::Left, btn, size, work, 6), (54, 309));
        let btn = RECT { left: 1872, top: 300, right: 1920, bottom: 348 };
        let work = RECT { right: 1872, ..WORK };
        assert_eq!(place(Edge::Right, btn, size, work, 6), (1872 - 6 - 100, 309));
    }

    #[test]
    fn clamped_to_the_work_area() {
        let size = (300, 30);
        // Start in the corner: the tip slides right instead of leaving the screen.
        let btn = RECT { left: 0, top: 1032, right: 48, bottom: 1080 };
        assert_eq!(place(Edge::Bottom, btn, size, WORK, 6).0, 0);
        let btn = RECT { left: 1880, top: 1032, right: 1920, bottom: 1080 };
        assert_eq!(place(Edge::Bottom, btn, size, WORK, 6).0, 1920 - 300);
        // A tip wider than the screen keeps its left edge on screen.
        assert_eq!(place(Edge::Bottom, btn, (4000, 30), WORK, 6).0, 0);
        // Near the bottom of a side bar it moves up.
        let btn = RECT { left: 0, top: 1020, right: 48, bottom: 1068 };
        assert_eq!(place(Edge::Left, btn, (100, 60), WORK, 6).1, 1032 - 60);
    }

    #[test]
    fn may_show_only_when_idle_and_nothing_open() {
        assert!(may_show(Busy::default()));
        let cases = [
            Busy { button_down: true, ..Default::default() },
            Busy { pressed: true, ..Default::default() },
            Busy { dragging: true, ..Default::default() },
            Busy { start_open: true, ..Default::default() },
            Busy { popup_open: true, ..Default::default() },
        ];
        for b in cases {
            assert!(!may_show(b));
        }
    }
}
