# Grids next to Start and the tray

This proposal makes `next_to_start` and `next_to_tray` usable. Each adjacent grid
takes one taskbar cell, such as an **Agents** button with several app tiles inside.
A pinned filesystem folder opens in File Explorer by default, with an optional
contents tile popup. Section 7 records the design decisions.

## 1. Current behavior

### Schema and editor

- `Grid` stores a name, a placement, `columns` and `rows` as `u8`, and a vector of
  slots in row-major order. `Placement` serializes as `in_taskbar`, `next_to_start`,
  `next_to_tray` or `start_menu`. Slots use a `kind` tag for `empty`, `app`, `folder`
  or `group`. Apps and folders have paths and optional labels. Groups have a label
  and their own slot list. `lenient_grid` recovers individual fields and slots.
  [Core schema](../../crates/core/src/lib.rs#L37),
  [lenient decoding](../../crates/core/src/lib.rs#L230)
- The Grids page creates a 3 × 1 taskbar grid by default. It displays the selected
  grid as a matrix, allows edits up to 12 columns and six rows, and retains filled
  cells outside a shrunken editor matrix. Slot moves swap neighboring cells.
  The slot editor supports app and folder browsing and one level of group editing.
  The placement picker presents loaded adjacent placements as “not shown yet” and
  offers only taskbar and Start-menu placement as choices.
  [Grid editor](../../crates/config/src/grids.rs#L22),
  [matrix and moves](../../crates/config/src/grids.rs#L88),
  [slot editor](../../crates/config/src/slots.rs#L27),
  [placement picker](../../crates/config/src/widgets.rs#L53)

### Shell

- `build_pins` reads synced Windows pins first, then flattens every `InTaskbar`
  grid's slots in config order. It drops empty slots and suppresses duplicates when
  importing a local `Pinned` entry that matches an earlier pin. `Pinned` with
  `InTaskbar` is the grid shell pin, unpin and reorder actions edit. `StartMenu`
  grids feed the Start home tiles, with group children expanded into the list.
  Both paths consume the stored slots independently of their editor dimensions.
  [Pin projection](../../crates/shell/src/pins.rs#L74),
  [local edits](../../crates/shell/src/pins.rs#L144),
  [Start projection](../../crates/shell/src/pins.rs#L247)
- An `in_taskbar` grid looks like consecutive ordinary taskbar buttons. Each app,
  folder or group gets one icon cell. A running app pin can show its title, running
  indicator and active face. A group has a folder image and opens a row list. Empty
  cells, row boundaries and grid boundaries have no visible representation.
  `groups.rs` matches apps by executable or AUMID and collects unpinned windows.
  [Pin faces](../../crates/shell/src/pins.rs#L9),
  [window matching](../../crates/shell/src/groups.rs#L6),
  [bar paint](../../crates/shell/src/paint.rs#L59)
- Order is Start, pins, window groups, overflow, clock. The clock stays at the
  trailing end. The Center anchor centers the leading block on horizontal bars,
  clamped to available space. Vertical bars start at the top for both anchor values.
  Start takes priority when it fits. The existing fitter shrinks titles, drops them,
  then replaces the last fitting cell with overflow if needed. Paint and hit testing
  use the shared cached button rectangles and grouped windows.
  [Layout](../../crates/shell/src/layout.rs#L72),
  [fitter](../../crates/shell/src/overflow.rs#L23),
  [layout cache](../../crates/shell/src/bar_layout.rs#L7)
- Clicks launch targets, toggle one running window or open a list for a group or
  multiple windows. A folder target opens in File Explorer. Popup rows take the
  mouse and wheel; the only key handled is Escape. Clicking the same group button
  again resets its scroll and leaves it open. Overflow lists hidden
  pins and window groups and routes their activation through the same handlers.
  The popup is anchored to the invoking button, including the overflow button when
  a hidden row opens another popup. It uses shared material, focus and close paths.
  [Click dispatch](../../crates/shell/src/input.rs#L50),
  [pin activation](../../crates/shell/src/input.rs#L94),
  [popup open](../../crates/shell/src/popup_open.rs#L95),
  [popup input](../../crates/shell/src/popup.rs#L140)

## 2. Taskbar placement

Both adjacent placements are regions of the existing taskbar window. They share its
app-bar reservation, material, hit testing and paint. Each region contains the grids
of its placement in `config.grids` order, read left to right or top to bottom.
Grid names can repeat. Address a grid by its config index and current generation.
Omit grids with no non-empty slots. A grid name becomes the button name and tooltip.

### 2.1 What appears on the bar

Each grid is one regular icon-size button with the stock folder icon
(`stock_icon(SIID_FOLDER)`) and the grid name as its tooltip. Click opens the named
grid of app, folder or group tiles. An Agents grid always takes one cell, even when it grows. Apps inside are
launchers; their windows continue to appear under the normal taskbar pin or
window group. One owned icon is shared by all grid buttons. It is made with the
pins and freed with them, so paint creates nothing.

### 2.2 Edges, anchors and visibility

```text
Leading pad | Start | Next to Start | Middle + More | Next to tray | [Status] | Clock
```

The middle contains synced pins, `in_taskbar` pins, and running-window groups. More
is the existing bar overflow button. The status region is the planned cluster of
volume, network, battery and Notification Center buttons (`docs/design/status-area.md`, branch
`docs/status-area-spec`). It has zero length until that lands.

| Bar edge | Reading direction | Next to Start when Start is shown | Next to tray (no status cluster) | Flyout opens |
| --- | --- | --- | --- | --- |
| Bottom | Left to right | Right of Start | Left of clock | Above |
| Top | Left to right | Right of Start | Left of clock | Below |
| Left | Top to bottom | Below Start | Above clock | Right |
| Right | Top to bottom | Below Start | Above clock | Left |

- **Left anchor.** Start, its adjacent grids and the middle form a leading block
  after the existing 12 DIP leading pad. Both vertical edges use this order for
  either anchor value, consistent with today's vertical layout.
- **Center anchor on a horizontal bar.** Center Start, its adjacent grids and the
  visible middle, including More, as one block in the visible bar. Clamp that block
  between the leading pad and the start of the trailing region, accounting for the
  inter-region gap. Start moves with its block as visible middle items change.
  The trailing region keeps its alignment when the middle changes.
- **Start hidden.** The adjacent grids become the first cells of the leading block,
  which retains its selected anchor. Reserve no phantom Start width or gap.
- **Clock hidden.** Align the trailing region to the trailing pad. The trailing
  region remains right-aligned on horizontal bars and bottom-aligned on side bars.
  If both are hidden, apply the two rules together.
- **Docked or floating.** Apply these rules to the visible client rectangle. The
  floating margin is outside that rectangle. Popup placement uses the inner edge
  of the visible window and the monitor work area. Floating and docked bars use
  the same button order and spacing.
- **Planned status cluster.** It reserves its length immediately before the clock,
  or at the padded end when the clock is hidden, with its own 4 DIP clock gap.
  `next_to_tray` grids sit immediately before it, or before the clock or end when
  the cluster is empty. The grid fitter works in the space left after status and
  clock. Status cells never enter More; grid cells can.

Use the existing button gap after Start and between cells of the same region.
Use `max(button_spacing, 8 DIP)` between nonempty adjacent and middle regions. A gap alone separates regions. If a region
has no visible buttons, charge only one gap between its remaining neighbors.
Keep the existing 12 DIP clearance before the clock or at the unoccupied trailing
end. With the status cluster, that clearance sits before the status and clock
reservation.

### 2.3 Fitting and overflow

An adjacent cell may enter More only when the minimum bar layout needs More and
the two adjacent regions cannot all fit alongside it. Untitled, fixed-size
adjacent cells retain priority over middle pins and windows. This keeps shortcuts
beside their intended anchors through ordinary window churn, and preserves access
when a small or high-DPI bar runs out of space.

1. Use the existing clock reservation and Start fit rule. Fit against the available
   bar axis after its pads. If all icon cells and their gaps fit, allocate both
   adjacent regions in full and run the existing title fitter on the middle.
2. Otherwise, reserve a cell for More if one fits beside Start and the clock.
   Keep the trailing cells closest to the trailing end first, then the leading
   cells closest to Start. Admit a cell only if its required gaps also fit. Retain
   a contiguous suffix on the trailing side and a contiguous prefix on the leading
   side, both in visual order. Pass any leftover middle budget to the existing
   fitter's icon-count calculation, with More and its required gap already paid
   for. Fill that budget with a prefix of middle icons and use one More button.
3. Keep More after the visible middle. List hidden leading cells first, then hidden
   middle cells, then hidden trailing cells, in visual order within each region.
   The same cell identity drives both displayed buttons and hidden rows. A hidden
   grid opens from More through the existing popup replacement path.
4. If there is no room for even More after the clock and Start reservations, omit
   it until a cell fits, as the bar does today. Leave config intact and never overlap
   rectangles. Resize and DPI changes recompute the full visible and hidden sets.

For example, with two Start-side grids, two tray-side grids and six middle
buttons, a bar that can hold the four grid buttons and More keeps all four grids
visible. When only three of those four grids fit with More, the Start-side grid
farther from Start joins the six middle buttons in the list. An app opening or
closing changes the middle count, with both tray-side buttons still at the end.

## 3. Tile popups and input

### 3.1 Content and size

- A grid button opens a tile popup whose height is determined by the row containing
  the last filled slot, subject to the work-area limit. Preserve holes before that
  slot and trim trailing empty rows. Include filled slots retained after the editor
  matrix shrinks. Configured rows only bound the editor matrix. Size storage from
  the retained slots rather than the declared dimensions.
- Use a labeled Windows 11-style matrix. Borrow the flyout frame and padding
  from popover style §1.6 and the labeled tile metrics from §1.5 and §2. The
  Windows preset uses 4 DIP `flyout_pad`, 96 × 84 `tile_w/h`, a 32 DIP `tile_icon`
  12 DIP from the cell top, and 8 DIP `tile_label_gap` before the two-line
  `caption_text` at 12 DIP. The 40 DIP `cell` with a 16 DIP `cell_icon` in §1.6 is
  the existing icon-only tray metric. Use a `list_row` of 40 DIP and `body_text`
  of 14 DIP for the Back and Open in File Explorer actions.
  [Popover style](popover-style.md#16-flyout-geometry-tray-overflow-measured-applies-to-group-and-overflow-popups),
  [Windows metrics](../../crates/core/src/popover_windows.rs#L3)
- Configured columns set the tile popup width to `columns × tile_w + 2 × flyout_pad`
  before work-area fitting. Treat zero configured columns as one. The 240–360 DIP
  `flyout_min_w`/`flyout_max_w` bounds are for row lists and do not apply.
- Choose the number of columns before placing the window. Reduce columns to the
  work-area fit and reflow by original slot index, preserving internal holes.
  If a whole tile cannot fit at base size, clamp the single column or row to the
  viewport and clip its contents. Scroll vertically for additional rows with the
  existing thumb metrics and wheel behavior. Reserve a thumb gutter only when needed.
  Paint visible rows, ellipsize long labels, and make holes inert to hit testing.
- Reuse `popup.rs` for lifecycle and input dispatch, `popup_open.rs` for creation
  and replacement, and `popover::placement::Kind::Flyout` for centering along the
  bar.
  Apply `gap` (12 DIP) from the work-area edge adjacent to the visible bar, and
  clamp to the monitor. Resolve the style and font set at the bar's current DPI
  on open. Close on DPI or anchor geometry change and resolve again on next open.
  Reuse the material path for Solid, Acrylic and Mica, including the DWM fallback.
- Use `flyout` for the background, `border` and the existing 8 DIP frame rule,
  `text` for labels, `text_secondary` for status, `text_disabled` for disabled
  entries, and `flyout_hover` and
  `flyout_pressed` with the 4 DIP `item_radius`. Use `focus_outer` for the 2 DIP
  outer ring and `flyout` for the 1 DIP inner ring. Inset the interactive face
  within its cell to leave room for both rings. Reuse `divider` for an action row
  boundary (`divider_glass` on the alpha path) and `scroll_thumb` for the thumb.
  Keep the existing bar palette roles.

### 3.2 Group and folder activation

- A new popup module builds each page's items (label, target, kind, icon source)
  from the config slots at open. `build_pins` covers `in_taskbar` grids only, and
  popup state today is a pin index or window list, so a grid page needs its own
  state alongside `popup` in `State`.
- A page change that resizes the window waits for, or stops, a running open
  animation (`popover::motion::running`), then places the window again.
- A group in a new grid opens labeled tiles for its items, defaulting to a maximum
  of four columns limited by the viewport. In a grid popup, it replaces the
  content in the same anchored window and offers Back to restore the previous
  focused tile and scroll position. Existing `in_taskbar` groups retain their row
  lists. Offer one level of group editing, as today.
  If a hand-edited nested group is encountered on a group page, display its label
  as disabled. Apps in tiles use the normal launch path.
- A folder with “Show contents” opens a tile page of immediate children, with
  the folder label and an **Open in File Explorer** action. Use up to four columns,
  subfolders first and then files, in case-insensitive natural name order. Skip
  hidden and system entries. An entry opens in Explorer or its associated app,
  closing the popup. Clicking a subfolder opens Explorer at that folder. There is
  no recursive scan. A folder tile inside a grid page uses the same Back path.
  A folder item in an existing `in_taskbar` group or More row list replaces that
  popup with the folder's tile page, without Back, anchored to the same button.
- Show “Folder is empty,” “Folder contents unavailable,” or a limited-results
  message when applicable. Keep the Explorer action available in each state.
  Incomplete folder lists are snapshots of the enumerated entries. Reopen to
  refresh. See §5 for locality, limits and enumeration scheduling.

### 3.3 Mouse, keyboard and tooltips

- Use the current bar hover, pressed and click-release rules. Reuse `TesseraTip`
  for grid, group and folder names (a folder can fall back to its basename). Hide
  the bar tip when the popup opens. For the full label of an ellipsized tile, the
  popup asks for its own `TrackMouseEvent` hover and leave and calls
  `tooltip::show_text`, as the Start footer does (the tip goes above the tile on
  every edge). The bar's hover path refuses while a popup is open. Hide the tip on
  scroll, page change or close.
- On open, focus the first actionable tile or action. Arrow keys move by row or
  column, skip holes and disabled entries, and scroll the focused tile into view.
  Home and End go to the first and last item. Tab and Shift+Tab traverse action
  rows and the tile grid. Enter and Space activate the focused control. Mouse hover
  leaves keyboard focus where it was.
- Escape or outside activation dismisses the whole popup and uses the existing
  focus handback rules. Back returns to the preceding page. Clicking the same grid
  button again closes its popup, matching Windows. Count `Kind::Grid` in
  `button_opens_popup` and `keep_popup_active` so the popup stays open until the
  click is resolved on release. Replacing a popup transfers focus through the
  current swap path. Keep the `WS_EX_NOACTIVATE` bar model and its current pointer
  entry points. Tile keyboard navigation starts when the popup takes focus.

## 4. Config contract and editor

- Keep all placement names, slot tags and dimensions. Adjacent grid buttons use
  existing settings. Start-menu tiles and `in_taskbar`
  stay on their existing projections. Config reload invalidates button geometry
  and closes a popup whose grid reference may be stale. The generation is
  `pins_generation`, which a grid change already bumps. Give each visible or
  overflowed grid the same `Kind::Grid(index)` identity. More rows today are pin
  indices then windows (`popup_pins`, `popup_wins`), so they also need a grid row
  kind. Before showing prepared
  content, recheck the generation and invoking button rectangle and discard a stale
  open. Snapshot actions before releasing state borrows for Win32 calls that can
  dispatch messages.
- For the per-folder contents option, add `open` to `Slot::Folder` with
  `#[serde(default)]` and the values `explorer` (default) and `contents`. Omit the
  default on serialization (`skip_serializing_if`). Decode it with a field
  `deserialize_with` that turns any unknown or non-string value into `explorer`:
  a plain enum error would make `lenient_slot` drop the whole folder. In
  `strict.rs`, allow `open` for folders only and report an invalid value as
  unclean, so the backup rule still applies. Existing files load unchanged. An
  older tessera ignores the key, reports the file as unclean and loses the key on
  its next save.
  Apply the choice on taskbar surfaces, including folders in group and overflow
  popups. Start-menu folder tiles continue to open in Explorer.
- Make both placements selectable and remove the current unavailable labels.
  Explain that Start-side grids follow Start and tray-side grids follow the clock
  end. Explain that configured rows only bound the editor matrix and configured
  columns set the popup width within the available work area. The last filled slot
  determines the popup height within that area. Shrinking the editor matrix
  preserves filled slots. Provide Move earlier/later for adjacent grids in the Grids
  page and preserve order across atomic saves and reload merges. The merge pairs
  each side's grids with the base by identity (`grid_pair.rs`), not by name and
  position among equal names, so renaming, deleting or moving one of two grids
  that share a name keeps an outside edit on the other; the editor still asks for
  a distinct name before moving one. Keep shell pin editing tied to `Pinned` with
  `InTaskbar`. The editor locks that grid's placement.
- Add a folder activation selector in the Folder editor for taskbar placements.
  Keep the folder picker, labels and any saved activation choice when moving a
  grid to Start. Runtime limits only constrain a preview and never rewrite slots.

## 5. Performance

- No new resident thread, timer, polling or watcher. Keep adjacent cells as keyed references
  in the existing layout cache, and reuse the shared grid icon. Populate child
  models, icons, fonts and surfaces on popup open. Shell icon calls can pump
  messages: make them with no `STATE` borrow and recheck the popup afterwards. For subsequent pages or scroll,
  stage new visible icons before paint and bound the open cache to two viewports.
  Release resources on teardown, including when a replacement aborts. Use fallback
  icons on first paint. Paint and hit testing never enumerate folders or load icons.
- On the folder scan thread, resolve the configured path and check for an absolute
  drive-letter path on a local fixed drive. Walk path components from the root,
  rejecting redirecting reparse points, cloud placeholders and offline paths.
  `start_recent_path.rs` needs a folder variant: today `chain` requires the last
  component to be a file, accepts cloud reparse points, ignores offline and
  recall-on-access attributes, rejects a bare drive root and is private to the
  `start` module. Skip unsupported roots before enumerating.
  Show “Folder contents unavailable” for an unsupported folder, including cloud-only
  OneDrive folders. Omit redirecting, offline and cloud entries from the preview.
  Preview never fetches cloud content.
  Use metadata-only stock icons for folder entries, avoiding thumbnail extraction,
  shortcut target resolution and file opens. Explicit user activation uses the
  existing launch path and may open Explorer for a location excluded from preview.
- Open the folder page immediately with a “Loading folder contents…” placeholder
  and the Explorer action. Use a short-lived thread like the Start scan for all
  folder listing work, including path checks, enumeration, filtering and sorting.
  Cap the scan at 256 raw entries and show the limit message if the scan reaches
  the cap before the end of the directory. The thread posts the result with a
  popup-page token and exits. The UI applies the result only to the matching page.
- Cancel on close, page change or reload. The scan checks for cancellation between
  filesystem calls and before publication, and releases its search handle when
  it exits. The UI never waits for the scan. An open page replaces its placeholder
  with the result, or shows the unavailable state if the scan fails.
- Follow [PERF.md](../../PERF.md) for before-and-after checks. Measure first frame
  under 50 ms, idle CPU at 0.0%, private working set under 10 MB idle and 40 MB
  open, and release binary under 2 MB. Include GDI and USER handle counts after
  repeated opens, scrolls and closes. Measure cold folder preview and first usable
  contents separately, including a large folder and a rejected remote path.

## 6. Implementation units

Each unit targets at most 300 changed lines including tests; split it further if it
grows past that. Logic units use pure tests alongside the code, following
`layout_tests.rs` and `overflow_tests.rs`. Run the repo's Rust checks for each
unit. A unit with a user-visible change adds its `UPDATE.md` bullet in the same
commit. UI checks run separately on a test desktop with a fixture config. Record
shell performance per integrated unit.

Bare file names are in `crates/shell/src`. **Parallel with** lists units that share
no dependency path and no file beyond one-line `mod` additions in `main.rs`.

| Unit | Route | Files | Depends on | Parallel with | Verification |
| --- | --- | --- | --- | --- | --- |
| 1. Adjacent layout | Logic | `layout.rs`, new `layout_zones.rs`, `layout_tests.rs`; `Kind::Grid` in `main.rs` with empty match arms in `input.rs`, `paint.rs`, `tooltip.rs` | None | 5, 6, 9, 10 | Rects on four edges, both anchors and all visibility combinations; empty regions match current rects. |
| 2. Reserved overflow | Logic | `layout.rs`, `layout_zones.rs` and new tests, `overflow.rs`, `overflow_tests.rs` | 1 | 5, 6, 9, 10 | Exact-fit ±1 px, no overlap, side priority, hidden order and 96/120/144 DPI. |
| 3. Grid projection | Logic | `layout.rs`, `bar_layout.rs`, `pins.rs`, `main.rs`, `reload.rs` | 2, 9 | 5, 6, 10 | Duplicate names, empty grids, generation invalidation, shared icon freed and existing projection. |
| 4. Grid cells | UI | `paint.rs`, `tooltip.rs`, `tip_text.rs` | 3 | 5, 6, 7, 10 | Hover, press and name on all edges; trailing alignment during window churn; right and middle click. |
| 5. Tile geometry | Logic | New `popup_grid_layout.rs` and tests; read `popup_rows.rs` scroll math | None | 1–4, 6, 9, 10 | Holes, retained slots, reflow, constrained bounds, scrolling and hit tests. |
| 6. Grid page model | Logic | New `popup_grid_model.rs` and tests | None | 1–5, 9, 10 | App, folder, group, empty and nested-group slots; zero dimensions; huge declared size. |
| 7. Grid frame and paint | UI | `popup.rs`, `popup_open.rs`, `popup_prepare.rs`, `popup_paint.rs`, `popup_look.rs`, `main.rs`, new `popup_grid_paint.rs` | 3, 5, 6 | 4, 10 | Themes, materials, long labels, edge gap, DPI, teardown handle counts and first-frame profile. |
| 8. Grid activation and focus | UI | `popup.rs`, `popup_open.rs`, `popup_swap.rs`, `input.rs`, new `popup_grid_input.rs` | 4, 7 | 10 | Keyboard, press/release, Escape, repeat click, tile tooltip and reload. |
| 9. Folder contract | Logic | `crates/core/src/lib.rs`, `strict.rs`; match arms in `crates/config/src/slots.rs` and shell `pins.rs` | None | 1, 2, 5, 6, 10 | Old configs, explicit values, invalid-value recovery, unclean flag and round trip. |
| 10. Folder listing | Logic | New `folder_list.rs`, `start_recent_path.rs`, `start.rs`, `main.rs` | None | 1–9 | Short-lived scan thread posts the bounded result and exits. Test locality, drive roots, filtering, sorting, the cap, cancellation and handle cleanup with fake enumeration. |
| 11. Grid rows in More | UI | `main.rs`, `input.rs`, `popup.rs`, `popup_open.rs`, `popup_prepare.rs`, `popup_look.rs`, `popup_paint.rs` | 8 | 10, 12 | Hidden grid listed in order, opens by click from More, and replaces the popup. |
| 12. Group pages | UI | `popup_grid_layout.rs`, `popup_grid_model.rs`, `popup_grid_paint.rs`, `popup_grid_input.rs` | 8 | 10, 11 | Back restores focus and scroll; empty groups and existing group and window rows work. |
| 13. Folder routing | UI | `pins.rs`, `main.rs`, `input.rs`, `popup.rs`, `popup_open.rs`, `popup_grid_model.rs`, `popup_grid_input.rs` | 9, 11, 12 | 10, 15 | Bar pin, group row, More row and tile all reach the folder page; Explorer default and Start unchanged. |
| 14. Folder pages | UI | `folder_list.rs`, `popup.rs`, `popup_grid_layout.rs`, `popup_grid_model.rs`, `popup_grid_paint.rs`, `popup_grid_input.rs` | 10, 13 | 15 | Immediate placeholder and responsive UI during a slow scan, posted result replaces placeholder, close cancels, stale results are discarded. Check small, empty, huge, missing, cloud and remote folders and first-usable time. |
| 15. Grid editor | UI | `crates/config/src/grids.rs`, `widgets.rs`, `merge.rs` | 11, 12 | 10, 13, 14 | Placements save and reload, reordering survives concurrent slot edits, duplicate names prompt for a rename before reordering, `Pinned` locked. |
| 16. Folder option editor | UI | `crates/config/src/slots.rs`, `grids.rs` | 14, 15 | None | Selector round trip, kept when the grid moves to Start, group items. |

The status-area units edit `layout.rs`, `bar_layout.rs`, `main.rs`, `paint.rs`,
`input.rs`, `tooltip.rs`, `tip_text.rs` and `reload.rs` too. Do not run them in
parallel with grid units 1–4, 7, 8, 11 or 13. Whichever feature lands second adds
the combined layout tests: `next_to_tray` before status, and More with both.

## 7. Decisions

### 2026-12-03, owner

1. Each `next_to_start` or `next_to_tray` grid is one bar button that opens a
   popup tile grid.
2. Of grids and groups, only the new adjacent grids use tile popups. Existing
   taskbar group popups keep their window rows. (Folder contents, below, are
   tiles too.)
3. A pinned filesystem folder opens in File Explorer by default. Its per-folder
   **Show contents** setting opens a tile popup of its contents instead.

### 2026-12-03, orchestrator (low impact)

1. Clicking the same grid button again closes its popup, matching Windows.
2. The popup shows filled slots retained when the grid shrinks.
3. Cloud-only folders, including OneDrive folders, show “Folder contents
   unavailable.” Preview never fetches cloud content.
4. The folder popup opens immediately with a placeholder. A short-lived thread
   scans a bounded number of entries, posts the result and exits, following
   the Start scan. Closing the popup cancels the scan. Folder listing and any
   wait for the scan stay off the UI thread.
5. Start-menu folder tiles always open File Explorer for this round.
6. Keyboard navigation within More is deferred to Later.
7. Grid buttons have fitting priority over window buttons.
8. The config app prompts for a distinct name before moving a grid whose name
   is shared by another grid.
9. The popup height follows the last filled slot. Trim trailing empty rows and
   keep holes before that slot. Configured columns set the popup width within the
   work area, and configured rows only bound the editor matrix.

### 2026-12-05, grid unit 12 (low impact)

1. A group page's Back row is one control across the popup: a back arrow and the
   group's name in `body_text`, like the sub-pages of Windows 11 quick settings,
   with a `divider` under it. It stays put while the tiles scroll.
2. A group page focuses its first app or folder tile; an empty group focuses Back
   and shows "Empty group" in the tile area. On the grid page a group tile can take
   focus on open, since Enter opens it.
3. Up or Left past the first row or tile reaches Back, and Tab and Shift+Tab pass
   through it on their way round. Escape still closes the whole popup.
4. A page change during the open slide ends the slide at once, then places the
   window again for the new page's size.

### 2026-12-08, grid unit 13 (low impact)

1. Clicking a folder pin again while its contents page is open closes the page,
   as a grid button does and as Windows closes a flyout on its own button.
2. A folder page opened from the bar, a group row or More names its folder in the
   action row where Back would be. That row does nothing. A folder page opened from
   a grid or group tile shows Back and the folder name there, as group pages do.
3. A group row's folder page stands for the group's button. Clicking that button
   again shows the group's rows, as a repeat click on a group keeps its popup open
   today. If the page cannot replace the group popup, the rows stay open, as for a
   grid row in More.
4. Entries of a folder page always open: a subfolder opens in File Explorer,
   never as another page.

### 2026-12-08, grid unit 14 (low impact)

1. Open in File Explorer is a row across the foot of a folder page, over a `divider`,
   like the settings link at the foot of a Windows 11 quick settings page. It stays put
   while the tiles scroll. Loading, empty and unavailable show in the tile area, in
   `caption_text` and `text_secondary`.
2. When the listing stops at its cap, "Not all items shown" sits at the right end of the
   Explorer row while the action keeps its whole name. If every entry read was hidden
   or left out, the note shows in the tile area instead of "Folder is empty".
3. A folder page opened from the bar focuses Open in File Explorer while it loads; one
   opened from a tile focuses Back. The first entry takes focus when the listing comes,
   unless a key moved the focus meanwhile. Down past the last row and Tab after the last
   tile reach the Explorer row; Tab from it goes round to Back or the first tile.
4. Entries draw the stock folder or document icon, with no per-type icon, so preview
   reads only directory records (§5). Names are as listed, except the `.lnk` and `.url`
   that File Explorer never shows. A name that is not valid Unicode is left out.
5. A listing that finishes during the open slide waits for the slide's end before the
   window grows, as icon loading does.

### 2026-12-08, grid unit 15 (low impact)

1. The placement picker lists In the taskbar, Next to Start, Next to the tray and
   In the Start menu, with a hint line under it per placement, as Windows 11
   Settings puts a description under a setting.
2. Move earlier and Move later appear only for grids next to Start or the tray. A
   step trades places with the previous or next grid of the same placement; grids of
   other placements keep their positions. Earlier is left on a horizontal bar and
   higher on a side bar.
3. The rename before a move is a modal dialog, like a Windows 11 Settings content
   dialog: the shared name in the text, a box filled with the first free
   "name 2", "name 3" ..., a primary **Rename and move** enabled only for a free
   non-empty name, and **Cancel**. Escape or a click outside cancels.
4. The `Pinned` grid's placement picker is disabled only while it is named `Pinned`
   and placed in the taskbar, with a hint that taskbar pins are saved there.
5. The grid order merges like a unit: the side that moved grids both sides have
   sets the order (this side when both did, reported as a conflict when the orders
   differ). A grid only one side has goes right after the grid before it on that side.
6. New grids take the first unused "Grid n" name from the next number, so a new grid
   never starts with a shared name.

### 2026-12-08, grid unit 15 review (low impact)

1. Grid names clash ignoring case and surrounding spaces, as Windows treats names
   that differ only in case as the same. `Pinned` in any case is kept for the grid
   already called exactly `Pinned`, which the shell matches exactly.
2. The inline Name box saves only a name the rename dialog would accept, trimmed.
   An invalid name stays in the box with a hint line under it and is not saved;
   leaving the box shows the saved name again.
3. Enter on an invalid name in the rename dialog keeps the box focused. A blank
   name proposes the next free "Grid n". The dialog and any unsaved name close on
   reload and while saving is off.
4. The merge pairs each side's grids with the base in passes: the first `Pinned`
   in the taskbar (the shell's pin grid), then equal grids in order, then same
   names, most shared slots first, then renames (another name, same size and
   slots). Grids new on both sides pair by name. A rename and a slot edit to the
   same grid within one save still read as a delete and an add.

### 2026-12-08, grid unit 16 (low impact)

1. The Folder editor shows an **Opens** dropdown, In File Explorer or Show contents,
   with a hint line under it per choice, as unit 15 does for placement. It shows for
   grids in the taskbar and beside Start or the tray, and for folders inside their
   groups.
2. In a Start menu grid the dropdown is hidden and a hint says folders there open in
   File Explorer. A saved Show contents stays in the file, the hint says it applies
   again on the taskbar, and moving the grid back brings the dropdown back with it.
3. Changing a slot's kind away from Folder and back starts the folder fresh, with In
   File Explorer, as its path and label already do.

## 8. Later

- Add Up/Down and keyboard activation within the More popup.
