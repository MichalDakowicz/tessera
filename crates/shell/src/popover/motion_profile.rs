//! Ignored release profile of one animation frame's Win32 cost. Run with:
//! `cargo test -p tessera --release --bin tessera motion_frame -- --ignored --nocapture`
//!
//! The window is never shown, so nothing appears on screen and DWM composes nothing: this is
//! the CPU cost of the two calls a frame makes on tessera's thread, not of DWM's composition.

use std::time::Instant;

use tessera_core::Edge;
use windows::core::w;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::super::animation::{frame, Phase, OPEN_MS};
use super::{layered, move_to, set_alpha};

#[test]
#[ignore = "profile: creates a hidden window; run in release with --nocapture"]
fn motion_frame() {
    // SAFETY: a hidden popup of a system class, owned and destroyed by this test's thread.
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            100,
            100,
            800,
            900,
            None,
            None,
            None,
            None,
        )
        .expect("hidden window");
        layered(hwnd, true, false);
        let n = 2_000u64;
        let t = Instant::now();
        for i in 0..n {
            let f = frame(Phase::Open { edge: Edge::Bottom, travel: 50 }, i % (OPEN_MS + 1));
            set_alpha(hwnd, f.alpha);
            move_to(hwnd, POINT { x: 100 + f.offset.x, y: 100 + f.offset.y });
        }
        let per = t.elapsed().as_secs_f64() * 1e6 / n as f64;
        layered(hwnd, false, false);
        let _ = DestroyWindow(hwnd);
        println!("motion frame: {per:.1} us per frame (alpha + move, hidden window)");
    }
}
