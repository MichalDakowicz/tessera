//! Bar metrics and button layout.

use super::*;

#[path = "layout_zones.rs"]
mod zones;

pub(crate) fn sc(s: &State, px: i32) -> i32 {
    px * s.dpi as i32 / 96
}

pub(crate) fn is_horizontal(e: Edge) -> bool {
    matches!(e, Edge::Top | Edge::Bottom)
}

pub(crate) fn scale(px: i32, dpi: u32) -> i32 {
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
    sc(s, logo::mark_size(&s.cfg.taskbar.start_icon, s.cfg.taskbar.icon_size as i32))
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
    /// Status items that want a cell before the clock.
    pub status: StatusMask,
}

/// Shortest titled button beyond the icon, so a title keeps a few letters.
const LABEL_MIN: i32 = 30;

/// On a vertical bar the title starts this far up into the icon cell...
pub(crate) const TITLE_IN: i32 = 4;
/// ...and ends at least this far before the end of the button (see `face_geom::title_end`).
pub(crate) const TITLE_END: i32 = 6;

#[cfg(test)]
pub(crate) fn compute(i: &LayoutIn) -> Vec<Btn> {
    compute_adjacent(i, &[], &[])
}

/// Button rectangles in visible client coordinates. Each side takes grid indices in visual
/// order. The full bar breadth is the hit area; the painter insets the visible faces.
pub(crate) fn compute_adjacent(i: &LayoutIn, leading: &[usize], trailing: &[usize]) -> Vec<Btn> {
    compute_with_overflow(i, leading, trailing).0
}

/// Visible buttons and the remaining cell identities in More's row order.
pub(crate) fn compute_with_overflow<'a>(
    i: &LayoutIn,
    leading: &'a [usize],
    trailing: &'a [usize],
) -> (Vec<Btn>, impl Iterator<Item = Kind> + 'a) {
    let horiz = is_horizontal(i.edge);
    let thick = thickness(i.icon, i.dpi);
    let bw = scale(i.icon + 20, i.dpi);
    let gap = scale(i.spacing, i.dpi);
    let mk = |pos: i32, len: i32| {
        if horiz {
            RECT { left: pos, top: 0, right: pos + len, bottom: i.h }
        } else {
            RECT { left: 0, top: pos, right: i.w, bottom: pos + len }
        }
    };
    // Pins, then window groups: the buttons that shrink and overflow. Start is never among them.
    let pins = i.pins;
    let kind = move |j: usize| if j < pins { Kind::Pin(j) } else { Kind::Win(j - pins) };
    let total = if horiz { i.w } else { i.h };
    let clock_len = match (i.show_clock, horiz) {
        (false, _) => 0,
        (true, true) => scale(100, i.dpi),
        (true, false) => thick,
    }
    .min(total);
    let clock_pos = total - clock_len;
    let status = status_layout::place(i.status, total, clock_pos, i.show_clock, i.dpi);
    let zones = zones::Zones::new(i, status.begin, bw, gap, leading.len(), trailing.len());
    // A titled button wants its preferred length across, or along a side bar the icon cell
    // plus its title written downwards; never more than the configured width.
    let full = scale(i.label_width, i.dpi).max(bw);
    let min_label = (bw + scale(LABEL_MIN, i.dpi)).min(full);
    let want = |j: usize| match i.titles.get(j).copied().filter(|&t| i.labels && t > 0) {
        None => bw,
        Some(_) if horiz => full,
        Some(t) => (bw - scale(TITLE_IN, i.dpi) + t + face_geom::title_end(i.dpi)).min(full),
    };
    let middle = pins + i.wins;
    let f = if zones.more {
        overflow::fit_reserved(middle, bw, gap, zones.middle_avail)
    } else {
        overflow::fit(middle, want, bw, min_label, gap, zones.middle_avail)
    };
    let blen = |j: usize| want(j).min(f.cap);
    let middle_slots = f.shown + f.overflow as usize;
    let middle_len =
        (0..f.shown).map(blen).sum::<i32>() + f.overflow as i32 * bw + (middle_slots as i32 - 1).max(0) * gap;
    let origin = zones.origin(total, middle_len, horiz && i.anchor == Anchor::Center);
    let fixed = zones.start as usize + zones.leading + zones.trailing + status.shown.len() + 1;
    let mut v = Vec::with_capacity(fixed + middle_slots);
    let mut pos = origin;
    let start = zones.start.then_some(Kind::Start);
    for kind in start.into_iter().chain(leading[..zones.leading].iter().copied().map(Kind::Grid)) {
        v.push(Btn { r: mk(pos, bw), kind, label: false });
        pos += bw + gap;
    }
    pos = origin + zones.middle_offset;
    let shown = (0..f.shown).map(|j| (kind(j), blen(j)));
    for (kind, l) in shown.chain(f.overflow.then_some((Kind::Overflow, bw))) {
        v.push(Btn { r: mk(pos, l), kind, label: l > bw });
        pos += l + gap;
    }
    pos = zones.tray_pos;
    let (hidden_trailing, shown_trailing) = trailing.split_at(trailing.len() - zones.trailing);
    for &index in shown_trailing {
        v.push(Btn { r: mk(pos, bw), kind: Kind::Grid(index), label: false });
        pos += bw + gap;
    }
    for (item, pos) in status.cells() {
        v.push(Btn { r: mk(pos, status.cell), kind: Kind::Status(item), label: false });
    }
    if i.show_clock {
        v.push(Btn { r: mk(clock_pos, clock_len), kind: Kind::Clock, label: false });
    }
    let hidden = leading[zones.leading..]
        .iter()
        .copied()
        .map(Kind::Grid)
        .chain((f.shown..middle).map(kind))
        .chain(hidden_trailing.iter().copied().map(Kind::Grid));
    (v, hidden)
}

/// Layout inputs for the window groups that will be stored alongside the rectangles.
pub(crate) fn layout_input(c: &RECT, s: &State, g: &Groups) -> LayoutIn {
    let tb = &s.cfg.taskbar;
    let labels = tb.labels == Labels::Titles;
    LayoutIn {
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
        // Stays empty until the status sources run; a change of this mask must invalidate the layout.
        status: StatusMask::EMPTY,
    }
}

pub(crate) unsafe fn client_rect(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = GetClientRect(hwnd, &mut r);
    r
}

#[cfg(test)]
#[path = "layout_tests.rs"]
pub(crate) mod tests;
