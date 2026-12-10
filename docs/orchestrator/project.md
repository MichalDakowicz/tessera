# Orchestration: project

How agents ship and track this project. Rules and testing live in CLAUDE.md (sections 8
and 9); the goal lives in goal.md; the last session's state lives in handoff.md.

## Project

- Root: `tessera`
- Layout: `crates/core` (config schema), `crates/shell` (tessera.exe, Win32/GDI),
  `crates/config` (tessera-config.exe, egui)
- Design source: none in the repo. The Windows 11 taskbar and Start menu are the visual
  reference for defaults; every option beyond that is listed in goal.md and was approved
  by the user. Feature specs live in `docs/design/` (grid-placement.md, status-area.md).
- Task list: `docs/TASKS.md`
- Brief: project `tessera`, id `7d74148d-3a30-4f3e-bdbb-c0ac2480cde1`, linked to this folder.
- Regression pass at session start: when stale

## Shipping

- Autonomy: merge. Reviewed and on-screen-tested PRs are merged without asking (owner
  approval 2026-12-04). Real product decisions still go to the owner.
- One branch per concern, based on `main`; merge commits; full checks on `main` after each
  merge; conflicts resolved keeping both sides.
- Every change gets a review from a different provider than its builder before merge.
- Visible changes get an on-screen test before merge; config-app-only changes rely on unit
  tests because testers do not click into tessera-config.
- Deploy: none (desktop app, built locally)
- Always ask first: anything that writes the Windows taskbar, Start11 or Explorer settings

## Models

- Builders: Claude (Opus for Win32/COM and status units, Sonnet for merges, splits and
  small fixups). UI work only on Claude models.
- Reviewers: a different provider from the builder (Codex when available, otherwise
  Gemini Hydrogen for review only).
- Testers: Sonnet or better.
- Never used: Astra, Luna. Hydrogen and Codex never do UI work.

## Open questions

<!-- Waiting on the user. Never resolve these yourself. -->
- Closing Windows panels (Notification Center, quick settings) from tessera's bar fails on
  this PC because Windows refuses the bar the foreground. Accept the limit for now, or keep
  investigating? (`fix/status-panel-toggle` is parked until then.)
