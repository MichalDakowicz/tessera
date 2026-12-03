//! Unit tests for `popup_open`: repeat-click reset, focus inheritance, open mode and outer size.

use super::*;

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
fn rect_size_counts_the_frame_on_both_sides() {
    // A client of 200 x 100 with a 1 px border adjusts to (-1, -1, 201, 101).
    assert_eq!(rect_size(&RECT { left: -1, top: -1, right: 201, bottom: 101 }), (202, 102));
    assert_eq!(rect_size(&RECT { left: 0, top: 0, right: 200, bottom: 100 }), (200, 100));
}
