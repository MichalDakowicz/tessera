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
    /// Window buttons show their title.
    pub labels: bool,
    /// Preferred length of a titled button on a horizontal bar.
    pub label_width: i32,
    /// Pins with running windows (titled like window buttons); missing entries count as false.
    pub pin_running: Vec<bool>,
}

/// Extra length a titled button gets on a vertical bar for its one line of text.
pub(crate) const LABEL_LINE: i32 = 14;

/// Shortest titled button on a horizontal bar beyond the icon, so a title keeps a few letters.
const LABEL_MIN: i32 = 30;

/// Button rectangles in client coordinates: Start, pins, window groups, overflow, clock.
/// The full bar breadth is the hit area; the visible face is inset by the painter.
/// Buttons never reach the clock or the bar end: titles shrink first, then the buttons that
/// still do not fit leave the bar and the last visible slot becomes `Kind::Overflow`.
/// Start never overflows: it is placed first whenever it fits, and the rest share what is left.
pub(crate) fn compute(i: &LayoutIn) -> Vec<Btn> {
    let horiz = is_horizontal(i.edge);
    let thick = thickness(i.icon, i.dpi);
    let bw = scale(i.icon + 20, i.dpi);
    let gap = scale(i.spacing, i.dpi);
    let pad = scale(12, i.dpi);
    let mk = |pos: i32, len: i32| {
        if horiz {
            RECT { left: pos, top: 0, right: pos + len, bottom: i.h }
        } else {
            RECT { left: 0, top: pos, right: i.w, bottom: pos + len }
        }
    };
    let labelled = |k: Kind| {
        i.labels
            && match k {
                Kind::Win(_) => true,
                Kind::Pin(p) => i.pin_running.get(p).copied().unwrap_or(false),
                _ => false,
            }
    };
    // Pins, then window groups: the buttons that shrink and overflow. Start is never among them.
    let kinds = || (0..i.pins).map(Kind::Pin).chain((0..i.wins).map(Kind::Win));
    let clock_len = match (i.show_clock, horiz) {
        (false, _) => 0,
        (true, true) => scale(100, i.dpi),
        (true, false) => thick,
    };
    let total = if horiz { i.w } else { i.h };
    let clock_pos = total - clock_len;
    // Buttons end one pad before the clock (or the bar end when the clock is hidden).
    let limit = clock_pos - pad;
    let (full, min_label) = if horiz {
        let full = scale(i.label_width, i.dpi).max(bw);
        (full, (bw + scale(LABEL_MIN, i.dpi)).min(full))
    } else {
        (bw + scale(LABEL_LINE, i.dpi), bw + scale(LABEL_LINE, i.dpi))
    };
    // Start comes first and stays whenever it fits at all; the rest fit into what is left.
    let start = i.show_start && limit - pad >= bw;
    let avail = limit - pad - if start { bw + gap } else { 0 };
    let n = kinds().count();
    let k = kinds().filter(|&k| labelled(k)).count();
    let f = overflow::fit(n, k, bw, full, min_label, gap, avail);
    let titled = |k: Kind| labelled(k) && f.lw > bw;
    let slots = start as usize + f.shown + f.overflow as usize;
    let len = start as i32 * bw
        + kinds().take(f.shown).map(|k| if titled(k) { f.lw } else { bw }).sum::<i32>()
        + f.overflow as i32 * bw
        + (slots as i32 - 1).max(0) * gap;
    // Left anchors the group at the start of the bar (the default); Center is the Windows 11 look.
    let mut pos = pad;
    if horiz && i.anchor == Anchor::Center {
        pos = ((total - len) / 2).min(limit - len).max(pad);
    }
    let mut v = Vec::with_capacity(slots + 1);
    let shown = kinds().take(f.shown).map(|k| (k, titled(k)));
    let start = start.then_some((Kind::Start, false));
    for (kind, label) in start.into_iter().chain(shown).chain(f.overflow.then_some((Kind::Overflow, false))) {
        let l = if label { f.lw } else { bw };
        v.push(Btn { r: mk(pos, l), kind, label });
        pos += l + gap;
    }
    if i.show_clock {
        v.push(Btn { r: mk(clock_pos, clock_len), kind: Kind::Clock, label: false });
    }
    v
}

pub(crate) fn layout(c: &RECT, s: &State) -> Vec<Btn> {
    layout_for(c, s, &Groups::of(s))
}

/// `layout` with the groups already worked out, so a paint computes them once.
pub(crate) fn layout_for(c: &RECT, s: &State, g: &Groups) -> Vec<Btn> {
    let tb = &s.cfg.taskbar;
    let labels = tb.labels == Labels::Titles;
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
        wins: g.grp.len(),
        labels,
        label_width: tb.label_width as i32,
        pin_running: if labels { g.pins.iter().map(|w| !w.is_empty()).collect() } else { vec![] },
    })
}

pub(crate) unsafe fn client_rect(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = GetClientRect(hwnd, &mut r);
    r
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn base() -> LayoutIn {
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
            labels: false,
            label_width: 160,
            pin_running: vec![],
        }
    }

    /// (left, top, right, bottom) of each button.
    pub(crate) fn rects(v: &[Btn]) -> Vec<(i32, i32, i32, i32)> {
        v.iter().map(|b| (b.r.left, b.r.top, b.r.right, b.r.bottom)).collect()
    }

    #[test]
    fn defaults_geometry() {
        assert_eq!(thickness(24, 96), 48);
        let v = compute(&base());
        assert_eq!(
            rects(&v),
            [(12, 0, 56, 48), (60, 0, 104, 48), (108, 0, 152, 48), (156, 0, 200, 48), (900, 0, 1000, 48)]
        );
        assert!(v[0].kind == Kind::Start && v[1].kind == Kind::Pin(0) && v[3].kind == Kind::Win(0));
        assert!(v[4].kind == Kind::Clock);
    }

    #[test]
    fn dpi_scales() {
        let v = compute(&LayoutIn { dpi: 144, h: 72, ..base() });
        assert_eq!(rects(&v)[0], (18, 0, 84, 72));
        assert_eq!(thickness(24, 144), 72);
        assert_eq!(rects(&v)[4].2 - rects(&v)[4].0, 150);
    }

    #[test]
    fn hide_start() {
        let v = compute(&LayoutIn { show_start: false, ..base() });
        assert!(v.iter().all(|b| b.kind != Kind::Start));
        assert_eq!(rects(&v)[0], (12, 0, 56, 48));
        assert!(v[0].kind == Kind::Pin(0));
    }

    #[test]
    fn hide_clock_frees_space() {
        let v = compute(&LayoutIn { show_clock: false, anchor: Anchor::Center, wins: 0, pins: 3, ..base() });
        assert!(v.iter().all(|b| b.kind != Kind::Clock));
        // 4 buttons: 4*44+3*4 = 188, centred in the full 1000 px.
        assert_eq!(v[0].r.left, (1000 - 188) / 2);
        let nothing = compute(&LayoutIn { show_start: false, show_clock: false, pins: 0, wins: 0, ..base() });
        assert!(nothing.is_empty());
    }

    #[test]
    fn centred_anchor() {
        let v = compute(&LayoutIn { anchor: Anchor::Center, ..base() });
        // 4 buttons: 188 px, centred in 1000.
        assert_eq!(v[0].r.left, 406);
        // Narrow bar: pushed left so it never runs under the clock.
        let n = compute(&LayoutIn { anchor: Anchor::Center, w: 320, ..base() });
        assert_eq!(n[0].r.left, 320 - 100 - 188 - 12);
        // A bar the clock fills shows only the clock: no button is drawn under it.
        let tiny = compute(&LayoutIn { anchor: Anchor::Center, w: 100, ..base() });
        assert_eq!(rects(&tiny), [(0, 0, 100, 48)]);
    }

    #[test]
    fn vertical_edges() {
        for edge in [Edge::Left, Edge::Right] {
            let v = compute(&LayoutIn { edge, w: 48, h: 800, anchor: Anchor::Center, ..base() });
            assert_eq!(
                rects(&v),
                [(0, 12, 48, 56), (0, 60, 48, 104), (0, 108, 48, 152), (0, 156, 48, 200), (0, 752, 48, 800)]
            );
        }
    }

    #[test]
    fn spacing_zero_and_sixteen() {
        let v = compute(&LayoutIn { spacing: 0, ..base() });
        assert_eq!(rects(&v)[..4], [(12, 0, 56, 48), (56, 0, 100, 48), (100, 0, 144, 48), (144, 0, 188, 48)]);
        let v = compute(&LayoutIn { spacing: 16, ..base() });
        assert_eq!(rects(&v)[..3], [(12, 0, 56, 48), (72, 0, 116, 48), (132, 0, 176, 48)]);
    }

    #[test]
    fn icon_16_and_64() {
        assert_eq!(thickness(16, 96), 40);
        let v = compute(&LayoutIn { icon: 16, h: 40, ..base() });
        assert_eq!(rects(&v)[..2], [(12, 0, 48, 40), (52, 0, 88, 40)]);
        assert_eq!(thickness(64, 96), 88);
        let v = compute(&LayoutIn { icon: 64, h: 88, ..base() });
        assert_eq!(rects(&v)[..2], [(12, 0, 96, 88), (100, 0, 184, 88)]);
        let v = compute(&LayoutIn { icon: 64, edge: Edge::Right, w: 88, h: 800, ..base() });
        assert_eq!(rects(&v)[4], (0, 712, 88, 800));
    }
}
