//! Headless measurement of the resources used by a bar reload and repaint.

use super::*;
use std::mem::size_of;
use std::time::Instant;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Memory::{
    GetProcessHeap, GetProcessHeaps, HeapCompact, HeapSummary, HEAP_FLAGS, HEAP_SUMMARY,
};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2};
use windows::Win32::System::Threading::{GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS};

struct Sample {
    private_ws: usize,
    private_commit: usize,
    heap: HEAP_SUMMARY,
    all_allocated: usize,
    all_committed: usize,
    gdi: u32,
    user: u32,
}

impl Sample {
    unsafe fn read() -> Self {
        let process = GetCurrentProcess();
        let mut counts = PROCESS_MEMORY_COUNTERS_EX2::default();
        let cb = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        counts.cb = cb;
        assert!(
            K32GetProcessMemoryInfo(process, (&mut counts as *mut PROCESS_MEMORY_COUNTERS_EX2).cast(), cb).as_bool()
        );
        let heap = heap_summary(GetProcessHeap().unwrap());
        let mut heaps = [HANDLE::default(); 128];
        let n = GetProcessHeaps(&mut heaps) as usize;
        assert!((1..=heaps.len()).contains(&n));
        let (mut all_allocated, mut all_committed) = (0, 0);
        for handle in &heaps[..n] {
            let s = heap_summary(*handle);
            all_allocated += s.cbAllocated;
            all_committed += s.cbCommitted;
        }
        Self {
            private_ws: counts.PrivateWorkingSetSize,
            private_commit: counts.PrivateUsage,
            heap,
            all_allocated,
            all_committed,
            gdi: GetGuiResources(process, GR_GDIOBJECTS),
            user: GetGuiResources(process, GR_USEROBJECTS),
        }
    }

    fn print(&self, stage: &str) {
        println!(
            "{stage:18} {:6} {:6}  {:6}/{:<6} {:6}/{:<6} {}/{}",
            self.private_ws / 1024,
            self.private_commit / 1024,
            self.heap.cbAllocated / 1024,
            self.heap.cbCommitted / 1024,
            self.all_allocated / 1024,
            self.all_committed / 1024,
            self.gdi,
            self.user
        );
    }
}

unsafe fn heap_summary(heap: HANDLE) -> HEAP_SUMMARY {
    let mut summary = HEAP_SUMMARY { cb: size_of::<HEAP_SUMMARY>() as u32, ..Default::default() };
    assert!(HeapSummary(heap, 0, &mut summary).as_bool());
    summary
}

/// Apply the resource work of reload without a bar HWND, app-bar reservation, or config file.
unsafe fn install(cfg: &Config) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.cfg = cfg.clone();
        s.invalidate_layout();
    });
    reload::rebuild_pin_resources(cfg);
    let (px, logo_px) = STATE.with(|s| {
        let s = s.borrow();
        (icon_px(&s), logo_px(&s))
    });
    let new_logo = cfg.taskbar.show_start.then(|| logo::render(&cfg.taskbar.start_icon, logo_px)).flatten();
    STATE.with(|s| s.borrow_mut().start_logo = new_logo);
    reimage_wins(px);
    surface::release_if_resized(surface::Slot::Bar, 1920, thickness(i32::from(cfg.taskbar.icon_size), 96));
}

unsafe fn draw(dc: HDC, cfg: &Config) {
    let h = thickness(i32::from(cfg.taskbar.icon_size), 96);
    paint::paint_frame(dc, RECT { right: 1920, bottom: h, ..Default::default() });
    let _ = GdiFlush();
}

#[test]
#[ignore = "manual Windows memory profile"]
fn reload_memory() {
    // SAFETY: this test thread owns every DC/bitmap and initializes COM and GDI+ before use.
    // All painting targets a compatible memory bitmap. No app window or config file is opened.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        logo::startup();
        dpi::set(96);
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, 1920, thickness(64, 96));
        ReleaseDC(None, screen);
        assert!(!dc.is_invalid() && !bmp.is_invalid());
        let old = SelectObject(dc, bmp.into());

        let dir = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let mut apps: Vec<_> = dir
            .read_dir()
            .unwrap()
            .filter_map(std::io::Result::ok)
            .map(|entry| entry.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
            .collect();
        apps.sort_unstable();
        apps.truncate(20);
        assert_eq!(apps.len(), 20);
        let slots = apps.iter().map(|p| Slot::App { path: p.to_string_lossy().into_owned(), label: None }).collect();
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let fonts = title_px::fonts(&s);
            s.wins = apps[..4]
                .iter()
                .map(|p| {
                    let title = format!("{} — running window", p.file_stem().unwrap().to_string_lossy());
                    let title_px = title_px::measure(fonts, &title);
                    Win {
                        hwnd: HWND::default(),
                        title,
                        exe: file_name_lower(p),
                        icon: LoadIconW(None, IDI_APPLICATION).unwrap(),
                        img: None,
                        aumid: None,
                        path: p.to_string_lossy().into_owned(),
                        title_px,
                    }
                })
                .collect();
        });
        drop(apps);

        let mut plain = Config::default();
        plain.taskbar.sync_windows_pins = false;
        let mut heavy = plain.clone();
        heavy.taskbar.icon_size = 64;
        heavy.taskbar.labels = Labels::Titles;
        heavy.grids.push(Grid { name: "Profile".into(), placement: Placement::InTaskbar, columns: 10, rows: 2, slots });

        println!("KiB                 privWS commit  process heap  all Win32 heaps  GDI/USER (allocated/committed)");
        for floating in [false, true] {
            plain.taskbar.floating = floating;
            heavy.taskbar.floating = floating;
            install(&plain);
            draw(dc, &plain);
            let before = Sample::read();
            install(&heavy);
            draw(dc, &heavy);
            let loaded = Sample::read();
            install(&plain);
            let before_repaint = Sample::read();
            draw(dc, &plain);
            let released = Sample::read();
            let start = Instant::now();
            let _ = HeapCompact(GetProcessHeap().unwrap(), HEAP_FLAGS(0));
            let elapsed = start.elapsed();
            let compacted = Sample::read();
            for _ in 0..4 {
                install(&heavy);
                draw(dc, &heavy);
                install(&plain);
                draw(dc, &plain);
            }
            let repeated = Sample::read();
            println!("{} (HeapCompact: {elapsed:?})", if floating { "alpha" } else { "opaque" });
            for (stage, sample) in [
                ("plain", before),
                ("20 pins + titles", loaded),
                ("before repaint", before_repaint),
                ("plain again", released),
                ("after compact", compacted),
                ("after 5 cycles", repeated),
            ] {
                sample.print(stage);
            }
        }
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.wins = Vec::new();
            s.invalidate_layout();
            s.start_logo = None;
        });
        logo::clear_cache();
        surface::release(surface::Slot::Bar);
        dpi::free_fonts();
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        Sample::read().print("all resources freed");
        logo::shutdown();
        Sample::read().print("after GDI+ shutdown");
        CoUninitialize();
    }
}
