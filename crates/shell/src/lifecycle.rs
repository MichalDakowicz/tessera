//! The shell's life: window and class setup, the main loop on messages and watches, teardown.

use super::*;

pub(super) fn run() -> Result<()> {
    // SAFETY: this is the owning UI thread. COM and GDI+ are initialized before
    // using the live bar, and STATE borrows end before any message-pumping calls.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
        // S_OK and S_FALSE both mean this thread is an STA and owe one CoUninitialize;
        // RPC_E_CHANGED_MODE means it is not, so the COM status sources stay off.
        let sta = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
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
        status::start(hwnd, sta);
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
        // Normally done by the bar's WM_DESTROY; again here in case the loop ended without it.
        status::stop();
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
        // Every COM object is gone: status sources stopped with the bar, pins and images above.
        if sta {
            CoUninitialize();
        }
    }
    Ok(())
}
