//! Hover and pressed state of the bar buttons, and repainting only the buttons it changes.

use windows::Win32::UI::Controls::HOVER_DEFAULT;

use super::*;

/// `MK_LBUTTON` in the key state of a mouse message's `wParam`.
pub(crate) const MK_LBUTTON: u32 = 0x0001;

/// What a button's face shows for the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Face {
    Plain,
    Hover,
    Pressed,
}

/// The button under the pointer and the button the left press began on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pointer {
    pub hover: Option<Kind>,
    pub pressed: Option<Kind>,
}

impl Pointer {
    /// A button reads as pressed only while the press is still over it.
    pub(crate) fn face(&self, k: Kind) -> Face {
        match (self.hover == Some(k), self.pressed == Some(k)) {
            (true, true) => Face::Pressed,
            (true, false) => Face::Hover,
            _ => Face::Plain,
        }
    }

    /// The pointer moved over `h`. A move without the left button ends a press whose release
    /// never reached the bar.
    fn moved(&mut self, h: Option<Kind>, left_down: bool) {
        self.hover = h;
        if !left_down {
            self.pressed = None;
        }
    }

    /// Left press over `h`. The clock does nothing on a click, so it never looks pressed.
    fn down(&mut self, h: Option<Kind>) {
        self.hover = h;
        self.pressed = h.filter(|k| *k != Kind::Clock);
    }

    /// The pointer left the bar. Without the capture its release cannot come back here, so the
    /// press ends too.
    fn leave(&mut self, captured: bool) {
        self.hover = None;
        if !captured {
            self.pressed = None;
        }
    }

    /// The press ended: released, or the capture or mode was taken away.
    fn up(&mut self) {
        self.pressed = None;
    }
}

/// The buttons whose face differs between `a` and `b`. Only a hovered button has a face, so
/// they are among the two hovered ones.
pub(crate) fn dirty(a: Pointer, b: Pointer) -> [Option<Kind>; 2] {
    let changed = |k: Option<Kind>| k.filter(|&k| a.face(k) != b.face(k));
    let first = changed(a.hover);
    let second = changed(b.hover).filter(|&k| Some(k) != first);
    [first, second]
}

/// Apply `f` to the bar's pointer state and repaint the buttons whose face changed. Returns
/// the state before and after.
unsafe fn update(hwnd: HWND, f: impl FnOnce(&mut Pointer)) -> (Pointer, Pointer) {
    let (a, b) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let a = s.pointer;
        f(&mut s.pointer);
        (a, s.pointer)
    });
    let kinds = dirty(a, b);
    if kinds.iter().any(Option::is_some) {
        let c = client_rect(hwnd);
        let rects = with_bar_layout(c, |_, layout| {
            kinds.map(|k| k.and_then(|kind| layout.buttons.iter().find(|btn| btn.kind == kind).map(|btn| btn.r)))
        });
        // InvalidateRect only marks the region; WM_PAINT comes later with no borrow held.
        for r in rects.iter().flatten() {
            let _ = InvalidateRect(Some(hwnd), Some(r), false);
        }
    }
    (a, b)
}

/// Whether client point `p` lies in client rect `c`.
pub(crate) fn inside(c: &RECT, p: POINT) -> bool {
    p.x >= c.left && p.x < c.right && p.y >= c.top && p.y < c.bottom
}

/// WM_MOUSEMOVE at client point `p`, over the button `h`. A new button under the pointer hides
/// the tooltip. Any move asks again for the leave and hover messages Windows has dropped (see
/// `track`).
pub(crate) unsafe fn moved(hwnd: HWND, h: Option<Kind>, p: POINT, wparam: WPARAM) {
    let left = wparam.0 as u32 & MK_LBUTTON != 0;
    let (a, b) = update(hwnd, |p| p.moved(h, left));
    let changed = a.hover != b.hover;
    if changed {
        tooltip::hide();
        status_wheel::hovered(a.hover, b.hover);
    }
    let within = inside(&client_rect(hwnd), p);
    let ask = track::with(|t| t.moved(changed, b.hover.is_some(), within));
    if !(ask.leave || ask.hover) {
        return;
    }
    let mut flags = TRACKMOUSEEVENT_FLAGS(0);
    if ask.leave {
        flags |= TME_LEAVE;
    }
    if ask.hover {
        flags |= TME_HOVER;
    }
    let mut tme = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: flags,
        hwndTrack: hwnd,
        dwHoverTime: HOVER_DEFAULT,
    };
    let _ = TrackMouseEvent(&mut tme);
}

/// WM_MOUSEHOVER: show the tip, and note whether it went up.
pub(crate) unsafe fn hovered(hwnd: HWND, wparam: WPARAM) {
    let shown = tooltip::show(hwnd, wparam);
    track::with(|t| t.hovered(shown));
}

/// Hide the tip in place (a click); the next move over the same button shows it again.
pub(crate) unsafe fn hide_tip() {
    tooltip::hide();
    track::with(track::Tracking::tip_hidden);
}

/// WM_MOUSELEAVE.
pub(crate) unsafe fn left(hwnd: HWND) {
    track::with(track::Tracking::left);
    let captured = GetCapture() == hwnd;
    update(hwnd, |p| p.leave(captured));
    tooltip::hide();
}

/// WM_LBUTTONDOWN over `h`.
pub(crate) unsafe fn pressed(hwnd: HWND, h: Option<Kind>) {
    hide_tip();
    update(hwnd, |p| p.down(h));
}

/// WM_LBUTTONUP.
pub(crate) unsafe fn released(hwnd: HWND) {
    update(hwnd, Pointer::up);
}

/// WM_CAPTURECHANGED and WM_CANCELMODE: the press ends, and the next move asks for a leave.
pub(crate) unsafe fn capture_ended(hwnd: HWND) {
    track::with(track::Tracking::capture_ended);
    released(hwnd);
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Kind = Kind::Pin(0);
    const B: Kind = Kind::Win(1);

    #[test]
    fn press_shows_only_while_over_the_button() {
        let mut p = Pointer::default();
        p.moved(Some(A), false);
        assert_eq!(p.face(A), Face::Hover);
        p.down(Some(A));
        assert_eq!(p.face(A), Face::Pressed);
        // Dragged off: A goes plain, B only hovers; back on A it is pressed again.
        p.moved(Some(B), true);
        assert_eq!((p.face(A), p.face(B)), (Face::Plain, Face::Hover));
        p.moved(Some(A), true);
        assert_eq!(p.face(A), Face::Pressed);
        p.up();
        assert_eq!(p.face(A), Face::Hover);
    }

    #[test]
    fn a_lost_release_ends_the_press_on_the_next_move() {
        let mut p = Pointer::default();
        p.down(Some(A));
        p.leave(false);
        assert_eq!(p, Pointer::default());
        // Captured (Start, a pin drag): the press survives leaving the bar.
        p.down(Some(Kind::Start));
        p.leave(true);
        assert_eq!(p.pressed, Some(Kind::Start));
        p.moved(Some(Kind::Start), false);
        assert_eq!(p.face(Kind::Start), Face::Hover);
    }

    #[test]
    fn inside_excludes_the_right_and_bottom_edges() {
        let c = RECT { left: 0, top: 0, right: 100, bottom: 40 };
        assert!(inside(&c, POINT { x: 0, y: 0 }));
        assert!(inside(&c, POINT { x: 99, y: 39 }));
        assert!(!inside(&c, POINT { x: 100, y: 10 }));
        assert!(!inside(&c, POINT { x: 10, y: 40 }));
        // A captured drag off the top or left edge reports negative client coordinates.
        assert!(!inside(&c, POINT { x: -1, y: 10 }));
        assert!(!inside(&c, POINT { x: 10, y: -5 }));
    }

    #[test]
    fn the_clock_never_looks_pressed() {
        let mut p = Pointer::default();
        p.down(Some(Kind::Clock));
        assert_eq!(p.face(Kind::Clock), Face::Hover);
        p.down(Some(Kind::Overflow));
        assert_eq!(p.face(Kind::Overflow), Face::Pressed);
    }

    #[test]
    fn dirty_lists_only_changed_faces() {
        let hov = |k| Pointer { hover: Some(k), pressed: None };
        assert_eq!(dirty(Pointer::default(), Pointer::default()), [None, None]);
        assert_eq!(dirty(hov(A), hov(A)), [None, None]);
        assert_eq!(dirty(hov(A), hov(B)), [Some(A), Some(B)]);
        assert_eq!(dirty(hov(A), Pointer::default()), [Some(A), None]);
        assert_eq!(dirty(Pointer::default(), hov(B)), [None, Some(B)]);
        // Pressing or releasing in place repaints that one button once.
        let down = Pointer { hover: Some(A), pressed: Some(A) };
        assert_eq!(dirty(hov(A), down), [Some(A), None]);
        assert_eq!(dirty(down, hov(A)), [Some(A), None]);
        // A press elsewhere that ends changes nothing on screen.
        let away = Pointer { hover: Some(B), pressed: Some(A) };
        assert_eq!(dirty(away, hov(B)), [None, None]);
    }
}
