//! The status sources' registrations, one slot per source, and the order they come and go in:
//! a new generation before each registration, the generation retired before each removal, so
//! a late callback from a removed sink can never wake the bar. Pure bookkeeping, unit tested in
//! `status_tests.rs`; `status.rs` makes the Windows calls with no borrow held.

use crate::status_glyph::{Battery, Network, Volume};
use crate::status_signal::{Signal, Sink, Source};

/// A fresh read of one source.
#[allow(dead_code)] // Read by the audio, network and power units (6, 7, 9).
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
}

/// Every dirty bit: the first read after subscribing, which seeds the snapshot.
pub(crate) const ALL_DIRTY: u32 = u32::MAX;

pub(crate) type Boxed = Box<dyn Watch>;

/// The live registrations and the signal their sinks raise.
pub(crate) struct Watches {
    signal: &'static Signal,
    slots: [Option<Boxed>; 3],
}

impl Watches {
    pub(crate) const fn new(signal: &'static Signal) -> Self {
        Self { signal, slots: [None, None, None] }
    }

    pub(crate) fn is_live(&self, source: Source) -> bool {
        self.slots[source as usize].is_some()
    }

    /// The sink for a registration about to be made. Any older registration's wakes go stale.
    pub(crate) fn begin(&self, source: Source) -> Sink {
        self.signal.renew(source)
    }

    /// Keep what `begin`'s registration produced. A failed one retires the sink it was handed,
    /// in case it registered anything before failing. Returns a watch to drop with no borrow
    /// held: the one already in the slot (a nested registration won) or the stale new one.
    pub(crate) fn install(&mut self, sink: Sink, watch: Option<Boxed>) -> Option<Boxed> {
        let slot = &mut self.slots[sink.source as usize];
        match watch {
            None => {
                if self.signal.generation(sink.source) == sink.generation {
                    self.signal.renew(sink.source);
                }
                None
            }
            Some(w) if self.signal.generation(sink.source) == sink.generation => slot.replace(w),
            stale => stale,
        }
    }

    /// Retire the source's generation, then hand back its watch to drop (unregister).
    pub(crate) fn detach(&mut self, source: Source) -> Option<Boxed> {
        self.signal.renew(source);
        self.slots[source as usize].take()
    }

    /// Borrow the watch out for a read that may pump; `restore` puts it back.
    pub(crate) fn lend(&mut self, source: Source) -> Option<(Boxed, u32)> {
        let w = self.slots[source as usize].take()?;
        Some((w, self.signal.generation(source)))
    }

    /// Return a lent watch. If its generation was retired during the read (the source was
    /// disabled, maybe enabled again), it comes back to be dropped and its reading is stale.
    pub(crate) fn restore(&mut self, source: Source, w: Boxed, generation: u32) -> Result<(), Boxed> {
        let slot = &mut self.slots[source as usize];
        if self.signal.generation(source) != generation || slot.is_some() {
            return Err(w);
        }
        *slot = Some(w);
        Ok(())
    }

    /// Shutdown: retire every generation, then hand back all watches to drop.
    pub(crate) fn stop_all(&mut self) -> [Option<Boxed>; 3] {
        for source in Source::ALL {
            self.signal.renew(source);
        }
        std::mem::take(&mut self.slots)
    }
}
