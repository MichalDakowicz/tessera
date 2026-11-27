# Goal

_Set 2026-11-18 · status: active_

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
- [ ] Theme mode System follows the Windows light/dark setting, and switches live when Windows switches · proof: unit test of the palette, tester run toggling the registry value
- [x] Accent is a custom colour or the Windows accent, and colours the active indicator, Start selection and focus marks · proof: tester run 1 (#FF00AA pill; Windows accent pixel = RGB 0,120,212 = AccentColor), run 2 Start override
- [ ] Bar background colour override, opacity (transparency) and backdrop Solid / Acrylic / Mica all work on the bar, group popups and Start menu · proof: tester screenshots of each backdrop at 100 % and 60 % opacity
- [x] Icon size scales icons, buttons and bar thickness (16 to 64); corner radius 0 to 24 is applied; button spacing is adjustable · proof: layout unit tests; tester run 1 bar 50/80/110 px at icon 16/40/64, radius 0/24, spacing 0/16
- [ ] Floating bar style: margin from the screen edge and rounded bar corners, reserved space matches · proof: screenshot, work-area check
- [ ] Window labels: icons only, or icon plus title with a width cap and ellipsis · proof: screenshots
- [x] Show or hide the Start button and the clock; clock 24 h / 12 h and date on or off · proof: tester run 1 and 2 (locale pl-PL date, 12 h PM), clock fit unit tests
- [ ] All four edges dock and release their space, in both anchors · proof: screenshots and `SystemParametersInfo(SPI_GETWORKAREA)` before/after
- [ ] More buttons than fit: overflow is handled, no button is drawn under the clock or off the bar · proof: layout unit test, screenshot with many windows
- [ ] The bar recovers from an Explorer restart, a DPI change and a display change, and steps aside for fullscreen apps · proof: tester run per event
- [ ] Start menu: opens anchored to the Start button on all four edges and both anchors, closes on focus loss and Esc, search with sort, keyboard (type, arrows, Enter), pinned tiles, a power row (lock, sign out, sleep, restart, shut down) and a tessera settings entry · proof: tester walk-through (power actions checked by code review, never clicked)
- [ ] "Start tessera with Windows" toggle in tessera-config writes and removes the HKCU Run value · proof: registry check on and off
- [x] An existing 0.1.0 `config.json` and a missing or broken one all load · proof: core tests (0.1.0 fixture, partial, bad values, UTF-16, garbage); tester runs 2 and 3 broken-file flows, no data lost
- [ ] All checks green: fmt, clippy (no warnings), tests, release build · proof: output

### Looks
- [x] No raw colour literals in paint code; bar, popups and Start take colours from one palette resolved from the theme · proof: grep of crates/shell/src finds none outside tests; audit 1
- [ ] Light and dark both look right on the bar, popups and Start menu; no clipped or overlapping text, icons centred · proof: tester screenshots per theme
- [ ] tessera-config shows plain labels (not enum names), settings grouped in sections, a reset-to-defaults action, and every new setting · proof: screenshots of each page

### Feels
- [ ] Hover and pressed states on every bar button; tooltips with the window title on running buttons · proof: tester run
- [x] A settings change shows on the bar in under a second · proof: tester run 1 (within the 0.8 s wait; app click to bar about 1.1-1.6 s including click delay), run 2 slider drag
- [ ] Idle CPU 0 %, private working set under 10 MB with the menu hidden and under 40 MB open, tessera.exe under 2 MB · proof: `Get-Process` numbers in the PR

### Holds up
- [ ] No GDI or USER handle growth across 50 config reloads and 20 Start menu open/close cycles · proof: handle counts before/after
- [ ] No `STATE` borrow held across a message-pumping call; unsafe calls carry their invariant · proof: audit
- [ ] Gap auditor's final pass has no blocker or major findings · proof: audit report

### Shipped
- [ ] Every unit committed in small conventional commits, branches pushed, PRs open · proof: PR links
- [ ] UPDATE.md has a bullet per user-visible change; docs/TASKS.md ticked with evidence · proof: files
- [ ] No TODO, FIXME, stub or dead setting in scope; CLAUDE.md section 1 says what now works · proof: grep
- [ ] handoff.md updated · proof: file

## Blocked on
- Acrylic and Mica cannot be seen on this PC: Windows blur is off system-wide (the Windows Start menu and taskbar do not blur either, 2026-11-19, confirmed by the user). Code is in place and falls back to a flat tint. (blocks: the Acrylic/Mica part of the backdrop bar)

## Changes
- 2026-11-18: raised to include the Start menu, autostart, floating bar and window labels; backdrop is implemented plus an opacity setting (approved by the user)
- 2026-11-27: Start footer, popover style system (Windows 11 base) and Recommended/All sections added at the user's request
