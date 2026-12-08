//! The status sources' lifecycle on the UI thread: which sources the config wants watched,
//! registering and removing them on start, reload and shutdown, and draining `WM_STATUS` into
//! fresh reads. `status_publish.rs` puts the reads on the bar. Unit tested in `status_tests.rs`.

use std::cell::{Cell, RefCell};

use super::*;
use crate::status_publish::{publish, sync_mask};
use crate::status_signal::{Sink, Source, SIGNAL};
use crate::status_watch::{pass, Boxed, Watches, ALL_DIRTY};

/// Which status items have a live source; Notifications needs none.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Live {
    pub volume: bool,
    pub network: bool,
    /// Watched, and the last read found a system battery.
    pub battery: bool,
}

/// The items that get a cell: enabled in config and, except Notifications, with a live source.
pub(crate) fn effective(cfg: &tessera_core::Status, live: Live) -> StatusMask {
    use crate::status_layout::StatusItem as I;
    [(I::Volume, cfg.volume && live.volume), (I::Network, cfg.network && live.network)]
        .into_iter()
        .chain([(I::Battery, cfg.battery && live.battery), (I::Notifications, cfg.notifications)])
        .filter(|&(_, on)| on)
        .fold(StatusMask::EMPTY, |m, (item, _)| m.with(item))
}

/// Whether each source should be watched. Audio and network need the UI thread's STA; power
/// arrives as window messages and does not.
pub(crate) fn wanted(cfg: &tessera_core::Status, sta: bool) -> [bool; 3] {
    [cfg.volume && sta, cfg.network && sta, cfg.battery]
}

struct Life {
    sta: bool,
    watches: Watches,
    battery: bool,
    /// Per source: a read is running (it may pump), and the bits that arrived meanwhile.
    reading: [bool; 3],
    again: [u32; 3],
    /// The bar's `WM_DESTROY` ran `stop`: nothing attaches, publishes or touches the bar again.
    stopped: bool,
}

thread_local! {
    static LIFE: RefCell<Life> = const {
        RefCell::new(Life { sta: false, watches: Watches::new(&SIGNAL), battery: false, reading: [false; 3], again: [0; 3], stopped: false })
    };
    /// A reconcile is running; one asked for meanwhile runs after it.
    static RECONCILING: Cell<bool> = const { Cell::new(false) };
    static RECONCILE_AGAIN: Cell<bool> = const { Cell::new(false) };
}

/// Called once with the new bar, before its first config. `sta` is whether the thread's COM
/// initialization made it a single-threaded apartment; without one no COM source is watched.
pub(crate) fn start(bar: HWND, sta: bool) {
    SIGNAL.set_bar(bar.0 as isize);
    LIFE.with(|l| l.borrow_mut().sta = sta);
}

/// Whether `stop` ran. Checked after every call that may pump.
pub(crate) fn stopped() -> bool {
    LIFE.with(|l| l.borrow().stopped)
}

/// Which sources are live now.
pub(crate) fn live() -> Live {
    LIFE.with(|l| {
        let l = l.borrow();
        Live {
            volume: l.watches.is_live(Source::Volume),
            network: l.watches.is_live(Source::Network),
            battery: l.watches.is_live(Source::Power) && l.battery,
        }
    })
}

/// Bring the watched sources and the cells in line with the installed config, after a reload
/// or at startup. Unchanged sources keep their registration; nothing redocks.
///
/// # Safety
///
/// `bar` is the live bar on the UI thread, with no `STATE` borrow held: registering pumps.
pub(crate) unsafe fn reconcile(bar: HWND) {
    if RECONCILING.replace(true) {
        RECONCILE_AGAIN.set(true);
        return;
    }
    loop {
        let sta = LIFE.with(|l| l.borrow().sta);
        let want = STATE.with(|s| wanted(&s.borrow().cfg.taskbar.status, sta));
        let is_live = |source| LIFE.with(|l| l.borrow().watches.is_live(source));
        let done = pass(want, is_live, stopped, |source, on| if on { attach(bar, source) } else { detach(source) });
        if !done {
            RECONCILE_AGAIN.set(false);
            break;
        }
        sync_mask(bar);
        if !RECONCILE_AGAIN.replace(false) {
            break;
        }
    }
    RECONCILING.set(false);
}

/// Register `source`, then seed its snapshot so a change during registration is not missed.
unsafe fn attach(bar: HWND, source: Source) {
    let sink = LIFE.with(|l| l.borrow().watches.begin(source));
    let watch = open(source, sink, bar);
    let ok = watch.is_some();
    let spare = LIFE.with(|l| l.borrow_mut().watches.install(sink, watch));
    drop(spare);
    // A `stop` during registration retired the sink, so the new watch came back stale.
    if ok && !stopped() {
        refresh(bar, source, ALL_DIRTY);
    }
}

/// Register the watcher for `source`, or None when it cannot run.
///
/// # Safety
///
/// UI thread, no borrow held: registration calls into Windows services and may pump.
unsafe fn open(source: Source, sink: Sink, bar: HWND) -> Option<Boxed> {
    // The network and power units (7, 9) register their watchers here.
    let _ = bar;
    match source {
        Source::Volume => crate::status_audio_com::open(sink),
        Source::Network | Source::Power => None,
    }
}

/// Retire `source`'s generation, unregister it and forget its snapshot.
unsafe fn detach(source: Source) {
    let watch = LIFE.with(|l| {
        let mut l = l.borrow_mut();
        if source == Source::Power {
            l.battery = false;
        }
        l.watches.detach(source)
    });
    drop(watch);
    crate::status_publish::forget(source);
}

/// `WM_STATUS`: read the source its live generation marked dirty; stale wakes do nothing.
pub(crate) unsafe fn on_signal(bar: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some((source, dirty)) = SIGNAL.take(wparam, lparam) {
        refresh(bar, source, dirty);
    }
    LRESULT(0)
}

/// `steps` wheel detents over Volume: nudge the live endpoint and publish the value read back.
/// A wheel during a volume read that pumps is dropped.
///
/// # Safety
///
/// `bar` is the live bar on the UI thread with no `STATE` borrow held.
pub(crate) unsafe fn wheel(bar: HWND, steps: i32) {
    let Some((mut w, generation)) = LIFE.with(|l| l.borrow_mut().watches.lend(Source::Volume)) else { return };
    let reading = w.nudge(steps);
    match LIFE.with(|l| l.borrow_mut().watches.restore(Source::Volume, w, generation)) {
        Ok(()) => reading.into_iter().for_each(|r| publish(bar, r)),
        Err(stale) => drop(stale),
    }
}

/// Read `source` and publish what changed. A wake dispatched while a read pumps waits for that
/// read to end, and a read whose generation was retired meanwhile is dropped unpublished.
unsafe fn refresh(bar: HWND, source: Source, mut dirty: u32) {
    if dirty == 0 {
        return;
    }
    let i = source as usize;
    let nested = LIFE.with(|l| {
        let mut l = l.borrow_mut();
        l.again[i] |= dirty;
        std::mem::replace(&mut l.reading[i], true)
    });
    if nested {
        return;
    }
    loop {
        LIFE.with(|l| l.borrow_mut().again[i] = 0);
        let Some((mut w, generation)) = LIFE.with(|l| l.borrow_mut().watches.lend(source)) else { break };
        let reading = w.read(dirty);
        let back = LIFE.with(|l| l.borrow_mut().watches.restore(source, w, generation));
        match back {
            Ok(()) => {
                if let crate::status_watch::Reading::Battery(b) = &reading {
                    LIFE.with(|l| l.borrow_mut().battery = b.is_some());
                }
                publish(bar, reading);
            }
            Err(stale) => drop(stale),
        }
        dirty = LIFE.with(|l| l.borrow().again[i]);
        if dirty == 0 {
            break;
        }
    }
    LIFE.with(|l| l.borrow_mut().reading[i] = false);
}

/// Shutdown, from the bar's `WM_DESTROY`: no wake reaches the window any more, every
/// generation is retired before its registration goes, and the snapshots are dropped while
/// the window and the apartment still exist.
///
/// # Safety
///
/// UI thread, no borrow held: unregistering may pump.
pub(crate) unsafe fn stop() {
    SIGNAL.set_bar(0);
    let all = LIFE.with(|l| {
        let mut l = l.borrow_mut();
        l.stopped = true;
        l.battery = false;
        l.watches.stop_all()
    });
    drop(all);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.status = Default::default();
        s.invalidate_layout();
    });
}

#[cfg(test)]
#[path = "status_tests.rs"]
mod tests;
