//! Native Windows Core Audio Master Volume reader/setter via COM `IAudioEndpointVolume`.
//! Zero external crates — pure Win32 COM vtable FFI with graceful fallback.

use core::ffi::c_void;
use std::ptr::null_mut;
use windows_sys::core::GUID;
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};

// CLSID_MMDeviceEnumerator = {BCDE0395-E52F-467C-8E3D-C4579291692E}
const CLSID_MM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
// IID_IMMDeviceEnumerator = {A95664D2-9614-4F35-A746-DE8DB63617E6}
const IID_IMM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
// IID_IAudioEndpointVolume = {5CDF2C82-841E-4546-9722-0CF74078229A}
const IID_IAUDIO_ENDPOINT_VOLUME: GUID = GUID::from_u128(0x5CDF2C82_841E_4546_9722_0CF74078229A);

#[repr(C)]
struct IUnknownVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct IMMDeviceEnumeratorVtbl {
    base: IUnknownVtbl,
    enum_audio_endpoints: *const c_void,
    get_default_audio_endpoint:
        unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> i32,
}

#[repr(C)]
struct IMMDeviceVtbl {
    base: IUnknownVtbl,
    activate: unsafe extern "system" fn(
        *mut c_void,
        *const GUID,
        u32,
        *mut c_void,
        *mut *mut c_void,
    ) -> i32,
}

#[repr(C)]
struct IAudioEndpointVolumeVtbl {
    base: IUnknownVtbl,
    register_control_change_notify: *const c_void,
    unregister_control_change_notify: *const c_void,
    get_channel_count: *const c_void,
    set_master_volume_level: *const c_void,
    set_master_volume_level_scalar:
        unsafe extern "system" fn(*mut c_void, f32, *const GUID) -> i32,
    get_master_volume_level: *const c_void,
    get_master_volume_level_scalar: unsafe extern "system" fn(*mut c_void, *mut f32) -> i32,
    set_channel_volume_level: *const c_void,
    set_channel_volume_level_scalar: *const c_void,
    get_channel_volume_level: *const c_void,
    get_channel_volume_level_scalar: *const c_void,
    set_mute: unsafe extern "system" fn(*mut c_void, i32, *const GUID) -> i32,
    get_mute: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32,
}

pub struct AudioControl {
    endpoint: *mut c_void,
    mic_endpoint: *mut c_void,
}

unsafe fn activate_endpoint(data_flow: u32) -> *mut c_void {
    let mut enumerator: *mut c_void = null_mut();
    let hr = CoCreateInstance(
        &CLSID_MM_DEVICE_ENUMERATOR,
        null_mut(),
        CLSCTX_ALL,
        &IID_IMM_DEVICE_ENUMERATOR,
        &mut enumerator,
    );
    if hr < 0 || enumerator.is_null() {
        return null_mut();
    }
    let enum_vtbl = &*(*(enumerator as *const *const IMMDeviceEnumeratorVtbl));
    let mut device: *mut c_void = null_mut();
    let hr2 = (enum_vtbl.get_default_audio_endpoint)(enumerator, data_flow, 0, &mut device);
    (enum_vtbl.base.release)(enumerator);
    if hr2 < 0 || device.is_null() {
        return null_mut();
    }
    let dev_vtbl = &*(*(device as *const *const IMMDeviceVtbl));
    let mut endpoint: *mut c_void = null_mut();
    let hr3 = (dev_vtbl.activate)(
        device,
        &IID_IAUDIO_ENDPOINT_VOLUME,
        CLSCTX_ALL,
        null_mut(),
        &mut endpoint,
    );
    (dev_vtbl.base.release)(device);
    if hr3 < 0 {
        return null_mut();
    }
    endpoint
}

impl AudioControl {
    pub fn new() -> Self {
        unsafe {
            CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
            // eRender = 0 (Speakers), eCapture = 1 (Microphone)
            let endpoint = activate_endpoint(0);
            let mic_endpoint = activate_endpoint(1);
            Self {
                endpoint,
                mic_endpoint,
            }
        }
    }

    pub fn is_mic_muted(&self) -> Option<bool> {
        if self.mic_endpoint.is_null() {
            return None;
        }
        unsafe {
            let vtbl = &*(*(self.mic_endpoint as *const *const IAudioEndpointVolumeVtbl));
            let mut muted: i32 = 0;
            if (vtbl.get_mute)(self.mic_endpoint, &mut muted) < 0 {
                return None;
            }
            Some(muted != 0)
        }
    }

    pub fn toggle_mic_mute(&self) -> Option<bool> {
        let cur = self.is_mic_muted()?;
        unsafe {
            let vtbl = &*(*(self.mic_endpoint as *const *const IAudioEndpointVolumeVtbl));
            let _ = (vtbl.set_mute)(self.mic_endpoint, if cur { 0 } else { 1 }, std::ptr::null());
        }
        Some(!cur)
    }

    /// Returns `(volume_percent_0_to_100, is_muted)`.
    pub fn get_state(&self) -> Option<(u8, bool)> {
        if self.endpoint.is_null() {
            return None;
        }
        unsafe {
            let vtbl = &*(*(self.endpoint as *const *const IAudioEndpointVolumeVtbl));
            let mut scalar: f32 = 0.0;
            let mut muted: i32 = 0;
            if (vtbl.get_master_volume_level_scalar)(self.endpoint, &mut scalar) < 0 {
                return None;
            }
            let _ = (vtbl.get_mute)(self.endpoint, &mut muted);
            Some(((scalar.clamp(0.0, 1.0) * 100.0).round() as u8, muted != 0))
        }
    }

    /// Set master volume to `0.0..=1.0` scalar.
    pub fn set_scalar(&self, val: f32) -> bool {
        if self.endpoint.is_null() {
            return false;
        }
        unsafe {
            let vtbl = &*(*(self.endpoint as *const *const IAudioEndpointVolumeVtbl));
            let _ = (vtbl.set_mute)(self.endpoint, 0, std::ptr::null());
            (vtbl.set_master_volume_level_scalar)(
                self.endpoint,
                val.clamp(0.0, 1.0),
                std::ptr::null(),
            ) >= 0
        }
    }

    pub fn step_volume(&self, delta_pct: i32) -> Option<(u8, bool)> {
        let (cur, _) = self.get_state()?;
        let next = (cur as i32 + delta_pct).clamp(0, 100) as f32 / 100.0;
        self.set_scalar(next);
        self.get_state()
    }

    pub fn toggle_mute(&self) -> Option<(u8, bool)> {
        if self.endpoint.is_null() {
            return None;
        }
        let (vol, muted) = self.get_state()?;
        unsafe {
            let vtbl = &*(*(self.endpoint as *const *const IAudioEndpointVolumeVtbl));
            let _ = (vtbl.set_mute)(self.endpoint, if muted { 0 } else { 1 }, std::ptr::null());
        }
        Some((vol, !muted))
    }
}

impl Drop for AudioControl {
    fn drop(&mut self) {
        unsafe {
            if !self.endpoint.is_null() {
                let vtbl = &*(*(self.endpoint as *const *const IAudioEndpointVolumeVtbl));
                (vtbl.base.release)(self.endpoint);
            }
            if !self.mic_endpoint.is_null() {
                let vtbl = &*(*(self.mic_endpoint as *const *const IAudioEndpointVolumeVtbl));
                (vtbl.base.release)(self.mic_endpoint);
            }
        }
    }
}
