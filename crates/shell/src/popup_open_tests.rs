//! Unit tests for `popup_open`: repeat-click reset, focus inheritance, open mode, publish decision,
//! swap order and outer size.

use super::*;
use popup_swap::{steps, Step};
use popup_window::inherit_focus;

#[test]
fn repeat_click_resets_only_the_same_group_at_the_same_anchor() {
    let popup = HWND(0x10 as *mut c_void);
    let anchor = RECT { right: 24, bottom: 24, ..Default::default() };
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.popup_hwnd = popup;
        s.popup_anchor = anchor;
        s.popup = Some((3, Some(2)));
        s.popup_view = popup_rows::View { top: 2, shown: 5, wheel: 20 };
    });

    assert!(!reset_group(popup, 4, anchor));
    assert!(!reset_group(popup, 3, RECT::default()));
    assert!(reset_group(popup, 3, anchor));
    STATE.with(|s| {
        let s = s.borrow();
        assert_eq!(s.popup, Some((3, None)));
        assert_eq!(s.popup_view, popup_rows::View { top: 0, shown: 5, wheel: 0 });
    });
}

#[test]
fn replacement_inherits_focus_only_when_previous_popup_is_foreground() {
    let popup = HWND(0x10 as *mut c_void);
    let app = HWND(0x20 as *mut c_void);
    let other = HWND(0x30 as *mut c_void);
    let saved = focus::Saved { hwnd: app, pid: 12, tid: 34 };
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.popup_hwnd = popup;
        s.popup_prev = app;
        s.popup_focus = saved;
    });

    assert_eq!(inherit_focus(popup), Some((app, saved)));
    assert_eq!(inherit_focus(other), None);
    assert_eq!(inherit_focus(HWND::default()), None);

    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.popup_hwnd = HWND::default();
        s.popup_prev = HWND::default();
        s.popup_focus = focus::Saved::NONE;
    });
    assert_eq!(inherit_focus(HWND::default()), None);
}

#[test]
fn open_mode_animates_fresh_replaces_live_and_aborts_dismissed() {
    assert_eq!(open_mode(false, false), OpenMode::Animate);
    assert_eq!(open_mode(false, true), OpenMode::Animate);
    assert_eq!(open_mode(true, true), OpenMode::ReplaceNow);
    assert_eq!(open_mode(true, false), OpenMode::Abort);
}

#[test]
fn a_moved_or_gone_button_never_publishes_the_prepared_popup() {
    let button = RECT { left: 10, right: 50, bottom: 40, ..Default::default() };
    let moved = RECT { left: 58, right: 98, ..button };
    let fresh = |anchor, current| publish(OpenMode::Animate, anchor, button, current);
    let swap = |anchor, current| publish(OpenMode::ReplaceNow, anchor, button, current);
    assert_eq!(fresh(Some(button), true), Publish::Go);
    assert_eq!(swap(Some(button), true), Publish::Go);
    // A swap hands focus back through the popup it leaves; a fresh open took none.
    for (anchor, current) in [(Some(moved), true), (None, true), (Some(button), false)] {
        assert_eq!(swap(anchor, current), Publish::Cancel, "{anchor:?} {current}");
        assert_eq!(fresh(anchor, current), Publish::Drop, "{anchor:?} {current}");
    }
    assert_eq!(publish(OpenMode::Abort, Some(button), button, true), Publish::Drop);
}

#[test]
fn a_swap_destroys_the_old_popup_only_after_the_new_one_is_composed() {
    let s = steps(true);
    let at = |step| s.iter().position(|&x| x == step).expect("step of a swap");
    assert!(at(Step::Cloak) < at(Step::ShowInactive), "no unpainted frame on screen");
    assert!(at(Step::ShowInactive) < at(Step::Paint));
    assert!(at(Step::Paint) < at(Step::Uncloak));
    assert!(at(Step::Uncloak) < at(Step::Flush));
    assert!(at(Step::Flush) < at(Step::Retire), "no frame without a popup");
    assert!(at(Step::Retire) < at(Step::Activate), "the old popup goes before focus moves");
    assert!(!s.contains(&Step::Show) && !s.contains(&Step::Slide), "no early activation or slide");
}

#[test]
fn a_fresh_popup_slides_shows_and_activates() {
    assert_eq!(steps(false), [Step::Slide, Step::Show, Step::Activate]);
}

#[test]
fn rect_size_counts_the_frame_on_both_sides() {
    // A client of 200 x 100 with a 1 px border adjusts to (-1, -1, 201, 101).
    assert_eq!(rect_size(&RECT { left: -1, top: -1, right: 201, bottom: 101 }), (202, 102));
    assert_eq!(rect_size(&RECT { left: 0, top: 0, right: 200, bottom: 100 }), (200, 100));
}

#[test]
fn a_tiny_work_area_keeps_a_client_pixel_past_the_frame() {
    let work = RECT { left: 100, top: 50, right: 102, bottom: 53 };
    // Placement squeezed the 2 px frame window into the 2 x 3 work area: no client left.
    let placed = RECT { left: 100, top: 50, right: 102, bottom: 53 };
    let r = keep_client(placed, work, (2, 2));
    assert_eq!(rect_size(&r), (3, 3), "one client pixel plus the frame on each axis");
    assert_eq!((r.left, r.top), (100, 50));
    // A roomy placement is left as it is.
    let roomy = RECT { left: 10, top: 10, right: 90, bottom: 40 };
    let big = RECT { right: 200, bottom: 200, ..Default::default() };
    assert_eq!(keep_client(roomy, big, (2, 2)), roomy);
    // It moves back inside the work area where there is room.
    let edge = RECT { left: 199, top: 10, right: 200, bottom: 40 };
    let r = keep_client(edge, big, (2, 2));
    assert_eq!((r.left, r.right), (197, 200));
    // No work area, no window.
    let none = RECT { left: 5, top: 5, right: 5, bottom: 5 };
    assert_eq!(keep_client(none, none, (2, 2)), none);
}
