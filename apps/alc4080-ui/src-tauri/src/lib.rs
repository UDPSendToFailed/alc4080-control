use alc4080_core::{
    DeviceSnapshot, EndpointInfo, EndpointVolume, EqApoStatus, EqFilter, ImpedanceReading,
    PinInfo, Uac2StreamSpec, get_eq_apo_status, get_snapshot, load_peace_preset,
    open_eq_apo_device_selector, parse_autoeq_text, protocol::reference_uac2_specs, read_ohms,
    save_eq_apo_profile, save_peace_preset, set_asus_amp_level, set_default_endpoint,
    set_endpoint_balance, set_endpoint_format,
    set_endpoint_mute, set_endpoint_volume, set_eq_apo_enabled, set_ess_filter_mode,
    set_hw_amp_level, set_loudness_eq, spawn_audio_change_watcher,
};
use tauri::Emitter;

#[tauri::command]
fn get_device_snapshot() -> DeviceSnapshot {
    get_snapshot()
}

#[tauri::command]
fn get_pins() -> Vec<PinInfo> {
    get_snapshot().pins
}

#[tauri::command]
fn get_endpoints() -> Vec<EndpointInfo> {
    get_snapshot().endpoints
}

#[tauri::command]
fn get_ohms() -> Result<ImpedanceReading, String> {
    read_ohms()
}

#[tauri::command]
fn get_uac2_specs() -> Vec<Uac2StreamSpec> {
    reference_uac2_specs()
}

#[tauri::command]
fn get_pin_raw_hex(index: u32) -> Option<String> {
    get_snapshot()
        .pins
        .into_iter()
        .find(|p| p.index == index)
        .map(|p| p.raw_status_hex)
}

#[tauri::command]
fn set_volume(endpoint_id: String, scalar: f32) -> Result<EndpointVolume, String> {
    set_endpoint_volume(&endpoint_id, scalar)
}

#[tauri::command]
fn set_mute(endpoint_id: String, muted: bool) -> Result<EndpointVolume, String> {
    set_endpoint_mute(&endpoint_id, muted)
}

#[tauri::command]
fn set_balance(endpoint_id: String, balance: f32) -> Result<EndpointVolume, String> {
    set_endpoint_balance(&endpoint_id, balance)
}

#[tauri::command]
fn set_default(endpoint_id: String) -> Result<(), String> {
    set_default_endpoint(&endpoint_id)
}

#[tauri::command]
fn set_format(
    endpoint_id: String,
    sample_rate_hz: u32,
    bits_per_sample: Option<u16>,
) -> Result<(), String> {
    set_endpoint_format(&endpoint_id, sample_rate_hz, bits_per_sample)
}

#[tauri::command]
fn set_amp_level(endpoint_id: String, tier: u32) -> Result<(), String> {
    set_asus_amp_level(&endpoint_id, tier)
}

#[tauri::command]
fn set_loudness(endpoint_id: String, enabled: bool) -> Result<(), String> {
    set_loudness_eq(&endpoint_id, enabled)
}

#[tauri::command]
fn set_hw_amp(hp_tier: u16, line_tier: u16) -> Result<u32, String> {
    set_hw_amp_level(hp_tier, line_tier)
}

#[tauri::command]
fn set_ess_filter(mode: u32) -> Result<u32, String> {
    set_ess_filter_mode(mode)
}

#[tauri::command]
fn get_eq_status() -> EqApoStatus {
    get_eq_apo_status()
}

#[tauri::command]
fn save_eq_profile(preamp_db: f32, filters: Vec<EqFilter>) -> Result<(), String> {
    save_eq_apo_profile(preamp_db, &filters)
}

#[tauri::command]
fn set_eq_enabled(enabled: bool) -> Result<(), String> {
    set_eq_apo_enabled(enabled)
}

#[tauri::command]
fn load_eq_preset(file_name: String) -> Result<(f32, Vec<EqFilter>), String> {
    load_peace_preset(&file_name)
}

#[tauri::command]
fn save_eq_preset(name: String, preamp_db: f32, filters: Vec<EqFilter>) -> Result<String, String> {
    save_peace_preset(&name, preamp_db, &filters)
}

#[tauri::command]
fn import_eq_text(text: String) -> (f32, Vec<EqFilter>) {
    parse_autoeq_text(&text)
}

#[tauri::command]
fn open_eq_device_selector() -> Result<(), String> {
    open_eq_apo_device_selector()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            spawn_audio_change_watcher(move || {
                let _ = handle.emit("audio-state-changed", ());
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_device_snapshot,
            get_pins,
            get_endpoints,
            get_ohms,
            get_uac2_specs,
            get_pin_raw_hex,
            set_volume,
            set_mute,
            set_balance,
            set_default,
            set_format,
            set_amp_level,
            set_loudness,
            set_hw_amp,
            set_ess_filter,
            get_eq_status,
            save_eq_profile,
            set_eq_enabled,
            load_eq_preset,
            save_eq_preset,
            import_eq_text,
            open_eq_device_selector
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
