# Orchestration: handoff

_Updated 2026-11-27_

**State.**
- PRs `#9`–`#15` are all merged into `main` (merge commits):
  - `#9` `chore/shell-split` (`d5fb71c`)
  - `#10` `feat/visual-settings` (`0e20b1b`)
  - `#12` `feat/bar-material` (`7792213`)
  - `#11` `fix/settings-reload` (`b29d666`)
  - `#14` `fix/bar-robustness` (`b48fa20`)
  - `#13` `feat/bar-labels` (`adc6b14`)
  - `#15` `feat/start-menu` (`f644131`)
- `feat/popover-style` is rebased onto `main` (spec `docs/design/popover-style.md` + user decisions; unit 1 core schema and unit 2 shell resolver/frame/placement/animation helpers done; units 3–8 wait on the remaining goal work).

**Goal.** Taskbar and Start menu usable daily and restyleable live; tessera can start with Windows: 13/28 bars met, status active. Acrylic/Mica blur part blocked (blur is off system-wide on this PC). Open bars: see `goal.md`.

**User decisions this session.**
- Overflow: shrink then overflow.
- Side-bar titles: vertical, same font size.
- Start footer: Win11 style; Settings gear next to power; avatar + name shown by default (setting to hide); confirm before sign out/restart/shut down.
- Popover base style: exact Windows 11, custom styles later; Recommended/All sections now; slide animation like Windows (timer only while animating).

**Brief.** Project linked to this folder; 16 open ideas are product backlog for the next goal (weather, music player, calendar, everything-style search, folder pinning, notification styling, grids next to Start/tray), none claimed.

**Next.**
1. Finish open goal bars:
   - Tooltips + hover/pressed states on bar buttons (not built yet).
   - System theme live test (needs user OK to toggle Windows light/dark).
   - Autostart registry check (`HKCU\...\Run` on and off).
   - Floating bar screenshot + work-area check.
   - Light/dark screenshots (bar, popups, Start menu).
   - Config app page screenshots.
   - DPI/display live test (needs user OK).
   - Final checks (`fmt`, `clippy`, `test`, `build --release`), final Opus audit + goal review, and remaining `Shipped` bars.
2. `feat/popover-style` units 3–8.
3. Leftovers from `docs/TASKS.md`.

**Housekeeping.**
- Testers must set `"sync_windows_pins": false`, never click running-window buttons or power actions, delete `config.json*` and stop tessera afterwards.
- Windows App Control blocks build scripts in new target dirs; use the default `target`.
