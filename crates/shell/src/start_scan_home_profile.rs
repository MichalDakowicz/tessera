//! Offscreen icon work for Start's initial home view and the two app batches.

use std::collections::{HashMap, HashSet};

use windows::Win32::Foundation::RECT;

use crate::{logo, popover::Px, Pin};

use super::super::super::start_home::{Counts, Home, Line};
use super::super::super::start_layout::Metrics;
use super::super::super::{start_all, start_icons};
use super::Scan;

/// Model the icon loader in the initial viewport, after Recent and the shortcut batch arrive,
/// and after the index completes. This measures Shell icon work without creating any windows.
pub(super) unsafe fn load(px: &Px, pins: &[Pin], scan: &Scan, recent_on: bool, all_on: bool) -> (usize, usize) {
    let metrics = Metrics::new(px);
    let client = RECT { right: px.start_w, bottom: px.start_h, ..Default::default() };
    let mut tiles = HashSet::new();
    let mut rows = HashMap::new();
    let batches =
        [(0, 0), (0, scan.recent_count), (scan.shortcuts, scan.recent_count), (scan.index.len(), scan.recent_count)];
    for (end, recent) in batches {
        let lines = if all_on { start_all::lines(&scan.index[..end]) } else { Vec::new() };
        let home = Home::new(
            &client,
            &metrics,
            Counts { pins: pins.len(), expanded: false, recent, lines: lines.len(), more_w: 80, rec_on: recent_on },
        );
        for i in home.shown_in(0, 1) {
            let pin = &pins[i];
            if let Some(target) = pin.target.as_deref().filter(|target| tiles.insert(*target)) {
                // SAFETY: the test owns the COM apartment and has started GDI+.
                let icon = start_icons::load_tile(target, metrics.tile_icon);
                if !icon.is_drawable() {
                    std::hint::black_box(logo::take_scaled(pin.icon, metrics.tile_icon));
                }
                std::hint::black_box(icon);
            }
        }
        for i in home.shown_in(0, 3) {
            if let Line::App(i) = lines[i] {
                let key = scan.index[i].path.as_str();
                // SAFETY: the test owns the COM apartment and has started GDI+.
                rows.entry(key).or_insert_with(|| start_icons::load_row(key, metrics.list_icon));
            }
        }
    }
    (tiles.len(), rows.len())
}
