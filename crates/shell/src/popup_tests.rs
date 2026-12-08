use super::*;

#[test]
fn only_the_first_close_path_claims_a_popup() {
    let a = HWND(0x10 as *mut c_void);
    let b = HWND(0x20 as *mut c_void);
    assert!(claim_close(a));
    assert!(!claim_close(a), "a reentrant path must not destroy it again");
    assert!(claim_close(b), "a newer popup is its own close");
    CLOSING.set(HWND::default());
}

#[test]
fn is_closing_tracks_claimed_and_fading_popups_only() {
    let a = HWND(0x10 as *mut c_void);
    let b = HWND(0x20 as *mut c_void);
    CLOSING.set(HWND::default());
    assert!(!is_closing(HWND::default()));
    assert!(!is_closing(a));
    {
        let _opening = popover::motion::TestRun::open(a);
        assert!(!is_closing(a), "an open slide is not a close");
    }
    {
        let _fading = popover::motion::TestRun::close(a);
        assert!(is_closing(a), "a close fade marks the popup closing");
        assert!(!is_closing(b));
    }
    assert!(!is_closing(a));
    assert!(claim_close(a));
    assert!(is_closing(a));
    assert!(!is_closing(b));
    CLOSING.set(HWND::default());
}
