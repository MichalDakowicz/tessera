# Orchestration: handoff

_Updated 2026-11-27_

**State.** Stacked branches, base `main` → `chore/shell-split` (PR #9, open) → `feat/visual-settings` (PR #10, open, base `chore/shell-split`):
- `feat/bar-material` (`9a8d5c9`, pushed, no PR yet; base `feat/visual-settings`): Start search box fixes, alpha fringe fix, `start.rs` split, audit round 4 closed; awaiting on-screen test then PR (draft body in session scratchpad).
- `fix/settings-reload` (PR #11, open, base `feat/bar-material`).
- `feat/bar-labels` (`cba6dc1`, pushed): window titles, vertical titles on side bars per user, shrink-then-overflow per user; review approved; awaiting on-screen test.
- `fix/bar-robustness` (`d7f8ba0`, pushed): Explorer restart, DPI, display change, fullscreen below the fullscreen window; review approved with 3 lows held for one final round after the live test (demote only if foreground covers monitor, restore when remembered window minimised/gone on activation, `FALSE` from another display).
- `feat/start-menu` (`d241123`, pushed): Store apps via AppsFolder, anchoring all edges, focus-loss toggle debounce, keyboard, Win11 footer with Settings + power menu with confirm for sign out/restart/shut down, tile scrolling; 3 review rounds, final verify clean; awaiting on-screen test; power actions verified by code review only, never clicked.
- `feat/popover-style` (pushed): spec `docs/design/popover-style.md` + user decisions; unit 1 core schema, unit 2 shell resolver/frame/placement/animation helpers, review fixes in progress; units 3–8 wait for `feat/bar-labels` and `feat/start-menu` to merge.

**Merge order proposal.** `#9` → `#10` → `feat/bar-material` → `fix/settings-reload` (`#11`) → `fix/bar-robustness` → `feat/bar-labels` → `feat/start-menu` → `feat/popover-style`.

**Goal.** Taskbar and Start menu usable daily and restyleable live; tessera can start with Windows: 7/28 bars met, status active. Acrylic/Mica part blocked (blur is off system-wide on this PC). Open bars: see `goal.md`.

**Blocker.** On-screen testing paused since a tester sent stray keys (`"n"`, `"o"`) while the session was locked; waiting for the user to check and say go. Test helper hardened (guarded input, `UNSAFE` stops the run); testers with keyboard input must be Sonnet or better.

**User decisions this session.**
- Overflow: shrink then overflow.
- Side-bar titles: vertical, same font size.
- Start footer: Win11 style; Settings gear next to power; avatar + name shown by default (setting to hide); confirm before sign out/restart/shut down.
- Popover base style: exact Windows 11, custom styles later; Recommended/All sections now; slide animation like Windows (timer only while animating).

**Brief.** Project linked to this folder; 16 open ideas are product backlog for the next goal (weather, music player, calendar, everything-style search, folder pinning, notification styling, grids next to Start/tray), none claimed.

**Next.** User says go → Sonnet tester runs on-screen checks per branch (`feat/bar-material` Start search; `feat/bar-labels` labels/overflow; `fix/bar-robustness` incl. one Explorer restart + fullscreen window, user approved; `feat/start-menu` without power clicks) → final robustness round → PRs in merge order → `feat/popover-style` units 3+.

**Housekeeping.**
- Testers must set `"sync_windows_pins": false`, never click running-window buttons or power actions, delete `config.json*` and stop tessera afterwards.
- Windows App Control blocks build scripts in new target dirs; use the default `target`.
- CLAUDE.md section 1 still describes 0.1.0 before this work (System theme, backdrop listed as not honoured); update it when the PRs land.
