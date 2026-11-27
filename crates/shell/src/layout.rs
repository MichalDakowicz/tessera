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
    /// Longest a titled button gets along the bar; across a horizontal bar every titled
    /// button wants this length.
    pub label_width: i32,
    /// Title text width (device px, not scaled) of each pin, then each window group; 0 (or
    /// missing) for no title. Only read when `labels` is on.
    pub titles: Vec<i32>,
}

/// Shortest titled button beyond the icon, so a title keeps a few letters.
const LABEL_MIN: i32 = 30;

/// On a vertical bar the title starts this far up into the icon cell...
pub(crate) const TITLE_IN: i32 = 4;
/// ...and ends this far before the end of the button.
pub(crate) const TITLE_END: i32 = 6;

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
    // Pins, then window groups: the buttons that shrink and overflow. Start is never among them.
    let kind = |j: usize| if j < i.pins { Kind::Pin(j) } else { Kind::Win(j - i.pins) };
    let clock_len = match (i.show_clock, horiz) {
        (false, _) => 0,
        (true, true) => scale(100, i.dpi),
        (true, false) => thick,
    };
    let total = if horiz { i.w } else { i.h };
    let clock_pos = total - clock_len;
    // Buttons end one pad before the clock (or the bar end when the clock is hidden).
    let limit = clock_pos - pad;
    // A titled button wants its preferred length across, or along a side bar the icon cell
    // plus its title written downwards; never more than the configured width.
    let full = scale(i.label_width, i.dpi).max(bw);
    let min_label = (bw + scale(LABEL_MIN, i.dpi)).min(full);
    let want = |j: usize| match i.titles.get(j).copied().filter(|&t| i.labels && t > 0) {
        None => bw,
        Some(_) if horiz => full,
        Some(t) => (bw - scale(TITLE_IN, i.dpi) + t + scale(TITLE_END, i.dpi)).min(full),
    };
    // Start comes first and stays whenever it fits at all; the rest fit into what is left.
    let start = i.show_start && limit - pad >= bw;
    let avail = limit - pad - if start { bw + gap } else { 0 };
    let f = overflow::fit(i.pins + i.wins, want, bw, min_label, gap, avail);
    let blen = |j: usize| want(j).min(f.cap);
    let slots = start as usize + f.shown + f.overflow as usize;
    let len = start as i32 * bw
        + (0..f.shown).map(blen).sum::<i32>()
        + f.overflow as i32 * bw
        + (slots as i32 - 1).max(0) * gap;
    // Left anchors the group at the start of the bar (the default); Center is the Windows 11 look.
    let mut pos = pad;
    if horiz && i.anchor == Anchor::Center {
        pos = ((total - len) / 2).min(limit - len).max(pad);
    }
    let mut v = Vec::with_capacity(slots + 1);
    let start = start.then_some((Kind::Start, bw));
    let shown = (0..f.shown).map(|j| (kind(j), blen(j)));
    for (kind, l) in start.into_iter().chain(shown).chain(f.overflow.then_some((Kind::Overflow, bw))) {
        v.push(Btn { r: mk(pos, l), kind, label: l > bw });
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
        titles: if labels {
            let kinds = (0..g.pins.len()).map(Kind::Pin).chain((0..g.grp.len()).map(Kind::Win));
            kinds.map(|k| labels::title_win(&s.wins, s.active, k, g).map_or(0, |j| s.wins[j].title_px)).collect()
        } else {
            vec![]
        },
    })
}

pub(crate) unsafe fn client_rect(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = GetClientRect(hwnd, &mut r);
    r
}

#[cfg(test)]
#[path = "layout_tests.rs"]
pub(crate) mod tests;
