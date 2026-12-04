# Custom popover styles

Status: design, not built. Extends [popover-style.md](popover-style.md) (sections 2.6 and 4,
unit 8). The `windows` style stays the default and stays pixel-identical. This page proposes
three more: **A Compact**, **B Square** and **C Soft**.

All keep the same content (search, Pinned, Recommended, All, footer; flyout rows), fonts, accent
and GDI, GDI+ and DWM drawing. No new blur, timer, thread or resident allocation. Sizes are DIPs.

## 1. What the abstraction does today

Checked against main `468e3e0`. This limits what a style can change without code.

| Field | Read by the shell? |
|---|---|
| Sizes, paddings, row heights, font sizes | yes |
| Colour tokens for surfaces, borders, text, hover, field, thumb | yes |
| `metrics.radius` | no: `popover::frame` only asks DWM for `DWMWCP_ROUND` |
| `flags.dwm_round` | yes, but `false` leaves the default corner and a system `WS_BORDER` |
| `flags.dwm_shadow` | only the default style's value, at window class registration |
| `flags.start_centre` | yes |
| `flags.flyout_centre`, `flags.bands`, `flags.anim` | no |
| `card`, `card_edge`, `text_disabled`, `cell`, `cell_icon` | no user yet |

So the outer corner is 8 or square, never larger (a bigger one needs a window region or a fully
layered window and loses the DWM shadow). The frame border is 1 px. A style without bands needs
no flag: a `band` token with alpha 0 resolves to the surface colour.

## 2. Candidates

| | Name | Config value | Line |
|---|---|---|---|
| A | Compact | `compact` | Windows colours, about a fifth smaller: the same apps in less screen |
| B | Square | `square` | Square corners, one flat surface and a hairline outline; keeps the Windows gap and animation |
| C | Soft | `soft` | Roomy and round: 12 px hovers, pill search, no bands or lines, bigger tiles |

Not proposed: a high-contrast outline style. It needs a new hover-edge token, and people who need
high contrast are better served by honouring the Windows contrast themes, which is separate work.

### 2.1 Metrics

Rows marked **new** do not exist yet (section 3); their Windows value is what is drawn today.

| Metric | Windows | A Compact | B Square | C Soft |
|---|---|---|---|---|
| `radius` (informative) / `item_radius` | 8 / 4 | 8 / 4 | 0 / 0 | 8 / 12 |
| `field_radius` **new** | 16 | 14 | 0 | 22 |
| `item_pad` / `user_pad` **new** | 4 / 12 | 4 / 8 | 4 / 12 | 4 / 12 |
| `gap` | 12 | 8 | 12 | 16 |
| `flyout_pad` | 4 | 2 | 1 | 8 |
| `flyout_min_w` / `flyout_max_w` | 240 / 360 | 200 / 320 | 240 / 360 | 256 / 376 |
| `start_w` / `start_h` | 642 / 726 | 516 / 560 | 626 / 726 | 608 / 720 |
| `band_h` / `footer_h` | 64 / 64 | 48 / 48 | 48 / 48 | 80 / 72 |
| `content_x` | 32 | 16 | 24 | 32 |
| `field_h` / `field_x` | 32 / 32 | 28 / 16 | 48 / 0 | 44 / 32 |
| `field_glyph` / `field_text_x` | 16 / 44 | 10 / 34 | 16 / 44 | 18 / 48 |
| `header_text` / `header_x` | 14 / 64 | 12 / 44 | 14 / 56 | 15 / 66 |
| `header_top` / `header_gap` | 34 / 20 | 20 / 12 | 24 / 16 | 24 / 18 |
| `section_gap` | 32 | 16 | 24 | 28 |
| `tile_w` / `tile_h` | 96 / 84 | 80 / 68 | 96 / 84 | 108 / 100 |
| `tile_icon` / `tile_icon_top` / `tile_label_gap` | 32 / 12 / 8 | 24 / 8 / 4 | 32 / 12 / 8 | 40 / 14 / 8 |
| Pinned columns (follows from the above) | 6 | 6 | 6 | 5 |
| `row_h` / `row_icon` / `col_pitch` | 56 / 32 / 288 | 40 / 24 / 242 | 56 / 32 / 289 | 60 / 36 / 272 |
| `list_row` / `list_icon` / `list_text_x` | 40 / 24 / 48 | 30 / 16 / 32 | 36 / 20 / 40 | 44 / 24 / 52 |
| `cell` / `cell_icon` | 40 / 16 | 32 / 16 | 40 / 16 | 40 / 16 |
| `foot_pad` / `foot_btn` / `foot_gap` | 52 / 40 / 4 | 36 / 32 / 2 | 44 / 40 / 0 | 54 / 44 / 8 |
| `avatar` / `glyph` / `chevron` | 32 / 16 / 8 | 24 / 14 / 8 | 28 / 16 / 8 | 32 / 16 / 8 |
| `body_text` / `caption_text` | 14 / 12 | 13 / 11 | 14 / 12 | 14 / 12 |
| `focus_outer` / `focus_inner` | 2 / 1 | 2 / 1 | 2 / 1 | 2 / 1 |
| `sel_pill_w` / `sel_pill_h` | 3 / 16 | 3 / 12 | 3 / 56 | 3 / 16 |
| `thumb_w` / `thumb_inset` | 2 / 4 | 2 / 3 | 2 / 0 | 4 / 4 |

- Square's search box is `band_h` tall and full width: a tinted header strip that covers the top
  divider. Its 56 selection pill is a full-height accent bar on the selected result.
- The widths are not round on purpose. Each style keeps a few DIPs of slack in the tile grid,
  because pixel rounding can otherwise drop a column (a 600 wide Soft with five 108 tiles shows
  four at 125 %).

### 2.2 Colour tokens

`#AARRGGBB` as in `popover_windows.rs`. Compact uses the Windows tables unchanged. Text,
secondary, tertiary, disabled and scroll thumb tokens are the Windows ones in every style.

| Token (dark) | Windows | B Square | C Soft |
|---|---|---|---|
| surface | `FF242424` | `FF1F1F1F` | `FF2A2A2E` |
| band | `FF1C1C1C` | `00000000` | `00000000` |
| flyout | `FF2C2C2C` | `FF1F1F1F` | `FF2A2A2E` |
| divider | `19000000` | `24FFFFFF` | `00000000` |
| border | `FF2F2F2F` | `40FFFFFF` | `14FFFFFF` |
| card / card_edge | `FF2C2C2C` / `FF202020` | `FF1F1F1F` / `24FFFFFF` | `FF2A2A2E` / `00000000` |
| hover / pressed | `0FFFFFFF` / `0AFFFFFF` | `17FFFFFF` / `10FFFFFF` | `18FFFFFF` / `10FFFFFF` |
| field / field_edge | `B31E1E1E` / `12FFFFFF` | `0AFFFFFF` / `00000000` | `14FFFFFF` / `00000000` |

| Token (light) | Windows | B Square | C Soft |
|---|---|---|---|
| surface | `FFF3F3F3` | `FFF5F5F5` | `FFFAFAFC` |
| band | `FFEEEEEE` | `00000000` | `00000000` |
| flyout | `FFF9F9F9` | `FFF5F5F5` | `FFFAFAFC` |
| divider | `0F000000` | `24000000` | `00000000` |
| border | `FFE5E5E5` | `40000000` | `14000000` |
| card / card_edge | `FFFFFFFF` / `FFE5E5E5` | `FFF5F5F5` / `24000000` | `FFFAFAFC` / `00000000` |
| hover / pressed | `09000000` / `06000000` | `14000000` / `0F000000` | `0F000000` / `0A000000` |
| field / field_edge | `B3FFFFFF` / `12000000` | `0A000000` / `00000000` | `0D000000` / `00000000` |

Resolved (dark / light):

| Role | B Square | C Soft |
|---|---|---|
| surface, band, flyout | `#1F1F1F` / `#F5F5F5` | `#2A2A2E` / `#FAFAFC` |
| divider | `#3F3F3F` / `#D2D2D2` | none |
| border | `#575757` / `#B8B8B8` | `#3B3B3E` / `#E6E6E8` |
| hover | `#333333` / `#E2E2E2` | `#3E3E42` / `#EBEBED` |
| field | `#282828` / `#EBEBEB` | `#3B3B3E` / `#EDEDEF` |

Primary and secondary text stay at 5:1 contrast or better on surface and hover in all of them.

### 2.3 Flags

| Flag | Windows | A Compact | B Square | C Soft |
|---|---|---|---|---|
| `dwm_round` | yes | yes | **no** | yes |
| `dwm_shadow` | yes | yes | yes | yes |
| `bands` | yes | yes | no | no |
| `start_centre` / `flyout_centre` | WorkArea / Anchor | same | same | same |
| `anim` | yes | yes | yes | yes |

`dwm_shadow` stays on everywhere: it is a class style, so a per-style value would need a second
window class. On Square's unrounded window expect the classic rectangular shadow, not the soft
Windows 11 one.

### 2.4 Material and colour overrides

- `theme.backdrop` Acrylic or Mica and `theme.opacity` work as today: surface and flyout become
  the tint.
- `theme.background` / `theme.foreground` replace every style's colours with ones derived from
  the override. Shapes and sizes stay, bands match the surface, and the search box gains the
  override's outline in every style.
- Bar, tooltip and system menus (context, power, account) do not follow the popover style.

## 3. Changes to the abstraction

Minimal, and none changes a Windows pixel. **Compact needs only items 1 and 2.**

1. **Style enum.** `Compact`, `Square`, `Soft` and `Other(String)`, serialised as text the way
   `StartIcon` is. An unknown value is kept through load and save, counts as clean and is drawn
   as Windows. The type stops being `Copy`; `def` takes a reference; `lenient` goes. This
   replaces popover-style.md 2.2, where an unknown value became `windows` and marked the file
   unclean. A non-string value is still unclean.
2. **Close on style change.** An open popover keeps its window size, so a change of the resolved
   style closes Start and the popup before the new config is applied.
3. **Three metrics (extension).** `field_radius` (today `field_h / 2` in `start_paint.rs`).
   `item_pad` for the tile label inset and the "Show all" padding (today `item_radius`, so
   radius 0 would leave no padding and radius 12 would squeeze labels). `user_pad` for the footer
   account button (today borrows `gap`, coupling padding to placement).
4. **Square means square (extension).** With `item_radius` 0, the focus ring, selection pill and
   scroll thumbs are drawn square too (today the ring adds its width to the radius, and pill and
   thumb round to half their width). The avatar stays a circle.
5. **Honour `dwm_round: false`.** Set `DWMWCP_DONOTROUND`, keep `WS_BORDER` off and draw a 1 px
   outline in `border`, after everything else (the alpha path already does this; the opaque
   paint needs one `FrameRect`). Windows 10, where DWM refuses rounding, keeps `WS_BORDER`.
6. **No-divider styles.** When the `divider` token has alpha 0, `divider_glass` is 0 too, and with
   colour overrides `divider` is the surface colour.

`bands`, `radius` and `flyout_centre` stay unread. Paint code still never matches on the style.

## 4. Config dropdown (unit 8)

- Page: Appearance, section "Theme", third row after Theme and Accent.
- Label: **Popover style**. Hint below: "Start menu and taskbar popups".
- Items, in order: **Windows 11**, **Compact**, **Square**, **Soft**. Only built styles are
  listed, so the row ships with the first custom style.
- Default: Windows 11. A missing field shows it, and nothing is written until the user changes a
  setting.
- Unknown value: the closed text reads `Unknown (<value>)`; it is saved unchanged unless the user
  picks another item.
- No preview picture and no per-popover choice: one style for all popovers.
- Live reload: the combo returns "changed" and the existing save writes `theme.popover_style`
  atomically. The shell's folder watch reloads; `reload::diff` sees the theme changed, closes
  open popovers when the style differs (section 3, item 2) and runs `material::apply_all`. The
  next open resolves the new style. Nothing is cached between opens, so no restart is needed.
- External edits: `theme` is already one merge unit in `merge.rs`; no change.

`widgets::combo` requires `Copy`; relax it to `Clone`.

## 5. Implementation plan

Each unit is at most about 300 changed lines and passes `cargo fmt`, `clippy`, `test` and
`build --release`. Shell units report idle CPU, working set (closed and each popover open), GDI
handles and exe size before and after.

| Unit | Title | Route | Files | Depends on | Content and tests |
|---|---|---|---|---|---|
| 8a | Style enum | Logic | `crates/core/src/popover_style.rs` (new), `popover.rs`, `lib.rs`; shell `popover.rs` and other `def` callers | None | Add `Other`, preserve `windows`; test missing, known, unknown and non-string values, clean round-trip and fallback |
| 8b | Compact and dropdown | UI | `crates/core/src/popover_compact.rs` (new), `lib.rs`, `popover.rs`; `crates/shell/src/reload.rs`; `crates/config/src/pages.rs`, `widgets.rs`; `UPDATE.md` | 8a | Add Compact, close popovers on resolved style change, add dropdown; test fit, reload diff, label order and unknown preservation |
| 8c | Shared style extensions | Logic | `crates/core/src/popover.rs`, `popover_windows.rs`; `crates/shell/src/popover.rs`, `start_paint.rs`, `start_tiles.rs`, `start_footer_layout.rs`, `popup_paint.rs` and affected paint/layout modules | 8b | Implement section 3 items 3–6; test unchanged Windows geometry and palette, padding at radii 0 and 12, and alpha-0 divider |
| 8d | Square | UI | `crates/core/src/popover_square.rs` (new), `lib.rs`, `popover.rs`; `crates/config/src/pages.rs`; `UPDATE.md` | 8c | Add Square and dropdown item; test fit, band equals surface, Windows 12 DIP gap on four edges and retained open slide/fade animation |
| 8e | Soft | UI | `crates/core/src/popover_soft.rs` (new), `lib.rs`, `popover.rs`; `crates/config/src/pages.rs`; `UPDATE.md` | 8d | Add Soft and dropdown item; test fit, five columns and no divider in either mode |

Fit checks, one test run over every style:

- `header_x == content_x + (tile_w - tile_icon) / 2` and `foot_pad + user_pad == header_x`
  (before 8c, `gap` stands in for `user_pad`).
- `tile_icon_top + tile_icon + tile_label_gap` plus two caption lines fits `tile_h`.
- `row_h` holds the larger of `row_icon` and two caption lines.
- `2 * col_pitch <= start_w - 2 * content_x`.
- The pinned column count, computed from rounded pixels, is the same at every DPI from 96 to 480.
- Primary and secondary text on surface, flyout and hover have contrast of at least 4.5.

On screen, per style: 100 %, 125 % and 150 %; dark and light; four bar edges; floating bar;
Solid, Acrylic and Mica; custom colours; keyboard focus ring and selection pill; no clipped text
in search results, tiles or flyout rows. Square also needs its outline, shadow and full-width
search box checked, with a docked bar.

Cost: one `const` table per style (under 1 KB of exe each, estimated) and nothing while closed.
Every candidate's Start window is smaller than the Windows one, so its back buffer is too
(Compact about 38 % fewer pixels). Soft holds 40 px tile icons while Start is open. Measure.

## 6. Decisions (2026-12-03, owner)

1. Build all three in order: A Compact, B Square, C Soft. Windows 11 remains the default.
2. Names and config values: Windows 11 / `windows`, Compact / `compact`, Square / `square`,
   Soft / `soft`. The existing Windows serde value is `windows` and stays unchanged.
3. Square keeps the Windows 12 DIP gap from the bar and the open slide/fade animation. Its
   corners, surfaces, outline and flat look change.
4. Soft keeps its outer corner at 8 DIPs to retain the DWM shadow.
5. High contrast is out of scope here.

## Later

- Consider supporting Windows contrast themes.
