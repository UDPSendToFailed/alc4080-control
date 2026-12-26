use crate::models::{AudioFormat, Uac2StreamSpec};

/// USB vendor/product IDs verified for ROG STRIX Z790-E GAMING WIFI ALC4080.
pub const USB_VID_ASUS: u16 = 0x0B05;
pub const USB_PID_ALC4080_Z790E: u16 = 0x1A52;

/// Vendor EP0 bRequest opcodes verified against live BIN 3077 (bcdDevice 0x0006).
pub const BREQ_IDENTITY: u8 = 0x07;
pub const BREQ_READ_IRAM: u8 = 0x23;
pub const BREQ_WRITE_XDATA: u8 = 0x24;
pub const BREQ_READ_XDATA: u8 = 0x25;
pub const BREQ_READ_CODE: u8 = 0x26;
pub const BREQ_READ_SPI: u8 = 0x2E;
pub const BREQ_MAILBOX_WRITE: u8 = 0x6C;
pub const BREQ_MAILBOX_READ: u8 = 0x6D;

/// Verified pure SRAM range for safe XDATA reads (avoids MMIO side effects).
pub const SAFE_XDATA_SRAM_START: u16 = 0xC000;
pub const SAFE_XDATA_SRAM_END: u16 = 0xCFFF;

/// Verified XDATA register addresses from RtUsbA64.sys (CAlc4080::SetMicBoost).
pub const REG_MIC_BOOST_0320: u16 = 0x0320;
pub const REG_MIC_BOOST_0321: u16 = 0x0321;
pub const REG_MIC_BOOST_0322: u16 = 0x0322;
pub const REG_MIC_BOOST_1700: u16 = 0x1700;
pub const REG_ESS_DIGITAL_FILTER: u8 = 0x58;

/// Mailbox wIndex slots shared by bRequest 0x6C (OUT) and 0x6D (IN).
pub const MAILBOX_DSD_MODE: u16 = 0;
pub const MAILBOX_RETASK: u16 = 1;
pub const MAILBOX_IMPEDANCE: u16 = 2;
pub const MAILBOX_DAC_GAIN: u16 = 5;
pub const MAILBOX_ENDPOINT_PATH: u16 = 6;

/// UAC2 standard class request codes (bmRequestType = 0xA1 for IN, 0x21 for OUT).
pub const UAC2_REQ_CUR: u8 = 0x01;
pub const UAC2_REQ_RANGE: u8 = 0x02;
pub const UAC2_CS_CONNECTOR: u8 = 0x02;
pub const UAC2_CS_SAM_FREQ: u8 = 0x01;
pub const UAC2_CS_CLOCK_VALID: u8 = 0x02;
pub const UAC2_FU_MUTE: u8 = 0x01;
pub const UAC2_FU_VOLUME: u8 = 0x02;

/// Convert a signed 16-bit UAC2 1/256 dB volume value to decibels.
pub fn uac2_db_from_raw(raw: i16) -> f32 {
    (raw as f32) / 256.0
}

/// Convert four big-endian uint16 pairs from bRequest 0x6D (wIndex=2) into host values.
pub fn parse_impedance_mailbox(buf: &[u8]) -> Option<[u16; 4]> {
    if buf.len() < 8 {
        return None;
    }
    Some([
        u16::from_be_bytes([buf[0], buf[1]]),
        u16::from_be_bytes([buf[2], buf[3]]),
        u16::from_be_bytes([buf[4], buf[5]]),
        u16::from_be_bytes([buf[6], buf[7]]),
    ])
}

/// Clamp and scale a raw impedance reading (in Ohms) using the ceiling observed
/// in RtUsbA64.sys (GetImpedanceSensingResultFromFW clamps to 1022.0 Ohms).
pub fn clamp_impedance_ohms(raw: u16) -> u32 {
    (raw as u32).min(1022)
}

/// Decode a Windows VT_BLOB-wrapped WAVEFORMATEX / WAVEFORMATEXTENSIBLE from
/// MMDEVAPI Properties (`{f19f064d-...},0` or `{e4870e26-...},0`).
pub fn parse_mmdevapi_waveformat(blob: &[u8]) -> Option<AudioFormat> {
    // Windows registry stores VT_BLOB as: u32 vt (0x41), u32 cbSize, then WAVEFORMATEX.
    if blob.len() < 8 + 16 {
        return None;
    }
    let vt = u32::from_le_bytes([blob[0], blob[1], blob[2], blob[3]]);
    if vt != 0x41 {
        return None;
    }
    let wf = &blob[8..];
    let w_format_tag = u16::from_le_bytes([wf[0], wf[1]]);
    let channels = u16::from_le_bytes([wf[2], wf[3]]);
    let sample_rate_hz = u32::from_le_bytes([wf[4], wf[5], wf[6], wf[7]]);
    let bits_per_sample = u16::from_le_bytes([wf[14], wf[15]]);
    let valid_bits_per_sample = if w_format_tag == 0xFFFE && wf.len() >= 20 {
        Some(u16::from_le_bytes([wf[18], wf[19]]))
    } else {
        None
    };
    if sample_rate_hz == 0 || channels == 0 {
        return None;
    }
    Some(AudioFormat {
        sample_rate_hz,
        bits_per_sample,
        channels,
        valid_bits_per_sample,
    })
}

/// Build the 3-byte payload for bRequest 0x6C (wIndex=5) on ALC4080 (0xE4).
/// HP tiers: 0 -> 0x66, 1 -> 0x33, 2 -> 0x00. Line/Spk tiers: 0 -> 0x77, 1 -> 0x44.
pub fn build_dac_gain_payload(hp_tier: Option<u8>, line_tier: Option<u8>) -> Result<[u8; 3], String> {
    let b0 = match hp_tier {
        None => 0xFF,
        Some(0) => 0x66,
        Some(1) => 0x33,
        Some(2) => 0x00,
        Some(other) => return Err(format!("Invalid HP gain tier {other} (expected 0..=2).")),
    };
    let b1 = match line_tier {
        None => 0xFF,
        Some(0) => 0x77,
        Some(1) => 0x44,
        Some(other) => return Err(format!("Invalid Line/Spk gain tier {other} (expected 0..=1).")),
    };
    Ok([b0, b1, 0xFF])
}

/// Compute read-modify-write byte for ALC4080 Mic Boost (`0x0320..0x0322` high nibble
/// or `0x1700` low nibble). Valid boost values: 0, 10, 20, 30 dB.
pub fn build_mic_boost_rmw(current: u8, high_nibble: bool, boost_db: u8) -> Result<u8, String> {
    let code = match boost_db {
        0 => 0x00,
        10 => 0x05,
        20 => 0x0A,
        30 => 0x0F,
        other => return Err(format!("Invalid mic boost {other} dB (expected 0, 10, 20, or 30).")),
    };
    Ok(if high_nibble {
        (current & 0xF0) | code
    } else {
        (current & 0x0F) | (code << 4)
    })
}

/// Compute read-modify-write byte for ESS Sabre digital filter (reg 0x58, bits 0..2).
pub fn build_ess_filter_rmw(current: u8, filter_index: u8) -> Result<u8, String> {
    if filter_index > 7 {
        return Err(format!("Invalid ESS filter index {filter_index} (expected 0..=7)."));
    }
    Ok((current & 0xF8) | filter_index)
}

/// Decode a UAC2 `GET_RANGE` volume reply (uint16 nSubranges + triplets of i16 LE 1/256 dB).
pub fn parse_uac2_volume_range(buf: &[u8]) -> Option<(f32, f32, f32)> {
    if buf.len() < 8 {
        return None;
    }
    let nsub = u16::from_le_bytes([buf[0], buf[1]]);
    if nsub == 0 {
        return None;
    }
    let mn = i16::from_le_bytes([buf[2], buf[3]]);
    let mx = i16::from_le_bytes([buf[4], buf[5]]);
    let res = i16::from_le_bytes([buf[6], buf[7]]);
    Some((uac2_db_from_raw(mn), uac2_db_from_raw(mx), uac2_db_from_raw(res)))
}

/// Decode a UAC2 `GET_RANGE` sample-frequency reply (uint16 nSubranges + triplets of u32 LE Hz).
pub fn parse_uac2_freq_range(buf: &[u8]) -> Vec<u32> {
    if buf.len() < 2 {
        return Vec::new();
    }
    let nsub = u16::from_le_bytes([buf[0], buf[1]]) as usize;
    let mut rates = Vec::with_capacity(nsub);
    for i in 0..nsub {
        let off = 2 + i * 12;
        if off + 12 > buf.len() {
            break;
        }
        let mn = u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]);
        rates.push(mn);
    }
    rates
}

/// Exact signed 16.16 fixed-point dB values observed from Realtek Audio Console
/// on `{3BA0CD54-830F-4551-A6EB-F3EAB68E3700}`,43 (L) and ,44 (R) for 0B05:1A52.
pub fn amp_level_q16_from_tier(tier: u32) -> Result<u32, String> {
    match tier {
        0 => Ok(0xFFF7_0000), // Performance: -9.00 dB
        1 => Ok(0xFFFB_8000), // Powerful:    -4.50 dB
        2 => Ok(0x0000_0000), // Extreme:      0.00 dB
        other => Err(format!("Invalid Amp Level tier {other} (expected 0..=2).")),
    }
}

pub fn amp_level_tier_from_q16(raw: u32) -> Option<u32> {
    match raw {
        0xFFF7_0000 => Some(0),
        0xFFFB_8000 => Some(1),
        0x0000_0000 => Some(2),
        _ => None,
    }
}

/// Pack `eca1a46a[0x49]` DWORD (live-verified on 0B05:1A52):
/// high 16 bits = active headphone Amplify Level (0=Performance, 1=Powerful, 2=Extreme);
/// low 16 bits = secondary/line tier (observed 2).
pub fn pack_eca1_amp_level(hp_tier: u16, low_tier: u16) -> Result<u32, String> {
    if hp_tier > 2 {
        return Err(format!("Invalid HP amp tier {hp_tier} (expected 0..=2)."));
    }
    if low_tier > 2 {
        return Err(format!("Invalid low/line amp tier {low_tier} (expected 0..=2)."));
    }
    Ok((low_tier as u32) | ((hp_tier as u32) << 16))
}

/// Unpack `eca1a46a[0x49]` DWORD into `(hp_tier_high16, low_tier_low16)`.
pub fn unpack_eca1_amp_level(raw: u32) -> (u16, u16) {
    (((raw >> 16) & 0xFFFF) as u16, (raw & 0xFFFF) as u16)
}

/// Compute normalized stereo balance in `[-1.0, 1.0]` (`-1.0` = hard L, `0.0` = center, `+1.0` = hard R).
pub fn compute_stereo_balance(left: f32, right: f32) -> f32 {
    let l = left.clamp(0.0, 1.0);
    let r = right.clamp(0.0, 1.0);
    let peak = l.max(r);
    if peak <= 1e-6 {
        return 0.0;
    }
    if l >= r {
        (r / l) - 1.0
    } else {
        1.0 - (l / r)
    }
}

/// Compute `(left, right)` channel scalars for a target `master` peak and `balance` in `[-1.0, 1.0]`.
pub fn apply_stereo_balance(master: f32, balance: f32) -> (f32, f32) {
    let m = master.clamp(0.0, 1.0);
    let b = balance.clamp(-1.0, 1.0);
    if b <= 0.0 {
        (m, m * (1.0 + b))
    } else {
        (m * (1.0 - b), m)
    }
}

/// Verified UAC2 stream matrix captured directly from VID_0B05&PID_1A52 (bcdDevice 0x0006).
pub fn reference_uac2_specs() -> Vec<Uac2StreamSpec> {
    vec![
        Uac2StreamSpec {
            clock_id: 0x06,
            name: "Headphones".to_string(),
            direction: "Output".to_string(),
            channels: 2,
            terminal_id: 0x16,
            feature_unit_id: 0x1E,
            db_min: Some(-65.25),
            db_max: Some(0.0),
            db_step: Some(0.75),
            controls: "Master Mute, Ch 1-2 Volume".to_string(),
            sample_rates_hz: vec![44100, 48000, 88200, 96000, 176400, 192000, 384000],
        },
        Uac2StreamSpec {
            clock_id: 0x05,
            name: "Speaker".to_string(),
            direction: "Output".to_string(),
            channels: 8,
            terminal_id: 0x15,
            feature_unit_id: 0x1D,
            db_min: Some(-65.25),
            db_max: Some(0.0),
            db_step: Some(0.75),
            controls: "Master Mute, Ch 1-8 Volume".to_string(),
            sample_rates_hz: vec![44100, 48000, 88200, 96000, 176400, 192000],
        },
        Uac2StreamSpec {
            clock_id: 0x08,
            name: "S/PDIF".to_string(),
            direction: "Output".to_string(),
            channels: 2,
            terminal_id: 0x18,
            feature_unit_id: 0x20,
            db_min: None,
            db_max: None,
            db_step: None,
            controls: "Master Mute".to_string(),
            sample_rates_hz: vec![44100, 48000, 88200, 96000, 192000],
        },
        Uac2StreamSpec {
            clock_id: 0x04,
            name: "Microphone".to_string(),
            direction: "Input".to_string(),
            channels: 2,
            terminal_id: 0x0C,
            feature_unit_id: 0x1C,
            db_min: Some(-17.25),
            db_max: Some(12.0),
            db_step: Some(0.75),
            controls: "Master Mute, Ch 1-2 Volume".to_string(),
            sample_rates_hz: vec![44100, 48000, 96000, 192000],
        },
        Uac2StreamSpec {
            clock_id: 0x03,
            name: "Line In".to_string(),
            direction: "Input".to_string(),
            channels: 2,
            terminal_id: 0x0B,
            feature_unit_id: 0x1B,
            db_min: Some(-17.25),
            db_max: Some(12.0),
            db_step: Some(0.75),
            controls: "Master Mute, Ch 1-2 Volume".to_string(),
            sample_rates_hz: vec![44100, 48000, 96000, 192000],
        },
        Uac2StreamSpec {
            clock_id: 0x01,
            name: "Analog In".to_string(),
            direction: "Input".to_string(),
            channels: 2,
            terminal_id: 0x09,
            feature_unit_id: 0x19,
            db_min: Some(-17.25),
            db_max: Some(12.0),
            db_step: Some(0.75),
            controls: "Master Mute, Ch 1-2 Volume".to_string(),
            sample_rates_hz: vec![44100, 48000, 96000, 192000],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_uac2_fixed_point_db() {
        assert_eq!(uac2_db_from_raw(0), 0.0);
        assert_eq!(uac2_db_from_raw(-16704), -65.25);
        assert_eq!(uac2_db_from_raw(3072), 12.0);
        assert_eq!(uac2_db_from_raw(192), 0.75);
    }

    #[test]
    fn parses_big_endian_impedance_mailbox() {
        let raw = [0x01, 0x08, 0x01, 0x08, 0x00, 0x00, 0x00, 0x00];
        let words = parse_impedance_mailbox(&raw).unwrap();
        assert_eq!(words, [264, 264, 0, 0]);
        assert_eq!(clamp_impedance_ohms(1500), 1022);
    }

    #[test]
    fn parses_vt_blob_waveformat_extensible() {
        let mut blob = vec![0u8; 48];
        blob[0..4].copy_from_slice(&0x41u32.to_le_bytes()); // VT_BLOB
        blob[4..8].copy_from_slice(&40u32.to_le_bytes()); // cbSize
        blob[8..10].copy_from_slice(&0xFFFEu16.to_le_bytes()); // WAVE_FORMAT_EXTENSIBLE
        blob[10..12].copy_from_slice(&2u16.to_le_bytes()); // 2 ch
        blob[12..16].copy_from_slice(&48_000u32.to_le_bytes()); // 48 kHz
        blob[22..24].copy_from_slice(&32u16.to_le_bytes()); // container 32-bit
        blob[26..28].copy_from_slice(&24u16.to_le_bytes()); // valid 24-bit
        let fmt = parse_mmdevapi_waveformat(&blob).unwrap();
        assert_eq!(fmt.sample_rate_hz, 48_000);
        assert_eq!(fmt.channels, 2);
        assert_eq!(fmt.bits_per_sample, 32);
        assert_eq!(fmt.valid_bits_per_sample, Some(24));
    }

    #[test]
    fn builds_dac_gain_mic_boost_and_ess_filter_bytes() {
        assert_eq!(build_dac_gain_payload(Some(0), Some(1)).unwrap(), [0x66, 0x44, 0xFF]);
        assert_eq!(build_dac_gain_payload(Some(2), None).unwrap(), [0x00, 0xFF, 0xFF]);
        assert!(build_dac_gain_payload(Some(3), None).is_err());

        assert_eq!(build_mic_boost_rmw(0x30, true, 20).unwrap(), 0x3A);
        assert_eq!(build_mic_boost_rmw(0x0D, false, 10).unwrap(), 0x5D);
        assert!(build_mic_boost_rmw(0x30, true, 15).is_err());

        assert_eq!(build_ess_filter_rmw(0xA8, 5).unwrap(), 0xAD);
        assert!(build_ess_filter_rmw(0xA8, 8).is_err());
    }

    #[test]
    fn parses_uac2_volume_and_freq_ranges() {
        let mut vol = Vec::new();
        vol.extend_from_slice(&1u16.to_le_bytes());
        vol.extend_from_slice(&(-16704i16).to_le_bytes());
        vol.extend_from_slice(&0i16.to_le_bytes());
        vol.extend_from_slice(&192i16.to_le_bytes());
        assert_eq!(parse_uac2_volume_range(&vol), Some((-65.25, 0.0, 0.75)));

        let mut freq = Vec::new();
        freq.extend_from_slice(&2u16.to_le_bytes());
        for hz in [48_000u32, 384_000u32] {
            freq.extend_from_slice(&hz.to_le_bytes());
            freq.extend_from_slice(&hz.to_le_bytes());
            freq.extend_from_slice(&0u32.to_le_bytes());
        }
        assert_eq!(parse_uac2_freq_range(&freq), vec![48_000, 384_000]);
    }

    #[test]
    fn maps_rog_amp_level_tiers_to_q16_db() {
        assert_eq!(amp_level_q16_from_tier(0).unwrap(), 0xFFF7_0000);
        assert_eq!(amp_level_q16_from_tier(1).unwrap(), 0xFFFB_8000);
        assert_eq!(amp_level_q16_from_tier(2).unwrap(), 0x0000_0000);
        assert!(amp_level_q16_from_tier(3).is_err());

        assert_eq!(amp_level_tier_from_q16(0xFFF7_0000), Some(0));
        assert_eq!(amp_level_tier_from_q16(0xFFFB_8000), Some(1));
        assert_eq!(amp_level_tier_from_q16(0x0000_0000), Some(2));
        assert_eq!(amp_level_tier_from_q16(0x1234_5678), None);
    }

    #[test]
    fn packs_and_unpacks_eca1_amp_level_high16_hp_tier() {
        assert_eq!(pack_eca1_amp_level(0, 2).unwrap(), 0x0000_0002); // Performance
        assert_eq!(pack_eca1_amp_level(1, 2).unwrap(), 0x0001_0002); // Powerful
        assert_eq!(pack_eca1_amp_level(2, 2).unwrap(), 0x0002_0002); // Extreme
        assert!(pack_eca1_amp_level(3, 2).is_err());
        assert!(pack_eca1_amp_level(0, 3).is_err());

        assert_eq!(unpack_eca1_amp_level(0x0000_0002), (0, 2));
        assert_eq!(unpack_eca1_amp_level(0x0001_0002), (1, 2));
        assert_eq!(unpack_eca1_amp_level(0x0002_0002), (2, 2));
    }

    #[test]
    fn computes_and_applies_stereo_balance() {
        assert!((compute_stereo_balance(0.5, 0.5) - 0.0).abs() < 1e-6);
        assert!((compute_stereo_balance(0.0, 0.0) - 0.0).abs() < 1e-6);
        assert!((compute_stereo_balance(0.8, 0.0) - (-1.0)).abs() < 1e-6);
        assert!((compute_stereo_balance(0.0, 0.8) - 1.0).abs() < 1e-6);
        assert!((compute_stereo_balance(0.8, 0.4) - (-0.5)).abs() < 1e-6);
        assert!((compute_stereo_balance(0.4, 0.8) - 0.5).abs() < 1e-6);

        let (l, r) = apply_stereo_balance(0.8, -0.5);
        assert!((l - 0.8).abs() < 1e-6 && (r - 0.4).abs() < 1e-6);
        let (l, r) = apply_stereo_balance(0.8, 0.5);
        assert!((l - 0.4).abs() < 1e-6 && (r - 0.8).abs() < 1e-6);
        let (l, r) = apply_stereo_balance(0.6, 0.0);
        assert!((l - 0.6).abs() < 1e-6 && (r - 0.6).abs() < 1e-6);
    }
}
