use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinInfo {
    pub index: u32,
    pub nid: u32,
    pub cfg: u32,
    pub caps: u32,
    pub effective_cfg: u32,
    pub status_flags: u32,
    pub plugged: bool,
    pub cfg_modified: bool,
    pub connectivity: String,
    pub location: String,
    pub default_device: String,
    pub connection_type: String,
    pub color: String,
    pub association: u8,
    pub sequence: u8,
    pub raw_status_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverInfo {
    pub backend: String,
    pub interface_name: String,
    pub device_path: String,
    pub codec_vendor_id: Option<u16>,
    pub codec_device_id: Option<u16>,
    pub usb_vid: Option<u16>,
    pub usb_pid: Option<u16>,
    pub bcd_device: Option<u16>,
    pub pin_count: u32,
    pub headset_detect_complete: Option<u32>,
    pub speaker_balance_db: Option<[f32; 2]>,
    pub prop_13: Option<u32>,
    pub prop_19_nonzero: Vec<(String, String)>,
    pub prop_4c_len: Option<usize>,
    pub prop_4c_preview: Option<String>,
    pub uaj_widgets: Option<[u32; 3]>,
    pub hda_bridge_available: Option<bool>,
    pub ioctl_220c04_hex: Option<String>,
    pub ioctl_220c04_dwords: Vec<u32>,
    pub ioctl_220c1c: Option<u32>,
    pub hw_amp_hp_tier: Option<u16>,
    pub hw_amp_line_tier: Option<u16>,
    pub ess_filter_mode: Option<u32>,
    pub eca1_prop_16: Option<u32>,
    pub driver_version: Option<String>,
    pub driver_date: Option<String>,
    pub inf_path: Option<String>,
    pub driver_file: Option<String>,
    pub amp_level_reg: Option<u32>,
    pub dis_fpjd_reg: Option<u32>,
    pub disable_smart_amp_reg: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioFormat {
    pub sample_rate_hz: u32,
    pub bits_per_sample: u16,
    pub channels: u16,
    pub valid_bits_per_sample: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointVolume {
    pub scalar: f32,
    pub percent: f32,
    pub db: f32,
    pub muted: bool,
    pub min_db: f32,
    pub max_db: f32,
    pub step_db: f32,
    pub channel_count: u32,
    pub balance: Option<f32>,
    pub channels: Option<[f32; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointInfo {
    pub id: String,
    pub name: String,
    pub flow: String,
    pub state: u32,
    pub is_default: bool,
    pub volume: Option<EndpointVolume>,
    pub device_format: Option<AudioFormat>,
    pub mix_format: Option<AudioFormat>,
    pub supported_rates_hz: Vec<u32>,
    pub apos: Vec<String>,
    pub impedance_ohms: Option<u32>,
    pub asus_amp_level: Option<u32>,
    pub headphone_power_index: Option<u32>,
    pub headphone_mode: Option<u32>,
    pub rec_boost_volume: Option<u32>,
    pub eq_enabled: Option<u32>,
    pub loudness_eq_enabled: Option<u32>,
    pub eq_bypassing_realtek: bool,
    pub fx_value_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqFilter {
    pub index: u32,
    pub enabled: bool,
    pub filter_type: String,
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqPresetInfo {
    pub name: String,
    pub file_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqApoStatus {
    pub installed: bool,
    pub install_path: Option<String>,
    pub config_path: Option<String>,
    pub device_selector_path: Option<String>,
    pub active_on_endpoints: Vec<String>,
    pub apo_mode: Option<String>,
    pub config_includes_peace: bool,
    pub eq_enabled: bool,
    pub active_file: Option<String>,
    pub preamp_db: f32,
    pub filters: Vec<EqFilter>,
    pub presets: Vec<EqPresetInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpedanceReading {
    pub source: String,
    pub ohms: Option<u32>,
    pub raw_words: Option<[u16; 4]>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Uac2StreamSpec {
    pub clock_id: u8,
    pub name: String,
    pub direction: String,
    pub channels: u8,
    pub terminal_id: u8,
    pub feature_unit_id: u8,
    pub db_min: Option<f32>,
    pub db_max: Option<f32>,
    pub db_step: Option<f32>,
    pub controls: String,
    pub sample_rates_hz: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSnapshot {
    pub connected: bool,
    pub platform: String,
    pub error: Option<String>,
    pub driver: Option<DriverInfo>,
    pub pins: Vec<PinInfo>,
    pub endpoints: Vec<EndpointInfo>,
    pub uac2_specs: Vec<Uac2StreamSpec>,
    pub notes: Vec<String>,
}
