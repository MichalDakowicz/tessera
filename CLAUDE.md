# tessera — working agreement

A lightweight Windows taskbar and Start menu replacement, written in Rust on raw Win32.
The point is to be fast and cheap: low CPU and low RAM matter more than visual effects.
Read [PERF.md](PERF.md) before adding anything that allocates, polls or draws.

Part of the workspace in `C:\stuff`. The sibling `../movie/CLAUDE.md` is the model for how
this repo is run; the rules below are adapted from it.

## 0. Layout

```
crates/core    shared config schema (serde). The contract between the two apps.
crates/shell   tessera.exe, the resident process.
  main.rs        module list, shared constants and the entry point
  lifecycle.rs   startup, the main loop on messages and watches, teardown
  state.rs       State, Win, Pin, Kind, Btn and the STATE thread_local
  bar.rs         bar window: wndproc and input
  appbar.rs      Explorer app-bar registration and position negotiation
  events.rs      Explorer restart, display, DPI, and app-bar callbacks
  dark_menu.rs   dark mode for Win32 context menus
  dpi.rs         bar fonts rebuilt for the current DPI
  fullscreen.rs  demote the bar below fullscreen apps on its display, restore after
  cfg.rs         config loading and small helpers (paths, strings, colours, icons)
  watch.rs       config folder and optional Windows pin watches on the main loop
  watch/folder.rs  directory notifications and replacement detection
  watch_retry.rs  watch backoff and one-shot retries for locked startup settings
  reload.rs      partial config reload (pins, palette, material, fonts)
  reload_diff.rs  config diff and cached Start logo decisions
  reload_tests.rs  config reload diff unit tests
  reload_memory.rs  headless measurement of resources used by a bar reload and repaint
  theme.rs       Windows theme and accent registry reads, theme change messages, palette
                 recompute, colour helpers
  material.rs    opacity, Acrylic/Mica backdrops, and floating window shape
  surface.rs     opaque double buffer and dual-pass DIB pair for translucent drawing
  alpha.rs       per-pixel alpha recovery from black/white GDI passes
  path_probe.rs  local fixed-drive path checks for shell probes
  path_probe/classify.rs  classifies paths using a DOS drive lookup
  path_probe_tests.rs  path probe unit tests
  pins.rs        Pin building and freeing, pin editing in the local Pinned grid
  grid_projection.rs  adjacent grid identities and shared stock icon lifetime
  grid_projection_tests.rs  adjacent grid projection, reload and icon lifetime tests
  grid_icon_tests.rs  shared grid icon size and unscaled fallback paint tests
  grid_cells_tests.rs  offscreen paint, tooltip and mouse-button tests for adjacent grid cells
  wins.rs        open-window tracking, rescans, redraws
  groups.rs      grouping windows under pins and by app
  layout.rs      bar metrics and button layout
  layout/input.rs  button layout inputs and how they are read from the shell state
  layout_tests.rs  bar geometry unit tests for `layout::compute`
  layout_zones.rs  adjacent grid zone geometry and placement
  status_layout.rs  status cluster reservation before the clock: items, mask, cell packing
  status_layout_tests.rs  status cluster geometry unit tests, alone and in the bar layout
  status_glyph.rs  status snapshots and the pure snapshot to icon-font code point map
  status_glyph_tests.rs  status glyph level, mute, Wi-Fi bar, battery and charger tests
  status_cover.rs  status glyphs the icon font covers, VolumeDisabled to Mute, text labels
  status_tip.rs  status cell tooltip text from the cached snapshots
  status_tip_tests.rs  status tooltip text unit tests
  status_font.rs  shared status glyph font (Fluent or MDL2 by coverage) and cell glyph paint
  status_actions.rs  status cell clicks: Quick Settings or Notification Center, right-click entries
  status.rs      status source lifecycle: register per config, reconcile on reload, shutdown
  status/read.rs  WM_STATUS reads and wheel nudges: one claim per source, wakes queued meanwhile
  status/read/tests.rs  wake during a wheel and wheel during a read unit tests
  status_tests.rs  status lifecycle, effective mask and snapshot store unit tests
  status_signal.rs  cross-thread status wake: generations, dirty bits, pending gate, WM_STATUS post
  status_signal_tests.rs  status wake coalescing, stale generation, failed post and COM sink tests
  status_watch.rs  status source registrations: slots, generation order on add, remove and shutdown
  status_publish.rs  status reads onto the bar: snapshot compare, cell repaint, mask, glyph font; wanted and effective rules
  status_audio.rs  volume source: default endpoint binding, rebind on failure, wheel nudge
  status_audio_com.rs  Core Audio enumerator, endpoint volume and their signal-only callbacks
  status_audio_tests.rs  volume binding, endpoint switch, invalidation and wheel unit tests
  status_wheel.rs  mouse wheel over the Volume cell: detent accumulation, 2-point steps
  bar_layout.rs  cached window groups and client-space geometry for bar paint and input
  bar_paint_bench.rs  offscreen release benchmark for repeated bar paints
  overflow.rs    fitting buttons into the bar: shrink titles, then an overflow slot
  overflow_tests.rs  whole-bar layout tests for titles, shrinking and overflow
  overflow_adjacent_tests.rs  tests for overflow with adjacent grids
  labels.rs      window titles on bar buttons (rotated on side bars), the overflow glyph
  title_px.rs    window title lengths for layout, measured in the rotated fonts paint uses
  clock.rs       minute timer, locale clock/date formatting and line fitting for the bar width
  paint.rs       bar painting, double buffered
  paint_button.rs  GDI content of one bar button (icon, logo, glyph, clock, title), lent the look's DC
  face_windows.rs  Windows 11 button look (default): outlined plate, group stack, pill
  face_geom.rs   pure plate, stack and pill geometry and state rules of the Windows look
  face_geom_tests.rs  Windows look geometry unit tests (125 % reference metrics)
  face_render_fixture.rs  offscreen bar fixture for the look tests: test STATE, 32-bit DIB paint
  face_render_tests.rs  offscreen paint of the Windows and classic looks against a capture
  face_render_mode_tests.rs  offscreen paint on the alpha path, light and white bars, and titles
  face_classic.rs  classic button look (`button_style: classic`), kept as an option, needs work
  input.rs       hit testing and left clicks
  input_tests.rs  popup bar-press routing unit tests
  pointer.rs     hover and pressed state of bar buttons, targeted button repaints
  track.rs       outstanding `TrackMouseEvent` hover and leave request flags
  tip_text.rs    pure bar tooltip text selection, sizing and placement
  tooltip.rs     tessera's own tooltip window (`TesseraTip`) for bar buttons and clock
  focus.rs       restores focus to the previous app when a tessera menu closes
  menu.rs        bar context menu
  popover.rs     shared popover style resolver
  popover_tests.rs  popover style resolver unit tests
  popover/corners.rs  DWM corners, who outlines the window, square ring, pill and thumb radii
  popover/fonts.rs      on-open GDI font handles owned by a popover
  popover/placement.rs  work-area placement for Start and flyout popovers
  popover/animation.rs  open slide/fade and close fade frames: progress, easing, offset per edge, alpha
  popover/motion.rs     runs the animation on a window: layered alpha + move per frame, timer only while running
  popover/motion/runs.rs  the running animations: one per window, two at once, generations against re-entry
  popover/motion/window.rs  window-style steps of a frame: layered style, constant alpha, move, repaint
  popover/motion_profile.rs  ignored release benchmark of one animation frame's Win32 cost
  popup.rs       group and window-list popup window procedure, state and close paths
  popup_tests.rs  popup close claim unit tests
  popup_rows_input.rs  row popup hover, press and wheel handlers
  popup_rows_input/release.rs  released row actions and the replace-or-close decisions
  popup_rows_input/release_tests.rs  row popup release decision unit tests
  popup_open.rs  opening group, window-list and overflow popups: icons, size and placement
  popup_open_tests.rs  popup open mode, swap order, repeat-click and focus unit tests
  popup_prepare.rs  prepares popup style, geometry and row icons before replacing the window
  popup_prepare_tests.rs  list popup row image unit tests
  popup_paint_tests.rs  row popup icon fallback paint test
  popup_swap.rs  shows and paints a popup, destroying the one it replaces only afterwards
  popup_grid_model.rs  pure grid popup navigation, activation and folder page opening
  popup_grid_model/page.rs  grid popup page data: kinds, folder contents, focus and slot actionability
  popup_folder.rs  routes folders set to show contents from bar pins, group rows and More to their page
  popup_folder_page.rs  folder page listing: started on show, result applied to its page only, dropped on leave
  popup_folder_page_tests.rs  folder page result, states, focus and stale result unit tests
  folder_list.rs  one-shot folder preview enumeration and result notices
  folder_list/path.rs  checks folder paths and metadata before enumeration
  folder_list/tests.rs  folder listing and worker delivery tests
  popup_look.rs  open popup style, row metrics, fonts and shadow window class
  popup_more.rs  list popup rows in order: hidden grids beside Start, pins, windows, grids beside the tray
  popup_grid_layout.rs  pure flyout tile geometry, reflow, scrolling and hit testing
  popup_grid_layout/actions.rs  flyout action row and scroll thumb geometry
  popup_window.rs  popup window creation, state publish, material and placement, shared
  popup_grid.rs  open grid popup state: tiles from config slots and wheel scrolling
  popup_grid_items.rs  grid popup tiles from page slots: label, icon source, enabled
  popup_grid_open.rs  opening a grid popup from a bar cell; the same cell again closes it
  popup_grid_input.rs  grid popup mouse, hover and key handlers
  popup_grid_hit.rs  grid popup hit testing and the cells to repaint
  popup_grid_tip.rs  grid tile tooltip for clipped labels
  popup_grid_page.rs  group pages in the grid popup: show a page, Back, refit the window
  popup_grid_page_tests.rs  group page, Back and empty group unit tests
  popup_grid_state.rs  grid popup pointer, focus and activation state, no window needed
  popup_grid_keyboard.rs  grid popup key mapping and keyboard focus movement
  popup_grid_nav.rs  pure keyboard movement over grid tiles
  popup_grid_nav_tests.rs  grid popup keyboard movement unit tests
  popup_grid_nav_foot.rs  pure keyboard movement to and from a folder page's Explorer row
  popup_grid_nav_foot_tests.rs  folder page Explorer row keyboard movement unit tests
  popup_grid_icons.rs  grid tile icons: fallbacks and a two-viewport cache with linear eviction
  popup_grid_load.rs  grid icon lookups, one per wake, queued behind input and paint
  popup_grid_wake.rs  grid popup wakes: icon lookups, folder listing results, end of the open slide
  popup_grid_paint.rs  grid tiles, hover and pressed faces, focus ring and scroll thumb
  popup_grid_footer.rs  folder page status text and the Open in File Explorer row
  popup_grid_footer_tests.rs  offscreen paint test of a folder page's status and Explorer row
  popup_grid_layout_tests.rs  flyout tile geometry unit tests
  popup_grid_model_tests.rs  grid popup page model unit tests
  popup_rows.rs  pure popup row metrics, visible range, scroll offset and hit testing
  popup_rows_tests.rs  popup row metrics, scrolling, hit and thumb unit tests
  popup_paint.rs popup painting: group items, window and overflow rows
  start.rs       Start menu: state, open (show), icon cache, theme hooks
  start_open.rs    Start menu window and edit creation
  start_click.rs   Start button click wiring: what the bar and menu saw, fed to the decision
  start_click_debounce_tests.rs  Start click debounce unit tests
  start_click_state.rs  pure click toggle decision from press-start state, press-close debounce
  start_click_tests.rs  Start button click decision unit tests
  start_layout.rs  Start menu geometry from the popover style: band, pill, tile parts and row rects
  start_layout_tests.rs  Start menu geometry unit tests against the Windows popover style
  start_home.rs    Start home view layout: Pinned, Recommended and All sections, flat slot numbers
  start_home_view.rs  home view visible slots, hit testing and scroll-into-view targets
  start_home_keys.rs  home view keyboard movement across sections and into the footer
  start_home_paint.rs  home view painting: headers, Show all, tiles, recent rows, All list
  start_home_thumb.rs  home view scroll thumb rectangle and fill
  start_home_tests.rs  home view layout, hit and keyboard unit tests
  start_all.rs     All list: installed apps A to Z under letter headers
  start_recent.rs  recent files from the Windows Recent folder, read on the scan thread
  start_recent_link.rs  recent shortcut resolving, kept only for existing files on local fixed drives
  start_recent_path.rs  recent file path checks: fixed drive, no reparse point on any component
  start_recent_icon.rs  recent file icons extracted and scaled on the scan thread
  start_ago.rs     relative time text for recent files ("2h ago", weekday, locale date)
  start_scroll.rs  Start home view pixel scrolling: wheel, follow selection, scroll thumb
  start_look.rs    Start menu resolved popover style, fonts and edit brush; restyle on theme change
  start_window.rs  Start menu wndproc: keys, mouse, scan notices, teardown, hit testing
  start_activate.rs  Start results recompute and item activation (launch, Show all)
  start_paint.rs   Start menu painting: content, then bands, search pill and glyph, footer
  start_tile_face.rs  pinned tile icon or neutral placeholder until its shell image loads
  start_tiles.rs   Start menu rounded item fills and focus ring, search result rows
  start_search.rs  Start menu indexing (apps, folders) and search ranking
  start_edit.rs    search box hint, IME state and painting (opaque and alpha)
  start_keys.rs    Start menu keyboard movement over results, the home view and the footer
  start_keys_tests.rs  Start keyboard movement unit tests
  start_enter.rs   Enter on Start, held until the open slide settles
  start_fg.rs      Start menu foreground: one ask on open, one guarded retry
  start_footer.rs  Start menu footer: hit testing, hover and press state, and the settings and power actions
  start_footer_paint.rs  Start menu footer fills, glyphs and account painting
  start_footer_layout.rs  Start menu footer geometry: strip and button rects
  start_power.rs   power and account menus: lock, sign out, sleep, restart, shut down
  start_user.rs    footer account: display name, initials, picture decoded when the scan reads it
  start_user_pic.rs  account picture file read on the scan thread (local, no reparse points)
  start_tip.rs     footer button tooltips (Settings, Power, account name) in the bar's tip window
  start_privilege.rs  enables the shutdown privilege, aborting the action when it fails
  start_apps.rs    AppsFolder enumeration on the scan thread
  start_shortcut_names.rs  resolves sibling shortcuts' localized names via one Shell folder
  start_scan_profile.rs  ignored release benchmark for profiling Start scan and search
  start_scan_home_profile.rs  offscreen icon work for Start's initial home view and app batches
  start_scan.rs    scan thread batches (recent files, shortcuts, folders, Store apps, account picture) and cancellation
  start_take.rs    applies scan batches to the open menu, keeping the selection per view
  start_icons.rs   Start menu icon cache for tiles, recent files, All apps and result rows
  start_icons_tests.rs  unit tests for Start menu icon cache and path classification
  start_icon_load.rs  posted loader for icons missing on screen, scaled before painting
  winpins.rs     read-only sync of the Windows taskbar pins (shortcut folder + Taskband blob)
  winpins/blob.rs  Taskband Favorites blob parsing
  winpins/watch.rs  Windows Taskband registry change notifications
  shellimg.rs    app icons through IShellItemImageFactory, the way Explorer gets them
  hicon.rs       reads 32-bit and masked HICON pixels with alpha intact
  logo.rs        GDI+ drawing: scaled icons, rounded rects
  logo/start_mark.rs  bundled Start button pictures (Windows logo and tessera designs)
  logo/round.rs  reusable GDI+ graphics, path and brush state for rounded fills
  logo/round/gdi.rs  GDI drawing between GDI+ fills on a DC the graphics lends and takes back
  logo/picture.rs  account picture DIB clipped to an anti-aliased circle for the Start footer
  assets/        tracked images: windows-11.png and start-{hidden-t,cube,split}.png
                 (256 px) for the Start button; hidden-t.ico is the app icon of both
                 exes, embedded through app.rc by each crate's build.rs
crates/config  tessera-config.exe, on-demand settings and grid editor (egui). Exits when closed.
  grids.rs       Grids page: grid picker, name, placement (Pinned locked), order, size
  grid_order.rs  pure grid rules: who moves, same-placement steps, distinct and new names
  grid_rename.rs  rename prompt before moving a grid whose name another grid shares
  grid_slots.rs  slot matrix, slot moves, kept slots past a shrunken matrix
  slots.rs       slot editor: kind, path, label, a folder's Opens choice, group items
  merge_grids.rs  grid part of the outside-edit merge: grids by name, order from the side that moved them
  merge_grids_tests.rs  grid merge, move and atomic save round-trip tests
```

- The shell and the config app only talk through `%APPDATA%\tessera\config.json`. The config
  app writes it atomically (temp file + rename); the shell watches the folder and reloads.
  The shell also writes it itself for pin, unpin and reorder (the `Pinned` grid).
- Schema changes go in `crates/core` first, and stay backwards compatible with existing
  `config.json` files (add fields with `#[serde(default)]`, do not rename or remove).
- The shell has no UI toolkit and no async runtime. Plain Win32, GDI and GDI+, double buffered.
  PERF.md still names Direct2D/DirectComposition; that is the ceiling, not what ships today.
- The config app is allowed to be heavier because it only runs while open. Keep that split.

## 1. Current scope (0.1.0, unreleased)

What works now, per `UPDATE.md` and the merged PRs (#1 to #79):

- App bar on any screen edge (docked or floating with rounded corners and margin) that
  reserves its space; hideable Start button (left or centred) with a selectable picture
  (`taskbar.start_icon`: `windows` | `hidden_t` | `cube` | `split`, default `hidden_t`,
  decoded only when shown); Hidden T app icon on both exes; hideable clock on a 60 s aligned
  timer (12/24 h, optional date, Windows region format). Recovers from Explorer restarts,
  DPI/display changes, and steps aside for fullscreen apps.
- Running windows as icon-only or icon + title buttons (vertical on side bars), grouped
  per app and under pinned apps with an active highlight, hover and pressed states on every
  button, cached bar layout between paints, and tessera's own tooltip window (`TesseraTip`)
  showing the window title, pin name or clock date; overflowing buttons shrink then move into
  an overflow menu. Shell hook events drive all of it. `taskbar.button_style` `windows`
  (default) draws Windows 11 buttons: a 40 x 40 DIP outlined plate (`theme.corner_radius`, 4 DIP by default) on the
  focused app with a 16 x 3 DIP accent pill (Windows' own `AccentPalette` shade with the
  system accent), a stacked plate peeking 5 DIP for a focused group, a 6 DIP grey pill on
  running apps, none on pins with no windows, a lighter plate on hover and darker when held;
  titled buttons get a plate the button's length with the pill centred, and the pill faces
  the screen edge on side bars. `classic` keeps the first look and needs work.
- Pins: `Pinned` grid in config plus read-only Windows taskbar pins (`sync_windows_pins`).
  Context menu: close, pin, unpin, move left/right, settings, exit. Group and overflow slots
  open a popup in the Windows 11 popover style (rounded corners, shadow, larger rows, widened
  for long names, 12 DIP from the visible bar (15 px at 125 %)), with stale-pin/reentrancy
  guards, clean popup swaps (new popup shown before old closes), and open slide/fade + close
  fade animations (`WS_EX_LAYERED` and timer only while animating; instant when Windows
  animations are off).
- Grids `next_to_start` and `next_to_tray`: nonempty grids draw as folder buttons beside Start or
  the tray with tooltips when they fit. Clicking one opens a tile popup (same popover style,
  open slide/fade and close fade) with mouse, hover, keyboard and launch; folder tiles open
  Explorer, or with `open: contents` (bar pins, group rows and More too) a page of the folder's
  subfolders and files (stock icons, listed on a one-shot thread, up to 256 entries) with an Open
  in File Explorer row and loading, empty, unavailable and capped states. Group tiles open their items as a page in the same popup under a Back row
  (arrow + group name) that restores the previous focused tile and scroll; nested groups
  show disabled. The same cell again, Esc or focus loss closes it. Grids that do not fit are
  rows in More (Start-side first, tray-side last); clicking one replaces More with its tile popup.
- Theme & material: Light, Dark, and `ThemeMode::System` (live Windows theme and accent),
  custom accent/bar/text colours, icon size, corner radius, spacing, opacity,
  `theme.popover_style` `windows` | `compact` | `square` | `soft` with a config dropdown, and
  `theme.backdrop` Solid / Acrylic / Mica on bar, popups, and Start (Acrylic/Mica blur
  is unverified on a PC with Windows blur off).
- Start menu: drawn in the Windows 11 popover style, opens anchored to Start on every edge (with about half the scan CPU)
  with one foreground ask + one guarded retry (no `AttachThreadInput`) and an open slide/fade
  + close fade (`WS_EX_LAYERED` and timer only while animating, scan results/uncached icons
  deferred until slide settles), toggles on Start click with press-close debounce, holds Enter
  until the slide settles, and closes on Esc and focus loss
  (handing focus back to the previous app). Keyboard navigation (arrows, Tab, Home, End,
  PageUp, PageDown, Enter; focus ring shown after key moves). Scrolling home view with
  Pinned (`StartMenu` grids, Show all/Show less), Recommended (up to 6 local recent files
  honouring `Start_TrackDocs`, keeping OneDrive placeholders without downloading, rejecting
  reparse points) and All apps A to Z; search over installed apps, Store apps, and
  `search.index_paths`, sorted by relevance, name, date or size (caret kept clear of hint,
  ellipsis on long paths). Built on open, dropped on close. Shift+click sends Win key.
  Windows 11-style footer with account picture/name (`start.show_account`, local picture or
  initials, Lock/Sign out menu), settings gear, and power menu (Sleep, Restart, Shut down,
  or all five when account is hidden, with confirmation for sign out, restart and shut down;
  power actions close Start immediately and are verified by code review).
- Config app (`tessera-config`): General (Start with Windows), Appearance, Taskbar (with
  button style dropdown and Start icon picker), Start (`show_account` toggle), Grids (all four
  placements, Move earlier/later for grids beside Start or the tray after a rename prompt when
  the name is shared, `Pinned` placement locked, folder slots' Opens choice In File Explorer or
  Show contents on taskbar placements, kept but hidden in Start menu grids), Search;
  live reload, external-edit merge, and `config.json.bad` backup on parse error. Config and pin watches
  recover after failures; the config watch recovers when the tessera folder is removed or renamed.

Not honoured by the shell yet. Do not claim these work:

- Keyboard movement in More (rows take the mouse and Escape only).
- Status area: Volume (live level, mute, wheel) and Notification Center show. Network and
  battery have cells, glyphs and clicks but no Windows sources yet, so they stay hidden.

Not built at all: notification area / tray icons, window thumbnails on hover, multi-monitor
bars, virtual desktop filtering, a Win key that opens tessera's Start, on-disk search index.

## 2. Efficiency rules

- Event driven. The main loop blocks in `MsgWaitForMultipleObjectsEx` on window messages,
  the config folder watch and the enabled Windows pin watches. No polling or sleep loops.
  The clock ticks every 60 s. The animation timer runs only while a popover animates.
  The one-shot watch retry timer is armed only while a watch is down or the startup config
  is locked.
- The Start menu scan and the folder listing use two short-lived threads that post their
  results and exit. There are no extra resident threads.
- Allocate UI resources when something opens and free them when it closes (Start menu,
  popups, search index, icon caches).
- Measure before and after anything that touches the resident shell: working set, CPU idle,
  exe size. Report the numbers in the PR. Targets are in PERF.md.
- Release profile stays size optimised, fat LTO, `panic = "abort"`, stripped.

## 3. Start of every chat: branch triage

Do this before touching code.

```sh
git branch --show-current
gh pr list --head <branch> --state all --limit 5
```

- On `main`: `git pull --ff-only`, then create a branch for the work.
- On a branch whose PR is still `OPEN`, or has no PR yet: it is live, continue on it.
- On a branch whose PR is `MERGED` or `CLOSED`: `git checkout main && git pull --ff-only`,
  branch fresh, delete the stale local branch.

## 4. Branches and PRs

- One branch per piece of work: `feat/<slug>`, `fix/<slug>`, `chore/<slug>`, `docs/<slug>`.
  Plain slugs only. No tool or agent prefixes such as `claude/` or `codex/`.
- Never commit work in progress straight to `main`.
- Open the PR with `gh pr create` when the work is complete and verified. Do not merge unless
  asked. One PR per branch, one concern per PR.
- PR body: what changed, why, how it was checked, and idle CPU / working set / exe size when
  the shell is touched.

## 5. Commits

- Commit at every coherent step. Small commits over one big one.
- Conventional Commits: `feat(taskbar): group windows under pinned apps`. Imperative, about
  50 characters, no trailing period. Add a body only when the why is not obvious, and say what
  changed and why, not the process. Scopes in use: `taskbar`, `start`, `config`, `core`, `docs`.
- **No attribution.** No `Co-Authored-By` lines, no "Generated with" footers, no mention of
  an assistant in commits, PR bodies or release notes. This overrides any default footer.

## 6. Update notes

`UPDATE.md` holds the user-facing release notes.

- The top section is `## <version> — Unreleased`. Every user-visible change adds a `- ` bullet
  there, in the same commit as the change. Do not reconstruct notes at release time.
- Present tense, sentence case, no trailing period, about 90 characters, one line per bullet.
  Say what the user can now do. Leave internals out.
- On release: change `Unreleased` to the date, make sure the workspace version matches, tag
  `v<version>`, and open a fresh `Unreleased` section.

## 7. Version

`[workspace.package] version` in the root `Cargo.toml` is the single source of truth (now
`0.1.0`, never released). Minor bump for new capability, patch for fixes only. One bump per
release, not per commit.

## 8. Checks before every commit

```sh
cargo fmt --all
cargo clippy --workspace --all-targets
cargo test --workspace
cargo build --release
```

Pure logic (search ranking, config parsing, layout maths, pin blob parsing) gets a unit test
next to it. Test the function, not the window. Docs-only commits may skip the cargo steps.

## 9. Running and testing the shell

Rust lives in `%USERPROFILE%\.cargo\bin`; add it to `PATH` if `cargo` is not found. If it is
not there either, say so and stop before claiming a build passed.

- The shell reserves screen space as an app bar. Always stop it afterwards
  (`taskkill /IM tessera.exe /F`); Windows then releases the reservation.
- To test with a config, write `%APPDATA%\tessera\config.json` without a BOM, and delete it
  when finished. That file is the user's real config; back it up first if it exists.
- Screenshots of the whole screen can capture private content. Crop to the bar before reading
  them and delete the image.
- Do not send keystrokes or clicks to the desktop unless you are sure which window has
  focus. The user's own windows are open.
- **Do not modify the user's Explorer taskbar or Start11 settings.** The shell runs next to
  them. `winpins.rs` reads the Windows pins and must never write them.
- Do not test on the phone. This is a desktop app.

## 10. Code shape

- Roughly 200 lines per file as a soft cap. `shell/src/main.rs` and `start.rs` have been
  split by area (see section 0); keep new code in focused modules under ~200 lines.
- Keep `unsafe` Win32 calls in small functions with the invariant stated. Never hold a
  `STATE` borrow across a call that can pump messages (`ShellExecute`, `SetForegroundWindow`,
  `SendMessage`, `DestroyWindow`, `TrackPopupMenu`).
- Colours come from the theme in config, not raw hex scattered through paint code.

## 11. Brief is the backlog

Project `tessera` in Brief, id `7d74148d-3a30-4f3e-bdbb-c0ac2480cde1`, linked to this folder.
Read it before inventing work.

1. `brief_orient` with the working directory. If no project is linked, use
   `brief_list_projects` and `brief_link_repo`.
2. `brief_list_entries` (`states: ["open"]`, `archived: false`, follow pagination), then
   `brief_get_entry` for notes, questions, documents and pictures.
3. `brief_claim_entry` before acting. One brief at a time. Leave briefs held by another agent,
   blocked, finished, parked or archived alone.
4. `brief_append_line` for each finding, in the user's voice: lowercase, one line, no full
   stop, no markdown, say what changed. Keep the original thought intact.
5. `brief_finish_entry` (`done`, `parked` or `dropped`) once the outcome is verified.
6. `brief_check_answers` between briefs and before ending.

If the Brief tools are not available in the session, say so at the start, work from section 1
and the user's message, and do not invent backlog items.

Ask only when ambiguity materially changes the work, essential information is missing, or a
destructive action is not authorised.
