use crate::backend::AudioBackend;
use crate::backend::core_audio;
use crate::hda::{decode_pin_entry, read_u16_le, read_u32_le, to_hex_spaced};
use crate::models::{DeviceSnapshot, DriverInfo, EndpointInfo, ImpedanceReading, PinInfo};
use crate::protocol::{
    amp_level_q16_from_tier, amp_level_tier_from_q16, parse_mmdevapi_waveformat,
    reference_uac2_specs,
};
use std::ffi::c_void;
use std::ptr;
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};

const DIGCF_PRESENT: u32 = 0x02;
const DIGCF_DEVICEINTERFACE: u32 = 0x10;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_READ: u32 = 0x01;
const FILE_SHARE_WRITE: u32 = 0x02;
const OPEN_EXISTING: u32 = 3;
const INVALID_HANDLE_VALUE: *mut c_void = (-1isize) as *mut c_void;

const IOCTL_KS_PROPERTY: u32 = 0x002F_0003;
const IOCTL_RTK_220C04: u32 = 0x0022_0C04;
const IOCTL_RTK_220C1C: u32 = 0x0022_0C1C;
const IOCTL_RTK_HDA_PING: u32 = 0x0022_6000;
const KSPROPERTY_TYPE_GET: u32 = 1;
const KSPROPERTY_TYPE_SET: u32 = 2;

const IFACE_RT_USB_4UI: (&str, Guid) = (
    "rtUsbInterface4UI",
    Guid::new(0x3fa739c9, 0xb7f2, 0x4552, [0xaa, 0x15, 0x2d, 0x79, 0xc0, 0x4d, 0x5e, 0x5d]),
);
const IFACE_RT_USB: (&str, Guid) = (
    "rtUsbInterface",
    Guid::new(0x145053e3, 0x1384, 0x4ed3, [0xaf, 0x99, 0x22, 0x8a, 0x9e, 0xed, 0x36, 0x75]),
);

const PROPSET_6128: Guid =
    Guid::new(0x6128a8c4, 0x6c26, 0x4373, [0xb6, 0x30, 0x06, 0x37, 0x59, 0xaa, 0x51, 0x41]);
const PROPSET_4FE4: Guid =
    Guid::new(0x4fe4c73a, 0x0e7a, 0x4e77, [0x90, 0x88, 0x65, 0xc5, 0xc8, 0x7a, 0x78, 0x1f]);
const PROPSET_ECA1: Guid =
    Guid::new(0xeca1a46a, 0xb68b, 0x4bc0, [0x9c, 0xe1, 0x81, 0x19, 0xcf, 0xf4, 0xbd, 0x4f]);

const ECA1_PROP_SMARTAMP_FLAG: u32 = 0x16;
const ECA1_PROP_HW_AMP_LEVEL: u32 = 0x49;
const ECA1_PROP_ESS_FILTER: u32 = 0x4E;

const PKEY_DEVICE_DESC: &str = "{a45c254e-df1c-4efd-8020-67d146a850e0},2";
const PKEY_DEVICE_INTERFACE_DESC: &str = "{b3f8fa53-0004-438e-9003-51a46e139bfc},6";
const PKEY_DEVICE_FORMAT: &str = "{f19f064d-082c-4e27-bc73-6882a1bb8e4c},0";
const PKEY_MIX_FORMAT: &str = "{e4870e26-3cc5-4cd2-ba46-ca0a9a70ed04},0";
const PKEY_IMPEDANCE_SENSING_RESULT: &str = "{C34EF349-30AD-4948-8EB5-E778BB242E1B},0";
const PKEY_AMP_PREGAIN_L: &str = "{3BA0CD54-830F-4551-A6EB-F3EAB68E3700},43";
const PKEY_HEADPHONE_POWER_INDEX: &str = "{6F3023AD-9C30-409D-A588-751D59CF7102},0";
const PKEY_HEADPHONE_MODE: &str = "{3BA0CD54-830F-4551-A6EB-F3EAB68E3700},4";
const PKEY_REC_BOOST_VOLUME: &str = "{83F774AE-6AD4-4737-98CC-6092E12453CC},8";
const PKEY_GFX_EQ_ENABLE: &str = "{4B361010-DEF7-43A1-A5DC-071D955B62F7},5";
const PKEY_GFX_EQ_ENABLE_HP: &str = "{4B361010-DEF7-43A1-A5DC-071D955B62F7},503";
const PKEY_LOUDNESS_EQ_ENABLE: &str = "{E0A941A0-88A2-4DF5-8D6B-DD20BB06E8FB},4";

#[repr(C)]
#[derive(Copy, Clone)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

impl Guid {
    const fn new(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Self {
        Self { data1, data2, data3, data4 }
    }

    fn to_le_bytes(self) -> [u8; 16] {
        let mut out = [0u8; 16];
        out[0..4].copy_from_slice(&self.data1.to_le_bytes());
        out[4..6].copy_from_slice(&self.data2.to_le_bytes());
        out[6..8].copy_from_slice(&self.data3.to_le_bytes());
        out[8..16].copy_from_slice(&self.data4);
        out
    }
}

#[repr(C)]
struct SpDeviceInterfaceData {
    cb_size: u32,
    interface_class_guid: Guid,
    flags: u32,
    reserved: usize,
}

#[link(name = "setupapi")]
unsafe extern "system" {
    fn SetupDiGetClassDevsW(
        class_guid: *const Guid,
        enumerator: *const u16,
        hwnd_parent: *mut c_void,
        flags: u32,
    ) -> *mut c_void;
    fn SetupDiEnumDeviceInterfaces(
        device_info_set: *mut c_void,
        device_info_data: *mut c_void,
        interface_class_guid: *const Guid,
        member_index: u32,
        device_interface_data: *mut SpDeviceInterfaceData,
    ) -> i32;
    fn SetupDiGetDeviceInterfaceDetailW(
        device_info_set: *mut c_void,
        device_interface_data: *mut SpDeviceInterfaceData,
        device_interface_detail_data: *mut u8,
        device_interface_detail_data_size: u32,
        required_size: *mut u32,
        device_info_data: *mut c_void,
    ) -> i32;
    fn SetupDiDestroyDeviceInfoList(device_info_set: *mut c_void) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileW(
        file_name: *const u16,
        desired_access: u32,
        share_mode: u32,
        security_attributes: *mut c_void,
        creation_disposition: u32,
        flags_and_attributes: u32,
        template_file: *mut c_void,
    ) -> *mut c_void;
    fn CloseHandle(object: *mut c_void) -> i32;
    fn DeviceIoControl(
        device: *mut c_void,
        io_control_code: u32,
        in_buffer: *const c_void,
        in_buffer_size: u32,
        out_buffer: *mut c_void,
        out_buffer_size: u32,
        bytes_returned: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
}

struct HandleGuard(*mut c_void);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub struct WindowsRtUsbBackend;

impl AudioBackend for WindowsRtUsbBackend {
    fn snapshot(&self) -> DeviceSnapshot {
        let endpoints = query_active_endpoints();
        let uac2_specs = reference_uac2_specs();

        match query_driver_and_pins() {
            Ok((mut drv, pins)) => {
                populate_driver_registry_metadata(&mut drv);
                DeviceSnapshot {
                    connected: true,
                    platform: "windows (RtUsbA64.sys)".to_string(),
                    error: None,
                    driver: Some(drv),
                    pins,
                    endpoints,
                    uac2_specs,
                    notes: vec![
                        "Controls write Core Audio volume/mute, IPolicyConfig FxProperties, and RtUsbA64.sys eca1a46a[0x49/0x4E] directly.".to_string(),
                        "EQ on 0B05:1A52 runs in software APO (Realtek APO / A-Volute NH3APO); SPI flash 0x20000-0x3FFFF contains no DSP image.".to_string(),
                    ],
                }
            }
            Err(err) => DeviceSnapshot {
                connected: false,
                platform: "windows (RtUsbA64.sys)".to_string(),
                error: Some(err),
                driver: None,
                pins: Vec::new(),
                endpoints,
                uac2_specs,
                notes: vec![
                    "Ensure RtUsbA64.sys is bound to USB\\VID_0B05&PID_1A52&MI_00.".to_string(),
                ],
            },
        }
    }

    fn read_ohms(&self) -> Result<ImpedanceReading, String> {
        let endpoints = query_active_endpoints();
        if let Some(hp) = endpoints
            .iter()
            .find(|e| e.flow == "Render" && e.impedance_ohms.is_some_and(|v| v > 0))
            .or_else(|| {
                endpoints
                    .iter()
                    .find(|e| e.flow == "Render" && e.impedance_ohms.is_some())
            })
        {
            return Ok(ImpedanceReading {
                source: format!("MMDEVAPI Properties ({})", hp.name),
                ohms: hp.impedance_ohms,
                raw_words: None,
                note: "Published by RtUsbA64.sys to PKEY_IMPEDANCE_SENSING_RESULT ({C34EF349-30AD-4948-8EB5-E778BB242E1B},0) in MMDEVAPI Properties (fallback FxProperties).".to_string(),
            });
        }
        Err("No active render endpoint exposes PKEY_IMPEDANCE_SENSING_RESULT.".to_string())
    }
}

fn find_interface_path(guid: Guid) -> Option<String> {
    let hdev = unsafe {
        SetupDiGetClassDevsW(
            &guid,
            ptr::null(),
            ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
    };
    if hdev.is_null() || hdev == INVALID_HANDLE_VALUE {
        return None;
    }

    let mut result = None;
    let mut index = 0u32;
    loop {
        let mut did = SpDeviceInterfaceData {
            cb_size: std::mem::size_of::<SpDeviceInterfaceData>() as u32,
            interface_class_guid: Guid::new(0, 0, 0, [0; 8]),
            flags: 0,
            reserved: 0,
        };
        let ok =
            unsafe { SetupDiEnumDeviceInterfaces(hdev, ptr::null_mut(), &guid, index, &mut did) };
        if ok == 0 {
            break;
        }
        index += 1;

        let mut req_size = 0u32;
        unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                hdev,
                &mut did,
                ptr::null_mut(),
                0,
                &mut req_size,
                ptr::null_mut(),
            );
        }
        if req_size < 6 {
            continue;
        }

        let mut buf = vec![0u8; req_size as usize];
        let cb_size: u32 = if cfg!(target_pointer_width = "64") { 8 } else { 6 };
        buf[0..4].copy_from_slice(&cb_size.to_le_bytes());

        let detail_ok = unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                hdev,
                &mut did,
                buf.as_mut_ptr(),
                req_size,
                &mut req_size,
                ptr::null_mut(),
            )
        };
        if detail_ok == 0 {
            continue;
        }

        let words: Vec<u16> = buf[4..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&w| w != 0)
            .collect();
        let path = String::from_utf16_lossy(&words);
        if path.to_ascii_lowercase().contains("vid_0b05&pid_1a52") {
            result = Some(path);
            break;
        }
    }

    unsafe {
        let _ = SetupDiDestroyDeviceInfoList(hdev);
    }
    result
}

fn open_device_handle() -> Result<(String, String, HandleGuard), String> {
    for (name, guid) in [IFACE_RT_USB_4UI, IFACE_RT_USB] {
        if let Some(path) = find_interface_path(guid) {
            let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            let raw = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    ptr::null_mut(),
                    OPEN_EXISTING,
                    0,
                    ptr::null_mut(),
                )
            };
            if !raw.is_null() && raw != INVALID_HANDLE_VALUE {
                return Ok((name.to_string(), path, HandleGuard(raw)));
            }
        }
    }
    Err("ALC4080 control interface (rtUsbInterface4UI / rtUsbInterface) not found or could not be opened.".to_string())
}

fn ks_property_get(handle: *mut c_void, set: Guid, prop_id: u32, out_len: usize) -> Option<Vec<u8>> {
    let mut req = [0u8; 24];
    req[0..16].copy_from_slice(&set.to_le_bytes());
    req[16..20].copy_from_slice(&prop_id.to_le_bytes());
    req[20..24].copy_from_slice(&KSPROPERTY_TYPE_GET.to_le_bytes());

    let mut out = vec![0u8; out_len.max(4)];
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_KS_PROPERTY,
            req.as_ptr() as *const c_void,
            req.len() as u32,
            out.as_mut_ptr() as *mut c_void,
            out_len as u32,
            &mut returned,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }
    out.truncate(returned as usize);
    Some(out)
}

/// Reads a 4-byte KSPROPERTY even when RtUsbA64.sys forgets to set `Information = 4`
/// (observed on eca1a46a[0x49, 0x4B, 0x4E, 0x4F], where the driver writes the DWORD into
/// the output buffer and completes the IRP with `bytes_returned == 0`).
fn ks_property_get_u32_quirk(handle: *mut c_void, set: Guid, prop_id: u32) -> Option<u32> {
    let mut req = [0u8; 24];
    req[0..16].copy_from_slice(&set.to_le_bytes());
    req[16..20].copy_from_slice(&prop_id.to_le_bytes());
    req[20..24].copy_from_slice(&KSPROPERTY_TYPE_GET.to_le_bytes());

    let mut out = [0xAAu8; 4];
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_KS_PROPERTY,
            req.as_ptr() as *const c_void,
            req.len() as u32,
            out.as_mut_ptr() as *mut c_void,
            4,
            &mut returned,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }
    if returned == 0 && out == [0xAAu8; 4] {
        return None;
    }
    Some(u32::from_le_bytes(out))
}

/// Triggers `CCommon::SetAmplifyLevel` (`bRequest = 0x6C, wIndex = 5`) directly inside
/// `RtUsbA64.sys` via `eca1a46a[0x49]` — no WinUSB and no RtkAudUService64.exe required.
/// Live-verified on 0B05:1A52: high 16 bits = active headphone Amp Level (0=Performance,
/// 1=Powerful, 2=Extreme); low 16 bits = secondary/line tier (observed 2).
pub fn set_hw_amp_level(hp_tier: u16, line_tier: u16) -> Result<u32, String> {
    if hp_tier > 2 {
        return Err(format!("Invalid HP hardware amp tier {hp_tier} (expected 0..=2)."));
    }
    if line_tier > 2 {
        return Err(format!("Invalid secondary/line hardware amp tier {line_tier} (expected 0..=2)."));
    }
    let (_name, _path, guard) = open_device_handle()?;
    let packed = crate::protocol::pack_eca1_amp_level(hp_tier, line_tier)?;
    ks_property_set(guard.0, PROPSET_ECA1, ECA1_PROP_HW_AMP_LEVEL, &packed.to_le_bytes())?;
    Ok(ks_property_get_u32_quirk(guard.0, PROPSET_ECA1, ECA1_PROP_HW_AMP_LEVEL).unwrap_or(packed))
}

/// Triggers `CCommon::SetEssDigitalFilter` (codec reg 0x58 bits 0..2, modes 0..=7)
/// directly inside `RtUsbA64.sys` via `eca1a46a[0x4E]`.
pub fn set_ess_filter_mode(mode: u32) -> Result<u32, String> {
    if mode > 7 {
        return Err(format!("Invalid ESS filter mode {mode} (expected 0..=7)."));
    }
    let (_name, _path, guard) = open_device_handle()?;
    ks_property_set(guard.0, PROPSET_ECA1, ECA1_PROP_ESS_FILTER, &mode.to_le_bytes())?;
    Ok(ks_property_get_u32_quirk(guard.0, PROPSET_ECA1, ECA1_PROP_ESS_FILTER).unwrap_or(mode))
}

fn ks_property_set(handle: *mut c_void, set: Guid, prop_id: u32, payload: &[u8]) -> Result<(), String> {
    let mut req = [0u8; 24];
    req[0..16].copy_from_slice(&set.to_le_bytes());
    req[16..20].copy_from_slice(&prop_id.to_le_bytes());
    req[20..24].copy_from_slice(&KSPROPERTY_TYPE_SET.to_le_bytes());

    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_KS_PROPERTY,
            req.as_ptr() as *const c_void,
            req.len() as u32,
            payload.as_ptr() as *mut c_void,
            payload.len() as u32,
            &mut returned,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(format!("KSPROPERTY SET 0x{prop_id:02X} failed."));
    }
    Ok(())
}

/// Sends KSPROPERTY 6128a8c4[0x12] (`SetRtskDevice`) with 8-byte `[pin_index, device_type]`.
pub fn set_pin_retask(pin_index: u32, device_type: u32) -> Result<(), String> {
    let (_name, _path, guard) = open_device_handle()?;
    let pin_count = ks_property_get(guard.0, PROPSET_6128, 0x00, 4)
        .and_then(|b| read_u32_le(&b, 0))
        .unwrap_or(0);
    if pin_index >= pin_count {
        return Err(format!("Invalid pin index {pin_index} (pin count is {pin_count})."));
    }
    let mut payload = [0u8; 8];
    payload[0..4].copy_from_slice(&pin_index.to_le_bytes());
    payload[4..8].copy_from_slice(&device_type.to_le_bytes());
    ks_property_set(guard.0, PROPSET_6128, 0x12, &payload)
}

const FMTID_RTK_DRV: u128 = 0x3ba0cd54_830f_4551_a6eb_f3eab68e3700;
const PID_AMP_PREGAIN_L: u32 = 43;
const PID_AMP_PREGAIN_R: u32 = 44;
const FMTID_MS_EFFECTS: u128 = 0xe0a941a0_88a2_4df5_8d6b_dd20bb06e8fb;
const PID_LOUDNESS_EQ_ENABLE: u32 = 4;

fn ensure_realtek_endpoint(endpoint_id: &str) -> Result<(), String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let target = endpoint_id.to_ascii_lowercase();
    for flow in ["Render", "Capture"] {
        let base = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\{flow}");
        let Ok(root) = hklm.open_subkey_with_flags(&base, KEY_READ) else {
            continue;
        };
        for eid in root.enum_keys().flatten() {
            if eid.to_ascii_lowercase() != target {
                continue;
            }
            let pk = root
                .open_subkey_with_flags(format!(r"{eid}\Properties"), KEY_READ)
                .map_err(|e| format!("Failed to open endpoint Properties: {e}"))?;
            let adapter: String = pk.get_value(PKEY_DEVICE_INTERFACE_DESC).unwrap_or_default();
            if !adapter.to_ascii_lowercase().contains("realtek usb audio") {
                return Err(format!("Endpoint {eid} does not belong to Realtek USB Audio."));
            }
            return Ok(());
        }
    }
    Err(format!("Endpoint {endpoint_id} not found."))
}

/// Sets ASUS ROG Amplify Level identically to Realtek Audio Console:
/// 1) Updates `eca1a46a[0x49]` high 16 bits (preserving low 16 bits, default 2) to trigger
///    the audible hardware gain step inside `RtUsbA64.sys` (`0x00000002` / `0x00010002` / `0x00020002`).
/// 2) Syncs `{3BA0CD54-830F-4551-A6EB-F3EAB68E3700}`,43 (L) and ,44 (R) via `IPolicyConfig`:
///    tier 0 = Performance (-9.00 dB), tier 1 = Powerful (-4.50 dB), tier 2 = Extreme (0.00 dB).
pub fn set_asus_amp_level(endpoint_id: &str, tier: u32) -> Result<(), String> {
    let q16 = amp_level_q16_from_tier(tier)?;
    ensure_realtek_endpoint(endpoint_id)?;
    let (_name, _path, guard) = open_device_handle()?;
    let existing = ks_property_get_u32_quirk(guard.0, PROPSET_ECA1, ECA1_PROP_HW_AMP_LEVEL)
        .unwrap_or(2);
    let (_prev_hp, low_tier) = crate::protocol::unpack_eca1_amp_level(existing);
    let packed = crate::protocol::pack_eca1_amp_level(tier as u16, low_tier)?;
    ks_property_set(guard.0, PROPSET_ECA1, ECA1_PROP_HW_AMP_LEVEL, &packed.to_le_bytes())?;
    core_audio::set_fx_dword_notify(endpoint_id, FMTID_RTK_DRV, PID_AMP_PREGAIN_L, q16)?;
    core_audio::set_fx_dword_notify(endpoint_id, FMTID_RTK_DRV, PID_AMP_PREGAIN_R, q16)
}

/// Sets `PKEY_MS_LoudnessEQ_Enable` via `IPolicyConfig::SetPropertyValue` so
/// `audiodg.exe` reloads the dynamic-range compressor immediately.
pub fn set_loudness_eq(endpoint_id: &str, enabled: bool) -> Result<(), String> {
    ensure_realtek_endpoint(endpoint_id)?;
    core_audio::set_fx_dword_notify(
        endpoint_id,
        FMTID_MS_EFFECTS,
        PID_LOUDNESS_EQ_ENABLE,
        if enabled { 1 } else { 0 },
    )
}

fn ioctl_get(handle: *mut c_void, code: u32, out_len: usize) -> Option<Vec<u8>> {
    let mut out = vec![0u8; out_len.max(4)];
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            code,
            ptr::null(),
            0,
            out.as_mut_ptr() as *mut c_void,
            out_len as u32,
            &mut returned,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }
    out.truncate(returned as usize);
    Some(out)
}

fn query_driver_and_pins() -> Result<(DriverInfo, Vec<PinInfo>), String> {
    let (iface_name, device_path, guard) = open_device_handle()?;
    let h = guard.0;

    let pin_count = ks_property_get(h, PROPSET_6128, 0x00, 4)
        .and_then(|b| read_u32_le(&b, 0))
        .unwrap_or(0);

    let mut pins = Vec::new();
    if pin_count > 0 && pin_count <= 32 {
        let cfg_len = (pin_count as usize) * 12;
        if let Some(cfg_buf) = ks_property_get(h, PROPSET_6128, 0x01, cfg_len) {
            let nid_base = (pin_count as usize) * 8;
            for i in 0..(pin_count as usize) {
                let cfg = read_u32_le(&cfg_buf, i * 8).unwrap_or(0);
                let caps = read_u32_le(&cfg_buf, i * 8 + 4).unwrap_or(0);
                let nid = read_u32_le(&cfg_buf, nid_base + i * 4).unwrap_or(0);
                let status = ks_property_get(h, PROPSET_6128, 0x02 + (i as u32), 0x7C)
                    .unwrap_or_default();
                pins.push(decode_pin_entry(i as u32, nid, cfg, caps, &status));
            }
        }
    }

    let codec_bytes = ks_property_get(h, PROPSET_4FE4, 0x00, 16);
    let codec_vendor_id = codec_bytes.as_deref().and_then(|b| read_u16_le(b, 0));
    let codec_device_id = codec_bytes.as_deref().and_then(|b| read_u16_le(b, 2));

    let usb_bytes = ks_property_get(h, PROPSET_4FE4, 0x04, 16);
    let usb_pid = usb_bytes.as_deref().and_then(|b| read_u16_le(b, 0));
    let usb_vid = usb_bytes.as_deref().and_then(|b| read_u16_le(b, 2));

    let speaker_balance_db = ks_property_get(h, PROPSET_6128, 0x51, 8).and_then(|b| {
        if b.len() < 8 {
            return None;
        }
        let l = i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 65536.0;
        let r = i32::from_le_bytes([b[4], b[5], b[6], b[7]]) as f32 / 65536.0;
        Some([l, r])
    });

    let uaj_widgets = ks_property_get(h, PROPSET_6128, 0x55, 12).and_then(|b| {
        Some([read_u32_le(&b, 0)?, read_u32_le(&b, 4)?, read_u32_le(&b, 8)?])
    });

    let headset_detect_complete =
        ks_property_get(h, PROPSET_6128, 0x70, 4).and_then(|b| read_u32_le(&b, 0));

    let prop_13 = ks_property_get(h, PROPSET_6128, 0x13, 4).and_then(|b| read_u32_le(&b, 0));

    let prop_19_nonzero = ks_property_get(h, PROPSET_6128, 0x19, 0x254)
        .map(|b| {
            let mut list = Vec::new();
            let mut off = 0usize;
            while off + 4 <= b.len() {
                if let Some(v) = read_u32_le(&b, off)
                    && v != 0
                {
                    list.push((format!("0x{off:03X}"), format!("0x{v:08X}")));
                }
                off += 4;
            }
            list
        })
        .unwrap_or_default();

    let prop_4c = ks_property_get(h, PROPSET_6128, 0x4C, 256);
    let prop_4c_len = prop_4c.as_ref().map(|b| b.len());
    let prop_4c_preview = prop_4c
        .as_deref()
        .map(|b| to_hex_spaced(&b[..b.len().min(24)]));

    let hda_bridge_available = ioctl_get(h, IOCTL_RTK_HDA_PING, 4)
        .and_then(|b| read_u32_le(&b, 0))
        .map(|v| v != 0);

    let ioctl_220c04 = ioctl_get(h, IOCTL_RTK_220C04, 0x90);
    let ioctl_220c04_hex = ioctl_220c04.as_deref().map(to_hex_spaced);
    let ioctl_220c04_dwords = ioctl_220c04
        .as_deref()
        .map(|b| {
            b.chunks_exact(4)
                .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect()
        })
        .unwrap_or_default();

    let ioctl_220c1c = ioctl_get(h, IOCTL_RTK_220C1C, 4).and_then(|b| read_u32_le(&b, 0));

    let eca1_prop_16 = ks_property_get_u32_quirk(h, PROPSET_ECA1, ECA1_PROP_SMARTAMP_FLAG);
    let hw_amp_raw = ks_property_get_u32_quirk(h, PROPSET_ECA1, ECA1_PROP_HW_AMP_LEVEL);
    let (hw_amp_hp_tier, hw_amp_line_tier) = match hw_amp_raw.map(crate::protocol::unpack_eca1_amp_level) {
        Some((hp, low)) => (Some(hp), Some(low)),
        None => (None, None),
    };
    let ess_filter_mode = ks_property_get_u32_quirk(h, PROPSET_ECA1, ECA1_PROP_ESS_FILTER);

    Ok((
        DriverInfo {
            backend: "RtUsbA64.sys".to_string(),
            interface_name: iface_name,
            device_path,
            codec_vendor_id,
            codec_device_id,
            usb_vid,
            usb_pid,
            bcd_device: None,
            pin_count,
            headset_detect_complete,
            speaker_balance_db,
            prop_13,
            prop_19_nonzero,
            prop_4c_len,
            prop_4c_preview,
            uaj_widgets,
            hda_bridge_available,
            ioctl_220c04_hex,
            ioctl_220c04_dwords,
            ioctl_220c1c,
            hw_amp_hp_tier,
            hw_amp_line_tier,
            ess_filter_mode,
            eca1_prop_16,
            driver_version: None,
            driver_date: None,
            inf_path: None,
            driver_file: None,
            amp_level_reg: None,
            dis_fpjd_reg: None,
            disable_smart_amp_reg: None,
        },
        pins,
    ))
}

fn populate_driver_registry_metadata(info: &mut DriverInfo) {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let class_root =
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e96c-e325-11ce-bfc1-08002be10318}";
    let Ok(root) = hklm.open_subkey_with_flags(class_root, KEY_READ) else {
        return;
    };

    for sub_name in root.enum_keys().flatten() {
        let Ok(sub) = root.open_subkey_with_flags(&sub_name, KEY_READ) else {
            continue;
        };
        let matching: String = sub.get_value("MatchingDeviceId").unwrap_or_default();
        if !matching.to_ascii_lowercase().contains("vid_0b05&pid_1a52") {
            continue;
        }
        info.driver_version = sub.get_value("DriverVersion").ok();
        info.driver_date = sub.get_value("DriverDate").ok();
        info.inf_path = sub.get_value("InfPath").ok();
        info.driver_file = sub.get_value("Driver").ok();
        info.amp_level_reg = sub.get_value("AMP_Level").ok();
        info.disable_smart_amp_reg = sub.get_value("DisableSmartAmpFunction").ok();
        if let Ok(jc) = sub.open_subkey_with_flags("JackConfig", KEY_READ) {
            info.dis_fpjd_reg = jc.get_value("DisFPJD").ok();
        } else {
            info.dis_fpjd_reg = sub.get_value("JackConfig.DisFPJD").ok();
        }
        break;
    }

    // Read USB bcdDevice / RevisionId from device parameters if present.
    let enum_root = r"SYSTEM\CurrentControlSet\Enum\USB\VID_0B05&PID_1A52&MI_00";
    if let Ok(ek) = hklm.open_subkey_with_flags(enum_root, KEY_READ) {
        for inst in ek.enum_keys().flatten() {
            if let Ok(dp) = ek.open_subkey_with_flags(format!(r"{inst}\Device Parameters"), KEY_READ)
            {
                if let Ok(rev) = dp.get_value::<u32, _>("RevisionId") {
                    info.bcd_device = Some(rev as u16);
                    break;
                }
            }
        }
    }
}

fn read_u32_ci(key: &RegKey, target: &str) -> Option<u32> {
    let target_l = target.to_ascii_lowercase();
    for (name, val) in key.enum_values().flatten() {
        if name.to_ascii_lowercase() == target_l && val.bytes.len() == 4 {
            return Some(u32::from_le_bytes([
                val.bytes[0],
                val.bytes[1],
                val.bytes[2],
                val.bytes[3],
            ]));
        }
    }
    None
}

fn read_bytes_ci(key: &RegKey, target: &str) -> Option<Vec<u8>> {
    let target_l = target.to_ascii_lowercase();
    for (name, val) in key.enum_values().flatten() {
        if name.to_ascii_lowercase() == target_l {
            return Some(val.bytes.to_vec());
        }
    }
    None
}

fn detect_apos(fx: &RegKey) -> Vec<String> {
    let mut found = Vec::new();
    for (name, val) in fx.enum_values().flatten() {
        if !name.ends_with(",100") {
            continue;
        }
        let s = String::from_utf16_lossy(
            &val.bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&w| w != 0)
                .collect::<Vec<_>>(),
        );
        let upper = s.to_ascii_uppercase();
        let label = if upper.contains("AVOLUTE_NH3APO") {
            "A-Volute NH3APO (Sonic Studio 3)".to_string()
        } else if upper.contains("REALTEKAPO") {
            "Realtek APO".to_string()
        } else {
            continue;
        };
        if !found.contains(&label) {
            found.push(label);
        }
    }
    found
}

fn supported_rates_for_endpoint(flow: &str, name: &str) -> Vec<u32> {
    let lower = name.to_ascii_lowercase();
    if flow == "Capture" {
        return vec![44100, 48000, 96000, 192000];
    }
    if lower.contains("digital") || lower.contains("spdif") {
        return vec![44100, 48000, 88200, 96000, 192000];
    }
    // Verified UAC2 CLK 0x06 range for Headphones on 0B05:1A52.
    vec![44100, 48000, 88200, 96000, 176400, 192000, 384000]
}

fn query_active_endpoints() -> Vec<EndpointInfo> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let volumes = core_audio::query_all_volumes();
    let defaults = core_audio::query_default_endpoints();
    let mut endpoints = Vec::new();

    for flow in ["Render", "Capture"] {
        let base = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\{flow}");
        let Ok(root) = hklm.open_subkey_with_flags(&base, KEY_READ) else {
            continue;
        };
        for eid in root.enum_keys().flatten() {
            let Ok(ek) = root.open_subkey_with_flags(&eid, KEY_READ) else {
                continue;
            };
            let state: u32 = ek.get_value("DeviceState").unwrap_or(0);
            if state != 1 {
                continue;
            }
            let Ok(pk) = ek.open_subkey_with_flags("Properties", KEY_READ) else {
                continue;
            };
            let adapter: String = pk.get_value(PKEY_DEVICE_INTERFACE_DESC).unwrap_or_default();
            if !adapter.to_ascii_lowercase().contains("realtek usb audio") {
                continue;
            }
            let name: String = pk
                .get_value(PKEY_DEVICE_DESC)
                .unwrap_or_else(|_| adapter.clone());
            let device_format =
                read_bytes_ci(&pk, PKEY_DEVICE_FORMAT).and_then(|b| parse_mmdevapi_waveformat(&b));
            let mix_format =
                read_bytes_ci(&pk, PKEY_MIX_FORMAT).and_then(|b| parse_mmdevapi_waveformat(&b));

            let prop_impedance = read_u32_ci(&pk, PKEY_IMPEDANCE_SENSING_RESULT).filter(|&v| v > 0);
            let (
                apos,
                fx_impedance_ohms,
                asus_amp_level,
                headphone_power_index,
                headphone_mode,
                rec_boost_volume,
                eq_enabled,
                loudness_eq_enabled,
                fx_value_count,
            ) = match ek.open_subkey_with_flags("FxProperties", KEY_READ) {
                Ok(fx) => {
                    let count = fx.enum_values().count();
                    let eq = read_u32_ci(&fx, PKEY_GFX_EQ_ENABLE_HP)
                        .or_else(|| read_u32_ci(&fx, PKEY_GFX_EQ_ENABLE));
                    (
                        detect_apos(&fx),
                        read_u32_ci(&fx, PKEY_IMPEDANCE_SENSING_RESULT),
                        read_u32_ci(&fx, PKEY_AMP_PREGAIN_L).and_then(amp_level_tier_from_q16),
                        read_u32_ci(&fx, PKEY_HEADPHONE_POWER_INDEX),
                        read_u32_ci(&fx, PKEY_HEADPHONE_MODE),
                        read_u32_ci(&fx, PKEY_REC_BOOST_VOLUME),
                        eq,
                        read_u32_ci(&fx, PKEY_LOUDNESS_EQ_ENABLE),
                        count,
                    )
                }
                Err(_) => (Vec::new(), None, None, None, None, None, None, None, 0),
            };
            let impedance_ohms = prop_impedance.or(fx_impedance_ohms);

            let eid_l = eid.to_ascii_lowercase();
            let volume = volumes.get(&eid_l).cloned();
            let is_default = defaults.contains(&eid_l);
            let supported_rates_hz = supported_rates_for_endpoint(flow, &name);
            let eq_bypassing_realtek = crate::eq_apo::endpoint_eq_bypassing_realtek(flow, &eid);
            endpoints.push(EndpointInfo {
                id: eid,
                name,
                flow: flow.to_string(),
                state,
                is_default,
                volume,
                device_format,
                mix_format,
                supported_rates_hz,
                apos,
                impedance_ohms,
                asus_amp_level,
                headphone_power_index,
                headphone_mode,
                rec_boost_volume,
                eq_enabled,
                loudness_eq_enabled,
                eq_bypassing_realtek,
                fx_value_count,
            });
        }
    }

    endpoints.sort_by(|a, b| a.flow.cmp(&b.flow).then(a.name.cmp(&b.name)));
    endpoints
}
