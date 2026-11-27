//! Sound: master volume, mute, output devices. Reads are free; every change takes `Mode` and does nothing in
//! `Mode::DryRun` (tests and probes use only that).
#![allow(non_snake_case)]
use crate::settings::Mode;
use crate::util::*;
use serde_json::{Value, json};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::*;
use windows::Win32::System::Com::*;
use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR};

fn enumerator() -> Res<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(|e| e.message())
}

fn default_render() -> Res<IMMDevice> {
    unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia) }.map_err(|e| format!("no output device: {}", e.message()))
}

fn endpoint_volume() -> Res<IAudioEndpointVolume> {
    unsafe { default_render()?.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }.map_err(|e| e.message())
}

fn friendly_name(d: &IMMDevice) -> String {
    unsafe {
        let Ok(ps) = d.OpenPropertyStore(STGM_READ) else { return String::new() };
        let Ok(mut pv) = ps.GetValue(&PKEY_Device_FriendlyName) else { return String::new() };
        let s = PropVariantToBSTR(&pv).map(|b| b.to_string()).unwrap_or_default();
        let _ = PropVariantClear(&mut pv);
        s
    }
}

#[derive(Clone, Debug, Default)]
pub struct Volume {
    /// 0..=100
    pub level: u32,
    pub muted: bool,
    pub device: String,
}

/// Current master volume of the default output. Call with COM initialised.
pub fn volume() -> Res<Volume> {
    let d = default_render()?;
    let v = endpoint_volume()?;
    unsafe {
        let level = v.GetMasterVolumeLevelScalar().map_err(|e| e.message())?;
        let muted = v.GetMute().map_err(|e| e.message())?.as_bool();
        Ok(Volume { level: (level * 100.0).round() as u32, muted, device: friendly_name(&d) })
    }
}

pub fn set_volume(level: u32, mode: Mode) -> Res<Value> {
    let level = level.min(100);
    let cur = volume()?;
    if mode == Mode::DryRun {
        return Ok(json!({"dry_run": true, "would": format!("set volume of {} from {} to {level}", cur.device, cur.level)}));
    }
    unsafe { endpoint_volume()?.SetMasterVolumeLevelScalar(level as f32 / 100.0, std::ptr::null()) }.map_err(|e| e.message())?;
    Ok(json!({"volume": level}))
}

pub fn set_mute(mute: bool, mode: Mode) -> Res<Value> {
    let cur = volume()?;
    if mode == Mode::DryRun {
        return Ok(json!({"dry_run": true, "would": format!("{} {}", if mute { "mute" } else { "unmute" }, cur.device), "now_muted": cur.muted}));
    }
    unsafe { endpoint_volume()?.SetMute(mute, std::ptr::null()) }.map_err(|e| e.message())?;
    Ok(json!({"muted": mute}))
}

#[derive(Clone, Debug)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub default: bool,
}

/// Active output devices.
pub fn outputs() -> Res<Vec<Device>> {
    unsafe {
        let en = enumerator()?;
        let def_id = en.GetDefaultAudioEndpoint(eRender, eMultimedia).ok().and_then(|d| d.GetId().ok()).map(take_pwstr).unwrap_or_default();
        let col = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).map_err(|e| e.message())?;
        let n = col.GetCount().map_err(|e| e.message())?;
        let mut out = vec![];
        for i in 0..n {
            let Ok(d) = col.Item(i) else { continue };
            let id = d.GetId().map(take_pwstr).unwrap_or_default();
            out.push(Device { default: id == def_id, name: friendly_name(&d), id });
        }
        Ok(out)
    }
}

// IPolicyConfig (undocumented, stable since Windows 7; what every "switch output" tool uses). Only
// SetDefaultEndpoint is called; the earlier slots only keep the vtable order.
#[windows_core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn GetMixFormat(&self, id: PCWSTR, fmt: *mut *mut core::ffi::c_void) -> HRESULT;
    fn GetDeviceFormat(&self, id: PCWSTR, default: i32, fmt: *mut *mut core::ffi::c_void) -> HRESULT;
    fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
    fn SetDeviceFormat(&self, id: PCWSTR, a: *mut core::ffi::c_void, b: *mut core::ffi::c_void) -> HRESULT;
    fn GetProcessingPeriod(&self, id: PCWSTR, default: i32, a: *mut i64, b: *mut i64) -> HRESULT;
    fn SetProcessingPeriod(&self, id: PCWSTR, a: *mut i64) -> HRESULT;
    fn GetShareMode(&self, id: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
    fn SetShareMode(&self, id: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
    fn GetPropertyValue(&self, id: PCWSTR, store: i32, key: *const core::ffi::c_void, pv: *mut core::ffi::c_void) -> HRESULT;
    fn SetPropertyValue(&self, id: PCWSTR, store: i32, key: *const core::ffi::c_void, pv: *mut core::ffi::c_void) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: i32) -> HRESULT;
    fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
}

const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Make `id` the default output for every role. Apply path not exercised by tests.
pub fn set_default_output(id: &str, mode: Mode) -> Res<Value> {
    let devs = outputs()?;
    let d = devs.iter().find(|d| d.id == id || d.name.eq_ignore_ascii_case(id)).ok_or("no such output device")?;
    if mode == Mode::DryRun {
        return Ok(json!({"dry_run": true, "would": format!("make {} the default output", d.name)}));
    }
    unsafe {
        let pc: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL).map_err(|e| e.message())?;
        let w = wide(&d.id);
        for role in [eConsole.0, eMultimedia.0, eCommunications.0] {
            pc.SetDefaultEndpoint(PCWSTR(w.as_ptr()), role).ok().map_err(|e| e.message())?;
        }
    }
    Ok(json!({"default_output": d.name}))
}

pub fn probe() -> Value {
    let v = volume();
    json!({
        "volume": v.as_ref().map(|v| json!({"level": v.level, "muted": v.muted, "device": v.device})).unwrap_or_else(|e| json!({"error": e})),
        "outputs": outputs().map(|d| d.iter().map(|d| json!({"id": d.id, "name": d.name, "default": d.default})).collect::<Vec<_>>()).unwrap_or_default(),
    })
}
