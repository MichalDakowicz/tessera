//! The status sources' registrations, one slot per source, and the order they come and go in:
//! a new generation before each registration, the generation retired before each removal, so
//! a late callback from a removed sink can never wake the bar. Pure bookkeeping, unit tested in
//! `status_tests.rs`; `status.rs` makes the Windows calls with no borrow held.

use crate::status_glyph::{Battery, Network, Volume};
use crate::status_signal::{Signal, Sink, Source};

/// A fresh read of one source.
#[allow(dead_code)] // Network and Battery are read by the network and power units (7, 9).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Reading {
    Volume(Volume),
    /// The preferred connection and its Wi-Fi SSID or network name.
    Network(Network, String),
    /// None: the system has no battery, so the cell collapses.
    Battery(Option<Battery>),
}

/// A source's live registration with Windows. Dropping it unregisters the callbacks and releases
/// the provider interfaces; the slot has retired its generation by then.
pub(crate) trait Watch {
    /// Read the providers after the `dirty` signals (`ALL_DIRTY` for the seed read).
    ///
    /// # Safety
    ///
    /// UI thread only, with no `STATE` borrow held: a read into another process can pump
    /// messages, including the next `WM_STATUS`.
    unsafe fn read(&mut self, dirty: u32) -> Reading;

    /// `steps` wheel detents over the cell (the volume source only): apply them and read back.
    ///
    /// # Safety
    ///
    /// As `read`.
    unsafe fn nudge(&mut self, steps: i32) -> Option<Reading> {
        let _ = steps;
        None
    }
}

/// Every dirty bit: the first read after subscribing, which seeds the snapshot.
pub(crate) const ALL_DIRTY: u32 = u32::MAX;

pub(crate) type Boxed = Box<dyn Watch>;

/// One source's registration: none, held here, or lent to a read that may pump. A lent
/// source stays live, so a reconcile or a mask sync during the read leaves it alone.
enum Slot {
    Empty,
    Held(Boxed),
    Lent,
}

impl Slot {
    /// Empty the slot, handing back a held watch to drop. A lent watch goes stale instead: its
    /// generation was retired first, so `restore` refuses it.
    fn take(&mut self) -> Option<Boxed> {
        match std::mem::replace(self, Slot::Empty) {
            Slot::Held(w) => Some(w),
            _ => None,
        }
    }
}

/// The live registrations and the signal their sinks raise.
pub(crate) struct Watches {
    signal: &'static Signal,
    slots: [Slot; 3],
}

impl Watches {
    pub(crate) const fn new(signal: &'static Signal) -> Self {
        Self { signal, slots: [Slot::Empty, Slot::Empty, Slot::Empty] }
    }

    pub(crate) fn is_live(&self, source: Source) -> bool {
        !matches!(self.slots[source as usize], Slot::Empty)
    }

    /// The sink for a registration about to be made. Any older registration's wakes go stale.
    pub(crate) fn begin(&self, source: Source) -> Sink {
        self.signal.renew(source)
    }

    /// Keep what `begin`'s registration produced. A failed one retires the sink it was handed,
    /// in case it registered anything before failing. Returns a watch to drop with no borrow
    /// held: the one already in the slot (a nested registration won) or the stale new one.
    pub(crate) fn install(&mut self, sink: Sink, watch: Option<Boxed>) -> Option<Boxed> {
        let current = self.signal.generation(sink.source) == sink.generation;
        match watch {
            None => {
                if current {
                    self.signal.renew(sink.source);
                }
                None
            }
            Some(w) if current => std::mem::replace(&mut self.slots[sink.source as usize], Slot::Held(w)).take(),
            stale => stale,
        }
    }

    /// Retire the source's generation, then hand back its watch to drop (unregister). A lent
    /// watch is dropped by `restore` when its read ends.
    pub(crate) fn detach(&mut self, source: Source) -> Option<Boxed> {
        self.signal.renew(source);
        self.slots[source as usize].take()
    }

    /// Borrow the watch out for a read that may pump; `restore` puts it back.
    pub(crate) fn lend(&mut self, source: Source) -> Option<(Boxed, u32)> {
        let slot = &mut self.slots[source as usize];
        match std::mem::replace(slot, Slot::Lent) {
            Slot::Held(w) => Some((w, self.signal.generation(source))),
            other => {
                *slot = other;
                None
            }
        }
    }

    /// Return a lent watch. If it was detached during the read (the source was disabled, maybe
    /// enabled again, or the bar stopped), it comes back to be dropped and its reading is stale.
    pub(crate) fn restore(&mut self, source: Source, w: Boxed, generation: u32) -> Result<(), Boxed> {
        let slot = &mut self.slots[source as usize];
        if !matches!(slot, Slot::Lent) {
            return Err(w);
        }
        if self.signal.generation(source) != generation {
            *slot = Slot::Empty;
            return Err(w);
        }
        *slot = Slot::Held(w);
        Ok(())
    }

    /// Shutdown: retire every generation, then hand back all held watches to drop.
    pub(crate) fn stop_all(&mut self) -> [Option<Boxed>; 3] {
        for source in Source::ALL {
            self.signal.renew(source);
        }
        self.slots.each_mut().map(Slot::take)
    }
}

/// One reconcile pass: attach (`true`) each wanted source that is not live and detach (`false`)
/// each live one no longer wanted. Every step may pump into the bar's `WM_DESTROY`, so the pass
/// ends as soon as `stopped` says so. Returns whether it finished with the bar still up.
pub(crate) fn pass(
    want: [bool; 3],
    live: impl Fn(Source) -> bool,
    stopped: impl Fn() -> bool,
    mut act: impl FnMut(Source, bool),
) -> bool {
    for source in Source::ALL {
        if stopped() {
            return false;
        }
        let on = want[source as usize];
        if on != live(source) {
            act(source, on);
        }
    }
    !stopped()
}
