# Native status area and Notification Center button

Design for Windows 11, based on the owner decisions of 2026-12-03. tessera draws
volume, network and battery status. Each opens Windows Quick Settings. A separate,
disableable button opens Windows Notification Center. Windows owns both panels and
continues to deliver and render toasts.

The scope is limited to Windows system status and panel launchers. Explorer keeps
its notification area and its `Shell_TrayWnd`. This design uses native APIs from
tessera's process and excludes injection and third-party tray icons. The layout has
a boundary before the status cluster where a future tray region could fit. It
allocates zero space for that region today.

## 1. Placement and appearance

```text
Start | Next to Start | Pins and running apps + More | Next to tray | Status | Clock
                                                             Status = Volume, Network, Battery, Notifications
```

- On Top and Bottom, read left to right with status immediately left of the clock.
  On Left and Right, read top to bottom with status immediately above the clock.
  Glyphs stay upright. Use client coordinates in both docked and floating modes.
  The floating margin sits outside the client area.
- Left starts the leading buttons at the existing pad. Center centers the leading
  buttons on horizontal bars and clamps them against the trailing reservation.
  Both anchors start at the top on vertical bars. Status and clock stay at the
  trailing end regardless of anchor and the number of running apps.
- Reserve the existing clock length first. Pack visible status cells against it
  with a 4 DIP gap between status and clock. When the clock is hidden, end status
  at the existing 12 DIP trailing pad. Keep 12 DIP between the trailing reservation
  and the preceding buttons. With no visible status, use today's clock or end
  clearance. Disabled or absent items contribute zero length and zero gaps.
- Use 32 DIP along the bar for each cell, with 2 DIP between cells. Scale lengths
  once at the bar DPI with existing metrics. The hit rectangle spans the bar's
  cross axis. Give each cell the bar's usual inset hover and pressed face and
  center a 16 DIP glyph using the resolved bar text color. Status has no running
  indicator. Use the existing GDI surface and identical glyphs in both alpha passes.
  Follow the icon-font convention in [Popover style §1.4](popover-style.md#14-glyphs).
- Reserve the status and clock geometry before applying Start's fit rule and the
  title/overflow fitter. More lists the overflowable app and grid items. Status
  never enters More. In a pathologically short client, remove internal status gaps
  and shrink cells to a minimum of 24 DIP before omitting any. If space still
  fails, keep complete trailing cells first and omit leading cells for that layout.
  A clock that cannot fit even by itself is omitted in that layout. Size or DPI
  recovery restores omitted cells from the effective visibility mask.
- With the planned grid feature, visible `next_to_tray` grids sit immediately
  before the status cluster, or before the clock/end when the cluster is empty.
  Apply its existing adjacent-grid fit and More rules to the space left after
  status and clock. The two features can land independently. Their integration
  changes the trailing budget used by the grid fitter. See [Grid placement
  §2](https://github.com/MichalDakowicz/tessera/blob/ba976937c376b2db93f79d16ce24592edc6d2c54/docs/design/grid-placement.md#2-taskbar-placement).

Add a stable `Kind::Status(StatusItem)` and return its rectangles from
`layout::compute`. Paint, hit test, hover, wheel and tooltips consume the same
`BarLayout`. Invalidate geometry when the effective item mask changes. A new
level or label affects only the item rectangle or its visible tooltip. Keep the
status reservation out of the pin/window collections and app-group lookups.

## 2. State and event sources

### Event handoff

Own the subscriptions, snapshots and registrations on the UI thread. Seed each
snapshot after subscribing so a concurrent change can queue another read. Apply
updates in the bar's message handler and compare snapshots before invalidating.
Use one private, noncolliding `WM_APP` code with the item and subscription
generation as integer parameters. A stale message is ignored after disable,
re-enable, endpoint replacement or window teardown.

Core Audio can invoke callbacks on an MTA/service callback thread. Treat every
off-thread callback as a signal. It sets dirty bits and posts at most one pending
`PostMessageW` per source and generation, then returns. Borrowed callback payloads
end at callback return. The callback never queries COM, blocks, allocates a message
payload, calls `SendMessageW`, or touches `STATE` or the UI. The UI clears the
pending gate before draining the dirty bits, then reads the live providers, so a
change during the read can queue another wake. If COM pumps messages during a
read, defer a nested refresh and check the generation again before publishing.
On failed post, leave the source dirty and release the pending gate for the next
event. Resume, re-enable and explicit interaction can also refresh the affected
source. Keep no retry timer.

### Volume

- On enable, create `IMMDeviceEnumerator`, register `IMMNotificationClient`
  and resolve the default `eRender/eMultimedia` endpoint. Activate
  `IAudioEndpointVolume`, register `IAudioEndpointVolumeCallback` and read
  `GetMasterVolumeLevelScalar` and `GetMute` on the UI STA.
- `OnNotify` marks the volume snapshot dirty. `OnDefaultDeviceChanged` for the
  selected flow/role marks the binding dirty. Device removal or state changes
  affecting the current endpoint also trigger a rebind. When both bits are set,
  rebind before reading volume. Retire the old endpoint generation, unregister
  its callback, then release the old interface. The device watcher stays active
  with no endpoint so a new default can restore the item state.
- Keep the button usable as a Quick Settings launcher if audio is unavailable.
  Show an unavailable glyph and tooltip and ignore wheel input until the endpoint
  is live. Use the latest scalar and mute state for the tooltip, e.g.
  **Volume 45%** or **Volume muted (45%)**.
  [Core Audio endpoint callback](https://learn.microsoft.com/en-us/windows/win32/api/endpointvolume/nn-endpointvolume-iaudioendpointvolumecallback),
  [Device notifications](https://learn.microsoft.com/en-us/windows/win32/api/mmdeviceapi/nn-mmdeviceapi-immnotificationclient).

### Network

- Advise `INetworkListManagerEvents` for aggregate connectivity and `INetworkEvents`
  for network addition, removal, connectivity and name/property changes. Save both
  connection-point cookies. A change posts a dirty signal to the bar. Omit cost
  subscriptions because the button has no metered state.
  [Network List Manager interfaces](https://learn.microsoft.com/en-us/windows/win32/nla/nlm-interfaces).
- On a dirty read, prefer the connected profile from
  `NetworkInformation::GetInternetConnectionProfile`. If unavailable or offline,
  enumerate active NLM connections once, rank Internet flags above local-only
  connectivity, then prefer Ethernet to Wi-Fi on a tie and break ties by adapter
  GUID. Classify Wi-Fi with
  `IsWlanConnectionProfile` or the corresponding interface type and Ethernet by
  `IF_TYPE_ETHERNET_CSMACD` on the selected adapter. Use a generic network glyph
  for an unclassified transport, including a preferred VPN adapter. A live local
  link keeps its transport glyph and shows **No Internet** in its tooltip.
  [Network profile selection](https://learn.microsoft.com/en-us/uwp/api/windows.networking.connectivity.networkinformation).
- Read `WlanConnectionProfileDetails::GetConnectedSsid` for the selected Wi-Fi
  name. Fall back to the profile or NLM network name. For Ethernet use the network
  name, or **Ethernet** when absent. Bound names before putting them in the existing
  single-line tip. Use **Not connected** for known loss of connectivity and
  **Network status unavailable** if the providers fail. No requests to the network.
  [Wi-Fi data and location access](https://learn.microsoft.com/en-us/windows/win32/nativewifi/wi-fi-access-location-changes).
- Use `NetworkInformation::NetworkStatusChanged` for preferred-profile changes
  and as the candidate wake for `ConnectionProfile::GetSignalBars`. The latter
  returns optional 0–5 bars. Verify signal-only transitions with the unpackaged
  app and location access off before enabling level glyphs. The event contract
  covers connection status and gives no guarantee for a signal-only change. Use
  the generic Wi-Fi glyph when the signal event or value is unavailable. Native
  Wi-Fi MSM signal notifications require the `wiFiControl` capability. Leave
  location-sensitive queries, scans and interval reads out of this path.
  [Signal bar API](https://learn.microsoft.com/en-us/uwp/api/windows.networking.connectivity.connectionprofile.getsignalbars?view=winrt-26100),
  [WLAN notification sources](https://learn.microsoft.com/en-us/windows/win32/api/wlanapi/nf-wlanapi-wlanregisternotification).

### Battery

- On enable, probe `GetSystemPowerStatus` once. When a system battery is present,
  register `GUID_BATTERY_PERCENTAGE_REMAINING` and `GUID_ACDC_POWER_SOURCE` with
  `RegisterPowerSettingNotification` for the existing bar HWND
  (`DEVICE_NOTIFY_WINDOW_HANDLE`). Re-read after registration. In
  `WM_POWERBROADCAST` for `PBT_POWERSETTINGCHANGE`, validate the GUID and payload
  length and read a fresh `GetSystemPowerStatus` snapshot. The snapshot supplies
  percent, charging flag and estimated time together.
- `BatteryFlag == 255` is unknown and must be checked before interpreting bit
  128 (no battery) or bit 8 (charging). Hide the slot on desktops without a
  system battery and release both registrations. While enabled, recheck presence
  on system power status, resume and device topology broadcasts to cover docks or
  battery removal. A transient failed read after confirmed presence keeps the
  slot with an unknown glyph and tooltip. A percent of 255 or time of `DWORD(-1)`
  is unknown and omitted. Use charging only when Windows reports the flag.
- Examples are **Battery 64% (2 h 15 min remaining)**, **Battery 64% (charging)**
  and **Battery 100% (plugged in)**. Show estimated remaining time only on battery
  when Windows supplies it. The API supplies no time-to-full estimate.
  [Power setting GUIDs](https://learn.microsoft.com/en-us/windows/win32/power/power-setting-guids),
  [System power status fields](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-system_power_status).

### Glyph selection

Use the Segoe Fluent Icons code points below with the same code points in Segoe
MDL2 Assets. Verify the selected face and glyph coverage. If both faces cannot
draw a glyph, draw the short label Vol, Net, Bat or N in the existing bar font.

| Item | State | Glyph (Unicode hex) |
| --- | --- | --- |
| Volume | Muted, regardless of scalar | `E74F` Mute |
| Volume | 0%, 1–33%, 34–66%, 67–100%, using rounded percent | `E992`, `E993`, `E994`, `E995` |
| Volume | No endpoint | `EA85` VolumeDisabled |
| Network | Wi-Fi, 0–1, 2–3, 4–5 bars | `E872`, `E873`, `E874` |
| Network | Wi-Fi, strength unavailable | `E701` Wifi |
| Network | Ethernet | `E839` Ethernet |
| Network | Disconnected or generic transport | `E774` Globe, with the tooltip carrying the connectivity state |
| Battery | Discharging or plugged in, with level `n = floor(percent / 10)` | `E850`–`E859` for 0–9, `E83F` for 10 |
| Battery | Charging, with the same level buckets | `E85A`–`E862` for 0–8, `E83E` for 9, `EA93` for 10 |
| Battery | Present, percent unavailable | `E996` BatteryUnknown |
| Notifications | Always | `E91C` ActionCenter |

[Segoe Fluent Icons](https://learn.microsoft.com/en-us/windows/apps/design/iconography/segoe-fluent-icons-font),
[Segoe MDL2 Assets](https://learn.microsoft.com/en-us/windows/apps/design/iconography/segoe-ui-symbol-font).

## 3. Actions and tooltips

| Item | Left click | Right-click entries |
| --- | --- | --- |
| Volume | Quick Settings | Sound settings (`ms-settings:sound`), Volume mixer (`ms-settings:apps-volume`) |
| Network | Quick Settings | Network & internet settings (`ms-settings:network`) |
| Battery | Quick Settings | Existing bar context menu |
| Notifications | Notification Center | Existing bar context menu |

- Call `ShellExecuteW` on the UI STA with the `open` verb, the literal URI as
  the target and no parameters. Use `ms-actioncenter:controlcenter/true` for Quick
  Settings (Win+A) and `ms-actioncenter:` for Notification Center (Win+N).
  These are observed Windows shell routes and are absent from the public URI
  contract. Verify both on supported Windows 11 builds with the actual Win32
  call, including after Explorer restart. Windows chooses panel position and
  focus. Check shell failure (`<= 32`) and use the corresponding Settings page
  when launch fails (Sound, Network, Power via `ms-settings:powersleep`, or
  Notifications via `ms-settings:notifications`). Record a build-specific
  fallback only if the acceptance check shows a silent failure. Use no
  synthetic key input.
  [Quick Settings URI reproduction](https://www.elevenforum.com/t/open-quick-settings-in-windows-11.243/),
  [Notification Center URI reproduction](https://www.elevenforum.com/t/list-of-uri-commands-to-open-microsoft-store-apps-in-windows-11.2683/),
  [Settings URI reference](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-settings).
- Activate on a press and release of the same visible status item. Clear the
  press on capture loss or geometry/config change and consume a cancelled
  release. End capture, hide the tooltip, and close tessera transients before
  launch through the existing launch-close focus policy. Reuse the bar's
  Win32 context-menu lifecycle for audio and network commands, allocating the
  menu on demand and destroying it on return. Do all calls that can pump
  messages outside `STATE` and layout borrows.
- Handle `WM_MOUSEWHEEL` only when delivered to the bar and the signed screen
  point converts to a hit on Volume. Accumulate signed partial deltas up to
  `WHEEL_DELTA` per step (120). Clear the remainder on leave, hide or endpoint
  change. Read the current scalar, add 0.02 per positive detent or subtract
  0.02 per negative detent, clamp to 0–1, and use
  `SetMasterVolumeLevelScalar`. Preserve the mute bit under the recommended
  behavior. Read back the applied value and accept subsequent notifications.
  Keep the bar nonactivating and respect Windows' inactive-window scroll routing.
- Reuse pointer tracking and `TesseraTip` with text from the cached snapshots.
  Refresh a visible tooltip on a relevant snapshot change and dismiss it when
  its anchor disappears. Status uses the same tooltip placement as other bar
  buttons on all edges. The notification tooltip reads **Notification Center**.
- Ship the notification button without an unread badge or Do Not Disturb
  indicator. The documented `UserNotificationListener` requires a manifest
  capability and consent, with no established no-identity unread API.
  `SHQueryUserNotificationState` reports presentation and interruption conditions,
  and provides no Windows 11 Do Not Disturb state and change subscription.
  The Cloud Data Store reference describes settings rather than a live event API.
  [Notification listener](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/notification-listener),
  [Shell notification state](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/ne-shellapi-query_user_notification_state),
  [Do Not Disturb settings reference](https://learn.microsoft.com/en-us/windows/apps/develop/settings/settings-common#do-not-disturb).

## 4. Config and lifecycle

- In `crates/core/src/taskbar.rs`, add `Taskbar::status` with a
  `#[serde(default)]` status struct. Use four bools at `taskbar.status.volume`,
  `.network`, `.battery` and `.notifications`. Defaults are all on (notification
  default pending below). Missing parent and child keys use defaults. Normalize
  `taskbar.status` through the existing lenient section reader before decoding
  the rest of `Taskbar`, so a malformed child falls back independently of valid
  siblings. Flag malformed or unknown keys through the existing warning path.
  No migration is needed.
- Add **Status area** to the config app's Taskbar page with independent
  **Volume**, **Network**, **Battery (when present)** and **Notification Center**
  toggles. Use the existing atomic save, external edit handling and live reload.
  Diff status visibility on reload and reconcile subscriptions without rebuilding
  pins, redocking or restarting. Disabling Notifications collapses its slot.
- Reuse `main.rs`'s UI STA and pair successful COM initialization (including
  `S_FALSE`) with `CoUninitialize` after dropping resources. Activate the optional
  WinRT profile path with a balanced `RoInitialize(RO_INIT_SINGLETHREADED)` on the
  same UI thread only while network uses it. Fall back to NLM if activation fails.
  Leave the short-lived Start scan untouched. There are zero new tessera threads,
  timers, wait handles or windows. Windows delivers callbacks and the existing
  message loop sleeps between events.
- Create the shared glyph font when at least one status cell is visible and
  replace it on DPI changes. Keep volume/network watchers only while enabled,
  and power registrations only while enabled with a detected battery. In the
  emergency short-bar case, enabled watchers keep their snapshots for reappearance.
  Notifications has no subscription or per-item resource.
- On disable or shutdown, invalidate the generation before unregistering audio,
  unadvising NLM, removing the WinRT token, or unregistering power handles as
  applicable. Retain the callback context through unregistration and any
  in-flight call. Retired sinks can only send a stale scalar message. Drop COM
  interfaces and stale snapshots before HWND and apartment teardown, also on
  partial initialization failure. Release the shared font after its last user.
- Targets are 0.0% idle CPU with the menu closed, private working set under
  10 MB and release binary under 2 MB ([PERF.md](../../PERF.md)). Budget at most
  512 KiB incremental private working set after warm-up, one persistent GDI font,
  zero extra USER objects, two power notification registrations and the named
  sink cookies/tokens only. Measure before/after in release, including a settled
  desktop, a laptop, all-off and repeated disable/re-enable cycles. Report CPU,
  thread count, USER/GDI/process handles, private working set and binary bytes.
  Verify no accumulating resources and no status wakes on a quiet bar.

## 5. Implementation units

Each estimate includes tests and stays below about 300 changed lines. New modules
stay focused. Windows checks below are for the implementation on a test desktop.

| Unit | Route and dependencies | Files and checks |
| --- | --- | --- |
| 1. Config contract (~110) | Logic. None. | `core/src/taskbar.rs`, `lib.rs`. Test old, partial and malformed config, explicit false and round trips. |
| 2. Layout (~220) | Logic. 1. | `shell/src/layout.rs`, `bar_layout.rs`, `main.rs`, layout/overflow tests. Test all edges, anchors, DPI, hidden clock and slots, narrow bars, More membership and grid boundary. Check docked/floating placement after 3. |
| 3. Glyphs and tooltips (~250) | UI. 2. | `status_glyph.rs`, `paint.rs`, `dpi.rs`, `tooltip.rs`, `tip_text.rs`. Test level boundaries, mute precedence, unknowns and charger glyphs. Check theme, fallback font, DPI and alpha paint. |
| 4. Panel activation (~230) | UI. 2–3. | `status_actions.rs`, `bar.rs`, `input.rs`, `pointer.rs`, `menu.rs`. Test press/release and URI selection. Check both panels, right-click entries, escape, focus and failure routes. |
| 5. Event lifecycle (~220) | Logic. 1–3. | `status.rs`, `bar.rs`, `reload.rs`, `main.rs`. Test coalescing, stale generations and shutdown after partial setup. Check reloads without app-bar moves. |
| 6. Audio (~275) | Logic. 4–5. | `status_audio.rs`, `status_wheel.rs`, `Cargo.toml`, wheel tests. Test delta accumulation, clamping and endpoint switch. Check external volume/mute changes, USB/Bluetooth switch and wheel with foreground apps. |
| 7. Network connectivity (~275) | Logic. 5. | `status_network.rs`, `Cargo.toml`. Test adapter ranking and state mapping. Check Wi-Fi ↔ Ethernet, link loss, local-only, VPN and reload. |
| 8. Wi-Fi profile and signal (~200) | Logic. 7. | `status_wifi.rs`, `Cargo.toml`. Test null/missing signal and name fallback. Check signal-only changes with location off and no consent prompt. |
| 9. Power (~160) | Logic. 5. | `status_power.rs`, `bar.rs`, `events.rs`, `Cargo.toml`. Test unknown and absent flags, charge state and missing estimate. Check unplug/plug, resume, dock and desktop collapse. |
| 10. Taskbar toggles (~100) | UI. 1, 4, 6–9. | `config/src/pages.rs`, `UPDATE.md`. Check independent live reload, all-off resource release and an unrelated external edit. Run the release budget comparison. |

File paths in the table are relative to `crates/` for crate sources and to the
owning crate for its `Cargo.toml`. Add new Rust modules under `crates/shell/src`.

## 6. Owner questions

1. Should Notification Center be visible by default? A. On, with a Taskbar toggle (recommended). B. Off until enabled.
2. What should the volume wheel do while muted? A. Adjust the saved level and keep mute (recommended). B. Unmute on a positive detent and adjust the level.
