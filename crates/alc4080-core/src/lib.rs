pub mod backend;
pub mod config;
pub mod eq_apo;
pub mod hda;
pub mod models;
pub mod protocol;

pub use backend::{AudioBackend, default_backend};
pub use models::{
    AudioFormat, DeviceSnapshot, DriverInfo, EndpointInfo, EndpointVolume, EqApoStatus, EqFilter,
    EqPresetInfo, ImpedanceReading, PinInfo, Uac2StreamSpec,
};

pub fn get_snapshot() -> DeviceSnapshot {
    default_backend().snapshot()
}

pub fn read_ohms() -> Result<ImpedanceReading, String> {
    default_backend().read_ohms()
}

#[cfg(target_os = "windows")]
pub fn set_endpoint_volume(endpoint_id: &str, scalar: f32) -> Result<EndpointVolume, String> {
    backend::core_audio::set_volume_scalar(endpoint_id, scalar)
}

#[cfg(not(target_os = "windows"))]
pub fn set_endpoint_volume(_endpoint_id: &str, _scalar: f32) -> Result<EndpointVolume, String> {
    Err("Core Audio volume control is only implemented on Windows.".to_string())
}

#[cfg(target_os = "windows")]
pub fn set_endpoint_mute(endpoint_id: &str, muted: bool) -> Result<EndpointVolume, String> {
    backend::core_audio::set_mute(endpoint_id, muted)
}

#[cfg(not(target_os = "windows"))]
pub fn set_endpoint_mute(_endpoint_id: &str, _muted: bool) -> Result<EndpointVolume, String> {
    Err("Core Audio mute control is only implemented on Windows.".to_string())
}

#[cfg(target_os = "windows")]
pub fn set_endpoint_balance(endpoint_id: &str, balance: f32) -> Result<EndpointVolume, String> {
    backend::core_audio::set_balance(endpoint_id, balance)
}

#[cfg(not(target_os = "windows"))]
pub fn set_endpoint_balance(_endpoint_id: &str, _balance: f32) -> Result<EndpointVolume, String> {
    Err("Core Audio balance control is only implemented on Windows.".to_string())
}

#[cfg(target_os = "windows")]
pub fn set_asus_amp_level(endpoint_id: &str, tier: u32) -> Result<(), String> {
    backend::windows::set_asus_amp_level(endpoint_id, tier)
}

#[cfg(not(target_os = "windows"))]
pub fn set_asus_amp_level(_endpoint_id: &str, _tier: u32) -> Result<(), String> {
    Err("FxProperties ASUS Amp Level is only implemented on Windows.".to_string())
}

#[cfg(target_os = "windows")]
pub fn set_loudness_eq(endpoint_id: &str, enabled: bool) -> Result<(), String> {
    backend::windows::set_loudness_eq(endpoint_id, enabled)
}

#[cfg(not(target_os = "windows"))]
pub fn set_loudness_eq(_endpoint_id: &str, _enabled: bool) -> Result<(), String> {
    Err("FxProperties Loudness EQ is only implemented on Windows.".to_string())
}

#[cfg(target_os = "windows")]
pub fn set_pin_retask(pin_index: u32, device_type: u32) -> Result<(), String> {
    backend::windows::set_pin_retask(pin_index, device_type)
}

#[cfg(not(target_os = "windows"))]
pub fn set_pin_retask(_pin_index: u32, _device_type: u32) -> Result<(), String> {
    Err("KSPROPERTY jack retasking is only implemented on Windows.".to_string())
}

#[cfg(target_os = "windows")]
pub fn set_hw_amp_level(hp_tier: u16, line_tier: u16) -> Result<u32, String> {
    backend::windows::set_hw_amp_level(hp_tier, line_tier)
}

#[cfg(not(target_os = "windows"))]
pub fn set_hw_amp_level(_hp_tier: u16, _line_tier: u16) -> Result<u32, String> {
    Err("Hardware amp level via eca1a46a[0x49] is only implemented on Windows.".to_string())
}

#[cfg(target_os = "windows")]
pub fn set_ess_filter_mode(mode: u32) -> Result<u32, String> {
    backend::windows::set_ess_filter_mode(mode)
}

#[cfg(not(target_os = "windows"))]
pub fn set_ess_filter_mode(_mode: u32) -> Result<u32, String> {
    Err("ESS digital filter via eca1a46a[0x4E] is only implemented on Windows.".to_string())
}

#[cfg(target_os = "windows")]
pub fn set_default_endpoint(endpoint_id: &str) -> Result<(), String> {
    backend::core_audio::set_default_endpoint(endpoint_id)
}

#[cfg(not(target_os = "windows"))]
pub fn set_default_endpoint(_endpoint_id: &str) -> Result<(), String> {
    Err("Default endpoint switching is only implemented on Windows.".to_string())
}

#[cfg(target_os = "windows")]
pub fn set_endpoint_format(
    endpoint_id: &str,
    sample_rate_hz: u32,
    bits_per_sample: Option<u16>,
) -> Result<(), String> {
    backend::core_audio::set_device_format(endpoint_id, sample_rate_hz, bits_per_sample)
}

#[cfg(not(target_os = "windows"))]
pub fn set_endpoint_format(
    _endpoint_id: &str,
    _sample_rate_hz: u32,
    _bits_per_sample: Option<u16>,
) -> Result<(), String> {
    Err("Default format switching is only implemented on Windows.".to_string())
}

pub fn get_eq_apo_status() -> EqApoStatus {
    let endpoints = get_snapshot().endpoints;
    eq_apo::get_eq_apo_status(&endpoints)
}

pub fn save_eq_apo_profile(preamp_db: f32, filters: &[EqFilter]) -> Result<(), String> {
    eq_apo::save_eq_apo_profile(preamp_db, filters)
}

pub fn set_eq_apo_enabled(enabled: bool) -> Result<(), String> {
    eq_apo::set_eq_apo_enabled(enabled)
}

pub fn load_peace_preset(file_name: &str) -> Result<(f32, Vec<EqFilter>), String> {
    eq_apo::load_peace_preset(file_name)
}

pub fn save_peace_preset(
    name: &str,
    preamp_db: f32,
    filters: &[EqFilter],
) -> Result<String, String> {
    eq_apo::save_peace_preset(name, preamp_db, filters)
}

pub fn parse_autoeq_text(text: &str) -> (f32, Vec<EqFilter>) {
    let (_headers, preamp, filters) = eq_apo::parse_eq_apo_text(text);
    (preamp, filters)
}

pub fn open_eq_apo_device_selector() -> Result<(), String> {
    eq_apo::open_device_selector()
}

#[cfg(target_os = "windows")]
pub fn spawn_audio_change_watcher<F: Fn() + Send + Sync + 'static>(on_change: F) {
    backend::core_audio::spawn_audio_change_watcher(on_change);
}

#[cfg(not(target_os = "windows"))]
pub fn spawn_audio_change_watcher<F: Fn() + Send + Sync + 'static>(_on_change: F) {}
