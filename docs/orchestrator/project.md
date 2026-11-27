# Orchestration: project

How agents ship and track this project. Rules and testing live in CLAUDE.md (sections 8
and 9); the goal lives in goal.md; the last session's state lives in handoff.md.

## Project

- Root: `tessera`
- Layout: `crates/core` (config schema), `crates/shell` (tessera.exe, Win32/GDI),
  `crates/config` (tessera-config.exe, egui)
- Design source: none in the repo. The Windows 11 taskbar and Start menu are the visual
  reference for defaults; every option beyond that is listed in goal.md and was approved
  by the user.
- Task list: `docs/TASKS.md`
- Brief: project `tessera`, id `7d74148d-3a30-4f3e-bdbb-c0ac2480cde1`. The Brief tools
  were not available in the 2026-11-18 session; the markdown list is the source of truth.
- Regression pass at session start: when stale

## Shipping

- Autonomy: push (commit + push the feature branch, open a PR, merge only on the user's yes)
- Branches are stacked, one concern each; each PR's base is the branch before it
- Deploy: none (desktop app, built locally)
- Always ask first: anything that writes the Windows taskbar, Start11 or Explorer settings

## Models

builder `sonnet` · tester `haiku` · gap auditor `opus`

## Open questions

<!-- Waiting on the user. Never resolve these yourself. -->
- none
