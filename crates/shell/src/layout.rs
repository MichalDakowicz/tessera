//! Bar metrics and button layout.

use super::*;

pub(crate) fn sc(s: &State, px: i32) -> i32 {
    px * s.dpi as i32 / 96
}

pub(crate) fn is_horizontal(e: Edge) -> bool {
    matches!(e, Edge::Top | Edge::Bottom)
}

fn scale(px: i32, dpi: u32) -> i32 {
    px * dpi as i32 / 96
}

/// Bar thickness for an icon size (px at 96 dpi).
pub(crate) fn thickness(icon: i32, dpi: u32) -> i32 {
    scale(icon + 24, dpi)
}

pub(crate) fn cell_size(s: &State) -> i32 {
    thickness(s.cfg.taskbar.icon_size as i32, s.dpi)
}

/// Drawn icon size in px.
pub(crate) fn icon_px(s: &State) -> i32 {
    sc(s, s.cfg.taskbar.icon_size as i32)
}

/// Start logo size in px.
pub(crate) fn logo_px(s: &State) -> i32 {
    sc(s, s.cfg.taskbar.icon_size as i32 * 22 / 24)
}

/// Everything the button layout depends on. Sizes are px at 96 dpi.
pub(crate) struct LayoutIn {
    pub edge: Edge,
    pub w: i32,
    pub h: i32,
    pub dpi: u32,
    pub icon: i32,
    pub spacing: i32,
    pub show_start: bool,
    pub show_clock: bool,
    pub anchor: Anchor,
    pub pins: usize,
    pub wins: usize,
}

/// Button rectangles in client coordinates: Start, pins, window groups, clock.
/// The full bar breadth is the hit area; the visible face is inset by the painter.
// Overflow, title labels and floating bars plug in here in a later unit.
pub(crate) fn compute(i: &LayoutIn) -> Vec<Btn> {
    let horiz = is_horizontal(i.edge);
    let thick = thickness(i.icon, i.dpi);
    let bw = scale(i.icon + 16, i.dpi);
    let gap = scale(i.spacing, i.dpi);
    let pad = scale(12, i.dpi);
    let mk = |pos: i32, len: i32| {
        if horiz {
            RECT { left: pos, top: 0, right: pos + len, bottom: i.h }
        } else {
            RECT { left: 0, top: pos, right: i.w, bottom: pos + len }
        }
    };
    let n = i.show_start as usize + i.pins + i.wins;
    let len = if n == 0 { 0 } else { n as i32 * bw + (n as i32 - 1) * gap };
    let clock_len = match (i.show_clock, horiz) {
        (false, _) => 0,
        (true, true) => scale(100, i.dpi),
        (true, false) => thick,
    };
    let total = if horiz { i.w } else { i.h };
    let clock_pos = total - clock_len;
    // Left anchors the group at the start of the bar (the default); Center is the Windows 11 look.
    let mut pos = pad;
    if horiz && i.anchor == Anchor::Center {
        pos = ((total - len) / 2).min(clock_pos - len - pad).max(pad);
    }
    let mut v = Vec::with_capacity(n + 1);
    let mut push = |kind: Kind| {
        v.push(Btn { r: mk(pos, bw), kind });
        pos += bw + gap;
    };
    if i.show_start {
        push(Kind::Start);
    }
    for p in 0..i.pins {
        push(Kind::Pin(p));
    }
    for w in 0..i.wins {
        push(Kind::Win(w));
    }
    if i.show_clock {
        v.push(Btn { r: mk(clock_pos, clock_len), kind: Kind::Clock });
    }
    v
}

pub(crate) fn layout(c: &RECT, s: &State) -> Vec<Btn> {
    let tb = &s.cfg.taskbar;
    compute(&LayoutIn {
        edge: tb.position,
        w: c.right,
        h: c.bottom,
        dpi: s.dpi,
        icon: tb.icon_size as i32,
        spacing: tb.button_spacing as i32,
        show_start: tb.show_start,
        show_clock: tb.show_clock,
        anchor: tb.start_button,
        pins: s.pins.len(),
        wins: groups(s).len(),
    })
}

pub(crate) unsafe fn client_rect(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = GetClientRect(hwnd, &mut r);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> LayoutIn {
        LayoutIn {
            edge: Edge::Bottom,
            w: 1000,
            h: 48,
            dpi: 96,
            icon: 24,
            spacing: 4,
            show_start: true,
            show_clock: true,
            anchor: Anchor::Left,
            pins: 2,
            wins: 1,
        }
    }

    /// (left, top, right, bottom) of each button.
    fn rects(v: &[Btn]) -> Vec<(i32, i32, i32, i32)> {
        v.iter().map(|b| (b.r.left, b.r.top, b.r.right, b.r.bottom)).collect()
    }

    #[test]
    fn defaults_match_old_geometry() {
        assert_eq!(thickness(24, 96), 48);
        let v = compute(&base());
        assert_eq!(
            rects(&v),
            [(12, 0, 52, 48), (56, 0, 96, 48), (100, 0, 140, 48), (144, 0, 184, 48), (900, 0, 1000, 48)]
        );
        assert!(v[0].kind == Kind::Start && v[1].kind == Kind::Pin(0) && v[3].kind == Kind::Win(0));
        assert!(v[4].kind == Kind::Clock);
    }

    #[test]
    fn dpi_scales() {
        let v = compute(&LayoutIn { dpi: 144, h: 72, ..base() });
        assert_eq!(rects(&v)[0], (18, 0, 78, 72));
        assert_eq!(thickness(24, 144), 72);
        assert_eq!(rects(&v)[4].2 - rects(&v)[4].0, 150);
    }

    #[test]
    fn hide_start() {
        let v = compute(&LayoutIn { show_start: false, ..base() });
        assert!(v.iter().all(|b| b.kind != Kind::Start));
        assert_eq!(rects(&v)[0], (12, 0, 52, 48));
        assert!(v[0].kind == Kind::Pin(0));
    }

    #[test]
    fn hide_clock_frees_space() {
        let v = compute(&LayoutIn { show_clock: false, anchor: Anchor::Center, wins: 0, pins: 3, ..base() });
        assert!(v.iter().all(|b| b.kind != Kind::Clock));
        // 4 buttons: 4*40+3*4 = 172, centred in the full 1000 px.
        assert_eq!(v[0].r.left, (1000 - 172) / 2);
        let nothing = compute(&LayoutIn { show_start: false, show_clock: false, pins: 0, wins: 0, ..base() });
        assert!(nothing.is_empty());
    }

    #[test]
    fn centred_anchor() {
        let v = compute(&LayoutIn { anchor: Anchor::Center, ..base() });
        // 4 buttons: 172 px, centred in 1000.
        assert_eq!(v[0].r.left, 414);
        // Narrow bar: pushed left so it never runs under the clock.
        let n = compute(&LayoutIn { anchor: Anchor::Center, w: 300, ..base() });
        assert_eq!(n[0].r.left, 300 - 100 - 172 - 12);
        let tiny = compute(&LayoutIn { anchor: Anchor::Center, w: 100, ..base() });
        assert_eq!(tiny[0].r.left, 12);
    }

    #[test]
    fn vertical_edges() {
        for edge in [Edge::Left, Edge::Right] {
            let v = compute(&LayoutIn { edge, w: 48, h: 800, anchor: Anchor::Center, ..base() });
            assert_eq!(
                rects(&v),
                [(0, 12, 48, 52), (0, 56, 48, 96), (0, 100, 48, 140), (0, 144, 48, 184), (0, 752, 48, 800)]
            );
        }
    }

    #[test]
    fn spacing_zero_and_sixteen() {
        let v = compute(&LayoutIn { spacing: 0, ..base() });
        assert_eq!(rects(&v)[..4], [(12, 0, 52, 48), (52, 0, 92, 48), (92, 0, 132, 48), (132, 0, 172, 48)]);
        let v = compute(&LayoutIn { spacing: 16, ..base() });
        assert_eq!(rects(&v)[..3], [(12, 0, 52, 48), (68, 0, 108, 48), (124, 0, 164, 48)]);
    }

    #[test]
    fn icon_16_and_64() {
        assert_eq!(thickness(16, 96), 40);
        let v = compute(&LayoutIn { icon: 16, h: 40, ..base() });
        assert_eq!(rects(&v)[..2], [(12, 0, 44, 40), (48, 0, 80, 40)]);
        assert_eq!(thickness(64, 96), 88);
        let v = compute(&LayoutIn { icon: 64, h: 88, ..base() });
        assert_eq!(rects(&v)[..2], [(12, 0, 92, 88), (96, 0, 176, 88)]);
        let v = compute(&LayoutIn { icon: 64, edge: Edge::Right, w: 88, h: 800, ..base() });
        assert_eq!(rects(&v)[4], (0, 712, 88, 800));
    }
}
