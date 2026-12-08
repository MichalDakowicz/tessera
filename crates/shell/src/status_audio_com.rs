//! Core Audio for the volume source: the device enumerator with its notification client, and
//! the default endpoint's `IAudioEndpointVolume` with its callback. Both callbacks arrive on
//! audio service threads and only raise the sink; every read and registration runs on the UI
//! thread in `status_audio.rs`.

use windows::core::{implement, Result, GUID, PCWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};

use crate::status_audio::{Audio, Core, BINDING, LEVEL};
use crate::status_signal::Sink;
use crate::status_watch::Boxed;

/// Passed with tessera's own volume changes, so their `OnNotify` is recognised and skipped: the
/// wheel already read the applied value back.
const CONTEXT: GUID = GUID::from_u128(0x5b0e_37c1_9d2a_4f6e_8a41_c7d3_e2f0_a915);

/// Whether a default-device change concerns the watched endpoint.
pub(crate) fn watched_default(flow: EDataFlow, role: ERole) -> bool {
    flow == eRender && role == eMultimedia
}

/// Device changes: a new default render endpoint, or a device changing state (unplugged,
/// disabled, back again), mark the binding dirty. Property changes are ignored.
#[implement(IMMNotificationClient)]
struct Devices(Sink);

impl IMMNotificationClient_Impl for Devices_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.0.raise(BINDING);
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if watched_default(flow, role) {
            self.0.raise(BINDING);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// Level and mute changes on the bound endpoint, except tessera's own.
#[implement(IAudioEndpointVolumeCallback)]
struct Level(Sink);

impl IAudioEndpointVolumeCallback_Impl for Level_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        // SAFETY: Core Audio passes a payload valid for this call, or null; it is only read here.
        let own = unsafe { data.as_ref() }.is_some_and(|d| d.guidEventContext == CONTEXT);
        if !own {
            self.0.raise(LEVEL);
        }
        Ok(())
    }
}

/// The enumerator and its registered device client; dropping it unregisters the client.
pub(crate) struct Com {
    sink: Sink,
    enumerator: IMMDeviceEnumerator,
    devices: IMMNotificationClient,
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: UI thread; `devices` was registered on `enumerator` in `open`, and no
        // callback waits on this thread, so unregistering cannot deadlock.
        let _ = unsafe { self.enumerator.UnregisterEndpointNotificationCallback(&self.devices) };
    }
}

/// An activated endpoint volume with `Level` registered on it.
pub(crate) struct Bound {
    volume: IAudioEndpointVolume,
    level: IAudioEndpointVolumeCallback,
}

impl Drop for Bound {
    fn drop(&mut self) {
        // SAFETY: UI thread; `level` was registered on `volume` in `bind`. A late `OnNotify`
        // from it is stale or re-reads the live endpoint, both harmless.
        let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.level) };
    }
}

/// Register the device watcher; the seed read binds the default endpoint.
///
/// # Safety
///
/// UI thread with COM initialised as an STA, no `STATE` borrow held.
pub(crate) unsafe fn open(sink: Sink) -> Option<Boxed> {
    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER).ok()?;
    let devices: IMMNotificationClient = Devices(sink).into();
    enumerator.RegisterEndpointNotificationCallback(&devices).ok()?;
    Some(Box::new(Audio::new(Com { sink, enumerator, devices })))
}

impl Core for Com {
    type Device = IMMDevice;
    type Bound = Bound;

    unsafe fn default(&self) -> Option<(Vec<u16>, IMMDevice)> {
        let device = self.enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        let p = device.GetId().ok()?;
        let id = p.as_wide().to_vec();
        // The id string is the caller's, allocated with the COM task allocator.
        CoTaskMemFree(Some(p.0 as *const _));
        Some((id, device))
    }

    unsafe fn bind(&self, device: IMMDevice) -> Option<Bound> {
        let volume: IAudioEndpointVolume = device.Activate(CLSCTX_INPROC_SERVER, None).ok()?;
        let level: IAudioEndpointVolumeCallback = Level(self.sink).into();
        volume.RegisterControlChangeNotify(&level).ok()?;
        Some(Bound { volume, level })
    }

    unsafe fn level(&self, b: &Bound) -> Option<(f32, bool)> {
        Some((b.volume.GetMasterVolumeLevelScalar().ok()?, b.volume.GetMute().ok()?.as_bool()))
    }

    unsafe fn set(&self, b: &Bound, scalar: f32) {
        // A failure shows in the read-back, which then rebinds.
        let _ = b.volume.SetMasterVolumeLevelScalar(scalar, &CONTEXT);
    }
}
