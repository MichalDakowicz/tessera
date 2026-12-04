//! Home view layout, hit testing and keyboard tests, against the Windows style at 100 %.

use super::super::start_all::lines;
use super::super::start_home_keys::Move;
use super::super::start_layout::tests::{sample, CLIENT};
use super::super::start_search::Entry;
use super::*;

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT { left, top, right, bottom }
}

fn home(pins: usize, expanded: bool, recent: usize, lines: usize) -> Home {
    Home::new(&CLIENT, &sample(), Counts { pins, expanded, recent, lines, more_w: 80, rec_on: true })
}

/// Ten All lines: A, two apps, B, three apps, C, two apps.
fn lines10() -> Vec<Line> {
    let (l, a) = (Line::Letter, Line::App);
    vec![l('A'), a(0), a(1), l('B'), a(2), a(3), a(4), l('C'), a(5), a(6)]
}

#[test]
fn sections_stack_like_the_mockup() {
    let h = home(20, false, 5, 10);
    assert!(h.more);
    assert_eq!((h.cols, h.tiles), (6, 12));
    // Two tile rows, 32 to the next header, 35 from a header box to its first row.
    assert_eq!((h.pin_head, h.grid), (93, 128));
    assert_eq!((h.rec_head, h.rec), (328, 363));
    assert_eq!((h.all_head, h.all), (563, 598));
    assert_eq!((h.bottom, h.max_scroll()), (1030, 368));
    assert_eq!(h.len(), 28);
    assert_eq!(h.header(h.rec_head, 0), rect(64, 328, 578, 348));
}

#[test]
fn content_that_fits_does_not_scroll() {
    let h = home(2, false, 0, 1);
    assert_eq!(h.max_scroll(), 0);
    // Only the trailing gap past the viewport is not a reason to scroll.
    let edge = Home { bottom: h.view_bottom + h.m.section_gap, ..h };
    assert_eq!(edge.max_scroll(), 0);
    let over = Home { bottom: edge.bottom + 1, ..h };
    assert_eq!(over.max_scroll(), h.m.section_gap + 1);
}

#[test]
fn show_all_expands_and_few_pins_hide_it() {
    let h = home(20, true, 5, 10);
    assert_eq!((h.tiles, h.rec_head), (20, 496));
    let few = home(12, false, 0, 0);
    assert!(!few.more);
    assert_eq!(few.slot(0), Some(Slot::Tile(0)));
    // Nothing pinned or recent: each section keeps one row for its hint.
    let empty = home(0, false, 0, 0);
    assert_eq!((empty.rec_head, empty.all_head), (128 + 84 + 32, 128 + 84 + 32 + 35 + 56 + 32));
}

#[test]
fn slots_number_the_sections_in_order() {
    let h = home(20, false, 5, 10);
    assert_eq!(h.slot(0), Some(Slot::More));
    assert_eq!(h.slot(8), Some(Slot::Tile(7)));
    assert_eq!(h.slot(16), Some(Slot::Recent(3)));
    assert_eq!(h.slot(20), Some(Slot::Line(2)));
    assert_eq!(h.slot(28), None);
    for i in 0..28 {
        assert_eq!(h.index(h.slot(i).unwrap()), i);
    }
}

#[test]
fn item_rects_follow_the_style() {
    let h = home(20, false, 5, 10);
    // The action's label ends at the header inset, padded by 8 and 4 above and below.
    assert_eq!(h.rect(Slot::More, 0), rect(506, 89, 586, 117));
    assert_eq!(h.rect(Slot::Tile(7), 0), rect(128, 212, 224, 296));
    assert_eq!(h.rect(Slot::Recent(3), 0), rect(320, 419, 608, 475));
    assert_eq!(h.rect(Slot::Line(2), 0), rect(32, 678, 610, 718));
    assert_eq!(h.rect(Slot::Line(2), 100), rect(32, 578, 610, 618));
}

#[test]
fn show_all_padding_does_not_follow_the_corner_radius() {
    for item_radius in [0, 12] {
        let style = tessera_core::PopoverMetrics { item_radius, ..tessera_core::WINDOWS.metrics };
        let m = Metrics::new(&crate::popover::Px::new(&style, 96));
        let h = Home::new(
            &CLIENT,
            &m,
            Counts { pins: 20, expanded: false, recent: 5, lines: 10, more_w: 80, rec_on: true },
        );
        assert_eq!(h.rect(Slot::More, 0), rect(506, 89, 586, 117), "radius {item_radius}");
    }
}

#[test]
fn only_slots_on_screen_are_visible() {
    let h = home(20, false, 5, 10);
    assert_eq!(h.visible(0), 0..20);
    assert_eq!(h.visible(h.max_scroll()), 15..28);
    assert_eq!(h.shown_in(0, 3), 0..2);
    assert_eq!(h.shown_in(h.max_scroll(), 1), 0..0);
    assert_eq!(h.shown_in(h.max_scroll(), 2), 2..5);
}

#[test]
fn hits_skip_letters_and_the_bands() {
    let (h, lines) = (home(20, false, 5, 10), lines10());
    assert_eq!(h.hit(POINT { x: 130, y: 220 }, 0, &lines), Some(8));
    assert_eq!(h.hit(POINT { x: 520, y: 100 }, 0, &lines), Some(0));
    assert_eq!(h.hit(POINT { x: 130, y: 30 }, 0, &lines), None);
    // Line 0 is a letter, line 1 an app, at 598 and 638 less the scroll.
    assert_eq!(h.hit(POINT { x: 100, y: 610 - 100 }, 100, &lines), None);
    assert_eq!(h.hit(POINT { x: 100, y: 650 - 100 }, 100, &lines), Some(19));
    // Scrolled under the footer.
    assert_eq!(h.hit(POINT { x: 100, y: 670 }, 0, &lines), None);
}

#[test]
fn arrows_cross_sections_and_skip_letters() {
    let (h, lines) = (home(20, false, 5, 10), lines10());
    let go = |sel, key| h.step(sel, key, false, &lines);
    assert_eq!(go(None, VK_DOWN), Move::To(0));
    assert_eq!(go(Some(0), VK_DOWN), Move::To(1));
    assert_eq!(go(Some(1), VK_UP), Move::To(0));
    assert_eq!(go(Some(0), VK_UP), Move::Stay);
    assert_eq!(go(Some(2), VK_DOWN), Move::To(8));
    assert_eq!(go(Some(7), VK_DOWN), Move::To(13));
    assert_eq!(go(Some(1), VK_LEFT), Move::Stay);
    assert_eq!(go(Some(12), VK_RIGHT), Move::Stay);
    assert_eq!(go(Some(13), VK_RIGHT), Move::To(14));
    // The short last recent row: Down from above it lands on its one item.
    assert_eq!(go(Some(15), VK_DOWN), Move::To(17));
    assert_eq!(go(Some(16), VK_DOWN), Move::To(17));
    assert_eq!(go(Some(17), VK_DOWN), Move::To(19));
    assert_eq!(go(Some(19), VK_UP), Move::To(17));
    assert_eq!(go(Some(20), VK_DOWN), Move::To(22));
    assert_eq!(go(Some(22), VK_UP), Move::To(20));
    assert_eq!(go(Some(27), VK_DOWN), Move::Footer);
    assert_eq!(go(Some(20), VK_RIGHT), Move::Stay);
}

#[test]
fn tab_jumps_between_sections_then_to_the_footer() {
    let (h, lines) = (home(20, false, 5, 10), lines10());
    let tab = |sel, shift| h.step(sel, VK_TAB, shift, &lines);
    assert_eq!(tab(None, false), Move::To(0));
    assert_eq!(tab(None, true), Move::Footer);
    assert_eq!(tab(Some(0), false), Move::To(1));
    assert_eq!(tab(Some(5), false), Move::To(13));
    assert_eq!(tab(Some(14), false), Move::To(19));
    assert_eq!(tab(Some(25), false), Move::Footer);
    assert_eq!(tab(Some(14), true), Move::To(1));
    assert_eq!(tab(Some(0), true), Move::Footer);
    assert_eq!((h.entry(false, &lines), h.entry(true, &lines)), (Some(0), Some(19)));
    // Empty sections are skipped.
    let bare = home(3, false, 0, 0);
    assert_eq!(bare.step(Some(1), VK_TAB, false, &[]), Move::Footer);
    assert_eq!(bare.step(Some(2), VK_DOWN, false, &[]), Move::Footer);
}

#[test]
fn reveal_brings_the_header_or_letter_along() {
    let (h, lines) = (home(20, false, 5, 10), lines10());
    assert_eq!(h.reveal(Slot::Tile(0), &lines), (93, 215));
    assert_eq!(h.reveal(Slot::Line(1), &lines), (598, 681));
    assert_eq!(h.reveal(Slot::Recent(2), &lines), (419 - 3, 475 + 3));
}

#[test]
fn all_lists_apps_by_letter_once_each() {
    let app = |name: &str, is_app| Entry {
        lname: name.to_lowercase(),
        name: name.into(),
        path: String::new(),
        is_app,
        mtime: 0,
        size: 0,
    };
    let index = [
        app("Zoom", true),
        app("apple", true),
        app("7-Zip", true),
        app("Calc", true),
        app("calc", true),
        app("notes.txt", false),
    ];
    let (l, a) = (Line::Letter, Line::App);
    assert_eq!(lines(&index), vec![l('#'), a(2), l('A'), a(1), l('C'), a(3), l('Z'), a(0)]);
    assert!(lines(&[]).is_empty());
}

#[test]
fn hidden_recent_files_leave_no_section() {
    let on = home(20, false, 0, 10);
    let off = Home::new(
        &CLIENT,
        &sample(),
        Counts { pins: 20, expanded: false, recent: 6, lines: 10, more_w: 80, rec_on: false },
    );
    assert!(!off.rec_on);
    assert_eq!(off.recent, 0, "no recent slots");
    // All takes Recommended's place.
    assert_eq!(off.all_head, on.rec_head);
    assert!(off.all < on.all);
    assert_eq!(off.len(), on.len());
    assert!(off.slot(off.len() - 1).is_some_and(|s| matches!(s, Slot::Line(_))));
}

#[test]
fn recommended_columns_fit_a_narrow_menu() {
    let wide = home(0, false, 6, 0);
    let narrow_client = rect(0, 0, 300, CLIENT.bottom);
    let n = Counts { pins: 0, expanded: false, recent: 6, lines: 0, more_w: 80, rec_on: true };
    let narrow = Home::new(&narrow_client, &sample(), n);
    let m = sample();
    // The wide menu keeps the style's pitch.
    assert_eq!(wide.rect(Slot::Recent(1), 0).right - wide.rect(Slot::Recent(0), 0).left, m.col_pitch * 2);
    for i in 0..6 {
        let r = narrow.rect(Slot::Recent(i), 0);
        assert!(r.left >= m.x && r.right <= 300 - m.x, "column {i} inside the client: {r:?}");
    }
    // Nothing is hit right of the client or left of it.
    let r = narrow.rect(Slot::Recent(1), 0);
    let y = (r.top + r.bottom) / 2;
    let lines: Vec<Line> = Vec::new();
    assert!(narrow.hit(POINT { x: r.right - 1, y }, 0, &lines).is_some());
    assert_eq!(narrow.hit(POINT { x: 300, y }, 0, &lines), None);
    assert_eq!(narrow.hit(POINT { x: -1, y }, 0, &lines), None);
}

#[test]
fn page_keys_find_boundaries_and_nearest_row() {
    let (h, lines) = (home(20, false, 5, 10), lines10());
    assert_eq!(h.page_target(Some(10), VK_HOME, &lines), Some(1));
    assert_eq!(h.page_target(Some(0), VK_END, &lines), Some(27));
    assert_eq!(h.page_target(Some(27), VK_NEXT, &lines), Some(27));
    // PageUp at or near the top selects the first tile, not Show all.
    assert_eq!(h.page_target(Some(0), VK_PRIOR, &lines), Some(1));
    assert_eq!(h.page_target(Some(3), VK_PRIOR, &lines), Some(1));
    assert_eq!(h.page_target(Some(15), VK_PRIOR, &lines), Some(1));
    assert_eq!(h.page_target(None, VK_PRIOR, &lines), Some(1));
    assert_eq!(h.page_target(Some(1), VK_NEXT, &lines), Some(22));
    let empty = home(0, false, 0, 0);
    for key in [VK_HOME, VK_END, VK_PRIOR, VK_NEXT] {
        assert_eq!(empty.page_target(None, key, &[]), None);
    }
}
