use super::*;

const QS: &str = "ms-actioncenter:controlcenter/true";
const NC: &str = "ms-actioncenter:";

fn w(n: usize) -> HWND {
    HWND(n as *mut c_void)
}

fn fresh(uri: &'static str) -> Option<Opened> {
    Some(Opened { uri, window: None })
}

#[test]
fn first_flyout_after_a_launch_is_that_panel() {
    let (open, after) = seen(fresh(NC), Front::Flyout(w(7)));
    assert_eq!(open, Some(NC));
    assert_eq!(after, Some(Opened { uri: NC, window: Some(w(7)) }));
}

#[test]
fn the_seen_window_is_recognised_again() {
    let bound = Some(Opened { uri: NC, window: Some(w(7)) });
    assert_eq!(seen(bound, Front::Flyout(w(7))), (Some(NC), bound));
    // Another flyout in front is one tessera did not open; the binding stays.
    assert_eq!(seen(bound, Front::Flyout(w(9))), (None, bound));
    // Nothing in front: nothing open, the binding stays for a later reopen.
    assert_eq!(seen(bound, Front::Other), (None, bound));
}

#[test]
fn a_launch_never_seen_is_forgotten_once_nothing_is_in_front() {
    assert_eq!(seen(fresh(QS), Front::Other), (None, None));
    assert_eq!(seen(None, Front::Other), (None, None));
    assert_eq!(seen(None, Front::Flyout(w(3))), (None, None));
}

#[test]
fn a_second_click_on_the_same_panel_launches_nothing() {
    assert!(!launches(Some(NC), NC));
    assert!(!launches(Some(QS), QS));
}

#[test]
fn another_panel_or_none_open_launches() {
    assert!(launches(Some(NC), QS));
    assert!(launches(Some(QS), NC));
    assert!(launches(None, NC));
    assert!(launches(None, QS));
}

#[test]
fn volume_network_and_battery_share_quick_settings() {
    use crate::status_layout::StatusItem;
    let uri = |i| status_actions::panel(i).uri;
    // Quick Settings opened from Volume closes from Network or Battery, as on Windows.
    assert!(!launches(Some(uri(StatusItem::Volume)), uri(StatusItem::Network)));
    assert!(!launches(Some(uri(StatusItem::Volume)), uri(StatusItem::Battery)));
    assert!(launches(Some(uri(StatusItem::Volume)), uri(StatusItem::Notifications)));
}

#[test]
fn shell_hosts_match_by_executable_name_in_any_case() {
    let u = |s: &str| s.encode_utf16().collect::<Vec<_>>();
    assert!(is_host(&u(r"C:\Windows\SystemApps\ShellExperienceHost_cw5n1h2txyewy\ShellExperienceHost.exe")));
    assert!(is_host(&u(r"C:\Windows\System32\SHELLHOST.EXE")));
    assert!(is_host(&u("shellhost.exe")));
    assert!(!is_host(&u(r"C:\Windows\explorer.exe")));
    assert!(!is_host(&u(r"C:\Windows\SystemApps\x\StartMenuExperienceHost.exe")));
    assert!(!is_host(&u(r"C:\Windows\SystemApps\x\SearchHost.exe")));
    assert!(!is_host(&u(r"C:\Tools\NotShellHost.exe")));
    assert!(!is_host(&u(r"C:\ShellHost.exe\other.exe")));
    assert!(!is_host(&[]));
}
