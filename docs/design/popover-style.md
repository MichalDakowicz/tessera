# Popover style

Status: design, not built. Covers every tessera popover: the Start menu, the group popup, the
overflow ("…") popup and future flyouts (tray overflow, an account menu, a custom power menu).
The base style, `windows`, reproduces the Windows 11 popovers. Other styles plug in later
through the same types (section 2.6).

Rules this design keeps (CLAUDE.md, PERF.md): GDI and GDI+ only, no toolkit; nothing resident
while a popover is closed; no new timer or thread; colours come from a palette, never raw hex in
paint code; schema changes go in `crates/core` first and stay backwards compatible.

## 1. The Windows 11 look

Measured from two reference screenshots (dark mode, 125 % scale, transparency effects off) and
checked against the Fluent / WinUI guidance. All sizes are DIPs at 100 % (px at 96 dpi). At 125 %,
multiply by 1.25: 8 → 10 px, 32 → 40 px, 642 → 802 px.

Sources:

- Geometry and corner radii: https://learn.microsoft.com/windows/apps/design/signature-experiences/geometry
- Rounded corners in Win32 (`DWMWA_WINDOW_CORNER_PREFERENCE`): https://learn.microsoft.com/windows/apps/desktop/modernize/ui/apply-rounded-corners
- DWM attributes (`DWMWA_BORDER_COLOR`, `DWMWA_SYSTEMBACKDROP_TYPE`): https://learn.microsoft.com/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute
- Materials (Acrylic for transient surfaces, Mica for long-lived ones): https://learn.microsoft.com/windows/apps/design/signature-experiences/materials and https://learn.microsoft.com/windows/apps/design/style/acrylic
- Layering and elevation (flyout shadow): https://learn.microsoft.com/windows/apps/design/signature-experiences/layering
- Type ramp: https://learn.microsoft.com/windows/apps/design/signature-experiences/typography and https://learn.microsoft.com/windows/apps/design/style/typography
- Colour roles: https://learn.microsoft.com/windows/apps/design/signature-experiences/color
- Icon font: https://learn.microsoft.com/windows/apps/design/style/segoe-fluent-icons-font
- Spacing: https://learn.microsoft.com/windows/apps/design/style/spacing
- Motion: https://learn.microsoft.com/windows/apps/design/motion/timing-and-easing
- Token values: `Common_themeresources_any.xaml` in microsoft/microsoft-ui-xaml (dark and light
  dictionaries for `TextFillColor*`, `SubtleFillColor*`, `ControlFillColor*`, `SolidBackgroundFillColor*`,
  `AcrylicBackgroundFillColorDefault`).

Token notation: `#AARRGGBB` is a Fluent token with alpha; GDI has no per-fill alpha, so the
resolver pre-blends each token over the surface it sits on (section 2.3). Measured values are
the pre-blended result on screen; where a measured value matches a token blend, the token is
named.

### 1.1 Frame (every popover)

| Property | Windows 11 | Notes |
|---|---|---|
| Corner radius | 8 | "Overlay" radius for top-level popovers and flyouts. Controls inside use 4. Measured 10 px at 125 %. |
| Border | 1 px, dark `#2F2F2F` on screen; light ≈ `#E5E5E5` (to verify) | Drawn by DWM around a rounded window. Measured on the Start frame. The tray flyout's border is not distinguishable from its fill. |
| Shadow | Soft, about 32 elevation, offset down, not visible against a black desktop | Reproduce with the DWM shadow, not by drawing (1.10). |
| Gap to the bar | 12 | Measured 16 px ≈ 12.8 DIP between the tray flyout and the taskbar top. Same gap from the screen edge when the popover would otherwise touch it. |

### 1.2 Surfaces

Transparency effects are off on the reference PC, so Windows shows its solid fallbacks. The base
style draws these solids. Acrylic / Mica stay an opt-in through the existing `theme.backdrop`
(section 2.5).

| Role | Dark (measured) | Light (derived, verify) | Token |
|---|---|---|---|
| Start body | `#242424` | `#F3F3F3` | Start's own; between `SolidBackgroundFillColorBase` and `…Tertiary` |
| Start search band and footer | `#1C1C1C` | `#EEEEEE` | `SolidBackgroundFillColorSecondary` |
| Band divider (1 px) | `#191919` | `#E0E0E0` | `CardStrokeColorDefault` dark `#19000000`, light `#0F000000` |
| Flyout fill (tray overflow, group, overflow, menus) | `#2C2C2C` | `#F9F9F9` | `AcrylicBackgroundFillColorDefault` fallback |
| Card (All-apps category) | `#2C2C2C`, 1 px edge `#202020` | `#FFFFFF`, edge `#E5E5E5` | `CardBackgroundFillColorDefault`-like |

### 1.3 Text

Font: Segoe UI Variable (GDI named instance "Segoe UI Variable Text"; weight 600 for Semibold),
falling back to "Segoe UI" when the face is missing (Windows 10).

| Use | Size / weight | Dark colour | Token |
|---|---|---|---|
| Section header ("Pinned", "Recommended", "All") | 14 Semibold | `#FFFFFF` | Body Strong, `TextFillColorPrimary` |
| Tile label, list title, footer user name | 12 Regular | `#FFFFFF` | Caption, `TextFillColorPrimary` |
| List secondary line ("Recently added", a date) | 12 Regular | `#CDCDCD` on `#242424` (brightest measured pixel `#D0D0D0`) | `TextFillColorSecondary` dark `#C5FFFFFF`, light `#9E000000` |
| Search placeholder | 14 Regular | `#959595` on `#1D1D1D` | `TextFillColorTertiary` dark `#87FFFFFF`, light `#72000000` |
| Section action ("Show all ›", "View: Category ⌄") | 12–14 Regular, glyph 8 | `#FFFFFF` | measured between Caption and Body; confirm side by side |
| Flyout list text (group, overflow) | 14 Regular | `#FFFFFF` | Body, as in `MenuFlyout` |
| Disabled | — | `#5DFFFFFF` / `#5C000000` | `TextFillColorDisabled` |

Light primary text is `#E4000000`.

### 1.4 Glyphs

Segoe Fluent Icons, falling back to Segoe MDL2 Assets (the in-flight `start_footer::glyph_font`
already does this).

| Glyph | Code point | Size |
|---|---|---|
| Search | `E721` | 16, in the pill (Windows uses a colour search logo; the monochrome glyph is the closest that needs no bitmap) |
| Power | `E7E8` | 16 (measured 20 px) |
| Settings | `E713` | 16 |
| Chevron right ("Show all") | `E76C` | 8 |
| Chevron down ("View ⌄") | `E70D` | 8 |
| Overflow chevron up / down | `E70E` / `E70D` | 16 font, about 10 visible |
| User placeholder | `E77B` | 16 inside the 32 avatar circle |

### 1.5 Start menu geometry (measured)

| Part | Value |
|---|---|
| Outer size | 642 × 726 (802 × 908 px), clamped to the work area minus 2 × 12 |
| Search band | 64 tall incl. its 1 px divider, colour `band` |
| Search pill | 32 tall, radius 16, 1 px stroke `#2C2C2C` (`ControlStrokeColorDefault` `#12FFFFFF`), fill `#1D1D1D` (`ControlFillColorInputActive` `#B31E1E1E`), vertically centred in the band |
| Pill inset | 32 left; 32 right (Windows leaves 64 right for its phone-link button, which tessera does not have) |
| Search glyph | 16, 16 from the pill's left |
| Placeholder / edit text | starts 44 from the pill's left, Body 14, tertiary colour |
| Content inset | 32 left and right, for the tile grid and the list columns |
| Section header | text left at 64 (lines up with the first tile's icon), ink top 34 below the band |
| Header to first tile | 20 |
| Pinned grid | 6 columns, cell 96 × 84, no gap (6 × 96 = 576 = 642 − 2 × 32 − 2) |
| Tile | icon 32 at 12 from the cell top, centred; label Caption 12, 8 below the icon, centred, up to 2 lines, end ellipsis |
| Recommended list | 2 columns, column pitch 288; row 56; icon 32; title and secondary line Caption 12, stacked and centred on the icon |
| Section spacing | about 32 between the last row of one section and the next header |
| All-apps category cards | about 154 wide, pitch 178, radius 8 |
| Footer | 64 tall incl. 1 px divider, colour `band` |
| Footer padding | 52 left and right |
| User button | 40 tall, radius 4: 12 pad, avatar 32 circle, 12 gap, name Caption 12, 12 pad |
| Power button | 40 × 40, radius 4, glyph centred (glyph centre 72 from the right edge) |
| Extra footer buttons (Windows "Start folders": Settings, Explorer, …) | 40 × 40 each, left of power, 4 apart |

### 1.6 Flyout geometry (tray overflow, measured; applies to group and overflow popups)

| Part | Value |
|---|---|
| Padding | 4 all round |
| Icon grid (tray) | cells 40 × 40, icon 16 centred; panel 5 × 40 + 8 = 208 wide |
| List rows (group, overflow) | 40 tall, inset 4 from the panel edge, icon 24 at 12 from the row left, text Body 14 at 12 after the icon. Windows has no exact analogue (the closest are jump lists and `MenuFlyout`); these follow `MenuFlyout` with a 24 icon |
| Width (group, overflow) | at least 240, grown to fit the widest row text up to 360, past which text ends in an ellipsis; measured once per open |
| Placement | centred on the anchor button along the bar, 12 from the visible bar (not its reservation, which a floating bar sits inside) |

### 1.7 States

| State | Windows | Dark on `#242424` | Light on `#F3F3F3` |
|---|---|---|---|
| Hover (tile, row, footer button) | rounded 4 fill, `SubtleFillColorSecondary` `#0FFFFFFF` / `#09000000` | `#313131` | `#EAEAEA` |
| Pressed | `SubtleFillColorTertiary` `#0AFFFFFF` / `#06000000` | `#2D2D2D` | `#EDEDED` |
| Selected list item | hover fill plus a 3 × 16 accent pill, radius 1.5, at the row's left | | |
| Keyboard focus | Fluent focus visual: 2 px outer ring `TextFillColorPrimary`, 1 px inner ring of the surface colour, outside the item, radius item + 2 | `#FFFFFF` / `#242424` | `#000000` / `#F3F3F3` |
| Taskbar button hover (chevron) | rounded 4, `ControlFillColorSecondary` `#15FFFFFF`, 1 px lighter top edge | `#2F2F2F` on `#1C1C1C` | bar work, listed for the tray |

Hover fills on `#2C2C2C` flyouts blend over that surface instead (`#383838` dark).

### 1.8 Scrollbar

Fluent overlay scrollbar: a 2 wide rounded thumb, 4 from the right edge, `ControlStrongFillColorDefault`
(`#8BFFFFFF` dark, `#72000000` light), shown only while the content overflows. Windows widens it to
6 with arrows on hover; the base style keeps the 2 px thumb (no extra hover state, no timer).
Start's pinned grid pages instead of scrolling in Windows; tessera does not page yet.

### 1.9 Open and close animation

Windows slides Start up from the bar by about 1/3 of its height and fades it in, roughly 250 ms
with a decelerate curve (`cubic-bezier(0,0,0,1)`, the "fast out, slow in" timing on the Motion
page); flyouts slide about 50 px and fade in about 167 ms; close is a quicker fade.

Decision for the base style: slide + fade over roughly 167 ms (`anim: true`), using a
short-lived timer that stops when the animation ends. Respect the Windows animation setting:
query `SystemParametersInfo` with `SPI_GETCLIENTAREAANIMATION`; when off, do not animate.

### 1.10 What DWM gives for free

On Windows 11 (build 22000+), for a `WS_POPUP` window that is not layered:

- `DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND)` clips to the 8 DIP radius
  at the window's DPI and draws a 1 px border.
- `DWMWA_BORDER_COLOR` sets that border colour (`#2F2F2F` dark).
- `CS_DROPSHADOW` on the window class gives the shadow; with rounding on, DWM draws it as the soft
  Windows 11 shadow that follows the corners (as Win32 context menus get). It follows the user's
  "Show shadows under windows" setting, which is the Windows behaviour. If a test shows no shadow,
  the fallback is a 1 px `DwmExtendFrameIntoClientArea` margin, which tessera's glass path already
  sets.

All of this costs no memory or drawing in tessera. On Windows 10 the attribute call fails: keep
square corners and `WS_BORDER`, as today.

### 1.11 Placement on every edge

Windows only has a bottom taskbar; the other edges mirror it.

- **Start**, bar alignment Center: centred on the monitor's work area along the bar (not on the
  Start button), 12 from the bar. Alignment Left: 12 from the work area's start, 12 from the bar.
  Left / Right bars: same rule along the vertical axis (Left alignment = 12 from the top).
- **Flyouts** (group, overflow, tray, future): centred on the anchor button along the bar, 12 from
  the bar.
- Always clamped to the work area inset by 12. Because the bar is an app bar, the work area's
  edge on the bar side is the bar's inner edge, so "12 from the bar" is `work.bottom − 12 − h` on a
  bottom bar.

## 2. The style abstraction

### 2.1 What a popover style is

Three parts, all plain data:

1. **Metrics** in DIPs (section 1.5 to 1.8): one `const` table per style.
2. **Palette roles**: Fluent-style tokens with alpha, one table for dark and one for light, per style.
3. **Flags**: DWM rounding, DWM shadow, tinted bands, centring rule, animation.

It is **resolved once per open** (and again on a theme or DPI change while open) into a `Copy`
struct of pixel metrics and opaque 0xRRGGBB colours. Paint code reads fields; it does not scale,
blend or allocate. The fonts the style names are created at open and deleted at close with the
rest of the popover's resources.

### 2.2 Core types (`crates/core/src/popover.rs`, pure, unit tested)

```rust
use serde::{Deserialize, Serialize};

/// Which popover style tessera draws. One value today; more variants are added without
/// renaming this one. Unknown values (a newer config read by an older shell) load as `Windows`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PopoverStyle {
    #[default]
    Windows,
}

/// A colour token: 0xAARRGGBB, the alpha applying over the surface it is drawn on.
pub type Token = u32;

/// Colour roles of one style in one mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopoverTokens {
    pub surface: Token,       // Start body
    pub band: Token,          // Start search band and footer
    pub flyout: Token,        // group, overflow, tray, menus
    pub divider: Token,
    pub border: Token,        // DWM border
    pub card: Token,
    pub card_edge: Token,
    pub text: Token,
    pub text_secondary: Token,
    pub text_tertiary: Token,
    pub text_disabled: Token,
    pub hover: Token,
    pub pressed: Token,
    pub field: Token,
    pub field_edge: Token,
    pub scroll_thumb: Token,
}

/// Sizes in DIPs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopoverMetrics {
    pub radius: u16, pub item_radius: u16, pub gap: u16, pub flyout_pad: u16,
    pub flyout_min_w: u16, pub flyout_max_w: u16,
    pub start_w: u16, pub start_h: u16, pub band_h: u16, pub footer_h: u16, pub content_x: u16,
    pub field_h: u16, pub field_x: u16, pub field_glyph: u16, pub field_text_x: u16,
    pub header_text: u16, pub header_x: u16, pub header_top: u16, pub header_gap: u16, pub section_gap: u16,
    pub tile_w: u16, pub tile_h: u16, pub tile_icon: u16, pub tile_icon_top: u16, pub tile_label_gap: u16,
    pub row_h: u16, pub row_icon: u16, pub col_pitch: u16,
    pub list_row: u16, pub list_icon: u16, pub list_text_x: u16,
    pub cell: u16, pub cell_icon: u16,
    pub foot_pad: u16, pub foot_btn: u16, pub foot_gap: u16, pub avatar: u16,
    pub glyph: u16, pub body_text: u16, pub caption_text: u16,
    pub focus_outer: u16, pub focus_inner: u16, pub sel_pill_w: u16, pub sel_pill_h: u16,
    pub thumb_w: u16, pub thumb_inset: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Centre { WorkArea, Anchor }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopoverFlags {
    pub dwm_round: bool,
    pub dwm_shadow: bool,
    pub bands: bool,          // tint the Start search band and footer
    pub start_centre: Centre, // Start with a centred bar
    pub flyout_centre: Centre,
    pub anim: bool,           // true for Windows (section 1.9)
}

pub struct PopoverDef {
    pub metrics: PopoverMetrics,
    pub dark: PopoverTokens,
    pub light: PopoverTokens,
    pub flags: PopoverFlags,
}

pub const WINDOWS: PopoverDef = PopoverDef { /* the values in section 1 */ };

pub fn def(style: PopoverStyle) -> &'static PopoverDef { match style { PopoverStyle::Windows => &WINDOWS } }

/// Opaque colours, every token blended over its surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopoverPalette {
    pub surface: u32, pub band: u32, pub flyout: u32, pub divider: u32, pub border: u32,
    pub card: u32, pub card_edge: u32,
    pub text: u32, pub text_secondary: u32, pub text_tertiary: u32, pub text_disabled: u32,
    pub hover: u32, pub pressed: u32,            // over `surface`
    pub flyout_hover: u32, pub flyout_pressed: u32, // over `flyout`
    pub band_hover: u32,                          // footer buttons, over `band`
    pub field: u32, pub field_edge: u32, pub field_text_tertiary: u32,
    pub scroll_thumb: u32, pub accent: u32,
    pub focus_outer: u32,
}

/// `token` (0xAARRGGBB) over the opaque `bg` (0xRRGGBB), rounded per channel.
pub fn over(token: Token, bg: u32) -> u32;

/// Resolve `theme.popover_style` for the current mode and accent. `theme.background` /
/// `theme.foreground` overrides keep their present meaning: when set, the roles derive from
/// them with `mix` as `Palette::menu_*` do today, so existing configs look the same.
pub fn popover_palette(theme: &Theme, dark: bool, accent: u32) -> PopoverPalette;
```

Schema: one field on the existing `Theme` (the config app's Appearance page edits `theme`; there
is no `appearance` object, and adding one would split the theme in two):

```rust
// crates/core/src/theme.rs, inside `Theme` (already #[serde(default)])
#[serde(deserialize_with = "popover::lenient")]
pub popover_style: PopoverStyle,
```

```json
{ "theme": { "popover_style": "windows" }, "start": { "show_account": true } }
```

The root `start` section controls Start menu options. `show_account` defaults to `true` and
controls whether the account is shown in the footer.

A missing field gives `Windows` (struct-level `#[serde(default)]`). `lenient` maps an unknown
string to `Windows` instead of failing the whole file, so a newer config never resets an older
shell to defaults. Adding a variant later is additive.

Tests in core: `over` on known pairs (`#C5FFFFFF` over `#242424` = `#CDCDCD`; `#87FFFFFF` over
`#1D1D1D` = `#959595`; `#19000000` over `#1C1C1C` = `#191919`); defaults; missing field; unknown
value; overrides still derive through `mix`.

### 2.3 Shell types (`crates/shell/src/popover.rs`)

```rust
/// One resolved style: pixel metrics at the popover's DPI, opaque colours, flags.
/// `Copy`, about 300 bytes, held by the open popover; never allocated in paint.
#[derive(Clone, Copy)]
pub(crate) struct Style {
    pub m: Px,                 // every PopoverMetrics field as i32 px
    pub c: PopoverPalette,     // 0xRRGGBB, converted with theme::rgb at the GDI call
    pub f: PopoverFlags,
}

pub(crate) fn resolve(s: &State) -> Style;   // def(theme.popover_style) + dpi + palette

/// Fonts a popover draws with, created on open and deleted on close.
pub(crate) struct Fonts { pub body: HFONT, pub caption: HFONT, pub strong: HFONT, pub glyph: HFONT }
impl Fonts { pub unsafe fn new(m: &Px, alpha: bool) -> Fonts; }
impl Drop for Fonts { /* DeleteObject each */ }

/// DWM frame: corner preference, border colour; false when the system refused (Windows 10).
pub(crate) unsafe fn frame(hwnd: HWND, st: &Style) -> bool;

/// Pure placement, unit tested on every edge.
pub(crate) enum Kind { Start(Anchor), Flyout }
pub(crate) fn place(kind: Kind, edge: Edge, work: RECT, button: RECT, w: i32, h: i32, gap: i32) -> RECT;
```

Scaling: `px = (dip * dpi + 48) / 96` (rounded, unlike `sc`, so 642 at 125 % is 803 and 8 at
150 % is 12). The DPI is the bar's (`State::dpi`, or the monitor DPI from `fix/bar-robustness`'s
`dpi.rs` once merged). A DPI change while a popover is open closes it; the next open resolves again.

Colours: `popover_palette` returns opaque colours, so paint keeps using plain `fill` /
`logo::fill_round`. On the glass path the background pass colour still comes from
`frame.bg(pass, …)`; hover and pressed fills stay opaque (as today).

### 2.4 How each popover consumes it

| Popover | Uses |
|---|---|
| Start | `start_w/h`, bands, field, headers, tiles, rows, footer, focus, `surface`/`band` colours, all four fonts |
| Group popup | `flyout` fill, `flyout_pad`, `list_*`, `item_radius`, hover/pressed over flyout, `body` font, `flyout_centre` |
| Overflow popup | as group, plus `thumb_*` when it scrolls |
| Tray flyout (future) | `cell`, `cell_icon`, `flyout_pad`, flyout colours |
| Account / power menu (future, optional) | `list_*` without icons, `body` font |

Every one goes through `popover::frame` after `CreateWindowExW`, and its class is registered with
`CS_DROPSHADOW` when `f.dwm_shadow`.

### 2.5 Interplay with the existing material

`material.rs` keeps backdrop and opacity. Two changes for popovers:

- `set_backdrop` sets `DWMWCP_ROUND` for popovers when `f.dwm_round` (today it rounds only the
  floating bar), and `border()` drops `WS_BORDER` when the corner preference was accepted,
  setting `DWMWA_BORDER_COLOR` instead.
- `material::spec` for popovers returns `round: None` when DWM rounds, so `alpha.rs` does not draw
  a square outline inside a rounded window.

With `theme.backdrop` Acrylic or Mica the style's `surface`, `band` and `flyout` become the tint
over the material, at the existing opacity rule; the Windows look with transparency on.

### 2.6 Adding a second style

1. Core: add a variant to `PopoverStyle` and a `const` `PopoverDef`; extend `def`. Tests for its
   palette.
2. Shell: nothing, unless the style needs a behaviour the flags do not cover; then add a flag
   (default = Windows behaviour) rather than a `match` on the style in paint code.
3. Config app: a "Popover style" dropdown on Appearance (only shown once there are two variants).

Paint code never matches on the style; it reads metrics, colours and flags.

## 3. Gaps: tessera today vs the Windows base

Main is `feat/bar-material`; in-flight branches are named where their files differ.

| # | Area | Today | Windows base | Where |
|---|---|---|---|---|
| 1 | Schema | no style field | `theme.popover_style` | `crates/core/src/theme.rs`, new `crates/core/src/popover.rs` |
| 2 | Colours | `Palette::menu_bg` `#202020`, `menu_text_dim` `#A0A0A0`, `menu_hover` `#404040`, `menu_sel` `#383838`, outline `face_edge` `#363636` | section 1.2 / 1.7 roles | `crates/core/src/palette.rs` (menu_* kept until unused) |
| 3 | Corners | square; popups round only on the glass path with radius 0 | DWM 8 | `material.rs` `set_backdrop`, `spec`, `border` |
| 4 | Shadow | none (`WS_BORDER` only) | DWM soft shadow | class registration in `main.rs` (popup class) and `start.rs::register` (`CS_DROPSHADOW`) |
| 5 | Fonts | one 12 DIP Segoe UI (`main.rs` `make_font`) for everything | Segoe UI Variable 12 / 14 / 14 Semibold + icon font | new `popover::fonts::Fonts`; reuse `start_footer::glyph_font` and `face_is` (feat/start-menu) |
| 6 | Start size | 560 × 660 | 642 × 726 | `start_open.rs::create` |
| 7 | Start placement | aligned to the Start button, no gap; Center centres on the button | 12 gap; Center centres on the work area | `start_layout.rs::menu_rect` (feat/start-menu) → `popover::placement::place` |
| 8 | Search band | none: field on the body colour | 64 band, `band` colour, 1 px divider | `start_paint.rs::paint`, `start_layout.rs::metrics` |
| 9 | Search field | 36 tall square box, outline `face_edge`, no glyph, edit at 10 px | 32 pill radius 16, `field`/`field_edge`, glyph `E721` at 16, text at 44, placeholder tertiary | `start_paint.rs`, `start_layout.rs::field_rect` / `edit_pos`, `start.rs::field_bg`, `start_edit.rs::hint` |
| 10 | Section headers | none | "Pinned" 14 Semibold at x 64 | `start_paint.rs` |
| 11 | Tiles | 104 × 92, square hover `menu_sel`, accent bar for selection | 96 × 84, icon 32, Caption label (2 lines), rounded 4 hover, focus ring | `start_layout.rs::metrics` / `tile_rect`, `start_paint.rs` |
| 12 | Search rows | 52 tall, icon 28, accent bar, sub-line "App · path" in `menu_text_dim` | 56, icon 32, title + secondary Caption, rounded 4 hover, focus ring | `start_paint.rs` rows, `start_layout.rs::row_rect` |
| 13 | Footer | `menu_bg` with a `face_edge` line; gear + "Settings" left, power right; selection = accent underline | `band` fill, `divider` line; avatar + name left; gear left of power; focus ring | `start_footer.rs::paint` / `foot_rect` (feat/start-menu) |
| 14 | Power menu | system `TrackPopupMenuEx`: Lock, Sign out, Sleep, Restart, Shut down | Windows: Sleep, Shut down, Restart in the power menu; Lock and Sign out in the account menu | `start_power.rs` (feat/start-menu) |
| 15 | Group popup | 240 / 300 wide, rows 36, icon 24, pad 4, full-width square hover, 12 DIP text, left edge on the button, no gap | rows 40, inset 4, rounded 4 hover, Body 14, centred on the button, 12 gap | `popup.rs` (main) → `popup_open.rs`, `popup_paint.rs`, `popup_rows.rs::place` (feat/bar-labels) |
| 16 | Overflow popup | same as group, scrolls with the wheel, no scroll indicator | as group + 2 px thumb | `popup_paint.rs`, `popup_rows.rs` (feat/bar-labels) |
| 17 | Empty group text | primary colour, 12 DIP | `text_secondary`, Body 14 | `popup_paint.rs` |
| 18 | Retheme | `popup::repaint`, `start::retheme` repaint with the new `Palette` | also re-resolve `Style` | `theme.rs::retheme` |
| 19 | Animation | none | slide and fade on open, quicker fade on close | unit 7 (1.9) |

## 4. Implementation plan

Order matters because three branches are open on the same files. Units 1 and 2 touch no file the
in-flight branches change in conflicting ways; units 3 to 5 wait for their branch to merge.
Every unit: `cargo fmt`, `clippy`, `test`, `build --release`; shell units report idle CPU,
working set (bar only and with the popover open), GDI handle count and exe size before and after.

### Unit 1 — core schema and palette (`feat/popover-style`, scope `core`)

- Files: new `crates/core/src/popover.rs`; `theme.rs` (field + default); `lib.rs` (module, re-exports).
- Content: `PopoverStyle`, `lenient`, `PopoverTokens`, `PopoverMetrics`, `PopoverFlags`, `WINDOWS`,
  `def`, `over`, `PopoverPalette`, `popover_palette`.
- Accept: tests in 2.2 pass; an existing `config.json` without the field loads unchanged and saves
  with `"popover_style": "windows"`; a file with `"popover_style": "glass"` loads as Windows with
  no reset; the config app builds and round-trips.
- Perf: none at runtime (const data, not yet read by the shell). Exe +< 2 KB.

### Unit 2 — shell style resolver, DWM frame, placement (`feat/popover-style`, scope `taskbar`)

- Files: new `crates/shell/src/popover.rs` and its helper modules, registered in `main.rs`.
- Content: `Style`, `Px`, `resolve`, `Fonts`, `frame`, `place` with tests for all four edges and
  both Start alignments, the 12 gap and the clamp.
- Accept: style resolution and placement tests pass.
- Integration moves to units 3 and 4 for `CS_DROPSHADOW` class registration, material
  backdrops and retheme. In those units, check the 8 DIP corners, DWM border colour and soft
  shadow at 100 % and 125 %, verify Solid, Acrylic and Mica, and keep `WS_BORDER` when DWM
  refuses rounding on Windows 10. Crop screenshots to the popover and delete them afterwards.
- Perf: no handle while closed; open adds nothing yet (fonts come in units 3 and 4). Exe +< 4 KB.

### Unit 3 — group and overflow popup restyle (after `feat/bar-labels` merges; scope `taskbar`)

- Files: `popup_open.rs` (size from `Style`, `place` with `Kind::Flyout`), `popup_paint.rs`
  (flyout fill, inset rounded hover via `logo::fill_round`, Body font, secondary empty text, thumb),
  `popup_rows.rs` (`place` replaced by `popover::placement::place`; row and pad from `Style`).
- Accept: popup centred on its button, 12 above a bottom bar (and mirrored on the other three
  edges), rows 40, hover rounded and inset, text 14, overflow thumb only when it scrolls; wheel
  scrolling unchanged; existing popup tests updated, new placement tests pass.
- Perf: +2 fonts while open (body, glyph), freed on close; GDI count back to baseline after close.
  GDI+ rounded hover only for the hovered row, one per paint.

### Unit 4 — Start menu restyle (after `feat/start-menu` merges; scope `start`)

- First a `chore(start)` commit if any touched file is past about 200 lines (`start_paint.rs`
  will be): split header/tiles/rows painting into `start_tiles.rs`.
- Files: `start_open.rs` (642 × 726, `place` with `Kind::Start`, fonts into `Start`),
  `start_layout.rs` (metrics from `Style`; band, field, header, tile and row rects),
  `start_paint.rs` (band, divider, pill, glyph, "Pinned" header, tiles, rows, focus ring),
  `start_edit.rs` (placeholder colour and edit position), `start.rs` (`field_bg` from `Style`).
- Accept: side-by-side with the Windows Start at 125 % dark: frame, band, pill, header and tile
  positions within 1 px of section 1.5; light mode checked; keyboard focus ring visible on tiles,
  rows and footer; typing, IME and the glass alpha path still work (existing `start_edit` tests);
  layout maths has unit tests (tile and row rects, header position).
- Perf: Start open adds 3 fonts (caption, body, strong; glyph already exists); freed on close.
  Menu-open working set stays < 40 MB, first frame < 50 ms.

### Unit 5 — Windows footer (after unit 4; scope `start`)

- Files: `start_footer.rs` (layout per 1.5: user button left, gear and power right), new
  `start_user.rs` (display name via `GetUserNameExW(NameDisplay)`, falling back to `GetUserNameW`;
  avatar from the account picture path under
  `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\<SID>` (`Image40`/`Image48`), loaded
  with GDI+ and clipped to a circle once per open; `E77B` placeholder when missing),
  `start_power.rs` (power: Sleep, Shut down, Restart; account menu from the user button: Lock,
  Sign out, and "tessera settings" if the user prefers it there).
- Settings placement: a 40 × 40 gear immediately left of power. This is the Windows-faithful spot:
  Windows 11 places Settings, File Explorer and other "Start folders" as icons next to the power
  button (Settings → Personalization → Start → Folders). The in-flight "Settings" text button on the
  left moves there; its label becomes the tooltip.
- Accept: avatar and name render (and the placeholder when the picture is missing); each footer
  button has hover, pressed and focus states; Tab / arrow keys reach all three; power and account
  menu actions unchanged in behaviour (confirmations kept).
- Perf: one 32 DIP avatar DIB (about 6 KB at 125 %) and one registry read per open, freed on close.
  No change while closed.

### Unit 6 — optional, user decision: Recommended and All sections

Built (`feat/popover-sections`): Pinned shows two tile rows until "Show all" (then "Show less");
Recommended lists up to six recent files from `%APPDATA%\Microsoft\Windows\Recent` in two
columns (name over "2h ago", "Yesterday", the weekday or the locale date), read on the Start scan
thread and hidden when Windows' "Show recently opened items" (`Start_TrackDocs`) is off; All lists
installed apps A to Z under letter headers (tessera has no app category data, so no category
cards and no "View" switch). The three sections scroll together with a 2 px thumb. Newly installed
apps ("Recently added") are not recommended yet.

Recent files are listed only when the shortcut's stored target and its resolved target are both
existing files on a local fixed drive with no redirecting reparse point (symbolic link, junction,
mount point or any other non-cloud tag) on the file or any folder above it; launching checks the
same attributes again without opening the file. OneDrive files are kept: their placeholders are
cloud reparse points (`IO_REPARSE_TAG_CLOUD` and `_1` to `_F`), the one tag allowed, read from the
parent folder's directory entry (`FindFirstFileExW`, `dwReserved0`) so the file is not opened.
A cloud file is never opened by the scan: its icon comes from its extension alone
(`SHGetFileInfoW` with `SHGFI_USEFILEATTRIBUTES`), so listing it downloads nothing; opening it
from Recommended goes through `ShellExecuteW` like any file, which may download it. Shortcuts are resolved with `SLR_NOSEARCH | SLR_NOTRACK`, so a
file that was moved or renamed since it was opened is dropped, not recovered: finding it would
mean searching drives or asking the link tracking service, which could reach a share.

Windows shows "Recommended" (recent files and new apps) and "All" (category cards or a list).
tessera has no recent-file source today; "All" could reuse the app index the search scan already
builds. Each is its own unit with its own perf budget (the index is built on open already; recent
files would need a read of the user's Recent folder on open).

### Unit 7 — open and close animation

Open with a roughly 167 ms slide and fade (`anim: true`). Close with a shorter fade and
zero travel. Stop the timer when either animation ends. Query `SystemParametersInfo` with
`SPI_GETCLIENTAREAANIMATION` and skip both animations when the setting is off.

Built (`feat/popover-animation`): open slides 40 DIP from the bar on any edge with the decelerate
curve and a linear fade over 167 ms; close fades in place over 100 ms (from the current opacity
when an open is cut short). The window is layered only while it animates and faded with one
constant alpha plus a `SetWindowPos` move per frame, so no frame repaints the content; one repaint
follows when the layered style comes off (`popover/motion.rs`). While opening, input works as
usual (the content moves with the window); while closing, the window is click-through and takes
no keys. Closes for geometry, reload or a replacing popup stay instant.

### Unit 8 — config app (when a second style exists; scope `config`)

Dropdown on the Appearance page writing `theme.popover_style`.

## 5. Open questions

1. Footer: show the Windows user avatar and display name, or keep the footer to buttons only?
2. Settings entry: gear left of power (recommended), or inside the power / account menu?
3. Recommended and All sections: in scope now, later, or never?
4. Animation: keep none (recommended) or add the 167 ms slide?
5. Start centred on the screen when the bar is centred (Windows), instead of on the Start button?
6. Group popup text at 14 (Windows flyout) or keep 12 (matches the bar)?
7. A light-mode screenshot of the Windows Start and a flyout would let the light column of 1.2 be
   measured instead of derived.

## Decisions (user, 2026-11-27)

- Footer: account picture and display name on the left by default, with a setting to hide them; clicking opens Lock / Sign out.
- Settings: a gear icon just left of the power button.
- Recommended and All sections: in scope now (recent items from the user's Windows Recent folder, read off the UI thread).
- Open with a slide and fade (~167 ms) and close with a shorter fade in place. Run the timer
  only while animating and respect the system animation setting.
- Defaults chosen by the orchestrator: when the bar is centred, Start is centred on the screen like Windows; group/overflow popup text uses the Windows flyout size (14).
