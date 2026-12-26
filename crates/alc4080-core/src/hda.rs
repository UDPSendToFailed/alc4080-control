use crate::models::PinInfo;

pub fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

pub fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

pub fn to_hex_spaced(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

// HDA Specification Rev 1.0a §7.3.3.31 Pin Configuration Default decoding.
pub fn decode_connectivity(cfg: u32) -> &'static str {
    match (cfg >> 30) & 0x3 {
        0 => "Jack",
        1 => "No Connection",
        2 => "Fixed",
        _ => "Jack + Fixed",
    }
}

pub fn decode_location(cfg: u32) -> &'static str {
    let gross = (cfg >> 28) & 0x3;
    let geometric = (cfg >> 24) & 0xF;
    match (gross, geometric) {
        (0, 1) => "Rear",
        (0, 2) => "Front",
        (0, 3) => "Left",
        (0, 4) => "Right",
        (0, 5) => "Top",
        (0, 6) => "Bottom",
        (1, 0) => "Internal",
        (1, 0xE) => "Internal (ATAPI)",
        (2, _) => "Separate Chassis",
        (3, _) => "Other",
        _ => "External",
    }
}

pub fn decode_default_device(cfg: u32) -> &'static str {
    match (cfg >> 20) & 0xF {
        0x0 => "Line Out",
        0x1 => "Speaker",
        0x2 => "Headphones",
        0x3 => "CD",
        0x4 => "S/PDIF Out",
        0x5 => "Digital Out",
        0x6 => "Modem Line",
        0x7 => "Modem Handset",
        0x8 => "Line In",
        0x9 => "AUX",
        0xA => "Microphone",
        0xB => "Telephony",
        0xC => "S/PDIF In",
        0xD => "Digital In",
        _ => "Other",
    }
}

pub fn decode_connection_type(cfg: u32) -> &'static str {
    match (cfg >> 16) & 0xF {
        0x0 => "Unknown",
        0x1 => "3.5 mm",
        0x2 => "6.35 mm",
        0x3 => "ATAPI",
        0x4 => "RCA",
        0x5 => "Optical",
        0x6 => "Digital",
        0x7 => "Analog",
        _ => "Other",
    }
}

pub fn decode_color(cfg: u32) -> &'static str {
    match (cfg >> 12) & 0xF {
        0x1 => "Black",
        0x2 => "Grey",
        0x3 => "Blue",
        0x4 => "Green",
        0x5 => "Red",
        0x6 => "Orange",
        0x7 => "Yellow",
        0x8 => "Purple",
        0x9 => "Pink",
        0xE => "White",
        _ => "Unknown",
    }
}

pub fn decode_pin_entry(
    index: u32,
    nid: u32,
    cfg: u32,
    caps: u32,
    status_bytes: &[u8],
) -> PinInfo {
    let status_flags = read_u32_le(status_bytes, 0).unwrap_or(0);
    let effective_cfg = read_u32_le(status_bytes, 0x24).unwrap_or(cfg);
    // Decode physical jack role from default `cfg` (RtUsbA64.sys sets private
    // flag bits in `effective_cfg` that do not match HDA Rev 1.0a enums).
    // Verified live against VID_0B05&PID_1A52 (unplug/replug test): bit 1 (0x02) tracks jack presence.
    let plugged = (status_flags & 0x02) != 0;
    PinInfo {
        index,
        nid,
        cfg,
        caps,
        effective_cfg,
        status_flags,
        plugged,
        cfg_modified: effective_cfg != cfg,
        connectivity: decode_connectivity(cfg).to_string(),
        location: decode_location(cfg).to_string(),
        default_device: decode_default_device(cfg).to_string(),
        connection_type: decode_connection_type(cfg).to_string(),
        color: decode_color(cfg).to_string(),
        association: ((cfg >> 4) & 0xF) as u8,
        sequence: (cfg & 0xF) as u8,
        raw_status_hex: to_hex_spaced(status_bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_front_headphone_and_rear_spdif_pins() {
        let mut status = vec![0u8; 0x7C];
        status[0..4].copy_from_slice(&0x0004_0127u32.to_le_bytes());
        status[0x24..0x28].copy_from_slice(&0x0221_4250u32.to_le_bytes());
        let hp = decode_pin_entry(8, 0x21, 0x0221_4250, 0x0003_0000, &status);
        assert_eq!(hp.location, "Front");
        assert_eq!(hp.default_device, "Headphones");
        assert_eq!(hp.connection_type, "3.5 mm");
        assert_eq!(hp.color, "Green");
        assert_eq!(hp.association, 5);
        assert_eq!(hp.sequence, 0);
        assert!(hp.plugged);
        assert!(!hp.cfg_modified);

        status[0..4].copy_from_slice(&0x0100_014Eu32.to_le_bytes());
        status[0x24..0x28].copy_from_slice(&0x0141_6560u32.to_le_bytes());
        let spdif = decode_pin_entry(9, 0x1E, 0x0145_6560, 0x0000_0700, &status);
        assert_eq!(spdif.location, "Rear");
        assert_eq!(spdif.default_device, "S/PDIF Out");
        assert_eq!(spdif.connection_type, "Optical");
        assert_eq!(spdif.color, "Orange");
        assert!(spdif.plugged);
        assert!(spdif.cfg_modified);

        status[0..4].copy_from_slice(&0x0003_01A9u32.to_le_bytes());
        status[0x24..0x28].copy_from_slice(&0x02B1_9430u32.to_le_bytes());
        let fmic = decode_pin_entry(3, 0x38, 0x02A1_9430, 0x0003_0100, &status);
        assert_eq!(fmic.location, "Front");
        assert_eq!(fmic.default_device, "Microphone");
        assert_eq!(fmic.connection_type, "3.5 mm");
        assert_eq!(fmic.color, "Pink");
        assert!(!fmic.plugged);
        assert!(fmic.cfg_modified);
    }
}
