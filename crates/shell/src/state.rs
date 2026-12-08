//! Shell state: the bar's windows, pins and buttons, and the `STATE` thread local that holds
//! them. Everything is read and written on the main thread only.

use std::cell::RefCell;

use tessera_core::{Config, Palette};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::HFONT;
use windows::Win32::UI::WindowsAndMessaging::HICON;

use crate::popup_look::Look;
use crate::status_layout::StatusItem;
use crate::{bar_layout, focus, grid_projection, logo, pointer, popup_grid, popup_more, popup_prepare, popup_rows};
use crate::{status_font, status_glyph};

pub(crate) struct Win {
    pub(crate) hwnd: HWND,
    pub(crate) title: String,
    /// Lowercase exe file name, used to group windows under a pinned slot.
    pub(crate) exe: String,
    pub(crate) icon: HICON,
    /// Shell image at the drawn size, preferred over `icon` on the bar.
    pub(crate) img: Option<logo::Img>,
    pub(crate) aumid: Option<String>,
    /// Full path of the exe, used to pin the window.
    pub(crate) path: String,
    /// Width of `title` in the bar font, px; sizes a titled button on a vertical bar.
    pub(crate) title_px: i32,
}

pub(crate) struct Pin {
    pub(crate) label: String,
    pub(crate) target: Option<String>,
    pub(crate) exe: String,
    pub(crate) icon: HICON,
    /// Shell image at the drawn size, preferred over `icon` on the bar.
    pub(crate) img: Option<logo::Img>,
    /// AppUserModelID, for packaged apps whose exe is not what runs.
    pub(crate) aumid: Option<String>,
    /// Index in the "Pinned" grid when tessera owns this pin.
    pub(crate) local: Option<usize>,
    /// Taken from the Windows taskbar, so read only here.
    pub(crate) synced: bool,
    /// Group slots only: items shown in the popup.
    pub(crate) items: Vec<Pin>,
    /// A folder set to show its contents: a click opens its page rather than File Explorer.
    pub(crate) contents: bool,
}

pub(crate) struct State {
    pub(crate) cfg: Config,
    /// Colours resolved from `cfg.theme`, the Windows theme and accent.
    pub(crate) pal: Palette,
    pub(crate) pins: Vec<Pin>,
    pub(crate) pins_generation: u64,
    pub(crate) adjacent_grids: grid_projection::GridProjection,
    pub(crate) grid_icon: Option<grid_projection::GridIcon>,
    /// Tiles of the Start menu grids, with groups flattened.
    pub(crate) start_tiles: Vec<Pin>,
    pub(crate) wins: Vec<Win>,
    pub(crate) active: HWND,
    pub(crate) layout_cache: RefCell<Option<bar_layout::BarLayout>>,
    /// The button under the pointer and the one held down.
    pub(crate) pointer: pointer::Pointer,
    /// Open group popup: (pin index, hovered row).
    pub(crate) popup: Option<(usize, Option<usize>)>,
    /// Window of the open popup; its WM_DESTROY clears the popup state only when it matches.
    pub(crate) popup_hwnd: HWND,
    /// The button that anchored the current popup, in screen coordinates.
    pub(crate) popup_anchor: RECT,
    /// That button's kind, to anchor a popup that replaces this one to it.
    pub(crate) popup_kind: Option<Kind>,
    /// The application window that was active when the popup opened; row clicks toggle against it.
    pub(crate) popup_prev: HWND,
    /// The foreground window and its owner, for Escape to hand focus back safely.
    pub(crate) popup_focus: focus::Saved,
    /// Rows the popup has room for and how far it is scrolled.
    pub(crate) popup_view: popup_rows::View,
    /// Index of the local pin being dragged to a new place.
    pub(crate) drag: Option<usize>,
    /// A reload cancelled the drag: the next button-up must not click.
    pub(crate) drag_cancelled: bool,
    /// When non-empty the popup lists these windows instead of a group's items.
    pub(crate) popup_wins: Vec<HWND>,
    /// Pins listed before `popup_wins` by the overflow popup.
    pub(crate) popup_pins: Vec<usize>,
    /// Adjacent grids the overflow popup lists before the pins and after the windows.
    pub(crate) popup_grids: popup_more::Grids,
    /// The popup is the overflow list: each of `popup_wins` stands for its window group.
    pub(crate) popup_overflow: bool,
    /// Row icons made when the popup opens: pin and window images rescaled (parallel to the rows),
    /// or for a group the shell images of items whose file icon failed (parallel to its items).
    pub(crate) popup_imgs: popup_prepare::RowImages,
    /// Page, geometry and icons of an open grid popup; `popup` is None then.
    pub(crate) popup_grid: Option<Box<popup_grid::GridPopup>>,
    /// Resolved style, row metrics and fonts of the open popup.
    pub(crate) popup_look: Option<Look>,
    /// Row the left button went down on, until released: only that row draws pressed and
    /// activates on release.
    pub(crate) popup_down: Option<usize>,
    pub(crate) dpi: u32,
    pub(crate) font: HFONT,
    /// The same face with natural (unhinted) ClearType metrics, for text drawn on the alpha path: `alpha.rs` folds its per channel coverage to grayscale.
    pub(crate) font_aa: HFONT,
    /// `font` and `font_aa` turned 270 degrees, for titles written down a vertical bar.
    pub(crate) font_v: HFONT,
    pub(crate) font_v_aa: HFONT,
    /// The backdrop that actually took effect (None until the material was applied once); it
    /// differs from the configured one when the system could not apply it.
    pub(crate) effective_backdrop: Option<tessera_core::Backdrop>,
    /// The configured Start button picture, scaled to the drawn size.
    pub(crate) start_logo: Option<logo::Logo>,
    /// Icon size in px that `start_logo` and the window images were made at.
    /// `start_logo` is also remade when the configured picture changes.
    pub(crate) img_px: i32,
    /// Status snapshots and the effective item mask the status cells show.
    pub(crate) status: status_glyph::Status,
    /// Glyph font of the status cells, made while the status mask is not empty.
    pub(crate) status_font: status_font::GlyphFont,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind {
    Start,
    Pin(usize),
    Win(usize),
    /// Index in the configured grids.
    Grid(usize),
    /// Lists the buttons that do not fit on the bar.
    Overflow,
    /// A system status cell in the cluster before the clock.
    Status(StatusItem),
    Clock,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct Btn {
    pub(crate) r: RECT,
    pub(crate) kind: Kind,
    /// Drawn with its window title next to (or under) the icon.
    pub(crate) label: bool,
}

thread_local! {
    pub(crate) static STATE: RefCell<State> = RefCell::new(State {
        cfg: Config::default(),
        pal: tessera_core::palette(&Config::default().theme, true, None),
        pins: vec![],
        pins_generation: 0,
        adjacent_grids: grid_projection::GridProjection::default(),
        grid_icon: None,
        start_tiles: vec![],
        wins: vec![],
        active: HWND::default(),
        layout_cache: RefCell::new(None),
        pointer: pointer::Pointer { hover: None, pressed: None },
        popup: None,
        popup_hwnd: HWND::default(),
        popup_anchor: RECT::default(),
        popup_kind: None,
        popup_prev: HWND::default(),
        popup_focus: focus::Saved::NONE,
        popup_view: popup_rows::View { top: 0, shown: 0, wheel: 0 },
        drag: None,
        drag_cancelled: false,
        popup_wins: vec![],
        popup_pins: vec![],
        popup_grids: popup_more::Grids::NONE,
        popup_overflow: false,
        popup_imgs: vec![],
        popup_grid: None,
        popup_look: None,
        popup_down: None,
        dpi: 96,
        font: HFONT::default(),
        font_aa: HFONT::default(),
        font_v: HFONT::default(),
        font_v_aa: HFONT::default(),
        effective_backdrop: None,
        start_logo: None,
        img_px: 0,
        status: status_glyph::Status::default(),
        status_font: status_font::GlyphFont::default(),
    });
}
