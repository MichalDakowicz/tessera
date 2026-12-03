//! Keyboard movement over the Start home view's sections (see `start_home`): arrows move inside
//! a section's grid or list and cross into the next or previous section at its edge, Tab and
//! Shift+Tab jump between sections. Leaving past the last section, or Tab before the first,
//! hands over to the footer. Pure.

use super::start_home::{selectable, Home, Line};
use super::*;

/// Where a key moves the home selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Move {
    To(usize),
    /// Past the content: the footer takes the key.
    Footer,
    Stay,
}

impl Home {
    /// Select the boundary or the item nearest one viewport away in the requested direction.
    pub(super) fn page_target(&self, sel: Option<usize>, key: VIRTUAL_KEY, lines: &[Line]) -> Option<usize> {
        let valid = || (0..self.len()).filter(|&i| self.ok(i, lines));
        let first_tile = || (self.starts()[0]..self.len()).find(|&i| self.ok(i, lines)).or_else(|| valid().next());
        if key == VK_HOME {
            return first_tile();
        }
        if key == VK_END {
            return valid().next_back();
        }
        let Some(current) = sel.filter(|&i| self.ok(i, lines)) else {
            return if key == VK_PRIOR { first_tile() } else { valid().next() };
        };
        let r = self.rect(self.slot(current)?, 0);
        let direction = if key == VK_PRIOR { -1 } else { 1 };
        let target = r.top + direction * (self.view_bottom - self.view_top).max(1);
        if key == VK_PRIOR {
            let home = first_tile()?;
            if current <= home || target <= self.rect(self.slot(home)?, 0).top {
                return Some(home);
            }
        }
        let next = valid()
            .filter(|&i| if direction < 0 { i < current } else { i > current })
            .min_by_key(|&i| {
                let other = self.rect(self.slot(i).unwrap(), 0);
                ((other.top - target).abs(), (other.left - r.left).abs())
            })
            .or(Some(current));
        if key == VK_PRIOR {
            next.map(|i| i.max(first_tile().unwrap_or(i)))
        } else {
            next
        }
    }

    fn ok(&self, i: usize, lines: &[Line]) -> bool {
        selectable(self.slot(i), lines)
    }

    /// The first selectable slot of section `s`, or its last.
    fn first_in(&self, s: usize, lines: &[Line]) -> Option<usize> {
        self.sections()[s].0.clone().find(|&i| self.ok(i, lines))
    }

    fn last_in(&self, s: usize, lines: &[Line]) -> Option<usize> {
        self.sections()[s].0.clone().rev().find(|&i| self.ok(i, lines))
    }

    /// The first selectable slot of the nearest section after `s` (before it when `back`).
    fn next_section(&self, s: usize, back: bool, lines: &[Line]) -> Option<usize> {
        if back {
            (0..s).rev().find_map(|t| self.first_in(t, lines))
        } else {
            (s + 1..4).find_map(|t| self.first_in(t, lines))
        }
    }

    /// Move the selection `sel` for `key` (`shift` held).
    pub(super) fn step(&self, sel: Option<usize>, key: VIRTUAL_KEY, shift: bool, lines: &[Line]) -> Move {
        let to = |i: Option<usize>, or: Move| i.map_or(or, Move::To);
        let Some(i) = sel.filter(|&i| i < self.len()) else {
            let first = (0..4).find_map(|s| self.first_in(s, lines));
            return match key {
                VK_TAB if shift => Move::Footer,
                VK_TAB | VK_DOWN => to(first, Move::Footer),
                _ => to(first, Move::Stay),
            };
        };
        let sections = self.sections();
        let Some(s) = sections.iter().position(|(r, _)| r.contains(&i)) else { return Move::Stay };
        let (range, cols) = sections[s].clone();
        let grid = cols > 1;
        match key {
            VK_TAB => to(self.next_section(s, shift, lines), Move::Footer),
            VK_LEFT if grid && i > range.start => Move::To(i - 1),
            VK_RIGHT if grid && i + 1 < range.end => Move::To(i + 1),
            VK_DOWN => {
                let inside = if grid {
                    let last = range.end - 1;
                    match i + cols {
                        j if j < range.end => Some(j),
                        _ if (i - range.start) / cols < (last - range.start) / cols => Some(last),
                        _ => None,
                    }
                } else {
                    (i + 1..range.end).find(|&j| self.ok(j, lines))
                };
                to(inside.or_else(|| self.next_section(s, false, lines)), Move::Footer)
            }
            VK_UP => {
                let inside = if grid {
                    (i >= range.start + cols).then(|| i - cols)
                } else {
                    (range.start..i).rev().find(|&j| self.ok(j, lines))
                };
                let before = || (0..s).rev().find_map(|t| self.last_in(t, lines));
                to(inside.or_else(before), Move::Stay)
            }
            _ => Move::Stay,
        }
    }

    /// The slot a Tab from the footer lands on: the first section's first item going forward,
    /// the last section's first item going back.
    pub(super) fn entry(&self, back: bool, lines: &[Line]) -> Option<usize> {
        if back {
            (0..4).rev().find_map(|s| self.first_in(s, lines))
        } else {
            (0..4).find_map(|s| self.first_in(s, lines))
        }
    }
}
