//! The one thing a status source's callback may do: mark its source dirty and wake the bar.
//!
//! Core Audio, NLM and WinRT deliver callbacks on their own pool threads. A callback shares
//! only the bar window handle and, per source, one atomic word packing the source's
//! generation, its dirty bits and its pending gate. It never touches `STATE`, never blocks or
//! allocates, and posts at most one `WM_STATUS` per source and generation until the UI drains
//! it. The UI clears the gate and the bits in one swap, so a change during its read queues
//! another wake. A message or callback from a retired generation does nothing, and a sink
//! retired mid-raise cannot leave bits in the next generation. Unit tested in
//! `status_signal_tests.rs`.

use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};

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

/// The low bit of a line: a wake is queued for its generation. The dirty bits sit above it
/// and the generation in the high half, so retiring a generation also drops its gate and bits
/// in one store that a late callback cannot undo.
const PENDING: u64 = 1;

/// The dirty bits a sink can raise: the low 31.
const DIRTY_BITS: u32 = u32::MAX >> 1;

fn idle(generation: u32) -> u64 {
    u64::from(generation) << 32
}

fn generation_of(state: u64) -> u32 {
    (state >> 32) as u32
}

/// The bar handle and every source's line, shared by the UI thread and the callbacks.
pub(crate) struct Signal {
    bar: AtomicIsize,
    lines: [AtomicU64; 3],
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

impl Signal {
    pub(crate) const fn new() -> Self {
        Self { bar: AtomicIsize::new(0), lines: [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)] }
    }

    /// Where wakes go; 0 sends none. UI thread only.
    pub(crate) fn set_bar(&self, bar: isize) {
        self.bar.store(bar, Ordering::Release);
    }

    pub(crate) fn generation(&self, source: Source) -> u32 {
        generation_of(self.lines[source as usize].load(Ordering::Acquire))
    }

    /// Start `source`'s next generation, retiring the current one with its queued wake and
    /// dirty bits. Returns the sink for a registration made after this. UI thread only.
    pub(crate) fn renew(&self, source: Source) -> Sink {
        // Generation 0 is never handed out, so a zeroed message matches nothing.
        let generation = self.generation(source).wrapping_add(1).max(1);
        self.lines[source as usize].store(idle(generation), Ordering::Release);
        Sink { source, generation }
    }

    /// The callback side of `Sink::raise`, with the post supplied (a test records it).
    pub(crate) fn raise(&self, sink: Sink, bits: u32, post: impl FnOnce(isize, WPARAM, LPARAM) -> bool) {
        let line = &self.lines[sink.source as usize];
        let mine = |s: u64| generation_of(s) == sink.generation;
        let set = u64::from(bits & DIRTY_BITS) << 1 | PENDING;
        // Mark and take the gate in one step, only while this generation is current.
        let Ok(before) = line.try_update(Ordering::AcqRel, Ordering::Acquire, |s| mine(s).then_some(s | set)) else {
            return; // A retired sink.
        };
        if before & PENDING != 0 {
            return; // A wake is already queued.
        }
        let bar = self.bar.load(Ordering::Acquire);
        let (wparam, lparam) = (WPARAM(sink.source as usize), LPARAM(sink.generation as isize));
        if bar == 0 || !post(bar, wparam, lparam) {
            // The bits stay dirty; the next event tries again. No retry timer.
            let _ = line.try_update(Ordering::AcqRel, Ordering::Acquire, |s| mine(s).then_some(s & !PENDING));
        }
    }

    /// `WM_STATUS` on the UI thread: the dirty bits to read, or None for a stale, foreign or
    /// empty message. Releases the gate as it drains, so a change during the read wakes again.
    pub(crate) fn take(&self, wparam: WPARAM, lparam: LPARAM) -> Option<(Source, u32)> {
        let source = Source::from_index(wparam.0)?;
        let generation = u32::try_from(lparam.0).ok()?;
        if generation == 0 || self.generation(source) != generation {
            return None;
        }
        // Only the UI thread changes the generation, so this swap keeps it.
        let state = self.lines[source as usize].swap(idle(generation), Ordering::AcqRel);
        let dirty = (state >> 1) as u32 & DIRTY_BITS;
        (dirty != 0).then_some((source, dirty))
    }
}

#[cfg(test)]
#[path = "status_signal_tests.rs"]
mod tests;
