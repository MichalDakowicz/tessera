use super::*;

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT { left, top, right, bottom }
}

#[test]
fn metrics_at_100_and_125_percent() {
    let m = metrics(96);
    assert_eq!((m.inset, m.trim, m.peek, m.gap), (4, 4, 5, 2));
    assert_eq!((m.pill, m.pill_active, m.pill_running, m.pill_margin), (3, 16, 6, 1));
    // The Windows 11 taskbar at 125 %: 50 px plate, 6 px peek with a 2 px gap, 20 x 4 px pill.
    let m = metrics(120);
    assert_eq!((m.inset, m.trim, m.peek, m.gap), (5, 5, 6, 2));
    assert_eq!((m.pill, m.pill_active, m.pill_running, m.pill_margin), (4, 20, 8, 1));
    let m = metrics(192);
    assert_eq!((m.inset, m.peek, m.gap, m.pill, m.pill_active, m.pill_running), (8, 10, 3, 6, 32, 12));
}

#[test]
fn fill_follows_pointer_then_focus() {
    assert_eq!(fill(Face::Plain, false), None);
    assert_eq!(fill(Face::Plain, true), Some(Fill::Active));
    assert_eq!(fill(Face::Hover, false), Some(Fill::Hover));
    assert_eq!(fill(Face::Hover, true), Some(Fill::Hover));
    assert_eq!(fill(Face::Pressed, false), Some(Fill::Pressed));
    assert_eq!(fill(Face::Pressed, true), Some(Fill::Pressed));
}

#[test]
fn pill_lengths() {
    let m = metrics(96);
    assert_eq!(pill_len(&m, false, false), None);
    assert_eq!(pill_len(&m, true, false), Some(6));
    assert_eq!(pill_len(&m, true, true), Some(16));
}

#[test]
fn reference_button_at_125_percent() {
    // A 55 x 60 px button at 125 %, as in the Windows 11 capture: plate columns 8..=57 and
    // rows 5..=54, front plate to 51, back plate visible 54..=57, pill rows 50..=53 and
    // columns 23..=42.
    let m = metrics(120);
    let p = plate(rect(6, 0, 61, 60), &m, true);
    assert_eq!(p, rect(8, 5, 58, 55));
    let s = stack(p, &m, true);
    assert_eq!(s.back, p);
    assert_eq!(s.front, rect(8, 5, 52, 55));
    assert_eq!(s.cut, rect(8, 5, 54, 55));
    assert_eq!(pill(p, &m, Edge::Bottom, m.pill_active), rect(23, 50, 43, 54));
}

#[test]
fn side_bar_plate_trims_along_the_bar() {
    let m = metrics(96);
    assert_eq!(plate(rect(0, 10, 48, 54), &m, false), rect(4, 12, 44, 52));
    assert_eq!(plate(rect(10, 0, 54, 48), &m, true), rect(12, 4, 52, 44));
}

#[test]
fn side_bar_stack_runs_down() {
    let m = metrics(96);
    let s = stack(rect(4, 4, 44, 44), &m, false);
    assert_eq!(s.front, rect(4, 4, 44, 39));
    assert_eq!(s.cut, rect(4, 4, 44, 41));
}

#[test]
fn pill_faces_the_screen_edge() {
    let m = metrics(96);
    let p = rect(4, 4, 44, 44);
    assert_eq!(pill(p, &m, Edge::Bottom, 16), rect(16, 40, 32, 43));
    assert_eq!(pill(p, &m, Edge::Top, 16), rect(16, 5, 32, 8));
    assert_eq!(pill(p, &m, Edge::Left, 16), rect(5, 16, 8, 32));
    assert_eq!(pill(p, &m, Edge::Right, 6), rect(40, 21, 43, 27));
    // An odd length keeps its length.
    let r = pill(p, &m, Edge::Bottom, 7);
    assert_eq!(r.right - r.left, 7);
}

/// A side-bar title that layout gave room for fits whole in the plain plate and in a stacked
/// group's shorter front plate, at every DPI, so focus or hover never adds an ellipsis.
#[test]
fn side_bar_title_that_fits_fits_when_stacked() {
    use crate::labels::title_rect;
    use crate::layout::{compute, tests::base, LayoutIn, TITLE_IN};
    for dpi in [96u32, 120, 144, 168, 192, 240, 288] {
        let px = |v: i32| v * dpi as i32 / 96;
        let m = metrics(dpi);
        assert!(title_end(dpi) > m.trim - m.trim / 2 + m.peek, "dpi {dpi}");
        for edge in [Edge::Left, Edge::Right] {
            for t in [1, 37, 60, 101] {
                let i = LayoutIn {
                    edge,
                    dpi,
                    w: px(48),
                    h: px(2000),
                    labels: true,
                    label_width: 1000,
                    titles: vec![0, 0, t],
                    ..base()
                };
                let v = compute(&i);
                let b = v.iter().find(|b| b.label).expect("titled button");
                let lead = px(44) - px(TITLE_IN);
                let plate = plate(b.r, &m, false);
                for front in [plate, stack(plate, &m, false).front] {
                    let r = title_rect(&b.r, &front, false, lead, title_end(dpi));
                    assert!(r.bottom - r.top >= t, "dpi {dpi} {edge:?} title {t}: {r:?} in {front:?}");
                }
            }
        }
    }
    // At 200 % the stacked front plate ends 14 px early, so 15 px are kept, not 12.
    assert_eq!(title_end(192), 15);
    assert_eq!((title_end(96), title_end(120)), (8, 10));
}
