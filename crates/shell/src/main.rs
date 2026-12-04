//! tessera shell: a docked taskbar (app bar) with a start button, pinned grid
//! slots, running-window buttons and a clock.
//!
//! Efficiency rules (see PERF.md): no polling and no resident background threads. The
//! loop blocks in the kernel until a window message, a shell-hook event or a
//! config-file change arrives. The only timer is one tick per minute for the
//! clock.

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
mod dpi;
mod events;
mod focus;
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
mod pins;
mod pointer;
mod popover;
mod popup;
mod popup_look;
mod popup_open;
mod popup_paint;
mod popup_prepare;
mod popup_rows;
mod popup_swap;
mod reload;
#[cfg(test)]
mod reload_memory;
mod shellimg;
mod start;
mod start_edit;
mod surface;
mod theme;
mod tip_text;
mod tooltip;
mod track;
mod winpins;
mod wins;

use bar::*;
use bar_layout::{with_bar_layout, BarLayout};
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
    /// The popup is the overflow list: each of `popup_wins` stands for its window group.
    popup_overflow: bool,
    /// Row icons made when the popup opens: pin and window images rescaled (parallel to the rows),
    /// or for a group the shell images of items whose file icon failed (parallel to its items).
    popup_imgs: Vec<Option<logo::Img>>,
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
        popup_prev: HWND::default(),
        popup_focus: focus::Saved::NONE,
        popup_view: popup_rows::View { top: 0, shown: 0, wheel: 0 },
        drag: None,
        drag_cancelled: false,
        popup_wins: vec![],
        popup_pins: vec![],
        popup_overflow: false,
        popup_imgs: vec![],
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
        apply_config(hwnd, load_config().unwrap_or_default(), true);
        events::start(hwnd);
        material::apply(hwnd, true);

        // Wake on config changes without a thread or a timer.
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let dir_w = wide(&dir.to_string_lossy());
        let mut watch = FindFirstChangeNotificationW(
            PCWSTR(dir_w.as_ptr()),
            false,
            FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
        )
        .ok();
        // Also wake when the Windows taskbar pins change, so synced pins follow.
        let mut win_pins = winpins::Watch::new();
        let mut handles: Vec<HANDLE> = watch.iter().copied().collect();
        if let Some(w) = &win_pins {
            handles.extend(w.handles());
        }

        let mut msg = MSG::default();
        'outer: loop {
            let r = MsgWaitForMultipleObjects(Some(&handles), false, INFINITE, QS_ALLINPUT);
            if wait_failed(r.0, handles.len()) {
                let block = block_after_wait_failure(handles.len());
                handles.clear();
                if let Some(h) = watch.take() {
                    let _ = FindCloseChangeNotification(h);
                }
                win_pins = None;
                if block {
                    let result = GetMessageW(&mut msg, None, 0, 0).0;
                    if result <= 0 {
                        break 'outer;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                continue;
            }
            // Retry once per successful wake; no timer or retry loop is needed.
            // A failed retry waits for another event before trying again.
            let old_count = handles.len();
            let idx = r.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
            if watch.is_none() {
                watch = FindFirstChangeNotificationW(
                    PCWSTR(dir_w.as_ptr()),
                    false,
                    FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
                )
                .ok();
                if let Some(h) = watch {
                    handles.push(h);
                    reload(hwnd); // Pick up changes made while the watch was unavailable.
                }
            }
            if idx < old_count {
                let h = handles[idx];
                if Some(h) == watch {
                    if FindNextChangeNotification(h).is_err() {
                        handles.retain(|&item| item != h);
                        let _ = FindCloseChangeNotification(h);
                        watch = None;
                    }
                    reload(hwnd);
                } else {
                    if win_pins.as_ref().is_some_and(|w| !w.rearm(h)) {
                        if let Some(w) = win_pins.take() {
                            let old = w.handles();
                            handles.retain(|item| !old.contains(item));
                        }
                    }
                    reload_pins(hwnd);
                }
                continue;
            }
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'outer;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if let Some(h) = watch {
            let _ = FindCloseChangeNotification(h);
        }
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

fn block_after_wait_failure(count: usize) -> bool {
    count == 0
}

// WAIT_FAILED or an abandoned handle cannot be safely retried.
fn wait_failed(result: u32, count: usize) -> bool {
    result == u32::MAX || (result >= 0x80 && (result - 0x80) < count as u32)
}

#[cfg(test)]
mod wait_tests {
    #[test]
    fn retires_failed_or_abandoned_waits() {
        assert!(super::block_after_wait_failure(0));
        assert!(!super::block_after_wait_failure(2));
        assert!(super::wait_failed(u32::MAX, 2));
        assert!(super::wait_failed(0x81, 2));
        assert!(!super::wait_failed(2, 2));
    }
}
