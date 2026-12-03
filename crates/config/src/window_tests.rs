use super::*;

#[test]
fn fits_outer_frame_at_common_scales() {
    let work = RectPx { left: 60, top: 48, right: 860, bottom: 548 };
    for (scale, frame) in [(1.0, [8, 31, 8, 8]), (1.25, [10, 39, 10, 10]), (1.5, [12, 47, 12, 12])] {
        let (x, y, w, h) = fit_window(work, scale, [820.0, 600.0], frame);
        assert!(x >= work.left && y >= work.top && x + w <= work.right && y + h <= work.bottom);
        assert!(w - frame[0] - frame[2] <= (820.0 * scale) as i32);
        assert!(h - frame[1] - frame[3] <= (600.0 * scale) as i32);
    }
}

#[test]
fn centres_in_negative_coordinate_work_area() {
    let work = RectPx { left: -1920, top: 0, right: 0, bottom: 1080 };
    let (x, y, w, h) = fit_window(work, 1.5, [820.0, 600.0], [12, 47, 12, 12]);
    assert_eq!((x, y, w, h), (-1587, 60, 1254, 959));
}

#[test]
fn converts_adjusted_rect_to_frame_insets() {
    assert_eq!(frame_insets(RECT { left: -12, top: -47, right: 12, bottom: 12 }), [12, 47, 12, 12]);
}
