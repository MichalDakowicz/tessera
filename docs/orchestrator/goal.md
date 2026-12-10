# Goal

_Set 2026-11-18 · status: active (wrapping up) · 21/28 bars met_

**Goal.** The taskbar and the Start menu are usable every day and can be restyled from
tessera-config: every visual setting applies live, without a restart, and looks right in
light and dark. tessera can start with Windows.

**In scope.** Taskbar look and layout settings, Start menu look and behaviour, config app
pages for all of it, autostart, robustness of the bar (overflow, Explorer restart, DPI and
display changes, fullscreen apps).
**Not in this goal.** Notification area / tray icons, multi-monitor bars, window
thumbnails, grid placements `next_to_start` / `next_to_tray`, virtual desktops, Win key
hook, on-disk search index.

## Done when

### Works
- [x] Unit zero: `cargo fmt --all -- --check` clean, clippy has no warnings, `main.rs` split by area with no behaviour change · proof: checks green; old main.rs token multiset equals new modules plus mod/use lines only; bar screenshot before/after identical (PR #9)
- [x] Theme mode System follows the Windows light/dark setting, and switches live when Windows switches · proof: palette unit tests; on-screen test 2026-11-27 (main at 598bac1, 125 % scale): switched AppsUseLightTheme/SystemUsesLightTheme with an ImmersiveColorSet broadcast; bar #1C1C1C → #F0F0F0 within ~1.5 s, Start and group popup also light; restored exactly
- [x] Accent is a custom colour or the Windows accent, and colours the active indicator, Start selection and focus marks · proof: tester run 1 (#FF00AA pill; Windows accent pixel = RGB 0,120,212 = AccentColor), run 2 Start override
- [ ] Bar background colour override, opacity (transparency) and backdrop Solid / Acrylic / Mica all work on the bar, group popups and Start menu · proof: tester screenshots of each backdrop at 100 % and 60 % opacity
- [x] Icon size scales icons, buttons and bar thickness (16 to 64); corner radius 0 to 24 is applied; button spacing is adjustable · proof: layout unit tests; tester run 1 bar 50/80/110 px at icon 16/40/64, radius 0/24, spacing 0/16
- [x] Floating bar style: margin from the screen edge and rounded bar corners, reserved space matches · proof: on-screen test 2026-11-27 (main at 598bac1, 125 % scale): bar inset 10 px (8 DIP) with rounded corners; reservation = thickness + margin on both sides (80 px band), docked again restores work area
- [x] Window labels: icons only, or icon plus title with a width cap and ellipsis · proof: tester run 2026-11-27 (PR #13): titles with ellipsis on bottom bar, vertical titles on left bar, screenshots
- [x] Show or hide the Start button and the clock; clock 24 h / 12 h and date on or off · proof: tester run 1 and 2 (locale pl-PL date, 12 h PM), clock fit unit tests
- [x] All four edges dock and release their space, in both anchors · proof: on-screen test 2026-11-27 (main at 598bac1, 125 % scale): bottom/top/left/right bar rects and work areas recorded; after stopping, work area returns to full screen minus the Windows taskbar (both anchors covered by the Start placement test of all 8 edge/anchor combos)
- [x] More buttons than fit: overflow is handled, no button is drawn under the clock or off the bar · proof: layout unit tests (0–1199 px width sweep) and tester run 2026-11-27 (PR #13): shrink then "…", nothing under the clock
- [x] The bar recovers from an Explorer restart, a DPI change and a display change, and steps aside for fullscreen apps · proof: tester run 2026-11-27 (PR #14) and on-screen test 2026-11-27 (main at 598bac1, 125 % scale) verified Explorer restart, display change and fullscreen recovery live; real display-scale change 125 → 150 → 125 → 100 → 125 % on main 598bac1: bar 60/72/48 px, work area reserved each time, fonts/icons rescaled, Start opens and fits, same process throughout, GDI/USER flat after the first Start open
- [x] Start menu: opens anchored to the Start button on all four edges and both anchors, closes on focus loss and Esc, search with sort, keyboard (type, arrows, Enter), pinned tiles, a power row (lock, sign out, sleep, restart, shut down) and a tessera settings entry · proof: tester run 2026-11-27 (PR #15): opens anchored on all 8 edge/anchor combos, Escape and focus loss close, search with sort, keyboard, pinned tiles, settings entry; power row verified by code review only
- [x] "Start tessera with Windows" toggle in tessera-config writes and removes the HKCU Run value · proof: on-screen test 2026-11-27 (test/autostart-live, cd6a58b): live round trip — value set to the quoted tessera.exe path, removed, registry identical to before
- [x] An existing 0.1.0 `config.json` and a missing or broken one all load · proof: core tests (0.1.0 fixture, partial, bad values, UTF-16, garbage); tester runs 2 and 3 broken-file flows, no data lost
- [x] All checks green: fmt, clippy (no warnings), tests, release build · proof: fmt clean, clippy 0, tests 175+32+49 pass, release build ok (main 1cbbf58)

### Looks
- [x] No raw colour literals in paint code; bar, popups and Start take colours from one palette resolved from the theme · proof: grep of crates/shell/src finds none outside tests; audit 1
- [x] Light and dark both look right on the bar, popups and Start menu; no clipped or overlapping text, icons centred · proof: on-screen test 2026-11-27 (main at 598bac1, 125 % scale): explicit Light and Dark screenshots, no clipped/overlapping text, icons centred; caret fix verified on screen (fix/start-caret: 6 px gap in dark and light, main had 1 px) — PR for fix/start-caret
- [ ] tessera-config shows plain labels (not enum names), settings grouped in sections, a reset-to-defaults action, and every new setting · proof: on-screen test 2026-11-27 (main at 598bac1, 125 % scale): all pages checked; plain labels, section headers, "Reset appearance and taskbar…" present; gap: Start footer account setting not exposed yet (comes with the popover style work)

### Feels
- [x] Hover and pressed states on every bar button; tooltips with the window title on running buttons · proof: pointer.rs unit tests (press_shows_only_while_over_the_button, a_lost_release_ends_the_press_on_the_next_move, the_clock_never_looks_pressed); on-screen smoke on main 1cbbf58 (hover fill on pins and running buttons; TesseraTip tooltips with pin name and full window title; hidden while popups/Start open; no crash; GDI/USER flat)
- [x] A settings change shows on the bar in under a second · proof: tester run 1 (within the 0.8 s wait; app click to bar about 1.1-1.6 s including click delay), run 2 slider drag
- [ ] Idle CPU 0 %, private working set under 10 MB with the menu hidden and under 40 MB open, tessera.exe under 2 MB · proof: `Get-Process` measurements on 2026-11-27: idle CPU 0 %, tessera.exe 546,816 B; private WS is 5.5 MB on a fresh start but ~18 MB after a heavy config + Start use; PR #24 (heap retention) pending on-screen verification

### Holds up
- [x] No GDI or USER handle growth across 50 config reloads and 20 Start menu open/close cycles · proof: tester runs 2026-11-27 across bar-material, bar-labels and start-menu (PRs #12, #13, #15): no GDI/USER growth across 50+ reloads and 20–40 Start cycles
- [x] No `STATE` borrow held across a message-pumping call; unsafe calls carry their invariant · proof: final audit 2026-11-27 found none; 265 unsafe sites documented (#17 + later)
- [ ] Gap auditor's final pass has no blocker or major findings · proof: audit report

### Shipped
- [x] Every unit committed in small conventional commits, branches pushed, PRs open · proof: PRs #9–#15 merged into main
- [ ] UPDATE.md has a bullet per user-visible change; docs/TASKS.md ticked with evidence · proof: files
- [ ] No TODO, FIXME, stub or dead setting in scope; CLAUDE.md section 1 says what now works · proof: grep
- [ ] handoff.md updated · proof: file

## Blocked on
- Acrylic and Mica cannot be seen on this PC: Windows blur is off system-wide (the Windows Start menu and taskbar do not blur either, 2026-11-19, confirmed by the user). Code is in place and falls back to a flat tint. (blocks: the Acrylic/Mica part of the backdrop bar)

## Changes
- 2026-11-18: raised to include the Start menu, autostart, floating bar and window labels; backdrop is implemented plus an opacity setting (approved by the user)
- 2026-11-27: Start footer, popover style system (Windows 11 base) and Recommended/All sections added at the user's request
- 2026-11-27: popover unit 8 (style picker in tessera-config) moved to the next goal; it only matters once a second style exists.
- 2026-12-03: owner chose the next streams (grid placements, popover unit 8 and custom styles, open-items cleanup, tray research); a new goal will be agreed for them
- 2026-12-10: next streams under way: grid placement units 1–16 and popover styles done; status area units 1–6 merged, units 7–10 next; Later cleanup ongoing. State in handoff.md
