//! Offscreen release benchmark for repeated bar paints.

use super::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Instant;

struct CountingAllocator;

thread_local! {
    static ALLOCATIONS: Cell<Option<usize>> = const { Cell::new(None) };
}

fn count_allocation() {
    let _ = ALLOCATIONS.try_with(|n| {
        if let Some(count) = n.get() {
            n.set(Some(count + 1));
        }
    });
}

// SAFETY: All requests are forwarded to System with their original pointers and layouts.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count_allocation();
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count_allocation();
        System.realloc(ptr, layout, size)
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn fill_uses_each_requested_color() {
    // SAFETY: Only this test uses these DCs and the offscreen bitmap. The previous bitmap is
    // selected back into the memory DC before deleting the test bitmap.
    let colors = unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, 2, 1);
        ReleaseDC(None, screen);
        assert!(!dc.is_invalid() && !bitmap.is_invalid());
        let old = SelectObject(dc, bitmap.into());

        fill(dc, &RECT { left: 0, top: 0, right: 1, bottom: 1 }, rgb(0x010203));
        fill(dc, &RECT { left: 1, top: 0, right: 2, bottom: 1 }, rgb(0xABCDEF));
        let colors = [GetPixel(dc, 0, 0), GetPixel(dc, 1, 0)];

        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        colors
    };
    assert_eq!(colors, [rgb(0x010203), rgb(0xABCDEF)]);
}

/// One adjacent grid on each side with the real shared icon, the first one hovered.
///
/// # Safety
///
/// Call on the thread that started GDI+, with no STATE borrow held.
unsafe fn add_grid_cells() {
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let grid = |placement| Grid {
        name: "Bench".into(),
        placement,
        columns: 1,
        rows: 1,
        slots: vec![Slot::App { path: "bench.exe".into(), label: None }],
    };
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let mut cfg = s.cfg.clone();
        cfg.grids = vec![grid(Placement::NextToStart), grid(Placement::NextToTray)];
        reload::install_config(&mut s, &cfg, true);
        s.pointer.hover = Some(Kind::Grid(0));
    });
    grid_projection::sync_icon(true);
    assert!(STATE.with(|s| s.borrow().grid_icon.is_some()));
}

#[test]
#[ignore = "manual offscreen release benchmark"]
fn bar_paint() {
    const FRAMES: usize = 5_000;
    let client = RECT { right: 1920, bottom: 48, ..Default::default() };
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.cfg.taskbar.show_clock = false;
        s.cfg.taskbar.labels = Labels::Titles;
        s.cfg.taskbar.floating = false;
        s.cfg.theme.backdrop = tessera_core::Backdrop::Solid;
        s.cfg.theme.opacity = 100;
        s.wins = (0..24)
            .map(|i| Win {
                hwnd: HWND((i + 1) as *mut c_void),
                title: format!("Window {i}"),
                exe: format!("app{}.exe", i / 2),
                icon: HICON::default(),
                img: None,
                aumid: None,
                path: String::new(),
                title_px: 80,
            })
            .collect();
        s.active = s.wins[0].hwnd;
    });

    // SAFETY: The test owns the offscreen DC and bitmap, and deselects the bitmap before
    // deleting it. Synthetic HWNDs are only compared, never passed to Windows.
    unsafe {
        logo::startup();
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, client.right, client.bottom);
        ReleaseDC(None, screen);
        assert!(!dc.is_invalid() && !bitmap.is_invalid());
        let old = SelectObject(dc, bitmap.into());

        let run = |name: &str| {
            for _ in 0..20 {
                paint_frame(dc, client);
            }
            let _ = GdiFlush();
            let start = Instant::now();
            ALLOCATIONS.set(Some(0));
            let made = logo::ROUND_MADE.load(std::sync::atomic::Ordering::Relaxed);
            for _ in 0..FRAMES {
                paint_frame(dc, client);
            }
            let _ = GdiFlush();
            let allocations = ALLOCATIONS.replace(None).unwrap();
            let made = logo::ROUND_MADE.load(std::sync::atomic::Ordering::Relaxed) - made;
            println!(
                "{name}: {FRAMES} paints, {:.2} µs/paint, {:.2} Rust allocations/paint, {:.2} GDI+ objects/paint",
                start.elapsed().as_secs_f64() * 1e6 / FRAMES as f64,
                allocations as f64 / FRAMES as f64,
                made as f64 / FRAMES as f64
            );
        };
        run("windows only");
        add_grid_cells();
        run("with two grid cells, one hovered");

        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        drop(STATE.with(|s| s.borrow_mut().grid_icon.take()));
        logo::shutdown();
    }
}
