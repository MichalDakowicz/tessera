# Orchestration: handoff

_Updated 2026-12-03_

**State.**
- `main` is at `31ebf15` with PRs `#9`–`#37` merged.
- Open branches / PRs:
  - `docs/round-items` — PR `#38` open (`docs/TASKS.md` open items), needs owner OK.
- Memory on `main`: fresh ~25–27 MB WS / ~5.5 MB private / ~342 handles; after Start use ~40 MB / ~10–12 MB private / ~437–495 handles, plateaus over 20 cycles; idle CPU 0 %; `tessera.exe` 643,584 B, `tessera-config.exe` 3,507,200 B. (local measurements by the orchestrator, 2026-12-03; PR #37 recorded ~36.4 MB / 9.0 MB private / 430 handles after 10 cycles)
- Last smoke test of `31ebf15` is incomplete: Start vanished ~1.2 s after opening (cause unknown, re-run in progress).

**Goal.** Taskbar and Start menu usable daily and restyleable live; tessera can start with Windows: 21/28 bars met, status active (wrapping up). Next work streams chosen by the owner (a new goal will be agreed for them):
1. Grid placements `next_to_start` / `next_to_tray` (spec first).
2. Popover unit 8 config dropdown + first custom styles (spec with owner).
3. Open-items cleanup from `docs/TASKS.md` Later list.
4. Tray / notification area research, then design, then owner decision.

**Approvals & environment.**
- The user pre-approved testing actions (running the shell, live theme/DPI/config tests, screenshots).
- Acrylic/Mica blur cannot be verified on this PC (Windows blur off system-wide; falls back to flat tint).
- Testers must set `"sync_windows_pins": false`, never click running-window buttons or power actions, delete `config.json*` and stop `tessera.exe` afterwards.
- Windows App Control blocks build scripts in new target dirs; use the default `target`.
- Provider note: Antigravity Claude quota exhausted until ~2026-12-08.

**Brief.** Project linked to this folder; Brief backlog items belong to the next goal (none claimed for this goal).
