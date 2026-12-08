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

use tessera_core::{Anchor, Config, Edge, Grid, Labels, Placement, Slot, PINNED_GRID};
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
mod folder_list;
mod fullscreen;
mod grid_projection;
mod groups;
mod hicon;
mod input;
mod labels;
mod layout;
mod lifecycle;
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
mod popup_folder_page;
mod popup_grid;
mod popup_grid_footer;
mod popup_grid_hit;
mod popup_grid_icons;
mod popup_grid_input;
mod popup_grid_items;
mod popup_grid_keyboard;
mod popup_grid_layout;
mod popup_grid_load;
mod popup_grid_model;
mod popup_grid_nav;
mod popup_grid_nav_foot;
mod popup_grid_open;
mod popup_grid_page;
mod popup_grid_paint;
mod popup_grid_state;
mod popup_grid_tip;
mod popup_grid_wake;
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
mod state;
mod status;
mod status_actions;
mod status_audio;
mod status_audio_com;
mod status_cover;
mod status_font;
mod status_glyph;
mod status_layout;
mod status_publish;
mod status_signal;
mod status_tip;
mod status_watch;
mod status_wheel;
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
use state::*;
use status_layout::StatusMask;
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

fn main() -> Result<()> {
    lifecycle::run()
}
