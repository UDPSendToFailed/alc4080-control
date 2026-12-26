use crate::models::EndpointVolume;
use std::collections::{HashMap, HashSet};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eAll, eCapture,
    eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::PCWSTR;

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Ok(Self { should_uninit: true })
        } else if hr == RPC_E_CHANGED_MODE {
            // Thread already initialized with STA (e.g., Tauri UI thread).
            Ok(Self { should_uninit: false })
        } else {
            Err(format!("CoInitializeEx failed: {hr:?}"))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

fn device_id_string(device: &IMMDevice) -> Option<String> {
    let pwstr = unsafe { device.GetId().ok()? };
    let s = unsafe { pwstr.to_string().ok() };
    unsafe {
        windows::Win32::System::Com::CoTaskMemFree(Some(pwstr.as_ptr() as *const _));
    }
    s
}

/// Extract the bare `{guid}` endpoint suffix from an MMDEVAPI ID like
/// `{0.0.0.00000000}.{6e2ab5c7-05e9-436e-87f4-6bc0d1dbfe96}`.
fn endpoint_guid(mmdev_id: &str) -> String {
    mmdev_id
        .rsplit_once('.')
        .map(|(_, g)| g.to_ascii_lowercase())
        .unwrap_or_else(|| mmdev_id.to_ascii_lowercase())
}

fn read_volume_from_device(device: &IMMDevice) -> Option<EndpointVolume> {
    let ep_vol: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None).ok()? };
    let scalar = unsafe { ep_vol.GetMasterVolumeLevelScalar().ok()? };
    let db = unsafe { ep_vol.GetMasterVolumeLevel().ok()? };
    let muted = unsafe { ep_vol.GetMute().ok()? }.as_bool();
    let (mut min_db, mut max_db, mut step_db) = (0.0f32, 0.0f32, 0.0f32);
    let _ = unsafe { ep_vol.GetVolumeRange(&mut min_db, &mut max_db, &mut step_db) };
    let channel_count = unsafe { ep_vol.GetChannelCount().unwrap_or(0) };
    let (channels, balance) = if channel_count >= 2 {
        match (
            unsafe { ep_vol.GetChannelVolumeLevelScalar(0) },
            unsafe { ep_vol.GetChannelVolumeLevelScalar(1) },
        ) {
            (Ok(l), Ok(r)) => (Some([l, r]), Some(crate::protocol::compute_stereo_balance(l, r))),
            _ => (None, None),
        }
    } else {
        (None, None)
    };
    Some(EndpointVolume {
        scalar,
        percent: (scalar * 100.0).round(),
        db,
        muted,
        min_db,
        max_db,
        step_db,
        channel_count,
        balance,
        channels,
    })
}

/// Query default Render and Capture endpoint lowercase `{guid}` IDs (eConsole role).
pub fn query_default_endpoints() -> HashSet<String> {
    let mut set = HashSet::new();
    let Ok(_com) = ComGuard::init() else {
        return set;
    };
    let enumerator: Result<IMMDeviceEnumerator, _> =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) };
    let Ok(enumerator) = enumerator else {
        return set;
    };
    for flow in [eRender, eCapture] {
        if let Ok(dev) = unsafe { enumerator.GetDefaultAudioEndpoint(flow, eConsole) }
            && let Some(id) = device_id_string(&dev)
        {
            set.insert(endpoint_guid(&id));
        }
    }
    set
}

/// Query live Core Audio volume and mute state keyed by lowercase `{guid}`.
pub fn query_all_volumes() -> HashMap<String, EndpointVolume> {
    let mut map = HashMap::new();
    let Ok(_com) = ComGuard::init() else {
        return map;
    };
    let enumerator: Result<IMMDeviceEnumerator, _> =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) };
    let Ok(enumerator) = enumerator else {
        return map;
    };
    let Ok(collection) = (unsafe { enumerator.EnumAudioEndpoints(eAll, DEVICE_STATE_ACTIVE) })
    else {
        return map;
    };
    let Ok(count) = (unsafe { collection.GetCount() }) else {
        return map;
    };
    for i in 0..count {
        let Ok(dev) = (unsafe { collection.Item(i) }) else {
            continue;
        };
        let Some(id) = device_id_string(&dev) else {
            continue;
        };
        if let Some(vol) = read_volume_from_device(&dev) {
            map.insert(endpoint_guid(&id), vol);
        }
    }
    map
}

fn find_mmdevice_by_guid(guid: &str) -> Result<(ComGuard, IMMDevice), String> {
    let com = ComGuard::init()?;
    let target = guid.to_ascii_lowercase();
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|e| format!("CoCreateInstance(MMDeviceEnumerator) failed: {e}"))?;
    let collection = unsafe { enumerator.EnumAudioEndpoints(eAll, DEVICE_STATE_ACTIVE) }
        .map_err(|e| format!("EnumAudioEndpoints failed: {e}"))?;
    let count = unsafe { collection.GetCount() }.map_err(|e| format!("GetCount failed: {e}"))?;
    for i in 0..count {
        let Ok(dev) = (unsafe { collection.Item(i) }) else {
            continue;
        };
        let Some(id) = device_id_string(&dev) else {
            continue;
        };
        if endpoint_guid(&id) == target || id.to_ascii_lowercase() == target {
            return Ok((com, dev));
        }
    }
    // Also attempt direct lookup if caller passed a full MMDEVAPI ID.
    let wide: Vec<u16> = guid.encode_utf16().chain(std::iter::once(0)).collect();
    if let Ok(dev) = unsafe { enumerator.GetDevice(PCWSTR(wide.as_ptr())) } {
        return Ok((com, dev));
    }
    Err(format!("Active audio endpoint {guid} not found."))
}

pub fn set_volume_scalar(endpoint_id: &str, scalar: f32) -> Result<EndpointVolume, String> {
    if !(0.0..=1.0).contains(&scalar) {
        return Err("Volume scalar must be between 0.0 and 1.0.".to_string());
    }
    let (_com, dev) = find_mmdevice_by_guid(endpoint_id)?;
    let ep_vol: IAudioEndpointVolume = unsafe { dev.Activate(CLSCTX_ALL, None) }
        .map_err(|e| format!("Activate(IAudioEndpointVolume) failed: {e}"))?;
    unsafe { ep_vol.SetMasterVolumeLevelScalar(scalar, std::ptr::null()) }
        .map_err(|e| format!("SetMasterVolumeLevelScalar failed: {e}"))?;
    read_volume_from_device(&dev).ok_or_else(|| "Failed to read back updated volume.".to_string())
}

pub fn set_mute(endpoint_id: &str, muted: bool) -> Result<EndpointVolume, String> {
    let (_com, dev) = find_mmdevice_by_guid(endpoint_id)?;
    let ep_vol: IAudioEndpointVolume = unsafe { dev.Activate(CLSCTX_ALL, None) }
        .map_err(|e| format!("Activate(IAudioEndpointVolume) failed: {e}"))?;
    unsafe { ep_vol.SetMute(muted, std::ptr::null()) }
        .map_err(|e| format!("SetMute failed: {e}"))?;
    read_volume_from_device(&dev).ok_or_else(|| "Failed to read back updated mute state.".to_string())
}

pub fn set_balance(endpoint_id: &str, balance: f32) -> Result<EndpointVolume, String> {
    if !(-1.0..=1.0).contains(&balance) {
        return Err("Balance must be between -1.0 (L) and 1.0 (R).".to_string());
    }
    let (_com, dev) = find_mmdevice_by_guid(endpoint_id)?;
    let ep_vol: IAudioEndpointVolume = unsafe { dev.Activate(CLSCTX_ALL, None) }
        .map_err(|e| format!("Activate(IAudioEndpointVolume) failed: {e}"))?;
    let count = unsafe { ep_vol.GetChannelCount() }
        .map_err(|e| format!("GetChannelCount failed: {e}"))?;
    if count < 2 {
        return Err("Endpoint has fewer than 2 channels; balance is not supported.".to_string());
    }
    let l = unsafe { ep_vol.GetChannelVolumeLevelScalar(0) }
        .map_err(|e| format!("GetChannelVolumeLevelScalar(0) failed: {e}"))?;
    let r = unsafe { ep_vol.GetChannelVolumeLevelScalar(1) }
        .map_err(|e| format!("GetChannelVolumeLevelScalar(1) failed: {e}"))?;
    let master = l.max(r);
    let (new_l, new_r) = crate::protocol::apply_stereo_balance(master, balance);
    unsafe { ep_vol.SetChannelVolumeLevelScalar(0, new_l, std::ptr::null()) }
        .map_err(|e| format!("SetChannelVolumeLevelScalar(0) failed: {e}"))?;
    unsafe { ep_vol.SetChannelVolumeLevelScalar(1, new_r, std::ptr::null()) }
        .map_err(|e| format!("SetChannelVolumeLevelScalar(1) failed: {e}"))?;
    read_volume_from_device(&dev).ok_or_else(|| "Failed to read back updated balance.".to_string())
}

// IPolicyConfig (CLSID {870AF99C-171D-4F9E-AF0D-E63DF40C2BC9}, IID {F8679F50-850A-41CF-9C72-430F290290C8})
// Triggers live IMMNotificationClient::OnPropertyValueChanged notifications to audiodg.exe and RtkAudUService64.exe.
const CLSID_POLICY_CONFIG: windows::core::GUID =
    windows::core::GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IID_POLICY_CONFIG: windows::core::GUID =
    windows::core::GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

#[repr(C)]
#[derive(Copy, Clone)]
struct PropertyKey {
    fmtid: windows::core::GUID,
    pid: u32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RawPropVariant {
    vt: u16,
    reserved1: u16,
    reserved2: u16,
    reserved3: u16,
    data: [u8; 16],
}

impl RawPropVariant {
    fn empty() -> Self {
        Self { vt: 0, reserved1: 0, reserved2: 0, reserved3: 0, data: [0; 16] }
    }

    fn ui4(value: u32) -> Self {
        let mut data = [0u8; 16];
        data[0..4].copy_from_slice(&value.to_le_bytes());
        Self { vt: 19, reserved1: 0, reserved2: 0, reserved3: 0, data } // VT_UI4
    }

    fn as_u32(&self) -> Option<u32> {
        // VT_UI4 (19), VT_I4 (3), VT_INT (22), VT_UINT (23)
        if matches!(self.vt, 3 | 19 | 22 | 23) {
            Some(u32::from_le_bytes([self.data[0], self.data[1], self.data[2], self.data[3]]))
        } else {
            None
        }
    }
}

#[repr(C)]
struct PolicyConfigVtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
    get_mix_format: usize,
    get_device_format: unsafe extern "system" fn(
        *mut std::ffi::c_void,
        PCWSTR,
        i32,
        *mut *mut std::ffi::c_void,
    ) -> windows::core::HRESULT,
    reset_device_format: usize,
    set_device_format: unsafe extern "system" fn(
        *mut std::ffi::c_void,
        PCWSTR,
        *const std::ffi::c_void,
        *const std::ffi::c_void,
    ) -> windows::core::HRESULT,
    get_processing_period: usize,
    set_processing_period: usize,
    get_share_mode: usize,
    set_share_mode: usize,
    get_property_value: unsafe extern "system" fn(
        *mut std::ffi::c_void,
        PCWSTR,
        i32,
        *const PropertyKey,
        *mut RawPropVariant,
    ) -> windows::core::HRESULT,
    set_property_value: unsafe extern "system" fn(
        *mut std::ffi::c_void,
        PCWSTR,
        i32,
        *const PropertyKey,
        *const RawPropVariant,
    ) -> windows::core::HRESULT,
    set_default_endpoint: unsafe extern "system" fn(
        *mut std::ffi::c_void,
        PCWSTR,
        u32,
    ) -> windows::core::HRESULT,
    set_endpoint_visibility: usize,
}

struct PolicyConfigGuard(*mut std::ffi::c_void);

impl PolicyConfigGuard {
    fn create() -> Result<Self, String> {
        let obj: windows::core::IUnknown =
            unsafe { CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL) }
                .map_err(|e| format!("CoCreateInstance(IPolicyConfig) failed: {e}"))?;
        let mut raw_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = unsafe {
            windows::core::Interface::query(&obj, &IID_POLICY_CONFIG, &mut raw_ptr)
        };
        if hr.is_err() || raw_ptr.is_null() {
            return Err(format!("QueryInterface(IPolicyConfig) failed: {hr:?}"));
        }
        Ok(Self(raw_ptr))
    }

    fn vtbl(&self) -> &PolicyConfigVtbl {
        unsafe { &*(*(self.0 as *const *const PolicyConfigVtbl)) }
    }
}

impl Drop for PolicyConfigGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                (self.vtbl().release)(self.0);
            }
        }
    }
}

/// Read a DWORD property from an endpoint's FxProperties via IPolicyConfig.
pub fn get_fx_dword_notify(endpoint_id: &str, fmtid: u128, pid: u32) -> Result<Option<u32>, String> {
    let (_com, dev) = find_mmdevice_by_guid(endpoint_id)?;
    let full_id = device_id_string(&dev).ok_or_else(|| "Failed to get full MMDEVAPI device ID.".to_string())?;
    let wide: Vec<u16> = full_id.encode_utf16().chain(std::iter::once(0)).collect();
    let pc = PolicyConfigGuard::create()?;
    let pkey = PropertyKey {
        fmtid: windows::core::GUID::from_u128(fmtid),
        pid,
    };
    let mut pv = RawPropVariant::empty();
    let hr = unsafe { (pc.vtbl().get_property_value)(pc.0, PCWSTR(wide.as_ptr()), 1, &pkey, &mut pv) };
    if hr.is_err() {
        return Err(format!("IPolicyConfig::GetPropertyValue failed: {hr:?}"));
    }
    Ok(pv.as_u32())
}

/// Set the Windows default audio endpoint across eConsole (0), eMultimedia (1), and eCommunications (2).
pub fn set_default_endpoint(endpoint_id: &str) -> Result<(), String> {
    let (_com, dev) = find_mmdevice_by_guid(endpoint_id)?;
    let full_id = device_id_string(&dev)
        .ok_or_else(|| "Failed to get full MMDEVAPI device ID.".to_string())?;
    let wide: Vec<u16> = full_id.encode_utf16().chain(std::iter::once(0)).collect();
    let pc = PolicyConfigGuard::create()?;
    for role in [0u32, 1u32, 2u32] {
        let hr = unsafe { (pc.vtbl().set_default_endpoint)(pc.0, PCWSTR(wide.as_ptr()), role) };
        if hr.is_err() {
            return Err(format!("IPolicyConfig::SetDefaultEndpoint(role={role}) failed: {hr:?}"));
        }
    }
    Ok(())
}

/// Update an endpoint's default shared-mode sample rate (and optional bit depth) via IPolicyConfig.
/// Preserves channel count, channel mask, and SubFormat from the current device format.
pub fn set_device_format(
    endpoint_id: &str,
    sample_rate_hz: u32,
    bits_per_sample: Option<u16>,
) -> Result<(), String> {
    if !(8_000..=768_000).contains(&sample_rate_hz) {
        return Err(format!("Unsupported sample rate {sample_rate_hz} Hz."));
    }
    let (_com, dev) = find_mmdevice_by_guid(endpoint_id)?;
    let full_id = device_id_string(&dev)
        .ok_or_else(|| "Failed to get full MMDEVAPI device ID.".to_string())?;
    let wide: Vec<u16> = full_id.encode_utf16().chain(std::iter::once(0)).collect();
    let pc = PolicyConfigGuard::create()?;

    let mut wf_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    let hr = unsafe { (pc.vtbl().get_device_format)(pc.0, PCWSTR(wide.as_ptr()), 1, &mut wf_ptr) };
    if hr.is_err() || wf_ptr.is_null() {
        return Err(format!("IPolicyConfig::GetDeviceFormat failed: {hr:?}"));
    }

    let mut buf = [0u8; 40];
    let (format_tag, cb_size) = unsafe {
        let raw_hdr = std::slice::from_raw_parts(wf_ptr as *const u8, 18);
        let tag = u16::from_le_bytes([raw_hdr[0], raw_hdr[1]]);
        let cb = u16::from_le_bytes([raw_hdr[16], raw_hdr[17]]);
        let copy_len = (18 + cb as usize).min(40);
        let src = std::slice::from_raw_parts(wf_ptr as *const u8, copy_len);
        buf[..copy_len].copy_from_slice(src);
        windows::Win32::System::Com::CoTaskMemFree(Some(wf_ptr as *const _));
        (tag, cb)
    };

    let channels = u16::from_le_bytes([buf[2], buf[3]]);
    let cur_bits = u16::from_le_bytes([buf[14], buf[15]]);
    let new_bits = bits_per_sample.unwrap_or(cur_bits);
    if !matches!(new_bits, 16 | 24 | 32) {
        return Err(format!("Unsupported bit depth {new_bits} (expected 16, 24, or 32)."));
    }
    let block_align = channels
        .checked_mul(new_bits / 8)
        .ok_or_else(|| "Invalid channel/bit-depth product.".to_string())?;
    let avg_bytes_per_sec = sample_rate_hz.saturating_mul(block_align as u32);

    buf[4..8].copy_from_slice(&sample_rate_hz.to_le_bytes());
    buf[8..12].copy_from_slice(&avg_bytes_per_sec.to_le_bytes());
    buf[12..14].copy_from_slice(&block_align.to_le_bytes());
    buf[14..16].copy_from_slice(&new_bits.to_le_bytes());
    if format_tag == 0xFFFE && cb_size >= 22 {
        buf[18..20].copy_from_slice(&new_bits.to_le_bytes());
    }

    let hr_set = unsafe {
        (pc.vtbl().set_device_format)(
            pc.0,
            PCWSTR(wide.as_ptr()),
            buf.as_ptr() as *const std::ffi::c_void,
            std::ptr::null(),
        )
    };
    if hr_set.is_err() {
        return Err(format!(
            "IPolicyConfig::SetDeviceFormat({sample_rate_hz} Hz, {new_bits}-bit) failed: {hr_set:?}"
        ));
    }
    Ok(())
}

/// Write a VT_UI4 property into an endpoint's FxProperties via IPolicyConfig so
/// audiodg.exe and RtkAudUService64.exe immediately receive OnPropertyValueChanged.
pub fn set_fx_dword_notify(
    endpoint_id: &str,
    fmtid: u128,
    pid: u32,
    value: u32,
) -> Result<(), String> {
    let (_com, dev) = find_mmdevice_by_guid(endpoint_id)?;
    let full_id = device_id_string(&dev).ok_or_else(|| "Failed to get full MMDEVAPI device ID.".to_string())?;
    let wide: Vec<u16> = full_id.encode_utf16().chain(std::iter::once(0)).collect();
    let pc = PolicyConfigGuard::create()?;
    let pkey = PropertyKey {
        fmtid: windows::core::GUID::from_u128(fmtid),
        pid,
    };
    let pv = RawPropVariant::ui4(value);
    let hr = unsafe { (pc.vtbl().set_property_value)(pc.0, PCWSTR(wide.as_ptr()), 1, &pkey, &pv) };
    if hr.is_err() {
        return Err(format!("IPolicyConfig::SetPropertyValue failed: {hr:?}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_config_reads_fx_property_live() {
        let vols = query_all_volumes();
        if vols.is_empty() {
            return;
        }
        // Read PKEY_DRV_Headphone_Mode ({3BA0CD54-830F-4551-A6EB-F3EAB68E3700}, 4) on any Render endpoint.
        let id = "{6e2ab5c7-05e9-436e-87f4-6bc0d1dbfe96}";
        if vols.contains_key(id) {
            let val = get_fx_dword_notify(id, 0x3ba0cd54_830f_4551_a6eb_f3eab68e3700, 4).unwrap();
            assert!(val.is_some(), "expected VT_UI4/I4 value from IPolicyConfig");
        }
    }
}

/// Minimal COM `IMMNotificationClient` implementation that triggers a callback on
/// endpoint add/remove, state change, default change, or property updates.
/// Runs forever on a dedicated MTA thread; returns cleanly if COM init fails.
pub fn spawn_audio_change_watcher<F>(on_change: F)
where
    F: Fn() + Send + Sync + 'static,
{
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    use windows::Win32::Media::Audio::IMMNotificationClient;
    use windows::core::{GUID, HRESULT, Interface};

    const IID_UNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
    const IID_NOTIFICATION_CLIENT: GUID = GUID::from_u128(0x7991eec9_7e89_4d85_8390_6c703cec60c0);

    #[repr(C)]
    struct ClientVtbl {
        query_interface: unsafe extern "system" fn(
            *mut ClientObj,
            *const GUID,
            *mut *mut std::ffi::c_void,
        ) -> HRESULT,
        add_ref: unsafe extern "system" fn(*mut ClientObj) -> u32,
        release: unsafe extern "system" fn(*mut ClientObj) -> u32,
        on_device_state_changed:
            unsafe extern "system" fn(*mut ClientObj, PCWSTR, u32) -> HRESULT,
        on_device_added: unsafe extern "system" fn(*mut ClientObj, PCWSTR) -> HRESULT,
        on_device_removed: unsafe extern "system" fn(*mut ClientObj, PCWSTR) -> HRESULT,
        on_default_device_changed:
            unsafe extern "system" fn(*mut ClientObj, i32, i32, PCWSTR) -> HRESULT,
        on_property_value_changed:
            unsafe extern "system" fn(*mut ClientObj, PCWSTR, PropertyKey) -> HRESULT,
    }

    #[repr(C)]
    struct ClientObj {
        vtbl: *const ClientVtbl,
        ref_count: AtomicU32,
        callback: Arc<dyn Fn() + Send + Sync>,
    }

    unsafe extern "system" fn qi(
        this: *mut ClientObj,
        riid: *const GUID,
        out: *mut *mut std::ffi::c_void,
    ) -> HRESULT {
        if out.is_null() || riid.is_null() {
            return HRESULT(-2147467261); // E_POINTER
        }
        let id = unsafe { *riid };
        if id == IID_UNKNOWN || id == IID_NOTIFICATION_CLIENT {
            unsafe {
                (*this).ref_count.fetch_add(1, Ordering::Relaxed);
                *out = this as *mut std::ffi::c_void;
            }
            HRESULT(0)
        } else {
            unsafe { *out = std::ptr::null_mut() };
            HRESULT(-2147467262) // E_NOINTERFACE
        }
    }

    unsafe extern "system" fn add_ref(this: *mut ClientObj) -> u32 {
        unsafe { (*this).ref_count.fetch_add(1, Ordering::Relaxed) + 1 }
    }

    unsafe extern "system" fn release(this: *mut ClientObj) -> u32 {
        let prev = unsafe { (*this).ref_count.fetch_sub(1, Ordering::AcqRel) };
        if prev == 1 {
            unsafe { drop(Box::from_raw(this)) };
        }
        prev.saturating_sub(1)
    }

    unsafe extern "system" fn on_state(this: *mut ClientObj, _id: PCWSTR, _s: u32) -> HRESULT {
        unsafe { ((*this).callback)() };
        HRESULT(0)
    }

    unsafe extern "system" fn on_added_removed(this: *mut ClientObj, _id: PCWSTR) -> HRESULT {
        unsafe { ((*this).callback)() };
        HRESULT(0)
    }

    unsafe extern "system" fn on_default(
        this: *mut ClientObj,
        _flow: i32,
        _role: i32,
        _id: PCWSTR,
    ) -> HRESULT {
        unsafe { ((*this).callback)() };
        HRESULT(0)
    }

    unsafe extern "system" fn on_prop(
        this: *mut ClientObj,
        _id: PCWSTR,
        _key: PropertyKey,
    ) -> HRESULT {
        unsafe { ((*this).callback)() };
        HRESULT(0)
    }

    static VTBL: ClientVtbl = ClientVtbl {
        query_interface: qi,
        add_ref,
        release,
        on_device_state_changed: on_state,
        on_device_added: on_added_removed,
        on_device_removed: on_added_removed,
        on_default_device_changed: on_default,
        on_property_value_changed: on_prop,
    };

    std::thread::spawn(move || {
        let Ok(_com) = ComGuard::init() else {
            return;
        };
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            (unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) })
        else {
            return;
        };
        let client_ptr = Box::into_raw(Box::new(ClientObj {
            vtbl: &VTBL,
            ref_count: AtomicU32::new(1),
            callback: Arc::new(on_change),
        }));
        let client = unsafe { IMMNotificationClient::from_raw(client_ptr as *mut std::ffi::c_void) };
        if unsafe { enumerator.RegisterEndpointNotificationCallback(&client) }.is_err() {
            return;
        }
        // Keep enumerator and COM apartment alive for the lifetime of the app.
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    });
}
