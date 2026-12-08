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
  §2](https://github.com/MichalDakowicz/tessera/blob/eb88fed/docs/design/grid-placement.md#2-taskbar-placement).
  That spec keeps its 12 DIP clearance before the tray-clock reservation; here
  that reservation is status plus clock, so both specs charge the same gap.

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
Use one private `WM_APP` code on the bar HWND with the item and subscription
generation as integer parameters. The bar's wndproc already sees `WM_APP + 1`
(app bar) and `WM_APP + 4` (`events.rs`); take the next free code and keep the
constant beside them. A stale message is ignored after disable,
re-enable, endpoint replacement or window teardown.

Threading model. The UI thread is the existing STA (`main.rs` calls
`CoInitializeEx(COINIT_APARTMENTTHREADED)` and today discards the result; status
must check it and leave volume and network off if the thread is not an STA).
Callbacks arrive as follows:

| Source | Delivering thread |
| --- | --- |
| `IAudioEndpointVolumeCallback`, `IMMNotificationClient` | Audio service RPC threads, whatever the client apartment |
| `INetworkListManagerEvents`, `INetworkEvents` | An RPC thread when the sink is agile (the windows-rs `#[implement]` default aggregates the free-threaded marshaler); the UI STA through the message pump with `Agile = false`, including inside modal loops |
| `NetworkStatusChanged` (WinRT) | A thread-pool thread |
| `WM_POWERBROADCAST` | The UI thread, as a window message |

These are Windows-owned pool threads that idle between events. tessera creates
none, which satisfies CLAUDE.md §2; the measurement still reports the process
thread count, and it must not grow across disable/enable cycles. Every sink is
written to be correct on any thread, so the agile choice does not change it.
The only state a sink shares with the UI is one immutable bar HWND and three
atomics: generation, dirty bits and the pending gate. No locks, no `RefCell`,
no thread-local access (`STATE` is a thread local and would be a different,
empty value on a callback thread). Treat every callback as a signal. It sets dirty bits and posts at most one pending
`PostMessageW` per source and generation, then returns. Borrowed callback payloads
end at callback return. The callback never queries COM, blocks, allocates a message
payload, calls `SendMessageW`, or touches `STATE` or the UI. The UI clears the
pending gate before draining the dirty bits, then reads the live providers, so a
change during the read can queue another wake. Provider reads that cross into
an out-of-process service (NLM above all) can pump messages from the STA, so treat
them like `SendMessage` under CLAUDE.md §10: no `STATE` or layout borrow across
them. If COM pumps messages during a
read, defer a nested refresh and check the generation again before publishing.
A callback never registers or unregisters a callback and never releases the last
reference to a Core Audio object (IMMNotificationClient contract); only the UI
thread does that.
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
- A read or `SetMasterVolumeLevelScalar` that fails with
  `AUDCLNT_E_DEVICE_INVALIDATED` (or after an audio service restart) marks the
  binding dirty and rebinds on the UI thread, so a lost registration recovers on
  the next interaction without a timer.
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
  name. Microsoft's location-change page lists it as the ungated way to get the
  SSID; still verify on screen that it raises no location prompt for unpackaged
  tessera (Windows shows a one-time prompt to apps outside System32 that call
  gated APIs). Fall back to the profile or NLM network name. For Ethernet use the network
  name, or **Ethernet** when absent. Bound names before putting them in the existing
  single-line tip. Use **Not connected** for known loss of connectivity and
  **Network status unavailable** if the providers fail. No requests to the network.
  [Wi-Fi data and location access](https://learn.microsoft.com/en-us/windows/win32/nativewifi/wi-fi-access-location-changes).
- Use `NetworkInformation::NetworkStatusChanged` for preferred-profile changes.
  Its handler runs on a thread-pool thread and follows the same signal rule.
  Remove the token before dropping the handler.
- Wi-Fi signal strength has no documented, unprivileged change event. The
  `NetworkStatusChanged` contract covers connection status only, and
  `WlanRegisterNotification` with `WLAN_NOTIFICATION_SOURCE_MSM` (the source of
  signal-quality changes) returns `ERROR_ACCESS_DENIED` without the `wiFiControl`
  capability and its location consent. Ship the generic full Wi-Fi glyph (`E701`)
  with the tooltip carrying the name and connectivity, and no strength. Unit 8 may
  read `ConnectionProfile::GetSignalBars` (optional 0–5) on each connectivity wake
  and switch to level glyphs only if an on-screen check shows signal-only
  transitions raise `NetworkStatusChanged` on the target builds. Otherwise the bars
  would go stale between connection events, which is worse than no bars. No polling,
  scans or interval reads. Leave location-gated calls (`WlanQueryInterface` with
  `wlan_intf_opcode_current_connection`, BSS lists, scans) out of this path.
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

Use the Segoe Fluent Icons code points below, with the same code points in Segoe
MDL2 Assets as the fallback face. All were rendered from both installed fonts on
build 26300: each draws in Fluent, and all but `EA85` draw in MDL2 (MDL2 shows
`EA85` as an empty box, so use `E74F` there). Check coverage at font creation
with `GetGlyphIndicesW` (`GGI_MARK_NONEXISTING_GLYPHS`) on a stack buffer. If both
faces cannot draw a glyph, draw the short label Vol, Net, Bat or N in the existing
bar font.

| Item | State | Glyph (Unicode hex) |
| --- | --- | --- |
| Volume | Muted, regardless of scalar | `E74F` Mute |
| Volume | 0%, 1–33%, 34–66%, 67–100%, using rounded percent | `E992`, `E993`, `E994`, `E995` |
| Volume | No endpoint | `EA85` VolumeDisabled (Fluent only; `E74F` in MDL2) |
| Network | Wi-Fi, 0–1, 2, 3, 4–5 bars (only if unit 8 verifies a signal wake) | `E872` (dot), `E873` (one arc), `E874` (two arcs), `E701` (full) |
| Network | Wi-Fi, strength unavailable (the shipped default) | `E701` Wifi |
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
| Network | Quick Settings | Network & internet settings (`ms-settings:network-status`) |
| Battery | Quick Settings | Existing bar context menu |
| Notifications | Notification Center | Existing bar context menu |

- Call `ShellExecuteW` on the UI STA with the `open` verb, the literal URI as
  the target and no parameters. Use `ms-actioncenter:controlcenter/true` for Quick
  Settings (Win+A) and `ms-actioncenter:` for Notification Center (Win+N).
  These are observed Windows shell routes and are absent from the public URI
  contract (no Microsoft page documents `ms-actioncenter:`). On build 26300 the
  scheme is registered to the `Microsoft.Windows.ShellExperienceHost` package
  (`HKCR\Extensions\ContractId\Windows.Protocol`); which panel each variant opens
  is unverified. On-screen acceptance check, on 24H2 (26100) and the current
  build, with the actual `ShellExecuteW` call from tessera: each URI opens the
  intended panel within one click; a second click while the panel is open does
  not stack a second panel; Esc and a click elsewhere close it; it still works
  after Explorer restarts and with Explorer's taskbar auto-hidden; and record where
  the panel appears with tessera on each edge (Windows anchors it to its own
  taskbar, not to tessera). Windows chooses panel position and focus. Check shell failure (`<= 32`) and use the corresponding Settings page
  when launch fails (Sound, Network, Power via `ms-settings:powersleep`, or
  Notifications via `ms-settings:notifications`). Record a build-specific
  fallback only if the acceptance check shows a silent failure. Use no
  synthetic key input.
  [Quick Settings URI reproduction](https://www.elevenforum.com/t/open-quick-settings-in-windows-11.243/),
  [Notification Center URI reproduction](https://www.elevenforum.com/t/list-of-uri-commands-to-open-microsoft-store-apps-in-windows-11.2683/),
  [Settings URI reference](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-settings).
- **Toggling and dismissing the panels** (decided after the on-screen test of
  units 4 and 5). The panels are light-dismiss shell flyouts: they close when they
  lose activation. Windows' taskbar is activated by every click, which is what
  closes them there; tessera's bar is `WS_EX_NOACTIVATE`, so a click on it left
  the panel in front, a second click on the same cell did not close it (the URI
  does not toggle: launching it again keeps the panel open), and a Start click
  opened the menu over a foreground flyout and it closed again within ~400 ms
  (most likely the flyout's own activation churn after the menu took the
  foreground; not traced). Decision (`status_panel.rs`): on every left
  press, read the foreground window; only when its process image is
  `ShellExperienceHost.exe` or `ShellHost.exe` (both run on build 26300; which
  one hosts which panel differs between builds, so both count;
  Windows Start and Search, `StartMenuExperienceHost.exe` and `SearchHost.exe`,
  are left alone so Shift+click on Start still toggles the Windows Start menu),
  call `SetForegroundWindow` on the bar. That is permitted because tessera
  received the press, and it is the same call the bar's context menu already
  makes. The flyout dismisses itself before the release acts, so a blank-bar
  click closes it, a window or pin button acts as usual, and Start opens from an
  ordinary foreground. tessera remembers the panel URI it last launched and
  binds it to the first flyout window a later press finds in front; a status
  click whose panel was the one in front at its press launches nothing, so it
  closes the panel, and any other status click launches its own panel (Volume,
  Network and Battery share Quick Settings, as on Windows). A flyout tessera did
  not open is still dismissed, but its cell's click opens the panel again.
  Without a flyout in front the press changes no activation. Rejected: invoking
  the URI again (does not toggle), returning `MA_ACTIVATE` from
  `WM_MOUSEACTIVATE` (unclear whether it activates a `WS_EX_NOACTIVATE` window
  without toggling the style per press, and it would activate the bar for clicks
  that need not), synthetic Esc or Win+A/Win+N (key
  injection into another process), `AttachThreadInput` (project rule),
  `LockSetForegroundWindow` (system-wide), window-title matching (localised) and a
  WinEvent hook (a resident hook for a press-time question). Cost: one
  `GetForegroundWindow`, and when another process is in front one
  `OpenProcess`/`QueryFullProcessImageNameW` per left press; no timer, thread,
  hook or allocation. After a dismissal the bar stays the foreground window
  until the user clicks elsewhere, as Windows' taskbar does, so a Start menu
  opened then has no previous app to hand focus back to on Esc.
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
  `SetMasterVolumeLevelScalar`. Preserve the mute bit (provisional decision,
  §6). Pass a tessera event-context GUID so its own `OnNotify` is
  recognisable. Read back the applied value and accept subsequent notifications.
  Keep the bar nonactivating and respect Windows' inactive-window scroll routing:
  with "Scroll inactive windows" off, the wheel goes to the foreground app and the
  bar never sees it, which is accepted.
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
  `.network`, `.battery` and `.notifications`. Defaults are all on (the
  notification default is provisional, see §6). The status struct carries its
  own container `#[serde(default)]`, so a partial object fills missing children;
  `Taskbar`'s container default already covers a missing parent. Today
  `lenient_section::<Taskbar>` (`core/src/lib.rs`) tries each `taskbar` key whole,
  so one bad child would reset all four. Run `lenient_section` on
  `taskbar.status` first and substitute its result before decoding `Taskbar`, so a
  malformed child falls back independently of valid siblings. `strict::has_unknown_keys`
  already recurses into nested objects, so an unknown child key marks the file
  unclean through the existing path. No migration is needed. A config written by
  this version gains a `status` key that older builds report as unknown; that is
  forward compatibility only and needs no handling.
- Add **Status area** to the config app's Taskbar page with independent
  **Volume**, **Network**, **Battery (when present)** and **Notification Center**
  toggles. Use the existing atomic save, external edit handling and live reload.
  Diff status visibility on reload and reconcile subscriptions without rebuilding
  pins, redocking or restarting. Disabling Notifications collapses its slot.
- Reuse `main.rs`'s UI STA and pair successful COM initialization (including
  `S_FALSE`) with `CoUninitialize` after dropping resources. Do not call
  `RoInitialize`: the thread is already a COM STA, which is all WinRT activation
  needs, and a second initialization only adds a count to balance. Fall back to
  NLM if `NetworkInformation` activation fails. The WinRT path adds windows-rs
  features (`Networking_Connectivity`, `Foundation`); measure the release binary
  in unit 7, and drop the WinRT path for NLM plus `GetIfEntry2` (`IfType` 71 Wi-Fi,
  6 Ethernet) if it costs more than about 100 KB.
  Leave the short-lived Start scan untouched. There are zero new tessera threads,
  timers, wait handles or windows. Windows delivers callbacks and the existing
  message loop sleeps between events.
- Create the shared glyph font when at least one status cell is visible and
  replace it on DPI changes. Create it with the quality of the bar's alpha font
  (`font_aa` in `dpi.rs`) and select it in both opaque and alpha paints, so one
  handle serves both. Paint allocates nothing: the glyph is one UTF-16 unit on
  the stack, and tooltip strings are formatted only when the tip shows or its
  visible snapshot changes. Keep volume/network watchers only while enabled,
  and power registrations only while enabled with a detected battery. In the
  emergency short-bar case, enabled watchers keep their snapshots for reappearance.
  Notifications has no subscription or per-item resource.
- On disable or shutdown, invalidate the generation before unregistering audio,
  unadvising NLM, removing the WinRT token, or unregistering power handles as
  applicable. Retain the callback context through unregistration and any
  in-flight call. Retired sinks can only send a stale scalar message. Order per
  source: bump the generation, unregister or unadvise (connection point before
  releasing it), release the provider interfaces, then let the sink's last COM
  reference drop wherever it falls. Unregistration runs on the UI thread, which
  no callback ever waits on, so it cannot deadlock. Drop COM
  interfaces and stale snapshots before HWND and apartment teardown, also on
  partial initialization failure. A message a late callback posts after
  `DestroyWindow` fails or is discarded, and the generation check covers a reused
  handle. Release the shared font after its last user.
- Targets are 0.0% idle CPU with the menu closed, private working set under
  10 MB and release binary under 2 MB ([PERF.md](../../PERF.md)). Budget at most
  512 KiB incremental private working set after warm-up, one persistent GDI font,
  zero extra USER objects, two power notification registrations and the named
  sink cookies/tokens only. Measure before/after in release, including a settled
  desktop, a laptop, all-off and repeated disable/re-enable cycles. Report CPU,
  thread count, USER/GDI/process handles, private working set and binary bytes.
  Verify no accumulating resources and no status wakes on a quiet bar. Windows
  pool threads that Core Audio, RPC or WinRT start in the process are allowed;
  record their count and require it to stay flat across ten disable/enable cycles.
  A volume slider drag fires many `OnNotify` calls; the pending gate must keep it
  to at most one queued message and one repaint of the volume cell per wake.

## 5. Implementation units

Each estimate includes tests and stays below about 300 changed lines. New modules
stay focused. Windows checks below are for the implementation on a test desktop.

| Unit | Route and dependencies | Files and checks |
| --- | --- | --- |
| 1. Config contract (~110) | Logic. None. | `core/src/taskbar.rs`, `core/src/lib.rs`. Test old, partial and malformed config (one bad child keeps its siblings), unknown child key marks unclean, explicit false and round trips. |
| 2. Layout (~220) | Logic. 1. | New `shell/src/status_layout.rs` and `status_layout_tests.rs` for the trailing reservation; hooks in `layout.rs`, `bar_layout.rs`, `main.rs` (`Kind::Status`). Test all edges, anchors, DPI, hidden clock and slots, narrow bars (24 DIP shrink, leading-cell omission), More membership and grid boundary. Check docked/floating placement after 3. |
| 3. Glyphs and tooltips (~250) | UI. 2. | New `status_glyph.rs` (pure state → code point and tip text); hooks in `paint.rs`, `dpi.rs`, `tooltip.rs`, `tip_text.rs`. Test level boundaries, mute precedence, Wi-Fi bar buckets, unknowns, charger glyphs and the MDL2 `EA85` substitution. Check theme, fallback font, DPI and alpha paint. |
| 4. Panel activation (~230) | UI. 2–3. | New `status_actions.rs`; hooks in `bar.rs`, `input.rs`, `pointer.rs`, `menu.rs`. Test press/release and URI selection. Run the §3 on-screen URI check, right-click entries, escape, focus and failure routes. |
| 5. Event lifecycle (~220) | Logic. 1–3. | New `status.rs` (signal atomics, generations, `WM_APP` handler, reload diff); hooks in `bar.rs`, `reload.rs`, `main.rs`. Adds windows-rs `#[implement]` support. Test coalescing, stale generations, failed post and shutdown after partial setup. Check reloads without app-bar moves. |
| 6. Audio (~275) | Logic. 4–5. | `status_audio.rs`, `status_wheel.rs`, `shell/Cargo.toml` (`Win32_Media_Audio`, `Win32_Media_Audio_Endpoints`), wheel tests. Test delta accumulation, clamping, mute kept and endpoint switch. Check external volume/mute changes, slider drag coalescing, USB/Bluetooth switch and wheel with foreground apps. |
| 7. Network connectivity (~275) | Logic. 5. | `status_network.rs`, `shell/Cargo.toml` (`Win32_Networking_NetworkListManager`, `Win32_NetworkManagement_IpHelper`, WinRT features if kept). Test adapter ranking and state mapping. Check Wi-Fi ↔ Ethernet, link loss, local-only, VPN, reload and the WinRT binary-size gate. |
| 8. Wi-Fi name and signal (~200) | Logic. 7. | `status_wifi.rs`, `shell/Cargo.toml`. Test null/missing signal and name fallback. Check no location prompt from `GetConnectedSsid`, and whether signal-only changes wake `NetworkStatusChanged`; level glyphs ship only if they do. |
| 9. Power (~160) | Logic. 5. | `status_power.rs`; hooks in `bar.rs`, `events.rs`; `shell/Cargo.toml` (`Win32_System_Power`). Test unknown and absent flags, charge state and missing estimate. Check unplug/plug, resume, dock and desktop collapse. |
| 10. Taskbar toggles (~100) | UI. 1; checks need 4, 6–9. | `config/src/pages.rs`. Check independent live reload, all-off resource release and an unrelated external edit. Run the release budget comparison. |

File paths in the table are relative to `crates/` for crate sources. Add new Rust
modules under `crates/shell/src`. `reload.rs`, `pointer.rs`, `paint.rs` and
`tooltip.rs` are already over the ~200-line cap, so new logic goes in the new
`status_*` modules and those files get only call-site hooks. Until unit 5 lands
the shell's effective status mask stays empty, so intermediate merges show no
inert cells. Each unit that changes what the user sees (4, 6, 7, 9, 10) adds its
`UPDATE.md` bullet in the same commit.

## 6. Owner decisions

Decided 2026-12-03: native status first, with no injection and no competing
`Shell_TrayWnd`; tessera draws its own volume, network and battery icons and
buttons that open Quick Settings and Notification Center; no toast restyling; the
Notification Center button can be turned off.

Provisional (low impact, recorded the same day, may change without a redesign):

1. Notification Center button is on by default, with a Taskbar toggle.
2. The volume wheel while muted adjusts the saved level and keeps mute.

Review judgement calls, open for the owner to overturn:

- Cluster order is Volume, Network, Battery, Notifications. Windows 11 orders
  Network, Volume, Battery; switching is a layout-only change.
- Status and clock are reserved before Start's fit rule, so on a pathologically
  short bar status survives before Start, as the clock already does.
- Sinks stay agile (thread-agnostic) instead of forcing NLM delivery onto the
  UI STA, so no callback can reenter a modal loop.
- Wi-Fi ships without strength bars until a signal-only wake is shown on screen.

Implementation decisions (unit 2, layout), open for the owner to overturn:

- On a short bar the cells first lose their gaps, then shrink together to the longest
  equal length that fits (never above 32 DIP, never below 24 DIP), then the leading
  cell drops and the remaining cells regrow under the same rule. Cell lengths are
  whole pixels, so a leftover pixel or two stays before the first cell.
- The clock keeps today's behaviour on a bar shorter than the clock: it is clamped to
  the client length rather than omitted. Status yields first, since its budget is
  what remains between the leading pad and the clock.
- `layout_input` passes an empty status mask until unit 5 supplies the effective
  one; unit 5 must call `invalidate_layout` when that mask changes.

Implementation decisions (unit 3, glyphs and tooltips), open for the owner to overturn:

- Snapshots and the effective mask live in `State.status` (`status_glyph::Status`);
  `layout_input` reads its mask. `dpi::set` makes the glyph font only while the mask is
  not empty, so unit 5 must also make or free it (`status_font::create`/`free`) when the
  mask turns non-empty or empty, and refresh a visible tip when its snapshot changes.
- One font serves every cell: Segoe Fluent Icons unless Segoe MDL2 Assets draws strictly
  more of the status glyphs. Coverage is checked per glyph in the chosen face, so a missing
  VolumeDisabled becomes Mute in either face and any other missing glyph draws its label.
- Tip wording follows Windows 11 where the spec is silent: **No audio output device is
  installed** for a missing endpoint; **Name (Internet access)** or **Name (No Internet)**
  for a connection, with **Wi-Fi**, **Ethernet** or **Network** when the name is empty;
  names over 40 characters end in an ellipsis and control characters show as spaces.
- Battery: a percent above 100 counts as full; the charging glyphs show only when Windows
  reports charging; without a percent the tip reads **Battery (charging)**, **Battery
  (plugged in)** or **Battery status unavailable**. A remaining time drops a zero part
  (**3 h**, **45 min**).

Implementation decisions (unit 4, panel activation), open for the owner to overturn:

- Right-click entries use Windows 11 order and wording: **Open volume mixer** then **Sound
  settings** on Volume, **Network and Internet settings** on Network. Like Windows 11's
  tray menus they list only the item's commands, without the tessera settings and exit
  entries, which stay on the rest of the bar. The entries open their Settings page with
  no fallback.
- A press that starts on a status cell and ends anywhere else clicks nothing, and so does a
  release on a cell whose press began elsewhere or was cancelled. Other buttons keep
  acting on the release alone, as today. A status press takes no capture, so leaving the
  bar cancels it. Every bar resize (`WM_SIZE`) and config reload clears the press; unit 5
  must also clear `pointer.pressed` when the effective mask changes.
- A status click with a tessera popup open passes through like a pin launch: the bar
  activates, the popup closes on that, and the release closes any popup left without
  handing focus back before the panel opens. Start closes on the bar's activation as it
  already does for pin launches.

Implementation decisions (unit 5, event lifecycle), open for the owner to overturn:

- Volume, network and battery get a cell only while their source is registered (and, for the
  battery, present). A source that cannot register shows no cell, as volume and network do
  without an STA, so no inert cell appears before units 6, 7 and 9; Notification Center needs
  no source and shows from this unit. A failed registration is tried again on the next config
  reload, with no timer.
- The wake is `WM_APP + 8`, the first code no tessera window uses (`+ 3` and `+ 5` to `+ 7`
  belong to Start, folder listing and grid popups), so a misrouted post can never be confused.
- Each source keeps its generation, dirty bits and pending gate in one atomic word, so
  retiring a generation also releases its gate and drops its bits in one store, and a late
  callback can neither re-take the gate nor leave bits in the next generation.
- A source lent to a read that pumps stays live: a reload or mask sync during the read leaves
  it alone, and a disable or shutdown during the read unregisters it once the read returns.
  After shutdown nothing attaches, publishes or touches the bar.
- A mask change resets hover and press like a reload, hides the tooltip and makes or frees the
  glyph font. A snapshot change repaints only its cell and redraws a tooltip showing it.
- The shell now pairs its successful `CoInitializeEx` with `CoUninitialize` at exit, after
  the status sources, pins and images are released.
