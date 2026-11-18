# tessera tasks

Ticked only after build, checks, test and audit passed. Evidence and commit after the dash.

## 0. Groundwork (`chore/shell-split`)
- [x] format the workspace and clear clippy warnings — fmt clean, clippy 0 (c1dc17b)
- [x] split `shell/src/main.rs` by area with no behaviour change — token diff shows only mod/use lines, bar screenshot unchanged, 7.3 MB / GDI 67 (f3f7946, PR #9)

## 1. Theme and palette (`feat/visual-settings`)
- [ ] core: new appearance and taskbar settings with defaults, palette resolver, tests
- [ ] shell: one palette for bar, popups and Start; System mode and Windows accent, live
- [ ] shell: icon size, corner radius, spacing, show/hide Start and clock, clock format
- [ ] shell: backdrop Acrylic / Mica and opacity on bar, popups and Start
- [ ] shell: floating bar style
- [ ] shell: window title labels and overflow
- [ ] config app: plain labels, sections, reset, every new setting, autostart toggle

## 2. Robustness (`fix/bar-robustness`)
- [ ] Explorer restart, DPI change, display change, fullscreen apps
- [ ] tooltips with window titles, hover and pressed states

## Later (found during the run, outside the goal)
- [ ] settings window uses the default egui "e" icon in its title bar and on the taskbar
- [ ] with "Windows accent" chosen, the accent swatch shows the stored custom colour greyed out instead of the Windows colour
- [ ] clicking a group button again while its popup is open leaves the popup open (Windows toggles it closed)
- [ ] a popup row whose path no longer exists shows no icon and no placeholder
- [ ] if config.json is briefly locked at startup the bar shows defaults until the next config change (needs a one-shot retry)

## 3. Start menu (`feat/start-menu`)
- [ ] anchoring on all edges, focus loss, keyboard
- [ ] power row and tessera settings entry
