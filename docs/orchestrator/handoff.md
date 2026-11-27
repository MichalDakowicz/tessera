# Orchestration: handoff

_Updated 2026-11-27_

**State.**
- `main` is at `1cbbf58` with PRs `#9`–`#23` merged (including `#17` unsafe invariants, `#18` goal evidence, `#19` Start open cost, `#20` Start row paint/deferred icons, `#21` bar tooltips and hover/pressed states, `#22` Windows 11 popover style base and group/overflow popups, `#23` Start search caret fix).
- Open branches / PRs:
  - `fix/popup-stale-pin` — PR `#25` open (pins generation counter and reentrancy guard for popup open).
  - `fix/audit-minors` — in progress.
  - `fix/heap-retention` — PR `#24` open, investigating memory retention (~18 MB after heavy config + Start use).
  - `feat/popover-start` — popover unit 4 in progress.

**Goal.** Taskbar and Start menu usable daily and restyleable live; tessera can start with Windows: 21/28 bars met, status active. Acrylic/Mica blur is blocked on this PC (Windows blur is off system-wide). Remaining for the goal:
- Popover units 4–7: Start menu restyle, account footer + `show_account` toggle in `tessera-config`, Recommended/All sections, and slide animation.
- Solid 100 % and 60 % opacity screenshots for the backdrop/opacity bar.
- Memory retention fix (`fix/heap-retention`).
- A second final audit (`Hold up` + `Shipped` bars).

**Approvals & environment.**
- The user pre-approved testing actions (running the shell, live theme/DPI/config tests, screenshots).
- Acrylic/Mica blur cannot be verified on this PC (Windows blur off system-wide; falls back to flat tint).
- Testers must set `"sync_windows_pins": false`, never click running-window buttons or power actions, delete `config.json*` and stop `tessera.exe` afterwards.
- Windows App Control blocks build scripts in new target dirs; use the default `target`.

**Brief.** Project linked to this folder; Brief backlog items belong to the next goal (none claimed for this goal).
