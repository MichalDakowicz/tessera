# Orchestration: handoff

_Updated 2026-12-10_

**State.**
- `main` is at `15d0f36` (PR `#82` merged). PRs `#9`–`#82` are merged.
- Last full checks on main: `e2ac96e` (#81) passed fmt, clippy 0, tests 580 + 67 + 86,
  release build; `tessera.exe` 762,880 B, `tessera-config.exe` 3,545,600 B. The check run
  after #82 was cut off by a rate limit: re-run it first. #82 itself passed all checks on
  its branch (596 + 67 + 86, `tessera.exe` 770,560 B at `0617a5f`).
- Idle cost on the #82 branch: 0 % CPU over 60 s, 5.52 MB private, 27.44 MB working set,
  5 threads, 402 handles (main before it: 5.46 MB, 26.29 MB, 7 threads, 376 handles).
- Open branches:
  - `fix/status-panel-toggle` @ `e3ace5c`: **parked, do not merge.** Tries to close a
    Windows panel (Notification Center, quick settings) when the bar is clicked. Failed on
    screen: Windows refuses `SetForegroundWindow` for the bar while the panel is in front
    (this PC has `ForegroundLockTimeout` at its maximum; not ours, never change it). Review
    findings on it are unaddressed. Waiting on the owner: accept the limit or investigate.
- No status unit 7 branch exists yet (the builder hit a rate limit before pushing).

**Streams.**
1. Grid placement (`docs/design/grid-placement.md`): **done**, units 1–16 merged.
2. Popover styles: **done**.
3. `docs/TASKS.md` Later cleanup: in progress (over-cap file splits merged as #81).
4. Status area (`docs/design/status-area.md`): units 1–6 merged (Notification Center button,
   Volume cell with live level, mute and wheel). **Next: unit 7**, then 8, 9, 10 in order.

**Later list (not yet done).**
- `popup_grid_layout` scroll thumb uses `size.0` instead of the fitted width.
- `Outline::System` `WS_BORDER` toggle during the open slide shifts the client 1 px (Win10).
- Unfocused multi-window group shows no second plate; hover top outline is dim.
- Battery glyph faint in the light theme; Windows 11 groups volume, network and battery
  into one hover pill (check when units 7 and 9 land).
- A clock-only config reload does not close open popups.
- Grid editor pairing heuristic: spurious conflict in rare renames (P3).
- Still over the ~200-line cap: `pointer.rs` 245, `status_tests.rs` 241.
- tessera's group popup does not take the foreground after a bar click on this PC, so
  Escape cannot reach it (may share the cause of the panel problem).
- Leftover worktrees to remove: `%TEMP%\verify-main-68`,
  `%USERPROFILE%\.t3\worktrees\tessera\tt-unit13-18b3c61`.

**Testing.**
- Testers use only the guarded input helpers in the session scratchpad `tt.ps1` (read
  `tt.md`). `Invoke-SafeBarWheel` (one detent, `TesseraBar` only) was added on 2026-12-08;
  `Invoke-SafeHover` takes client coordinates. No helper for right-click, press-hold,
  modifiers, or keys into system panels.
- Testers never click Volume, Network or Notification Center cells (they open Windows panels
  a tester cannot close), never click or type in tessera-config (screenshots only), never
  launch notepad or click `.txt` files, and read system volume only read-only. The owner's
  system volume was 0 %, muted, and must be left as found.
- The config app cannot be driven on screen; its interaction logic relies on unit tests.

**Approvals & environment.**
- Owner approved auto-merge of reviewed and tested PRs without asking (since 2026-12-04).
- Owner pre-approved on-screen test actions, including theme, DPI, animation and
  transparency toggles and Explorer restarts, as long as everything is restored.
- Acrylic/Mica blur cannot be verified on this PC (Windows blur off system-wide).
- Display is 125 %; work area without tessera is 1920x1020.

**Brief.** Grid placement brief `37033029` finished as done. Status brief `2d094e43` is
still claimed and in progress.
