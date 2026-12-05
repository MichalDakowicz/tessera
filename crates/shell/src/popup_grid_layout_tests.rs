use super::*;
use tessera_core::WINDOWS;

fn metrics(dpi: u32) -> Px {
    Px::new(&WINDOWS.metrics, dpi)
}

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT { left, top, right, bottom }
}

#[test]
fn follows_the_labeled_tile_tokens_at_each_dpi() {
    for (dpi, pad, w, h, ring, icon_size, icon_top, label_gap, radius) in
        [(96, 4, 96, 84, 3, 32, 12, 8, 4), (120, 5, 120, 105, 4, 40, 15, 10, 5), (144, 6, 144, 126, 5, 48, 18, 12, 6)]
    {
        let px = metrics(dpi);
        let layout = Layout::new(&px, 2, 4, (1000, 1000));
        assert_eq!(layout.size, (2 * w + 2 * pad, 2 * h + 2 * pad));
        let tile = layout.tile(&px, 3).unwrap();
        let (x, y) = (pad + w, pad + h);
        let icon_x = x + (w - icon_size) / 2;
        let icon_y = y + icon_top;
        assert_eq!(tile.cell, rect(x, y, x + w, y + h));
        assert_eq!(tile.face, rect(x + ring, y + ring, x + w - ring, y + h - ring));
        assert_eq!(tile.icon, rect(icon_x, icon_y, icon_x + icon_size, icon_y + icon_size));
        assert_eq!(tile.label, rect(x + radius, icon_y + icon_size + label_gap, x + w - radius, y + h));
    }
}

#[test]
fn label_padding_follows_item_pad_not_the_corner_radius() {
    let inset = |px: &Px| {
        let tile = Layout::new(px, 2, 4, (1000, 1000)).tile(px, 0).unwrap();
        (tile.label.left - tile.cell.left, tile.cell.right - tile.label.right)
    };
    for item_radius in [0, 12] {
        let style = tessera_core::PopoverMetrics { item_radius, ..WINDOWS.metrics };
        assert_eq!(inset(&Px::new(&style, 96)), (4, 4), "radius {item_radius}");
    }
    // The built styles keep the pixels they had when the inset was the corner radius.
    for d in [&WINDOWS, &tessera_core::COMPACT] {
        for (dpi, want) in [(96, 4), (120, 5), (144, 6)] {
            assert_eq!(inset(&Px::new(&d.metrics, dpi)), (want, want), "{dpi}");
        }
    }
}

#[test]
fn empty_and_single_slot_grids_have_no_empty_trailing_rows() {
    let px = metrics(96);
    let empty = Layout::new(&px, 12, 0, (2000, 1000));
    assert_eq!(empty.size.1, 8);
    assert_eq!(empty.visible_slots(), 0..0);
    assert!(empty.tile(&px, 0).is_none());
    assert!(empty.thumb(&px, 0).is_none());
    assert_eq!(empty.hit(&px, POINT { x: 8, y: 8 }, |_| true), None);

    let single = Layout::new(&px, 0, 1, (1000, 1000));
    assert_eq!((single.cols, single.size, single.visible_slots()), (1, (104, 92), 0..1));
    assert_eq!(single.hit(&px, POINT { x: 7, y: 7 }, |_| true), Some(0));
    assert!(single.tile(&px, 1).is_none());
}

#[test]
fn exact_fit_has_no_gutter_and_a_pixel_less_reflows() {
    let px = metrics(96);
    let exact = Layout::new(&px, 3, 6, (296, 176));
    assert_eq!((exact.cols, exact.size, exact.visible_slots()), (3, (296, 176), 0..6));
    assert!(exact.thumb(&px, 0).is_none());
    let narrow = Layout::new(&px, 3, 6, (295, 176));
    assert_eq!((narrow.cols, narrow.size, narrow.visible_slots()), (2, (202, 176), 0..4));
    assert!(narrow.thumb(&px, 0).is_some());
}

#[test]
fn reflow_preserves_internal_holes_and_retained_slots() {
    let px = metrics(96);
    // A configured 3 × 2 grid with a retained entry at original index 6.
    let layout = Layout::new(&px, 3, 7, (200, 400));
    let occupied = |i| [0, 2, 4, 6].contains(&i);
    assert_eq!((layout.cols, layout.size, layout.visible_slots()), (2, (200, 344), 0..7));
    assert_eq!(layout.tile(&px, 6).unwrap().cell, rect(4, 256, 100, 340));
    assert_eq!(layout.hit(&px, POINT { x: 103, y: 7 }, occupied), None);
    assert_eq!(layout.hit(&px, POINT { x: 7, y: 91 }, occupied), Some(2));
    assert_eq!(layout.hit(&px, POINT { x: 7, y: 259 }, occupied), Some(6));
    assert_eq!(layout.hit(&px, POINT { x: 103, y: 259 }, |_| true), None);
}

#[test]
fn scrolls_by_wheel_notches_and_reveals_offscreen_slots() {
    let px = metrics(96);
    let mut layout = Layout::new(&px, 2, 9, (202, 176));
    assert_eq!((layout.cols, layout.size, layout.visible_slots()), (2, (202, 176), 0..4));
    assert_eq!(layout.thumb(&px, 0), Some(rect(196, 4, 198, 71)));
    layout.wheel(-60);
    assert_eq!(layout.visible_slots(), 0..4);
    layout.wheel(-60);
    assert_eq!(layout.visible_slots(), 2..6);
    assert!(layout.tile(&px, 1).is_none());
    assert_eq!(layout.hit(&px, POINT { x: 7, y: 7 }, |_| true), Some(2));
    layout.reveal(8);
    assert_eq!(layout.visible_slots(), 6..9);
    assert_eq!(layout.thumb(&px, 0), Some(rect(196, 105, 198, 172)));
    layout.wheel(-120);
    assert_eq!(layout.visible_slots(), 6..9);
    layout.wheel(120);
    assert_eq!(layout.visible_slots(), 4..8);
    layout.reveal(4);
    assert_eq!(layout.visible_slots(), 4..8);
    layout.reveal(0);
    assert_eq!(layout.visible_slots(), 0..4);
}

#[test]
fn restores_saved_top_row_in_a_new_layout() {
    let px = metrics(96);
    let mut original = Layout::new(&px, 2, 9, (202, 176));
    original.wheel(-240);
    let saved = original.top();
    assert_eq!(saved, 2);

    let mut restored = Layout::new(&px, 2, 9, (202, 176));
    assert_eq!(restored.top(), 0);
    restored.set_top(saved);
    assert_eq!(restored.top(), saved);
    assert_eq!(restored.visible_slots(), original.visible_slots());
}

#[test]
fn clamps_top_to_the_last_scrollable_row() {
    let px = metrics(96);
    let mut layout = Layout::new(&px, 2, 9, (202, 176));
    layout.set_top(usize::MAX);
    assert_eq!(layout.top(), 3);
    assert_eq!(layout.visible_slots(), 6..9);
    layout.set_top(0);
    assert_eq!(layout.visible_slots(), 0..4);

    for slots in [0, 4] {
        let mut layout = Layout::new(&px, 2, slots, (202, 176));
        layout.set_top(1);
        assert_eq!(layout.top(), 0);
    }
}

#[test]
fn gaps_padding_and_the_thumb_gutter_are_inert() {
    let px = metrics(96);
    let layout = Layout::new(&px, 2, 5, (202, 176));
    for (x, y) in [(3, 7), (7, 3), (6, 7), (97, 7), (100, 7), (7, 85), (7, 88), (196, 7), (7, 172)] {
        assert_eq!(layout.hit(&px, POINT { x, y }, |_| true), None, "({x}, {y})");
    }
    assert_eq!(layout.hit(&px, POINT { x: 96, y: 84 }, |_| true), Some(0));
    assert_eq!(layout.hit(&px, POINT { x: 103, y: 91 }, |_| true), Some(3));
}

#[test]
fn clamps_a_single_cell_to_a_cramped_viewport() {
    let px = metrics(96);
    let mut layout = Layout::new(&px, 12, 3, (25, 16));
    assert_eq!((layout.cols, layout.size, layout.visible_slots()), (1, (25, 16), 0..1));
    assert_eq!(layout.tile(&px, 0).unwrap().cell, rect(4, 4, 19, 12));
    assert_eq!(layout.thumb(&px, 0), Some(rect(19, 4, 21, 12)));
    layout.wheel(-120);
    assert_eq!(layout.hit(&px, POINT { x: 7, y: 7 }, |_| true), Some(1));
    let pixel = Layout::new(&px, 12, 3, (1, 1));
    assert_eq!(pixel.tile(&px, 0).unwrap().cell, rect(0, 0, 1, 1));
    assert_eq!(pixel.hit(&px, POINT { x: 0, y: 0 }, |_| true), Some(0));
    let hidden = Layout::new(&px, 12, 3, (0, 1));
    assert_eq!(hidden.visible_slots(), 0..0);
    assert_eq!(hidden.hit(&px, POINT { x: 0, y: 0 }, |_| true), None);
}

#[test]
fn a_flush_thumb_keeps_a_gap_inside_a_painted_outline() {
    for dpi in [96, 120, 144, 480] {
        let px = Px::new(&tessera_core::SQUARE.metrics, dpi);
        let layout = Layout::new(&px, 2, 40, (1000, 600));
        let (w, h) = layout.size;
        let span = |line| layout.thumb(&px, line).map(|t| (t.left, t.right)).unwrap();
        assert_eq!(span(0), (w - px.thumb_w, w), "{dpi}");
        assert_eq!(span(1), (w - 2 - px.thumb_w, w - 2), "{dpi}: the outline column, then a gap");
        // It gives up those columns without moving onto the tiles.
        assert!(span(1).0 >= layout.viewport.right, "{dpi}");
        let t = layout.thumb(&px, 1).unwrap();
        assert!(t.top >= 2 && t.bottom <= h - 2, "{dpi}");
    }
    // A 4 px client: a 1 px tile and a 1 px gutter, which the outline's gap needs.
    let px = Px::new(&tessera_core::SQUARE.metrics, 96);
    let tiny = Layout::new(&px, 1, 3, (4, 100));
    assert_eq!((tiny.size.0, tiny.viewport.right), (4, 2));
    assert_eq!(tiny.thumb(&px, 1), None, "no column clear of the tile, the gap and the outline");
    assert_eq!(tiny.thumb(&px, 0).map(|t| (t.left, t.right)), Some((3, 4)), "flush");
    for d in [&WINDOWS, &tessera_core::COMPACT] {
        let px = Px::new(&d.metrics, 96);
        let layout = Layout::new(&px, 2, 40, (1000, 600));
        assert_eq!(layout.thumb(&px, 1), layout.thumb(&px, 0));
    }
}
