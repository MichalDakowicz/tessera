//! The one thing a status source's callback may do: mark its source dirty and wake the bar.
//!
//! Core Audio, NLM and WinRT deliver callbacks on their own pool threads. A callback shares
//! only the bar window handle and, per source, two atomics with the UI thread: the dirty bits
//! and a word packing the source's generation with its pending gate. It never touches `STATE`,
//! never blocks or allocates, and posts at most one `WM_STATUS` per source and generation until
//! the UI drains it. The UI clears the gate before draining, so a change during its read queues
//! another wake. A message or callback from a retired generation does nothing. Unit tested in
//! `status_signal_tests.rs`.

use std::sync::atomic::{AtomicIsize, AtomicU32, AtomicU64, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Posted to the bar: `wparam` is the `Source`, `lparam` the generation that raised it. Bar
/// window codes in use are `WM_APP + 1` (app bar), `+ 2` (Start files) and `+ 4` (bar
/// refresh); `+ 3` and `+ 5` to `+ 7` belong to Start, folder listing and grid popups, so the
/// status wake takes the next code no window uses yet.
pub(crate) const WM_STATUS: u32 = WM_APP + 8;

/// A status source that watches Windows. Notifications has none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Source {
    Volume,
    Network,
    Power,
}

impl Source {
    pub(crate) const ALL: [Self; 3] = [Self::Volume, Self::Network, Self::Power];

    pub(crate) fn from_index(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }
}

/// The low bit of a line's state: a wake is queued for its generation.
const PENDING: u64 = 1;

/// One source's shared atomics. `state` is `generation << 1 | pending`, so retiring a
/// generation and releasing its gate is one store that a late callback cannot undo.
struct Line {
    state: AtomicU64,
    dirty: AtomicU32,
}

/// The bar handle and every source's line, shared by the UI thread and the callbacks.
pub(crate) struct Signal {
    bar: AtomicIsize,
    lines: [Line; 3],
}

/// The process's signal. Tests make their own.
pub(crate) static SIGNAL: Signal = Signal::new();

/// What a sink keeps from registration: its source and the generation it belongs to. Copy and
/// thread safe, so a callback on any thread can raise it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Sink {
    pub source: Source,
    pub generation: u32,
}

#[allow(dead_code)] // Raised by the audio and network callbacks (units 6, 7).
impl Sink {
    /// Mark `bits` dirty and wake the bar once. Safe to call on any thread, at any time.
    pub(crate) fn raise(self, bits: u32) {
        SIGNAL.raise(self, bits, post);
    }
}

/// Post `WM_STATUS` to the bar. Returns whether the message was queued.
fn post(bar: isize, wparam: WPARAM, lparam: LPARAM) -> bool {
    // SAFETY: PostMessageW only queues; it takes a plain handle that may be stale (it then
    // fails, or lands on a reused window that ignores the code or fails the generation check).
    unsafe { PostMessageW(Some(HWND(bar as *mut _)), WM_STATUS, wparam, lparam).is_ok() }
}

impl Line {
    const fn new() -> Self {
        Self { state: AtomicU64::new(0), dirty: AtomicU32::new(0) }
    }

    fn generation(&self) -> u32 {
        (self.state.load(Ordering::Acquire) >> 1) as u32
    }
}

impl Signal {
    pub(crate) const fn new() -> Self {
        Self { bar: AtomicIsize::new(0), lines: [Line::new(), Line::new(), Line::new()] }
    }

    /// Where wakes go; 0 sends none. UI thread only.
    pub(crate) fn set_bar(&self, bar: isize) {
        self.bar.store(bar, Ordering::Release);
    }

    pub(crate) fn generation(&self, source: Source) -> u32 {
        self.lines[source as usize].generation()
    }

    /// Start `source`'s next generation, retiring the current one with its queued wake and
    /// dirty bits. Returns the sink for a registration made after this. UI thread only.
    pub(crate) fn renew(&self, source: Source) -> Sink {
        let line = &self.lines[source as usize];
        // Generation 0 is never handed out, so a zeroed message matches nothing.
        let generation = line.generation().wrapping_add(1).max(1);
        line.state.store(u64::from(generation) << 1, Ordering::Release);
        line.dirty.store(0, Ordering::Release);
        Sink { source, generation }
    }

    /// The callback side of `Sink::raise`, with the post supplied (a test records it).
    pub(crate) fn raise(&self, sink: Sink, bits: u32, post: impl FnOnce(isize, WPARAM, LPARAM) -> bool) {
        let line = &self.lines[sink.source as usize];
        let idle = u64::from(sink.generation) << 1;
        if line.state.load(Ordering::Acquire) & !PENDING != idle {
            return; // A retired sink.
        }
        line.dirty.fetch_or(bits, Ordering::AcqRel);
        // Take the gate only for this generation; a renewal in between makes this fail.
        if line.state.compare_exchange(idle, idle | PENDING, Ordering::AcqRel, Ordering::Acquire).is_err() {
            return;
        }
        let bar = self.bar.load(Ordering::Acquire);
        let (wparam, lparam) = (WPARAM(sink.source as usize), LPARAM(sink.generation as isize));
        if bar == 0 || !post(bar, wparam, lparam) {
            // The bits stay dirty; the next event tries again. No retry timer.
            let _ = line.state.compare_exchange(idle | PENDING, idle, Ordering::AcqRel, Ordering::Acquire);
        }
    }

    /// `WM_STATUS` on the UI thread: the dirty bits to read, or None for a stale or foreign
    /// message. Releases the gate before draining, so a change during the read wakes again.
    pub(crate) fn take(&self, wparam: WPARAM, lparam: LPARAM) -> Option<(Source, u32)> {
        let source = Source::from_index(wparam.0)?;
        let line = &self.lines[source as usize];
        let generation = u32::try_from(lparam.0).ok()?;
        if generation == 0 || line.generation() != generation {
            return None;
        }
        // Only the UI thread changes the generation, so this store keeps it.
        line.state.store(u64::from(generation) << 1, Ordering::Release);
        Some((source, line.dirty.swap(0, Ordering::AcqRel)))
    }
}

#[cfg(test)]
#[path = "status_signal_tests.rs"]
mod tests;
