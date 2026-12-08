//! Reads and wheel nudges of a source's watch on the UI thread. Either may pump: one claim per
//! source at a time, wakes that arrive meanwhile are queued and read when it ends.

use super::*;
use crate::status_publish::publish;
use crate::status_watch::{Reading, Watch};

/// `steps` wheel detents over Volume: nudge the live endpoint and publish the value read back.
/// A wheel during a volume read that pumps is dropped; a wake during the wheel is read after it.
///
/// # Safety
///
/// `bar` is the live bar on the UI thread with no `STATE` borrow held.
pub(crate) unsafe fn wheel(bar: HWND, steps: i32) {
    if claim(Source::Volume, 0) {
        run(bar, Source::Volume, |w| w.nudge(steps));
        drain(bar, Source::Volume);
    }
}

/// Read `source` and publish what changed. A wake dispatched while a read or wheel pumps
/// waits for it to end, and a read whose generation was retired meanwhile is dropped.
pub(super) unsafe fn refresh(bar: HWND, source: Source, dirty: u32) {
    if dirty != 0 && claim(source, dirty) {
        drain(bar, source);
    }
}

/// Queue `dirty` for `source` and claim its watch. False when a read or wheel already holds it:
/// that one reads the queued bits when it ends.
fn claim(source: Source, dirty: u32) -> bool {
    LIFE.with(|l| {
        let mut l = l.borrow_mut();
        l.again[source as usize] |= dirty;
        !std::mem::replace(&mut l.reading[source as usize], true)
    })
}

/// Read the bits queued for the claimed `source` until none are left, then release the claim.
unsafe fn drain(bar: HWND, source: Source) {
    loop {
        let dirty = LIFE.with(|l| std::mem::take(&mut l.borrow_mut().again[source as usize]));
        if dirty == 0 || !run(bar, source, |w| Some(w.read(dirty))) {
            break;
        }
    }
    LIFE.with(|l| l.borrow_mut().reading[source as usize] = false);
}

/// Lend the claimed `source`'s watch to `f`, which may pump, and publish its reading if the
/// watch is still current when it comes back. False when the source has no watch.
unsafe fn run(bar: HWND, source: Source, f: impl FnOnce(&mut dyn Watch) -> Option<Reading>) -> bool {
    let Some((mut w, generation)) = LIFE.with(|l| l.borrow_mut().watches.lend(source)) else { return false };
    let reading = f(&mut *w);
    match LIFE.with(|l| l.borrow_mut().watches.restore(source, w, generation)) {
        Ok(()) => {
            if let Some(Reading::Battery(b)) = &reading {
                LIFE.with(|l| l.borrow_mut().battery = b.is_some());
            }
            reading.into_iter().for_each(|r| publish(bar, r));
        }
        Err(stale) => drop(stale),
    }
    true
}

#[cfg(test)]
mod tests;
