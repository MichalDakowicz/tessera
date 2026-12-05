//! Rows of a list popup in row order. More lists the hidden grids next to Start, then the hidden
//! pins and window groups, then the hidden grids next to the tray, each in visual order; a window
//! list has window rows only.

use super::*;
use grid_projection::GridProjection;

/// Adjacent grids with no button on the bar, by config index, in visual order within each region.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub(crate) struct Grids {
    /// Next to Start: listed before the middle rows.
    pub lead: Vec<usize>,
    /// Next to the tray: listed after them.
    pub trail: Vec<usize>,
}

impl Grids {
    pub(crate) const NONE: Grids = Grids { lead: Vec::new(), trail: Vec::new() };

    /// The grids of `projection` without a button among `shown`. The bar keeps a prefix of the
    /// leading region and a suffix of the trailing one, so the rest stays in visual order.
    pub(crate) fn hidden(shown: &[Btn], projection: &GridProjection) -> Grids {
        let off = |grids: &[usize]| {
            grids.iter().copied().filter(|&i| !shown.iter().any(|b| b.kind == Kind::Grid(i))).collect()
        };
        Grids { lead: off(&projection.leading), trail: off(&projection.trailing) }
    }

    pub(crate) fn len(&self) -> usize {
        self.lead.len() + self.trail.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// What one row of a list popup stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    /// A configured grid; clicking it opens its tile popup in place of the list.
    Grid(usize),
    Pin(usize),
    /// A window; in More it stands for its window group.
    Win(HWND),
}

/// Every row, in row order.
pub(crate) fn rows<'a>(grids: &'a Grids, pins: &'a [usize], wins: &'a [HWND]) -> impl Iterator<Item = Row> + 'a {
    let lead = grids.lead.iter().copied().map(Row::Grid);
    let trail = grids.trail.iter().copied().map(Row::Grid);
    lead.chain(pins.iter().copied().map(Row::Pin)).chain(wins.iter().copied().map(Row::Win)).chain(trail)
}

/// The rows of the open popup.
pub(crate) fn listed(s: &State) -> impl Iterator<Item = Row> + '_ {
    rows(&s.popup_grids, &s.popup_pins, &s.popup_wins)
}

/// Row `i` of the open popup.
pub(crate) fn row(s: &State, i: usize) -> Option<Row> {
    listed(s).nth(i)
}

/// Icon, bar image and label of `row`. A row whose grid, pin or window is gone stays as a blank
/// row, so the indices of the rows after it keep matching.
pub(crate) fn face(s: &State, row: Row) -> (HICON, Option<&logo::Img>, &str) {
    let blank = (HICON::default(), None, "");
    match row {
        Row::Grid(i) => s.cfg.grids.get(i).map_or(blank, |g| {
            // The shared folder icon of the grid buttons; the popup draws a copy scaled at open.
            (s.grid_icon.as_ref().map_or(HICON::default(), |icon| icon.handle()), None, g.name.as_str())
        }),
        Row::Pin(i) => s.pins.get(i).map_or(blank, |p| (p.icon, p.img.as_ref(), p.label.as_str())),
        Row::Win(h) => {
            s.wins.iter().find(|w| w.hwnd == h).map_or(blank, |w| (w.icon, w.img.as_ref(), w.title.as_str()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::tests::base;
    use crate::layout::{compute_with_overflow, LayoutIn};

    fn hwnd(n: usize) -> HWND {
        HWND(n as *mut c_void)
    }

    #[test]
    fn rows_list_leading_grids_then_pins_then_windows_then_trailing_grids() {
        let grids = Grids { lead: vec![4, 1], trail: vec![3] };
        let all: Vec<Row> = rows(&grids, &[2], &[hwnd(0x10), hwnd(0x20)]).collect();
        let want = [Row::Grid(4), Row::Grid(1), Row::Pin(2), Row::Win(hwnd(0x10)), Row::Win(hwnd(0x20)), Row::Grid(3)];
        assert_eq!(all, want);
        assert_eq!(grids.len(), 3);
        assert!(!grids.is_empty());
        assert!(Grids::NONE.is_empty());
        assert_eq!(rows(&Grids::NONE, &[], &[hwnd(1)]).collect::<Vec<_>>(), [Row::Win(hwnd(1))]);
    }

    /// More's rows are exactly the cells the layout hid, in its order, at every bar length.
    #[test]
    fn hidden_grids_follow_the_layout_order_at_every_length() {
        let projection = GridProjection { leading: vec![9, 2], trailing: vec![8, 1] };
        for w in 0..900 {
            let i = LayoutIn { pins: 2, wins: 3, w, ..base() };
            let (shown, hidden) = compute_with_overflow(&i, &projection.leading, &projection.trailing);
            let hidden: Vec<Kind> = hidden.collect();
            let grids = Grids::hidden(&shown, &projection);
            let pins: Vec<usize> = (0..2).filter(|&p| hidden.contains(&Kind::Pin(p))).collect();
            // Window group `g` stands in as a fake handle `g + 1`; it is only compared.
            let wins: Vec<HWND> = (0..3).filter(|&g| hidden.contains(&Kind::Win(g))).map(|g| hwnd(g + 1)).collect();
            let listed = rows(&grids, &pins, &wins).map(|r| match r {
                Row::Grid(g) => Kind::Grid(g),
                Row::Pin(p) => Kind::Pin(p),
                Row::Win(h) => Kind::Win(h.0 as usize - 1),
            });
            assert!(listed.eq(hidden.iter().copied()), "{w}");
            for g in [9, 2, 8, 1] {
                let on_bar = shown.iter().any(|b| b.kind == Kind::Grid(g));
                assert!(on_bar != (grids.lead.contains(&g) || grids.trail.contains(&g)), "{w} grid {g}");
            }
        }
    }

    /// The design's example: four grids fit with More, then only three, and the Start-side grid
    /// farther from Start is the first row.
    #[test]
    fn the_start_side_grid_farther_from_start_is_listed_first() {
        let projection = GridProjection { leading: vec![0, 1], trailing: vec![2, 3] };
        // Six middle buttons: three pins and three window groups.
        let at = |w| compute_with_overflow(&LayoutIn { pins: 3, wins: 3, w, ..base() }, &[0, 1], &[2, 3]).0;
        let hidden_at = |w| Grids::hidden(&at(w), &projection);
        let roomy = (0..1200).find(|&w| hidden_at(w).is_empty()).expect("every grid fits somewhere");
        let tight = (0..roomy).rev().find(|&w| hidden_at(w).len() == 1).expect("one grid hidden");
        assert!(at(tight).iter().any(|b| b.kind == Kind::Overflow));
        assert_eq!(hidden_at(tight), Grids { lead: vec![1], trail: vec![] });
    }
}
