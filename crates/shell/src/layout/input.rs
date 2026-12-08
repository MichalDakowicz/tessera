//! What the button layout depends on, and reading it from the shell state.

use super::*;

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
        // `status_publish::sync_mask` invalidates the layout when it changes.
        status: s.status.mask,
    }
}
