use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use crate::status_glyph::Volume;

type Log = Rc<RefCell<Vec<String>>>;

/// A volume watch whose nudge pumps a wake for the same source, as a Core Audio call on the STA
/// can dispatch `WM_STATUS` before it returns.
struct Pumping(Log);

impl Watch for Pumping {
    unsafe fn read(&mut self, dirty: u32) -> Reading {
        self.0.borrow_mut().push(format!("read {dirty:#x}"));
        Reading::Volume(Volume::Unavailable)
    }

    unsafe fn nudge(&mut self, steps: i32) -> Option<Reading> {
        self.0.borrow_mut().push(format!("nudge {steps}"));
        // SAFETY: test thread; the reading equals the empty snapshot and the mask stays empty,
        // so publishing makes no Windows call.
        unsafe { refresh(HWND::default(), Source::Volume, 0x2) };
        self.0.borrow_mut().push("nudged".into());
        Some(Reading::Volume(Volume::Unavailable))
    }
}

#[test]
fn a_wake_while_the_wheel_holds_the_volume_watch_is_read_after_it() {
    // No cell is enabled, so the mask stays empty.
    let off = tessera_core::Status { volume: false, network: false, battery: false, notifications: false };
    STATE.with(|s| s.borrow_mut().cfg.taskbar.status = off);
    let log = Log::default();
    LIFE.with(|l| {
        let mut l = l.borrow_mut();
        let sink = l.watches.begin(Source::Volume);
        assert!(l.watches.install(sink, Some(Box::new(Pumping(log.clone())))).is_none());
    });
    // SAFETY: as in `Pumping::nudge`.
    unsafe { wheel(HWND::default(), 1) };
    assert_eq!(*log.borrow(), ["nudge 1", "nudged", "read 0x2"]);
    LIFE.with(|l| {
        let l = l.borrow();
        assert!(l.watches.is_live(Source::Volume));
        assert_eq!((l.reading, l.again), ([false; 3], [0; 3]));
    });
}

#[test]
fn a_wheel_while_a_volume_read_pumps_is_dropped() {
    LIFE.with(|l| l.borrow_mut().reading[Source::Volume as usize] = true);
    // SAFETY: the claim is held, so the wheel returns before any call.
    unsafe { wheel(HWND::default(), 1) };
    LIFE.with(|l| assert_eq!(l.borrow().again, [0; 3]));
}
