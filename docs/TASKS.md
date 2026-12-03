# tessera tasks

Ticked only after build, checks, test and audit passed. Evidence and commit after the dash.

## 0. Groundwork (`chore/shell-split`)
- [x] format the workspace and clear clippy warnings — fmt clean, clippy 0 (c1dc17b)
- [x] split `shell/src/main.rs` by area with no behaviour change — token diff shows only mod/use lines, bar screenshot unchanged, 7.3 MB / GDI 67 (f3f7946, PR #9)

## 1. Theme and palette (`feat/visual-settings`)
- [x] core: new appearance and taskbar settings with defaults, palette resolver, tests — PR #10 (7fab8b8, fd06b4d)
- [x] shell: one palette for bar, popups and Start; System mode and Windows accent, live — PR #10, PR #12 (1b69df4, ac4991a)
- [x] shell: icon size, corner radius, spacing, show/hide Start and clock, clock format — PR #10 (1b69df4, 136b99f)
- [x] shell: backdrop Acrylic / Mica and opacity on bar, popups and Start — PR #12 (1263ce9, 832f374, 8ff7328, cea8497; blur unverified on this PC with Windows blur off)
- [x] shell: floating bar style — PR #12 (1263ce9)
- [x] shell: window title labels and overflow — tests labels_width_cap, shrink_to_icon_only_before_overflow, overflow_slot_exactly_when_icons_do_not_fit, nothing_intersects_the_clock, vertical_titles_go_below_and_keep_the_bar_thin, centred_anchor_with_overflow; clippy 0, release 469504 B (61689d8, 386531f, 13cc594, ced7a62, PR #13)
- [x] config app: plain labels, sections, reset, every new setting, autostart toggle — PR #10, PR #11, PR #12 (f8592ac, ee6089d, 38ff88b, 33ede53)

## 2. Robustness (`fix/bar-robustness`)
- [ ] Recover Windows pin watches after a wait or re-arm failure; config watch retries on the next successful wake, so changes alone cannot wake it while it is unavailable
- [x] Explorer restart, DPI change, display change, fullscreen apps — PR #14 (4cf1bc3, f7d30d7, d7f8ba0, da6e008; Explorer restart and fullscreen verified live, DPI and display change unverified live)
- [x] tooltips with window titles, hover and pressed states — PR #21 (ec8fead, d31d945, 4908a2a, 4ac0ae0)

## Later (found during the run, outside the goal)
- [ ] settings window uses the default egui "e" icon in its title bar and on the taskbar
- [ ] with "Windows accent" chosen, the accent swatch shows the stored custom colour greyed out instead of the Windows colour
- [ ] clicking a group button again while its popup is open leaves the popup open (Windows toggles it closed)
- [ ] a popup row whose path no longer exists shows no icon and no placeholder
- [ ] if config.json is briefly locked at startup the bar shows defaults until the next config change (needs a one-shot retry)

- [x] settings: selecting an empty grid cell adds Empty slots without marking a change — slots grow only on a real edit, test slots_grow_only_on_real_change (33ede53)
- [x] settings: columns and rows accept up to 255 through the number box — SliderClamping::Edits (33ede53)
- [ ] config writes: compare-then-rename is two steps, a simultaneous shell + settings write can still lose one change; consider a short lock file
- [x] settings: a reload after an outside change clears the conflict / cleaned-file warning — warning_survives_reload_and_clears_on_save_or_dismiss
- [ ] settings merge: a grid renamed differently on both sides becomes two grids with no conflict; a reorder on the other side is dropped; the kept-note is hidden when there is a conflict
- [x] settings: after a reload the selected grid is kept by index, not by name — selection_kept_by_name_across_insert_remove_reorder_and_rename
- [x] popup border trims 2 px bottom padding on opaque path (popup_open.rs) — (f1eb6f6, PR #22)
- [x] stale pin index if config reload pumps during popup open (PR #25)
- [x] Store app icons fetched on UI thread during paint (measure) — deferred result row icon loading, PR #20 (a397b68)
- [x] unsafe blocks across the shell lack stated invariants (chore after merges) — PR #17 (b966f60, 79bd77c, e0a7878, 473250e, e487701)
- [ ] main.rs 350 lines and start_window/start/start_layout/start_search slightly over 200
- [x] Start open costs ~0.4 s CPU (app index rebuilt per open) — PR #19 (2fba871)
- [x] search rows allocate per paint — PR #20 (a397b68)
- [ ] heap not returned after heavy configs
- [x] Start search caret overlaps the hint's first letter (fix/start-caret) — PR #23 (2aa9f60)
- [ ] Start footer account setting not in tessera-config yet (popover units)
- [ ] bar groups/layout rebuilt on every paint and hover (perf)
- [ ] files over 200 lines (material 377, main 330, logo 294, config/main 279, start_window 276, core/lib 269, winpins 254)
- [ ] memory stays ~18 MB after heavy config + Start use (fix/heap-retention investigating)
- [ ] Start Recent: AppData redirected to a network share is not handled
- [ ] Start Recent: paths with trailing spaces are not normalised
- [ ] Start Recent: OneDrive folder listing may trigger a cloud fetch
- [ ] Start Recent: selection does not retarget when the list is truncated
- [ ] Start Recent: an extra entry can appear after a cancelled scan
- [ ] Win32 context menus stay light in dark mode
- [ ] Start open CPU: Recent loads up to 32 shortcuts per open (about 94-125 ms first open, 16-47 ms warm); no cheap cut keeps results identical
- [x] Start sometimes fails to take foreground on open — PR #33 (6f54ebc, df01ef2, 6dbee1e)
- [ ] start_window.rs and start_recent_path.rs are over the 200-line soft cap
- [ ] Shell working set grows to about 12-18 MB after heavy config/Start use (fresh 5.5 MB); Windows heap retention
- [ ] Pin icons still use SHGetFileInfoW on the UI thread (pins.rs, cfg.rs); a pin on an offline UNC share or a bare exe name probing an offline PATH entry can stall startup, reload or Start open
- [ ] GetDriveTypeW can still open the drive for letters missing from the device map; DRIVE_UNKNOWN/NO_ROOT_DIR results still go to shell icon extraction
- [ ] A pinned .lnk tile whose shell image fails falls back to the pin's SHGetFileInfoW icon and can show the shortcut arrow
- [x] Start keyboard: End, Home, PageUp and PageDown do nothing — PR #35 (60800d2, f468c04)
- [ ] Memory notes: fresh shell is about 27 MB working set / 5.8 MB private; about 40-42 MB WS / 11-14 MB private after opening Start (same on main)
- [ ] Start: Enter during the 167 ms open slide does nothing until results load
- [ ] Start: pinned tile icons visibly switch from the pin icon to the shell image right after the slide
- [ ] Start: clicking Start within about 250 ms of a click-close does nothing (press-close debounce)
- [ ] Popups: closing a popup by clicking blank bar space leaves focus on the bar, not the previous app
- [ ] Config app: default window position at 125 % overlaps the tessera bar by about 21 px
- [ ] Acrylic and Mica blur still unverified on a PC with Windows blur off

## 3. Start menu (`feat/start-menu`)
- [x] anchoring on all edges, focus loss, keyboard — PR #15 (45fdaf6, 1bac394, 77fc43c, 75436b0)
- [x] power row and tessera settings entry — footer_sits_at_the_bottom_and_shrinks_the_rows, footer_rects_scale_with_dpi, settings_never_overlaps_power_on_a_narrow_menu, footer_hit_matches_button_rects, menu_commands_round_trip_and_zero_is_cancel, confirms_sign_out_restart_and_shut_down_only, dispatches_each_action_to_its_call, tab_cycles_content_settings_power, down_past_last_row_enters_footer_and_up_leaves, last_row_of_grid_and_list (de4cd67 + keyboard follow-up, PR #15)
- [x] search finds Store apps without a Start Menu shortcut (typing "cal" does not find Calculator) — PR #15 (523731d, 682fcbc, 154bc92)
