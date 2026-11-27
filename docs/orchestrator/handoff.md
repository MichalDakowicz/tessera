# Orchestration: handoff

_Updated 2026-11-27_

**State.** Three stacked branches, base `main`:
`chore/shell-split` (PR #9, open) → `feat/visual-settings` (PR #10, open, base chore/shell-split)
→ `feat/bar-material` (pushed, no PR yet, base feat/visual-settings, tip after aa40a84).
Checks on `feat/bar-material`: fmt clean, clippy 0 warnings, 114 unit tests pass
(`cargo test --workspace --lib --bins`; doc-test step was blocked by Smart App Control, now off).
tessera.exe 462,848 B. Idle CPU 0, private 7–9 MB, Start open 12–13 MB.

**Goal.** Taskbar and Start menu usable daily and restyleable live; tessera can start with
Windows: 7/28 bars met, status active. Acrylic/Mica part blocked (blur is off system-wide on
this PC). Open bars: see goal.md.

**Done this session.**
- Unit 0: fmt, clippy, main.rs split (PR #9).
- Visual settings (PR #10): palette, System theme + Windows accent, colour overrides, icon
  size/radius/spacing, show/hide Start and clock, locale clock, active-button look approved by
  the user, settings app rewrite with General page (autostart, reset), shared config read/write
  rule with backups and three-way merge. 6 audit rounds; last had only minors.
- Bar material (feat/bar-material): opacity, floating bar, Acrylic (accent policy) and Mica
  (DWM), two-pass per-pixel alpha with natural ClearType folding, contrast-picked text on custom
  bar colours, outlined and centred Start search field with tessera-drawn hint, settings app
  refreshes from disk while idle, wide grids scroll. 3 audit rounds; user approved 3 more.

**Not verified.** Acrylic/Mica blur (Windows blur off on this PC). Windows' own light/dark switch
watched live. Start menu below opacity 100 over real windows (privacy rule: PrintWindow only).

**In flight.** feat/bar-material, audit round 4 (user said continue). Findings to fix:
1. major: on the default (opaque) Start the search hint does not come back after deleting text
   back to empty (start.rs ~361 recompute gating; invalidate the EDIT when length crosses zero).
2. minor: faint ClearType edge of saturated custom text colours recovers whitish (alpha.rs ~50
   grey fallback); add a test with one channel < 32 for #22D3EE / #FF8800.
3. minor: hint drawn during IME composition (track WM_IME_START/ENDCOMPOSITION).
4. minor: hint drawn twice on partial repaints on the default path (clip GetDC to update rgn).
5. minor: clicking the field padding does not focus the EDIT.
6. minor: stale module doc in start_edit.rs. 7. minor: start.rs 517 lines, split further.
Tester (low, not reproduced): closing Start by clicking empty bar space once needed two clicks;
each Start open/close costs ~0.3 s CPU (index rebuild).
After fixing: re-test the Start field, re-audit, then open the PR for feat/bar-material with
base feat/visual-settings and measured numbers.

**Parked.** none.

**Claimed but unfinished.** Brief tools were not available in this session; no Brief entries
touched. Sync docs/TASKS.md with Brief next time Brief is available.

**Next.** Finish bar-material (above). Then: title labels + overflow (goal bars), robustness
(Explorer restart / TaskbarCreated, WM_DPICHANGED, display change, fullscreen apps, tooltips),
Start menu unit (anchoring all edges, focus loss, keyboard, power row, settings entry, Store app
search), goal review, ask the user about merging #9 → #10 → material PR in order.

**Housekeeping.**
- Test helper used by testers lives only in the session scratchpad (tt.ps1); recreate it:
  FindWindow on classes TesseraBar/TesseraPopup/TesseraStart, crop captures to those windows,
  PrintWindow for popup/Start, focus-checked clicks, config.json written without BOM.
- Testers must set `"sync_windows_pins": false`, never click running-window buttons, delete
  config.json* and stop tessera afterwards.
- Windows App Control blocks build scripts in new target dirs; use the default `target`.
- An empty `C:\stuff` folder and a leftover `.claude/worktrees/agent-a8890c2cffb05def6` folder
  (gitignored) can be deleted by hand.
- CLAUDE.md section 1 still describes 0.1.0 before this work (System theme, backdrop listed as
  not honoured); update it when the PRs land.
