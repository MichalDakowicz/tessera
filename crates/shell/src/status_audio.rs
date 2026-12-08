//! The volume source: which endpoint to watch, when to rebind it, and the wheel's nudge, over a
//! small `Core` so the decisions are unit tested (`status_audio_tests.rs`) against a fake.
//! `status_audio_com.rs` is the Core Audio side; its callbacks only raise the sink.

use crate::status_glyph::{percent_of, Volume};
use crate::status_watch::{Reading, Watch};

/// Dirty bit: the endpoint's level or mute changed.
pub(crate) const LEVEL: u32 = 1;
/// Dirty bit: the default endpoint or a device's state changed, so check the binding.
pub(crate) const BINDING: u32 = 2;

/// What the volume logic asks of Core Audio. Every call runs on the UI thread with no `STATE`
/// borrow held and may reach the audio service.
pub(crate) trait Core {
    /// The resolved default render endpoint, before its volume is activated.
    type Device;
    /// A live endpoint volume with this source's callback registered; dropping it unregisters.
    type Bound;
    /// The default `eRender/eMultimedia` endpoint and its id, None when there is none.
    unsafe fn default(&self) -> Option<(Vec<u16>, Self::Device)>;
    /// Activate the endpoint volume and register for its changes.
    unsafe fn bind(&self, device: Self::Device) -> Option<Self::Bound>;
    /// Master volume scalar and mute, None when the read failed (an invalidated endpoint).
    unsafe fn level(&self, bound: &Self::Bound) -> Option<(f32, bool)>;
    /// Set the master volume scalar with tessera's event context, leaving mute alone.
    unsafe fn set(&self, bound: &Self::Bound, scalar: f32);
}

/// The volume watch: the bound endpoint, if any, then the device watcher. Fields drop in order,
/// so the endpoint's callback goes before the device watcher's.
pub(crate) struct Audio<C: Core> {
    bound: Option<(Vec<u16>, C::Bound)>,
    core: C,
}

impl<C: Core> Audio<C> {
    pub(crate) fn new(core: C) -> Self {
        Self { bound: None, core }
    }

    /// Follow the default endpoint. The same endpoint keeps its registration unless `force`
    /// (its reads failed); a new one is bound only after the old one is unregistered.
    unsafe fn bind(&mut self, force: bool) {
        let found = self.core.default();
        let same = matches!((&found, &self.bound), (Some((id, _)), Some((cur, _))) if id == cur);
        if same && !force {
            return;
        }
        self.bound = None;
        crate::status_wheel::reset();
        self.bound = found.and_then(|(id, device)| Some((id, self.core.bind(device)?)));
    }

    unsafe fn level(&self) -> Option<Volume> {
        let (_, bound) = self.bound.as_ref()?;
        let (scalar, muted) = self.core.level(bound)?;
        Some(Volume::Live { percent: percent_of(scalar), muted })
    }

    /// Read after the `dirty` signals. With no endpoint every read tries to bind one; a read
    /// that fails (endpoint invalidated, audio service restarted) rebinds once and retries.
    pub(crate) unsafe fn volume(&mut self, dirty: u32) -> Volume {
        if dirty & BINDING != 0 || self.bound.is_none() {
            self.bind(false);
        }
        if let Some(v) = self.level() {
            return v;
        }
        if self.bound.is_none() {
            return Volume::Unavailable;
        }
        self.bind(true);
        self.level().unwrap_or_default()
    }

    /// `steps` wheel detents: nudge the live endpoint and read the applied value back. With no
    /// endpoint the steps are dropped and the read tries to bind one; when the endpoint's read
    /// fails they are dropped too and it rebinds, then reads once.
    pub(crate) unsafe fn nudge(&mut self, steps: i32) -> Volume {
        let Some((_, bound)) = &self.bound else { return self.volume(0) };
        match self.core.level(bound) {
            Some((now, _)) => {
                self.core.set(bound, crate::status_wheel::nudged(now, steps));
                self.volume(0)
            }
            None => {
                self.bind(true);
                self.level().unwrap_or_default()
            }
        }
    }
}

impl<C: Core + 'static> Watch for Audio<C> {
    unsafe fn read(&mut self, dirty: u32) -> Reading {
        Reading::Volume(self.volume(dirty))
    }

    unsafe fn nudge(&mut self, steps: i32) -> Option<Reading> {
        Some(Reading::Volume(Audio::nudge(self, steps)))
    }
}

#[cfg(test)]
#[path = "status_audio_tests.rs"]
mod tests;
