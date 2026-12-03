# Grids next to Start and the tray

This proposal makes `next_to_start` and `next_to_tray` usable. An adjacent grid can
take one taskbar cell, such as an **Agents** button with several app tiles inside.
A filesystem folder can also be pinned and opened as a grid of its contents.
Section 7 records the choices on grid presentation, app groups and folder activation.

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
  [bar paint](../../crates/shell/src/paint.rs#L108)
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
  multiple windows. A folder target opens in File Explorer. Overflow lists hidden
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

- **One button per grid (recommended).** A regular icon-size cell with a stock
  folder image and the grid name as its tooltip. Click opens the named grid of app,
  folder or group tiles. An Agents grid always takes one cell, even when it grows.
  Apps inside are launchers. Their windows continue to appear under the normal
  taskbar pin or window group. A stock image can be shared across grid buttons.
- **Inline slots.** A compact run of icon-size buttons in slot order, with empty
  cells skipped. App slots are regular pins with normal single-window and window-list
  activation. Folder and group slots each take one cell and can open a tile popup.
  The adjacent regions use the same fitting rules, with a larger gap between grids.
  In this option, existing middle pins keep first claim on app windows. If none
  matches, the first matching adjacent app in visual order owns the windows.
  Other matches act as launchers. This preserves existing pin behavior when the
  same program is also in an adjacent grid or synced from Windows.

### 2.2 Edges, anchors and visibility

```text
Leading pad | Start | Next to Start | Middle + More | Next to tray | [Tray] | Clock
```

The middle contains synced pins, `in_taskbar` pins, and running-window groups. More
is the existing bar overflow button. The tray region has zero length today.

| Bar edge | Reading direction | Next to Start when Start is shown | Next to tray | Flyout opens |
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
- **Future notification area.** Reserve its measured width or height immediately
  before the clock, or at the padded end when the clock is hidden. `next_to_tray`
  stays on the inner side of that reservation. The notification area's own overflow
  remains a separate control.

Use the existing button gap after Start and between cells of the same region.
Use `max(button_spacing, 8 DIP)` between nonempty adjacent and middle regions and,
for the inline option, between grids. A gap alone separates regions. If a region
has no visible buttons, charge only one gap between its remaining neighbors.
Keep the existing 12 DIP clearance before the clock or at the unoccupied trailing
end. With a future tray, use that clearance before the tray-clock reservation.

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

- A grid button opens its configured `rows × columns` matrix, preserving empty
  cells as holes. Treat zero dimensions as one. Rows after the configured matrix
  expose any filled slots retained by the editor. Do not materialize trailing
  empty rows or allocate an array proportional to the declared dimensions.
- Use a labeled Windows 11-style matrix. Borrow the flyout frame and padding
  from popover style §1.6 and the labeled tile metrics from §1.5 and §2. The
  Windows preset uses 4 DIP `flyout_pad`, 96 × 84 `tile_w/h`, a 32 DIP `tile_icon`
  12 DIP from the cell top, and 8 DIP `tile_label_gap` before the two-line
  `caption_text` at 12 DIP. The 40 DIP `cell` with a 16 DIP `cell_icon` in §1.6 is
  the existing icon-only tray metric. Use a `list_row` of 40 DIP and `body_text`
  of 14 DIP for the Back and Open in File Explorer actions.
  [Popover style](popover-style.md#16-flyout-geometry-tray-overflow-measured-applies-to-group-and-overflow-popups),
  [Windows metrics](../../crates/core/src/popover_windows.rs#L3)
- Choose the number of columns before placing the window. Reduce columns to the
  work-area fit and reflow by original slot index, preserving internal holes.
  If a whole tile cannot fit at base size, clamp the single column or row to the
  viewport and clip its contents. Scroll vertically for additional rows with the
  existing thumb metrics and wheel behavior. Reserve a thumb gutter only when needed.
  Paint visible rows, ellipsize long labels, and make holes inert to hit testing.
- Reuse `popup.rs` for lifecycle and input dispatch, `popup_open.rs` for creation
  and replacement, and `popover::placement::Flyout` for centering along the bar.
  Apply `gap` (12 DIP) from the work-area edge adjacent to the visible bar, and
  clamp to the monitor. Resolve the style and font set at the bar's current DPI
  on open. Close on DPI or anchor geometry change and resolve again on next open.
  Reuse the material path for Solid, Acrylic and Mica, including the DWM fallback.
- Use `flyout` for the background, `border` and the existing 8 DIP frame rule,
  `text` for labels, `text_secondary` for status, and `flyout_hover` and
  `flyout_pressed` with the 4 DIP `item_radius`. Use `focus_outer` for the 2 DIP
  outer ring and `flyout` for the 1 DIP inner ring. Inset the interactive face
  within its cell to leave room for both rings. Reuse `divider` for an action row
  boundary and `scroll_thumb` for the thumb. Keep the existing bar palette roles.

### 3.2 Group and folder activation

- A group in a new grid opens labeled tiles for its items, defaulting to a maximum
  of four columns limited by the viewport. In a grid popup, it replaces the
  content in the same anchored window and offers Back to restore the previous
  focused tile and scroll position. A top-level group under the inline option
  opens directly from its button. Existing `in_taskbar` groups retain their row
  lists under the recommended rollout. Offer one level of group editing, as today.
  If a hand-edited nested group is encountered on a group page, display its label
  as disabled. Apps in tiles use the normal launch path.
- A folder with “Show contents” opens a tile page of immediate children, with
  the folder label and an **Open in File Explorer** action. Use up to four columns,
  subfolders first and then files, in case-insensitive natural name order. Skip
  hidden and system entries. An entry opens in Explorer or its associated app,
  closing the popup. Clicking a subfolder opens Explorer at that folder. There is
  no recursive scan. A folder tile inside a grid or group uses the same Back path.
- Show “Folder is empty,” “Folder contents unavailable,” or a limited-results
  message when applicable. Keep the Explorer action available in each state.
  Incomplete folder lists are snapshots of the enumerated entries. Reopen to
  refresh. See §5 for locality, limits and enumeration scheduling.

### 3.3 Mouse, keyboard and tooltips

- Use the current bar hover, pressed and click-release rules. Reuse `TesseraTip`
  for grid, group and folder names (a folder can fall back to its basename). Hide
  the bar tip when the popup opens. Reuse `TrackMouseEvent` hover and leave events
  and the tip window for the full label of an ellipsized tile. Hide it on scroll,
  page change or close.
- On open, focus the first actionable tile or action. Arrow keys move by row or
  column, skip holes and disabled entries, and scroll the focused tile into view.
  Home and End go to the first and last item. Tab and Shift+Tab traverse action
  rows and the tile grid. Enter and Space activate the focused control. Give the
  overflow list equivalent Up/Down and activation so a hidden launcher can be
  opened once More has focus. Mouse hover leaves keyboard focus where it was.
- Escape or outside activation dismisses the whole popup and uses the existing
  focus handback rules. Back returns to the preceding page. Clicking the same grid
  button again dismisses it. Replacing a popup transfers focus through the current
  swap path. Keep the `WS_EX_NOACTIVATE` bar model and its current pointer entry
  points. Keyboard navigation starts when the popup takes focus.

## 4. Config contract and editor

- Keep all placement names, slot tags and dimensions. Adjacent grid buttons use
  existing settings. If the owner chooses inline placement, use that projection
  for both placements with the same schema. Start-menu tiles and `in_taskbar`
  stay on their existing projections. Config reload invalidates button geometry
  and closes a popup whose grid reference may be stale. Give each visible or
  overflowed grid the same `Kind::Grid(index)` identity. Before showing prepared
  content, recheck the generation and invoking button rectangle and discard a stale
  open. Snapshot actions before releasing state borrows for Win32 calls that can
  dispatch messages.
- For an opt-in folder preview, add `open` to `Slot::Folder` with
  `#[serde(default)]` and the values `explorer` (default) and `contents`. Omit the
  default on serialization. Update strict key handling and recover an invalid
  `open` value as `explorer` in lenient decoding without losing the folder.
  Apply the choice on taskbar surfaces, including folders in group and overflow
  popups. Start-menu folder tiles continue to open in Explorer.
- Make both placements selectable and remove the current unavailable labels.
  Explain that Start-side grids follow Start and tray-side grids follow the clock
  end. Explain how rows and columns affect the popup and that shrinking does not
  delete filled slots. Provide Move earlier/later for adjacent grids in the Grids
  page and preserve order across atomic saves and reload merges. Keep shell pin
  editing tied to `Pinned` with `InTaskbar`. That grid retains its pin placement.
- Add a folder activation selector in the Folder editor for taskbar placements.
  Keep the folder picker, labels and any saved activation choice when moving a
  grid to Start. Runtime limits only constrain a preview and never rewrite slots.

## 5. Performance

- No new thread, timer, polling or watcher. Keep adjacent cells as keyed references
  in the existing layout cache, and reuse the stock bar image. Populate child
  models, icons, fonts and surfaces on popup open. For subsequent pages or scroll,
  stage new visible icons before paint and bound the open cache to two viewports.
  Release resources on teardown, including when a replacement aborts. Use fallback
  icons on first paint. Paint and hit testing never enumerate folders or load icons.
- For folder preview, check an absolute drive-letter path on a local fixed drive.
  Walk path components from the root, rejecting redirecting reparse points, cloud
  placeholders and offline paths. Reuse the pure locality checks from
  `start_recent_path.rs` where applicable. Skip unsupported roots before enumerating.
  Omit redirecting, offline and cloud entries from the preview as well.
  Use metadata-only stock icons for folder entries, avoiding thumbnail extraction,
  shortcut target resolution and file opens. Explicit user activation uses the
  existing launch path and may open Explorer for a location excluded from preview.
- Show the first frame and Explorer action before scanning. On the UI thread, run
  one posted continuation at a time, reading up to 16 raw entries or 2 ms of work
  per dispatch before yielding. Cap the scan at 256 raw entries and 25 ms of
  cumulative work between filesystem calls. A single filesystem call can overrun
  the budget. Stop at the next boundary, sort the bounded result once and show
  the limit message if the scan did not reach end of directory. Use a popup-page
  token to discard stale messages and release the search handle on close, page
  change, reload or failure.
- Follow [PERF.md](../../PERF.md) for before-and-after checks. Measure first frame
  under 50 ms, idle CPU at 0.0%, private working set under 10 MB idle and 40 MB
  open, and release binary under 2 MB. Include GDI and USER handle counts after
  repeated opens, scrolls and closes. Measure cold folder preview and first usable
  contents separately, including a large folder and a rejected remote path.

## 6. Implementation units

Each unit targets at most 300 changed lines including tests. Logic units use pure
tests alongside the code, following `layout_tests.rs` and `overflow_tests.rs`.
Run the repo's Rust checks for each implementation unit. UI checks run separately
on a test desktop with a fixture config. Record shell performance per integrated unit.

| Unit | Route and files | Verification |
| --- | --- | --- |
| 1. Adjacent layout | Logic. `layout.rs`, new `layout_zones.rs`, `layout_tests.rs`. | Rects on four edges × two anchors × four visibility combinations. Empty regions match current rects. |
| 2. Reserved overflow | Logic. `overflow.rs`, `layout_zones.rs`, `overflow_tests.rs`. | Exact-fit ±1 px, no overlap, stable side priority, correct hidden order, 96/120/144 DPI. |
| 3. Grid projection | Logic. `bar_layout.rs`, `pins.rs`, `main.rs`, `reload.rs`. | Duplicate names, empty grids, generation invalidation, existing pin and window projection. |
| 4. Grid cells | UI. `paint.rs`, `pointer.rs`, `input.rs`, `menu.rs`, `tip_text.rs`. | Hover, press and name on all four edges, floating and docked. Rolling window churn leaves trailing alignment intact. |
| 5. Tile geometry | Logic. New `popup_grid_layout.rs` and tests, reuse `popup_rows.rs` scroll math. | Holes, retained slots, reflow, constrained bounds, scrolling and hit tests. |
| 6. Grid frame and paint | UI. `popup_open.rs`, `popup_prepare.rs`, `popup_paint.rs`, new `popup_grid_paint.rs`. | Light/dark, Solid/Acrylic/Mica, long labels, edge gap, 100/125/150%, first-frame profile. |
| 7. Grid activation and focus | UI. `popup.rs`, new `popup_grid_input.rs`, `popup_swap.rs`, `input.rs`. | Arrows through holes, matching press/release, Escape handback, repeat click, More replacement, reload during open. |
| 8. Group pages | UI. Popup grid model and activation modules from units 5–7. | Group page, Back restores focus and scroll, empty groups, ordinary group and window rows still work. |
| 9. Folder contract | Logic. `crates/core/src/lib.rs`, `strict.rs`, `crates/config/src/slots.rs`. | Old configs, explicit values, invalid-value recovery, round trip and folder selector. |
| 10. Folder listing | Logic. New `folder_list.rs`, `start_recent_path.rs`. | Locality, filtering, sorting, cap, continuation cancellation and handle cleanup with fake enumeration. |
| 11. Folder pages | UI. `pins.rs`, `input.rs`, popup grid content and input modules. | Small, empty, huge, missing and remote folders, Explorer fallback, old Start behavior and cancellation on close. |
| 12. Grid editor | UI. `grids.rs`, `widgets.rs`, `merge.rs`, `UPDATE.md`. | Both choices save and reload, reordering survives a concurrent slot edit, reserved Pinned behavior. |

## 7. Owner decisions

1. What should each adjacent grid show on the bar? A. One button that opens its tile grid (recommended). B. Its slots inline.
2. Where should app groups switch from rows to tiles? A. In the new adjacent grids only (recommended). B. In adjacent grids and existing taskbar groups.
3. How should a pinned filesystem folder open? A. File Explorer by default, with a per-folder Show contents option (recommended). B. A contents popup by default, with an Open in File Explorer action.
