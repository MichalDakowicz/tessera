//! tessera shell: a docked taskbar (app bar) with a start button, pinned grid
//! slots, running-window buttons and a clock.
//!
//! Efficiency rules (see PERF.md): no polling and no resident background threads. The
//! loop blocks in the kernel until a window message, a shell-hook event or a
//! config or Windows pin change arrives. Recovery uses a one-shot timer while
//! a watch is unavailable or the startup config is locked.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use tessera_core::{Anchor, Config, Edge, Grid, Labels, Palette, Placement, Slot, PINNED_GRID};
use windows::core::{w, Result, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

mod alpha;
mod appbar;
mod bar;
mod bar_layout;
#[cfg(test)]
mod bar_paint_bench;
mod cfg;
mod clock;
mod dark_menu;
mod dpi;
mod events;
mod face_classic;
mod face_geom;
mod face_windows;
mod focus;
#[allow(dead_code)] // Unit 14 connects folder scans to the popup lifecycle.
mod folder_list;
mod fullscreen;
mod grid_projection;
mod groups;
mod hicon;
mod input;
mod labels;
mod layout;
mod logo;
mod material;
mod menu;
mod overflow;
mod paint;
mod paint_button;
mod pins;
mod pointer;
mod popover;
mod popup;
mod popup_folder;
mod popup_grid;
mod popup_grid_icons;
mod popup_grid_input;
mod popup_grid_layout;
mod popup_grid_load;
mod popup_grid_model;
mod popup_grid_nav;
mod popup_grid_open;
mod popup_grid_page;
mod popup_grid_paint;
mod popup_grid_state;
mod popup_grid_tip;
mod popup_look;
mod popup_more;
mod popup_open;
mod popup_paint;
mod popup_prepare;
mod popup_rows;
mod popup_rows_input;
mod popup_swap;
mod popup_window;
mod reload;
mod reload_diff;
#[cfg(test)]
mod reload_memory;
mod shellimg;
mod start;
mod start_edit;
mod surface;
mod theme;
mod tip_text;
mod title_px;
mod tooltip;
mod track;
mod watch;
mod watch_retry;
mod winpins;
mod wins;

use bar::*;
use bar_layout::with_bar_layout;
use cfg::*;
use groups::*;
use input::*;
use layout::*;
use menu::*;
use paint::*;
use pins::*;
use popup::*;
use popup_look::Look;
use popup_open::*;
use popup_paint::*;
use reload::*;
use theme::*;
use wins::*;
const WM_APPBAR: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_MOUSEHOVER: u32 = 0x02A1;
const HSHELL_WINDOWCREATED: usize = 1;
const HSHELL_WINDOWDESTROYED: usize = 2;
const HSHELL_WINDOWACTIVATED: usize = 4;
const HSHELL_REDRAW: usize = 6;
const HSHELL_RUDEAPPACTIVATED: usize = 0x8004;
const CLOCK_TIMER: usize = 1;

static SHELLHOOK: AtomicU32 = AtomicU32::new(0);

struct Win {
    hwnd: HWND,
    title: String,
    /// Lowercase exe file name, used to group windows under a pinned slot.
    exe: String,
    icon: HICON,
    /// Shell image at the drawn size, preferred over `icon` on the bar.
    img: Option<logo::Img>,
    aumid: Option<String>,
    /// Full path of the exe, used to pin the window.
    path: String,
    /// Width of `title` in the bar font, px; sizes a titled button on a vertical bar.
    title_px: i32,
}

struct Pin {
    label: String,
    target: Option<String>,
    exe: String,
    icon: HICON,
    /// Shell image at the drawn size, preferred over `icon` on the bar.
    img: Option<logo::Img>,
    /// AppUserModelID, for packaged apps whose exe is not what runs.
    aumid: Option<String>,
    /// Index in the "Pinned" grid when tessera owns this pin.
    local: Option<usize>,
    /// Taken from the Windows taskbar, so read only here.
    synced: bool,
    /// Group slots only: items shown in the popup.
    items: Vec<Pin>,
    /// A folder set to show its contents: a click opens its page rather than File Explorer.
    contents: bool,
}

struct State {
    cfg: Config,
    /// Colours resolved from `cfg.theme`, the Windows theme and accent.
    pal: Palette,
    pins: Vec<Pin>,
    pins_generation: u64,
    adjacent_grids: grid_projection::GridProjection,
    grid_icon: Option<grid_projection::GridIcon>,
    /// Tiles of the Start menu grids, with groups flattened.
    start_tiles: Vec<Pin>,
    wins: Vec<Win>,
    active: HWND,
    layout_cache: RefCell<Option<bar_layout::BarLayout>>,
    /// The button under the pointer and the one held down.
    pointer: pointer::Pointer,
    /// Open group popup: (pin index, hovered row).
    popup: Option<(usize, Option<usize>)>,
    /// Window of the open popup; its WM_DESTROY clears the popup state only when it matches.
    popup_hwnd: HWND,
    /// The button that anchored the current popup, in screen coordinates.
    popup_anchor: RECT,
    /// That button's kind, to anchor a popup that replaces this one to it.
    popup_kind: Option<Kind>,
    /// The application window that was active when the popup opened; row clicks toggle against it.
    popup_prev: HWND,
    /// The foreground window and its owner, for Escape to hand focus back safely.
    popup_focus: focus::Saved,
    /// Rows the popup has room for and how far it is scrolled.
    popup_view: popup_rows::View,
    /// Index of the local pin being dragged to a new place.
    drag: Option<usize>,
    /// A reload cancelled the drag: the next button-up must not click.
    drag_cancelled: bool,
    /// When non-empty the popup lists these windows instead of a group's items.
    popup_wins: Vec<HWND>,
    /// Pins listed before `popup_wins` by the overflow popup.
    popup_pins: Vec<usize>,
    /// Adjacent grids the overflow popup lists before the pins and after the windows.
    popup_grids: popup_more::Grids,
    /// The popup is the overflow list: each of `popup_wins` stands for its window group.
    popup_overflow: bool,
    /// Row icons made when the popup opens: pin and window images rescaled (parallel to the rows),
    /// or for a group the shell images of items whose file icon failed (parallel to its items).
    popup_imgs: popup_prepare::RowImages,
    /// Page, geometry and icons of an open grid popup; `popup` is None then.
    popup_grid: Option<Box<popup_grid::GridPopup>>,
    /// Resolved style, row metrics and fonts of the open popup.
    popup_look: Option<Look>,
    /// Row the left button went down on, until released: only that row draws pressed and
    /// activates on release.
    popup_down: Option<usize>,
    dpi: u32,
    font: HFONT,
    /// The same face with natural (unhinted) ClearType metrics, for text drawn on the alpha path: `alpha.rs` folds its per channel coverage to grayscale.
    font_aa: HFONT,
    /// `font` and `font_aa` turned 270 degrees, for titles written down a vertical bar.
    font_v: HFONT,
    font_v_aa: HFONT,
    /// The backdrop that actually took effect (None until the material was applied once); it
    /// differs from the configured one when the system could not apply it.
    effective_backdrop: Option<tessera_core::Backdrop>,
    /// The configured Start button picture, scaled to the drawn size.
    start_logo: Option<logo::Logo>,
    /// Icon size in px that `start_logo` and the window images were made at.
    /// `start_logo` is also remade when the configured picture changes.
    img_px: i32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Start,
    Pin(usize),
    Win(usize),
    /// Index in the configured grids.
    Grid(usize),
    /// Lists the buttons that do not fit on the bar.
    Overflow,
    Clock,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
struct Btn {
    r: RECT,
    kind: Kind,
    /// Drawn with its window title next to (or under) the icon.
    label: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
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
    });
}

fn main() -> Result<()> {
    // SAFETY: this is the owning UI thread. COM and GDI+ are initialized before
    // using the live bar, and STATE borrows end before any message-pumping calls.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ =
            windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED)
                .ok();
        let hinst = GetModuleHandleW(None)?;
        let class = w!("TesseraBar");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);
        popup_look::register(hinst.into())?;
        start::register(hinst.into())?;
        events::register_messages();
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class,
            w!("tessera"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            100,
            48,
            None,
            None,
            Some(hinst.into()),
            None,
        )?;

        tooltip::create(hwnd);
        logo::startup();
        dpi::init(hwnd);
        let mut watches = watch::Watches::new();
        let config = startup_config().unwrap_or_else(|StartupLocked| {
            watches.startup_locked();
            Config::default()
        });
        watches.set_pin_sync(config.taskbar.sync_windows_pins);
        apply_config(hwnd, config, true);
        dark_menu::sync(STATE.with(|s| s.borrow().pal.dark));
        events::start(hwnd);
        material::apply(hwnd, true);

        let mut msg = MSG::default();
        'outer: loop {
            match watches.wait(hwnd) {
                watch::Wake::Again => continue,
                watch::Wake::Messages => {}
                watch::Wake::Block => {
                    // With no watch handles, block on messages (including recovery).
                    if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                        break;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'outer;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        watch_retry::sync_timer(hwnd, None);
        drop(watches);
        let pins = STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.invalidate_layout();
            std::mem::take(&mut s.pins)
        });
        free_pins(pins);
        let tiles = STATE.with(|s| std::mem::take(&mut s.borrow_mut().start_tiles));
        free_pins(tiles);
        dpi::free_fonts();
        surface::release(surface::Slot::Bar);
        drop(STATE.with(|s| s.borrow_mut().start_logo.take()));
        logo::clear_cache();
        drop(STATE.with(|s| s.borrow_mut().grid_icon.take()));
        logo::shutdown();
    }
    Ok(())
}
