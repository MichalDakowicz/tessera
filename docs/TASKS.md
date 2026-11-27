# tessera tasks

Ticked only after build, checks, test and audit passed. Evidence and commit after the dash.

## 0. Groundwork (`chore/shell-split`)
- [ ] format the workspace and clear clippy warnings
- [ ] split `shell/src/main.rs` by area with no behaviour change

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

## 3. Start menu (`feat/start-menu`)
- [ ] anchoring on all edges, focus loss, keyboard
- [ ] power row and tessera settings entry
