//! tessera entry point.
//!
//! Efficiency rules (see PERF.md): no polling, no background threads unless
//! needed, no UI resources allocated while hidden, event-driven message loop.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use windows::core::Result;
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, TranslateMessage, MSG};

fn main() -> Result<()> {
    let mut msg = MSG::default();
    // GetMessageW blocks in the kernel: 0% CPU while idle.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
