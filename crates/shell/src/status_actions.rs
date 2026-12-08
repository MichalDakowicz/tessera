//! What the status cells do when clicked: open the Windows panel behind them, and their own
//! right-click entries. Windows owns the panels, their position and their focus.

use super::*;
use crate::status_layout::StatusItem;

/// The panel a left click opens, and the Settings page used when the shell cannot open it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Panel {
    pub uri: &'static str,
    pub fallback: &'static str,
}

/// Quick Settings (Win+A).
const QUICK_SETTINGS: &str = "ms-actioncenter:controlcenter/true";
/// Notification Center (Win+N).
const NOTIFICATION_CENTER: &str = "ms-actioncenter:";

/// The panel behind `item`.
pub(crate) fn panel(item: StatusItem) -> Panel {
    let (uri, fallback) = match item {
        StatusItem::Volume => (QUICK_SETTINGS, "ms-settings:sound"),
        StatusItem::Network => (QUICK_SETTINGS, "ms-settings:network-status"),
        StatusItem::Battery => (QUICK_SETTINGS, "ms-settings:powersleep"),
        StatusItem::Notifications => (NOTIFICATION_CENTER, "ms-settings:notifications"),
    };
    Panel { uri, fallback }
}

/// One right-click entry: its label and the Settings page it opens.
pub(crate) type Entry = (&'static str, &'static str);

/// The right-click entries of `item`, in Windows 11 order and wording. Empty means the item
/// shows the bar's own context menu.
pub(crate) fn entries(item: StatusItem) -> &'static [Entry] {
    match item {
        StatusItem::Volume => {
            &[("Open volume mixer", "ms-settings:apps-volume"), ("Sound settings", "ms-settings:sound")]
        }
        StatusItem::Network => &[("Network and Internet settings", "ms-settings:network-status")],
        StatusItem::Battery | StatusItem::Notifications => &[],
    }
}

/// The button a left release at `up` clicks, given the button the press began on (`None` when
/// it ended early: capture lost, the bar resized or the config reloaded). A status cell acts only
/// on a press and release of the same cell; a release that ends a status press elsewhere, or a
/// release on a cell whose press began elsewhere or was cancelled, clicks nothing. Other buttons
/// keep acting on the release alone.
pub(crate) fn release_target(pressed: Option<Kind>, up: Option<Kind>) -> Option<Kind> {
    let status = |k: Option<Kind>| matches!(k, Some(Kind::Status(_)));
    if status(up) || status(pressed) {
        up.filter(|_| pressed == up)
    } else {
        up
    }
}

/// Whether `ShellExecuteW`'s result means the launch failed (32 or below).
fn failed(result: HINSTANCE) -> bool {
    result.0 as isize <= 32
}

/// Open `uri` with the `open` verb and no parameters. Returns whether the shell took it.
///
/// # Safety
///
/// `owner` must be the live bar window on the UI thread (an STA). No `STATE` borrow may be
/// held: the shell pumps messages during the call.
unsafe fn launch(owner: HWND, uri: &str) -> bool {
    let t = wide(uri);
    // SAFETY: `t` is terminated and outlives the call.
    !failed(ShellExecuteW(Some(owner), w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL))
}

/// Left click on `item`: close tessera's own transients, then open its panel, or its Settings
/// page if the shell refuses the panel. When the press found that panel open it already
/// dismissed it, so the click closes it instead (see `status_panel`). The press already ended
/// the capture and hid the tip.
///
/// # Safety
///
/// `bar` must be the live bar window on the UI thread, with no `STATE` borrow held: closing
/// the popup and launching both pump messages.
pub(crate) unsafe fn activate(bar: HWND, item: StatusItem) {
    pointer::hide_tip();
    let p = panel(item);
    if !status_panel::click_launches(p.uri) {
        return;
    }
    // A launch owns the foreground next, so the popup goes without handing focus back.
    popup::close();
    if launch(bar, p.uri) {
        status_panel::launched(Some(p.uri));
    } else {
        status_panel::launched(None);
        launch(bar, p.fallback);
    }
}

/// Right click on `target`: show its own entries if it is a status cell that has them.
/// Returns false when the bar's context menu should show instead.
///
/// # Safety
///
/// `bar` must be the live bar window on the UI thread, with no `STATE` borrow held: the menu
/// and the launch pump messages.
pub(crate) unsafe fn context_menu(bar: HWND, target: Option<Kind>) -> bool {
    let Some(Kind::Status(item)) = target else { return false };
    let list = entries(item);
    if list.is_empty() {
        return false;
    }
    dark_menu::sync(STATE.with(|s| s.borrow().pal.dark));
    let Ok(menu) = CreatePopupMenu() else { return true };
    for (i, (label, _)) in list.iter().enumerate() {
        let t = wide(label);
        // SAFETY: `t` is terminated and outlives the call; the menu copies the text.
        let _ = AppendMenuW(menu, MF_STRING, i + 1, PCWSTR(t.as_ptr()));
    }
    let cmd = menu::track(bar, menu);
    if let Some((_, uri)) = cmd.checked_sub(1).and_then(|i| list.get(i)) {
        launch(bar, uri);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const VOL: Kind = Kind::Status(StatusItem::Volume);
    const NET: Kind = Kind::Status(StatusItem::Network);

    #[test]
    fn a_status_cell_acts_on_a_press_and_release_of_itself() {
        assert_eq!(release_target(Some(VOL), Some(VOL)), Some(VOL));
        // Released on another cell, on a pin or off the buttons: nothing.
        assert_eq!(release_target(Some(VOL), Some(NET)), None);
        assert_eq!(release_target(Some(VOL), Some(Kind::Pin(0))), None);
        assert_eq!(release_target(Some(VOL), None), None);
        // Pressed elsewhere, or the press was cancelled: the release is consumed.
        assert_eq!(release_target(Some(Kind::Pin(0)), Some(VOL)), None);
        assert_eq!(release_target(None, Some(VOL)), None);
    }

    #[test]
    fn other_buttons_keep_acting_on_the_release() {
        assert_eq!(release_target(Some(Kind::Pin(0)), Some(Kind::Pin(1))), Some(Kind::Pin(1)));
        assert_eq!(release_target(None, Some(Kind::Overflow)), Some(Kind::Overflow));
        assert_eq!(release_target(Some(Kind::Start), None), None);
    }

    #[test]
    fn status_cells_open_quick_settings_and_notifications_its_own_panel() {
        for item in [StatusItem::Volume, StatusItem::Network, StatusItem::Battery] {
            assert_eq!(panel(item).uri, "ms-actioncenter:controlcenter/true");
        }
        assert_eq!(panel(StatusItem::Notifications).uri, "ms-actioncenter:");
        let fallbacks: Vec<_> = StatusItem::ALL.iter().map(|&i| panel(i).fallback).collect();
        assert_eq!(
            fallbacks,
            ["ms-settings:sound", "ms-settings:network-status", "ms-settings:powersleep", "ms-settings:notifications"]
        );
    }

    #[test]
    fn only_volume_and_network_have_their_own_menu() {
        let uris = |i| entries(i).iter().map(|e| e.1).collect::<Vec<_>>();
        assert_eq!(uris(StatusItem::Volume), ["ms-settings:apps-volume", "ms-settings:sound"]);
        assert_eq!(uris(StatusItem::Network), ["ms-settings:network-status"]);
        assert!(entries(StatusItem::Battery).is_empty());
        assert!(entries(StatusItem::Notifications).is_empty());
    }

    #[test]
    fn shell_results_up_to_32_are_failures() {
        let r = |n: isize| HINSTANCE(n as *mut c_void);
        assert!(failed(r(0)));
        assert!(failed(r(2)));
        assert!(failed(r(32)));
        assert!(!failed(r(33)));
        assert!(!failed(r(42)));
    }
}
