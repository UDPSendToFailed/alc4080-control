use crate::models::{EndpointInfo, EqApoStatus, EqFilter, EqPresetInfo};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Standard Equalizer APO Pre-Mix / Post-Mix CLSID.
pub const EQUALIZER_APO_CLSID: &str = "{EACD2258-FCAC-4FF4-B36D-419E924A6D79}";

/// Parse Equalizer APO text syntax (e.g., `peace.txt`).
/// Returns `(header_lines, preamp_db, filters)`.
pub fn parse_eq_apo_text(text: &str) -> (Vec<String>, f32, Vec<EqFilter>) {
    let mut headers = Vec::new();
    let mut preamp_db = 0.0f32;
    let mut filters = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("device:") || lower.starts_with("channel:") {
            headers.push(line.to_string());
            continue;
        }
        if lower.starts_with("preamp:") {
            let rest = line[7..].trim();
            if let Some(num) = rest.split_whitespace().next()
                && let Ok(val) = num.parse::<f32>()
            {
                preamp_db = val;
            }
            continue;
        }
        if lower.starts_with("filter")
            && let Some(filter) = parse_filter_line(line)
        {
            filters.push(filter);
        }
    }

    filters.sort_by_key(|f| f.index);
    (headers, preamp_db, filters)
}

fn parse_filter_line(line: &str) -> Option<EqFilter> {
    let (lhs, rhs) = line.split_once(':')?;
    let index: u32 = lhs
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);

    let tokens: Vec<&str> = rhs.split_whitespace().collect();
    if tokens.len() < 2 {
        return None;
    }
    let enabled = tokens[0].eq_ignore_ascii_case("ON");
    let filter_type = tokens[1].to_ascii_uppercase();

    let mut freq_hz = 1000.0f32;
    let mut gain_db = 0.0f32;
    let mut q = 1.0f32;

    let mut i = 2usize;
    while i + 1 < tokens.len() {
        match tokens[i].to_ascii_lowercase().as_str() {
            "fc" => {
                if let Ok(v) = tokens[i + 1].parse::<f32>() {
                    freq_hz = v;
                }
                i += 2;
            }
            "gain" => {
                if let Ok(v) = tokens[i + 1].parse::<f32>() {
                    gain_db = v;
                }
                i += 2;
            }
            "q" => {
                if let Ok(v) = tokens[i + 1].parse::<f32>() {
                    q = v;
                }
                i += 2;
            }
            _ => i += 1,
        }
    }

    Some(EqFilter {
        index,
        enabled,
        filter_type,
        freq_hz,
        gain_db,
        q,
    })
}

fn fmt_num(v: f32) -> String {
    let safe = if v.is_finite() { v } else { 0.0 };
    let rounded = (safe * 100.0).round() / 100.0;
    if (rounded - rounded.round()).abs() < 1e-4 {
        format!("{:.0}", rounded)
    } else if ((rounded * 10.0) - (rounded * 10.0).round()).abs() < 1e-4 {
        format!("{:.1}", rounded)
    } else {
        format!("{:.2}", rounded)
    }
}

fn clamp_finite(v: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() { v.clamp(min, max) } else { fallback }
}

/// Serialize preamp and filters back into Equalizer APO / Peace-compatible syntax.
pub fn format_eq_apo_text(headers: &[String], preamp_db: f32, filters: &[EqFilter]) -> String {
    let mut out = String::new();
    if headers.is_empty() {
        out.push_str("Device: all\r\nChannel: all\r\n");
    } else {
        for h in headers {
            out.push_str(h);
            out.push_str("\r\n");
        }
    }
    out.push_str(&format!("Preamp: {} dB\r\n", fmt_num(clamp_finite(preamp_db, 0.0, -30.0, 12.0))));
    for (i, f) in filters.iter().enumerate() {
        let state = if f.enabled { "ON" } else { "OFF" };
        let ft = normalize_filter_type(&f.filter_type);
        let idx = i + 1;
        let freq = fmt_num(clamp_finite(f.freq_hz, 1000.0, 10.0, 24000.0));
        let gain = fmt_num(clamp_finite(f.gain_db, 0.0, -24.0, 24.0));
        let q = fmt_num(clamp_finite(f.q, 1.0, 0.1, 20.0));
        let line = match ft {
            "LP" | "HP" | "LPQ" | "HPQ" | "NO" | "BP" | "AP" => format!(
                "Filter {idx}: {state} {ft} Fc {freq} Hz Q {q}\r\n",
            ),
            _ => format!(
                "Filter {idx}: {state} {ft} Fc {freq} Hz Gain {gain} dB Q {q}\r\n",
            ),
        };
        out.push_str(&line);
    }
    out
}

fn normalize_filter_type(ft: &str) -> &'static str {
    match ft.to_ascii_uppercase().as_str() {
        "LS" | "LSC" | "LSQ" => "LS",
        "HS" | "HSC" | "HSQ" => "HS",
        "LP" | "LPQ" => "LP",
        "HP" | "HPQ" => "HP",
        "NO" => "NO",
        "BP" => "BP",
        "AP" => "AP",
        _ => "PK",
    }
}

/// Map Peace numeric filter code (`[Filters]` section) to Equalizer APO filter token.
fn peace_filter_code(code: &str) -> &'static str {
    match code.trim() {
        "1" => "LP",
        "2" => "HP",
        "3" => "LPQ",
        "4" => "HPQ",
        "5" => "BP",
        "6" => "NO",
        "7" => "AP",
        "8" | "14" => "LS",
        "9" | "15" => "HS",
        _ => "PK",
    }
}

/// Parse a Peace GUI `.peace` INI preset file into `(preamp_db, filters)`.
pub fn parse_peace_preset(text: &str) -> (f32, Vec<EqFilter>) {
    let mut section = String::new();
    let mut preamp_db = 0.0f32;
    let mut freqs: BTreeMap<u32, f32> = BTreeMap::new();
    let mut gains: BTreeMap<u32, f32> = BTreeMap::new();
    let mut quals: BTreeMap<u32, f32> = BTreeMap::new();
    let mut ftypes: BTreeMap<u32, String> = BTreeMap::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match section.as_str() {
            "general" => {
                if key.eq_ignore_ascii_case("preamp")
                    && let Ok(p) = val.parse::<f32>()
                {
                    preamp_db = p;
                }
            }
            "frequencies" => {
                if let Some(idx) = key.strip_prefix("Frequency").and_then(|s| s.parse::<u32>().ok())
                    && let Ok(f) = val.parse::<f32>()
                {
                    freqs.insert(idx, f);
                }
            }
            "gains" => {
                if let Some(idx) = key.strip_prefix("Gain").and_then(|s| s.parse::<u32>().ok())
                    && let Ok(g) = val.parse::<f32>()
                {
                    gains.insert(idx, g);
                }
            }
            "qualities" => {
                if let Some(idx) = key.strip_prefix("Quality").and_then(|s| s.parse::<u32>().ok())
                    && let Ok(q) = val.parse::<f32>()
                {
                    quals.insert(idx, q);
                }
            }
            "filters" => {
                if let Some(idx) = key.strip_prefix("Filter").and_then(|s| s.parse::<u32>().ok()) {
                    ftypes.insert(idx, peace_filter_code(val).to_string());
                }
            }
            _ => {}
        }
    }

    let mut filters = Vec::new();
    for (&idx, &freq_hz) in &freqs {
        let gain_db = *gains.get(&idx).unwrap_or(&0.0);
        let q = *quals.get(&idx).unwrap_or(&1.0);
        let filter_type = ftypes
            .get(&idx)
            .cloned()
            .unwrap_or_else(|| "PK".to_string());
        filters.push(EqFilter {
            index: idx,
            enabled: true,
            filter_type,
            freq_hz,
            gain_db,
            q,
        });
    }
    (preamp_db, filters)
}

/// Inspect `config.txt` to check whether the target include file (e.g. `peace.txt`)
/// is present and currently enabled (uncommented). Returns `(has_include, is_enabled)`.
pub fn inspect_config_include(config_text: &str, include_name: &str) -> (bool, bool) {
    let target = include_name.to_ascii_lowercase();
    let mut found = false;
    for raw_line in config_text.lines() {
        let trimmed = raw_line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower == format!("include: {target}") {
            return (true, true);
        }
        if let Some(rest) = lower.strip_prefix('#') {
            if rest.trim() == format!("include: {target}") {
                found = true;
            }
        }
    }
    (found, false)
}

/// Inspect direct `Preamp:` / `Filter ` lines in `config.txt` (used when Peace is not installed).
/// Returns `(has_eq_lines, is_enabled)`.
pub fn inspect_direct_eq_lines(config_text: &str) -> (bool, bool) {
    let mut found = false;
    let mut active = false;
    for raw_line in config_text.lines() {
        let trimmed = raw_line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("preamp:") || lower.starts_with("filter ") {
            found = true;
            active = true;
        } else if let Some(rest) = lower.strip_prefix('#') {
            let inner = rest.trim();
            if inner.starts_with("preamp:") || inner.starts_with("filter ") {
                found = true;
            }
        }
    }
    (found, active)
}

/// Comment or uncomment direct `Preamp:` / `Filter ` lines in `config.txt`, leaving
/// all other lines (`Include:`, `Device:`, `Channel:`, user comments) untouched.
pub fn toggle_direct_eq_lines(config_text: &str, enabled: bool) -> String {
    let mut out = Vec::new();
    for raw_line in config_text.lines() {
        let trimmed = raw_line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("preamp:") || lower.starts_with("filter ") {
            out.push(if enabled {
                trimmed.to_string()
            } else {
                format!("# {trimmed}")
            });
        } else if let Some(rest) = trimmed.strip_prefix('#') {
            let inner = rest.trim();
            let inner_l = inner.to_ascii_lowercase();
            if inner_l.starts_with("preamp:") || inner_l.starts_with("filter ") {
                out.push(if enabled {
                    inner.to_string()
                } else {
                    format!("# {inner}")
                });
            } else {
                out.push(raw_line.to_string());
            }
        } else {
            out.push(raw_line.to_string());
        }
    }
    let mut result = out.join("\r\n");
    if !result.ends_with("\r\n") {
        result.push_str("\r\n");
    }
    result
}

/// Parse Equalizer APO text while optionally reading commented `# Preamp:` / `# Filter `
/// lines so disabled standalone `config.txt` profiles still show their bands in the UI.
pub fn parse_eq_apo_text_including_commented(text: &str) -> (Vec<String>, f32, Vec<EqFilter>) {
    let uncommented = toggle_direct_eq_lines(text, true);
    parse_eq_apo_text(&uncommented)
}

/// Toggle `Include: <name>` <-> `# Include: <name>` in `config.txt` while preserving
/// every other line intact.
pub fn toggle_config_include(config_text: &str, include_name: &str, enabled: bool) -> String {
    let target = include_name.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut updated = false;

    for raw_line in config_text.lines() {
        let trimmed = raw_line.trim();
        let lower = trimmed.to_ascii_lowercase();
        let is_active = lower == format!("include: {target}");
        let is_commented = lower
            .strip_prefix('#')
            .is_some_and(|r| r.trim() == format!("include: {target}"));

        if is_active || is_commented {
            if !updated {
                out.push(if enabled {
                    format!("Include: {include_name}")
                } else {
                    format!("# Include: {include_name}")
                });
                updated = true;
            }
        } else {
            out.push(raw_line.to_string());
        }
    }

    if !updated && enabled {
        out.push(format!("Include: {include_name}"));
    }

    let mut result = out.join("\r\n");
    if !result.ends_with("\r\n") {
        result.push_str("\r\n");
    }
    result
}

fn backup_once(path: &Path) {
    let mut bak = path.to_path_buf();
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("config");
    bak.set_file_name(format!("{file_name}.bak"));
    if path.exists() && !bak.exists() {
        let _ = fs::copy(path, bak);
    }
}

#[cfg(target_os = "windows")]
fn read_eq_apo_paths() -> Option<(PathBuf, PathBuf)> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm
        .open_subkey_with_flags(r"SOFTWARE\EqualizerAPO", KEY_READ)
        .ok()?;
    let install: String = key.get_value("InstallPath").ok()?;
    let config: String = key
        .get_value("ConfigPath")
        .unwrap_or_else(|_| format!(r"{install}\config"));
    Some((PathBuf::from(install), PathBuf::from(config)))
}

/// Pure helper: returns true when Equalizer APO hooks legacy LFX/GFX keys without
/// chaining the original Realtek APO (`PreMixChild` / `PostMixChild` blank).
pub fn is_lfx_bypassing_original(has_lfx: bool, has_sfx: bool, has_child_apo: bool) -> bool {
    has_lfx && !has_sfx && !has_child_apo
}

#[cfg(target_os = "windows")]
pub fn endpoint_eq_bypassing_realtek(flow: &str, endpoint_id: &str) -> bool {
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let clsid_l = EQUALIZER_APO_CLSID.to_ascii_lowercase();
    let fx_path = format!(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\{flow}\{endpoint_id}\FxProperties"
    );
    let Ok(fx) = hklm.open_subkey_with_flags(fx_path, KEY_READ) else {
        return false;
    };

    let mut has_sfx = false;
    let mut has_lfx = false;
    for (name, val) in fx.enum_values().flatten() {
        let name_l = name.to_ascii_lowercase();
        if !name_l.starts_with("{d04e05a6-") {
            continue;
        }
        let txt = String::from_utf16_lossy(
            &val.bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        )
        .to_ascii_lowercase();
        if !txt.contains(&clsid_l) {
            continue;
        }
        if name_l.ends_with(",13") || name_l.ends_with(",14") || name_l.ends_with(",15") {
            has_sfx = true;
        } else if name_l.ends_with(",5") || name_l.ends_with(",6") || name_l.ends_with(",7") {
            has_lfx = true;
        }
    }

    if !has_lfx || has_sfx {
        return false;
    }

    let child_path = format!(r"SOFTWARE\EqualizerAPO\Child APOs\{endpoint_id}");
    let has_child_apo = hklm
        .open_subkey_with_flags(child_path, KEY_READ)
        .ok()
        .is_some_and(|ck| {
            let pre: String = ck.get_value("PreMixChild").unwrap_or_default();
            let post: String = ck.get_value("PostMixChild").unwrap_or_default();
            !pre.trim().is_empty() || !post.trim().is_empty()
        });

    is_lfx_bypassing_original(has_lfx, has_sfx, has_child_apo)
}

#[cfg(not(target_os = "windows"))]
pub fn endpoint_eq_bypassing_realtek(_flow: &str, _endpoint_id: &str) -> bool {
    false
}

#[cfg(target_os = "windows")]
fn detect_active_apo_endpoints(endpoints: &[EndpointInfo]) -> (Vec<String>, Option<String>) {
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let clsid_l = EQUALIZER_APO_CLSID.to_ascii_lowercase();
    let mut active = Vec::new();
    let mut detected_mode: Option<String> = None;

    for ep in endpoints {
        let mut has_sfx = false;
        let mut has_lfx = false;
        let fx_path = format!(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\{}\{}\FxProperties",
            ep.flow, ep.id
        );
        if let Ok(fx) = hklm.open_subkey_with_flags(fx_path, KEY_READ) {
            for (name, val) in fx.enum_values().flatten() {
                let name_l = name.to_ascii_lowercase();
                if !name_l.starts_with("{d04e05a6-") {
                    continue;
                }
                let txt = String::from_utf16_lossy(
                    &val.bytes
                        .chunks_exact(2)
                        .map(|c| u16::from_le_bytes([c[0], c[1]]))
                        .collect::<Vec<_>>(),
                )
                .to_ascii_lowercase();
                if !txt.contains(&clsid_l) {
                    continue;
                }
                if name_l.ends_with(",13") || name_l.ends_with(",14") || name_l.ends_with(",15") {
                    has_sfx = true;
                } else if name_l.ends_with(",5") || name_l.ends_with(",6") || name_l.ends_with(",7") {
                    has_lfx = true;
                }
            }
        }
        if has_sfx || has_lfx {
            active.push(ep.id.clone());
            if has_sfx {
                detected_mode = Some("SFX/EFX".to_string());
            } else if detected_mode.is_none() {
                detected_mode = Some("LFX/GFX".to_string());
            }
        }
    }
    (active, detected_mode)
}

#[cfg(target_os = "windows")]
fn active_eq_file_path(config_dir: &Path) -> (String, PathBuf, bool, bool) {
    let cfg_path = config_dir.join("config.txt");
    let cfg_text = fs::read_to_string(&cfg_path).unwrap_or_default();
    let (has_peace, peace_on) = inspect_config_include(&cfg_text, "peace.txt");
    let (has_direct, direct_on) = inspect_direct_eq_lines(&cfg_text);
    // Only use peace.txt if config.txt actually references it, or if config.txt has no direct EQ rules.
    if has_peace || (!has_direct && config_dir.join("peace.txt").exists()) {
        return (
            "peace.txt".to_string(),
            config_dir.join("peace.txt"),
            has_peace,
            peace_on,
        );
    }
    (
        "config.txt".to_string(),
        cfg_path,
        false,
        if has_direct { direct_on } else { true },
    )
}

#[cfg(target_os = "windows")]
pub fn get_eq_apo_status(endpoints: &[EndpointInfo]) -> EqApoStatus {
    let Some((install_dir, config_dir)) = read_eq_apo_paths() else {
        return EqApoStatus {
            installed: false,
            install_path: None,
            config_path: None,
            device_selector_path: None,
            active_on_endpoints: Vec::new(),
            apo_mode: None,
            config_includes_peace: false,
            eq_enabled: false,
            active_file: None,
            preamp_db: 0.0,
            filters: Vec::new(),
            presets: Vec::new(),
        };
    };

    let selector = install_dir.join("DeviceSelector.exe");
    let (active_name, active_path, has_peace, eq_enabled) = active_eq_file_path(&config_dir);
    let content = fs::read_to_string(&active_path).unwrap_or_default();
    let (_headers, preamp_db, filters) = if !has_peace && active_name == "config.txt" {
        parse_eq_apo_text_including_commented(&content)
    } else {
        parse_eq_apo_text(&content)
    };

    let mut presets = Vec::new();
    if let Ok(entries) = fs::read_dir(&config_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("peace"))
                && let Some(fname) = path.file_name().and_then(|n| n.to_str())
            {
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(fname)
                    .to_string();
                presets.push(EqPresetInfo {
                    name,
                    file_name: fname.to_string(),
                });
            }
        }
    }
    presets.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));

    let (active_on_endpoints, apo_mode) = detect_active_apo_endpoints(endpoints);

    EqApoStatus {
        installed: true,
        install_path: Some(install_dir.display().to_string()),
        config_path: Some(config_dir.display().to_string()),
        device_selector_path: selector.exists().then(|| selector.display().to_string()),
        active_on_endpoints,
        apo_mode,
        config_includes_peace: has_peace,
        eq_enabled,
        active_file: Some(active_name),
        preamp_db,
        filters,
        presets,
    }
}

#[cfg(target_os = "windows")]
pub fn save_eq_apo_profile(preamp_db: f32, filters: &[EqFilter]) -> Result<(), String> {
    let (_install_dir, config_dir) =
        read_eq_apo_paths().ok_or_else(|| "Equalizer APO is not installed.".to_string())?;
    let (active_name, active_path, has_peace, eq_enabled) = active_eq_file_path(&config_dir);
    let existing = fs::read_to_string(&active_path).unwrap_or_default();
    let (headers, _, _) = if !has_peace && active_name == "config.txt" {
        parse_eq_apo_text_including_commented(&existing)
    } else {
        parse_eq_apo_text(&existing)
    };
    backup_once(&active_path);
    let mut content = format_eq_apo_text(&headers, preamp_db, filters);
    // Preserve bypassed state when editing standalone config.txt directly.
    if !has_peace && active_name == "config.txt" && !eq_enabled {
        content = toggle_direct_eq_lines(&content, false);
    }
    fs::write(&active_path, content)
        .map_err(|e| format!("Failed to write {}: {e}", active_path.display()))?;
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn set_eq_apo_enabled(enabled: bool) -> Result<(), String> {
    let (_install_dir, config_dir) =
        read_eq_apo_paths().ok_or_else(|| "Equalizer APO is not installed.".to_string())?;
    let cfg_path = config_dir.join("config.txt");
    let existing = fs::read_to_string(&cfg_path).unwrap_or_default();
    backup_once(&cfg_path);
    let (has_peace, _) = inspect_config_include(&existing, "peace.txt");
    let updated = if has_peace {
        toggle_config_include(&existing, "peace.txt", enabled)
    } else {
        toggle_direct_eq_lines(&existing, enabled)
    };
    fs::write(&cfg_path, updated)
        .map_err(|e| format!("Failed to update {}: {e}", cfg_path.display()))?;
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn load_peace_preset(file_name: &str) -> Result<(f32, Vec<EqFilter>), String> {
    let (_install_dir, config_dir) =
        read_eq_apo_paths().ok_or_else(|| "Equalizer APO is not installed.".to_string())?;
    // Guard against path traversal.
    if file_name.contains('/') || file_name.contains('\\') || file_name.contains("..") {
        return Err("Invalid preset file name.".to_string());
    }
    let path = config_dir.join(file_name);
    if !path.exists() {
        return Err(format!("Preset '{file_name}' not found."));
    }
    let text = fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read preset '{file_name}': {e}"))?;
    Ok(parse_peace_preset(&text))
}

/// Serialize preamp and filters into a valid Peace GUI `.peace` INI preset file.
pub fn format_peace_preset(preamp_db: f32, filters: &[EqFilter]) -> String {
    let mut out = String::new();
    out.push_str("[Frequencies]\r\n");
    for (i, f) in filters.iter().enumerate() {
        out.push_str(&format!("Frequency{}={}\r\n", i + 1, fmt_num(f.freq_hz.clamp(10.0, 24000.0))));
    }
    out.push_str("[Gains]\r\n");
    for (i, f) in filters.iter().enumerate() {
        let g = if f.enabled { f.gain_db.clamp(-24.0, 24.0) } else { 0.0 };
        out.push_str(&format!("Gain{}={}\r\n", i + 1, fmt_num(g)));
    }
    out.push_str("[Qualities]\r\n");
    for (i, f) in filters.iter().enumerate() {
        out.push_str(&format!("Quality{}={}\r\n", i + 1, fmt_num(f.q.clamp(0.1, 20.0))));
    }
    out.push_str("[Filters]\r\n");
    for (i, f) in filters.iter().enumerate() {
        let code = match f.filter_type.to_ascii_uppercase().as_str() {
            "LP" => "1",
            "HP" => "2",
            "LPQ" => "3",
            "HPQ" => "4",
            "BP" => "5",
            "NO" => "6",
            "AP" => "7",
            "LS" | "LSC" | "LSQ" => "8",
            "HS" | "HSC" | "HSQ" => "9",
            _ => "0",
        };
        out.push_str(&format!("Filter{}={code}\r\n", i + 1));
    }
    out.push_str("[General]\r\n");
    out.push_str(&format!("PreAmp={}\r\n", fmt_num(preamp_db.clamp(-30.0, 12.0))));
    out
}

/// Sanitize a user-supplied preset name into `<stem>.peace`.
pub fn sanitize_preset_filename(raw_name: &str) -> Result<String, String> {
    let trimmed = raw_name.trim().trim_end_matches(".peace").trim();
    if trimmed.is_empty() {
        return Err("Preset name cannot be empty.".to_string());
    }
    if trimmed.contains("..")
        || trimmed.chars().any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
    {
        return Err("Preset name contains invalid filename characters.".to_string());
    }
    Ok(format!("{trimmed}.peace"))
}

#[cfg(target_os = "windows")]
pub fn save_peace_preset(
    name: &str,
    preamp_db: f32,
    filters: &[EqFilter],
) -> Result<String, String> {
    let (_install_dir, config_dir) =
        read_eq_apo_paths().ok_or_else(|| "Equalizer APO is not installed.".to_string())?;
    let file_name = sanitize_preset_filename(name)?;
    let path = config_dir.join(&file_name);
    let content = format_peace_preset(preamp_db, filters);
    fs::write(&path, content)
        .map_err(|e| format!("Failed to save preset '{file_name}': {e}"))?;
    Ok(file_name)
}

#[cfg(not(target_os = "windows"))]
pub fn save_peace_preset(
    _name: &str,
    _preamp_db: f32,
    _filters: &[EqFilter],
) -> Result<String, String> {
    Err("Peace presets are only supported on Windows.".to_string())
}

#[cfg(target_os = "windows")]
pub fn open_device_selector() -> Result<(), String> {
    let (install_dir, _config_dir) =
        read_eq_apo_paths().ok_or_else(|| "Equalizer APO is not installed.".to_string())?;
    let exe = install_dir.join("DeviceSelector.exe");
    if !exe.exists() {
        return Err(format!("DeviceSelector.exe not found at {}", exe.display()));
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut std::ffi::c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show_cmd: i32,
        ) -> isize;
    }

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = format!("{}\0", exe.display()).encode_utf16().collect();
    let dir: Vec<u16> = format!("{}\0", install_dir.display()).encode_utf16().collect();
    let rc = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            dir.as_ptr(),
            1, // SW_SHOWNORMAL
        )
    };
    if rc <= 32 {
        return Err(format!("ShellExecuteW(runas) failed (code {rc})."));
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn get_eq_apo_status(_endpoints: &[EndpointInfo]) -> EqApoStatus {
    EqApoStatus {
        installed: false,
        install_path: None,
        config_path: None,
        device_selector_path: None,
        active_on_endpoints: Vec::new(),
        apo_mode: None,
        config_includes_peace: false,
        eq_enabled: false,
        active_file: None,
        preamp_db: 0.0,
        filters: Vec::new(),
        presets: Vec::new(),
    }
}

#[cfg(not(target_os = "windows"))]
pub fn save_eq_apo_profile(_preamp_db: f32, _filters: &[EqFilter]) -> Result<(), String> {
    Err("Equalizer APO is only supported on Windows.".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn set_eq_apo_enabled(_enabled: bool) -> Result<(), String> {
    Err("Equalizer APO is only supported on Windows.".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn load_peace_preset(_file_name: &str) -> Result<(f32, Vec<EqFilter>), String> {
    Err("Peace presets are only supported on Windows.".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn open_device_selector() -> Result<(), String> {
    Err("Equalizer APO DeviceSelector is only available on Windows.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_eq_apo_text() {
        let sample = "\
Device: all\r\n\
Channel: all\r\n\
Preamp: -6.5 dB\r\n\
Filter 1: ON PK Fc 40 Hz Gain 4.5 dB Q 1.2\r\n\
Filter 2: OFF LS Fc 105 Hz Gain 2 dB Q 0.71\r\n\
Filter 3: ON HP Fc 30 Hz Q 0.7\r\n";

        let (headers, preamp, filters) = parse_eq_apo_text(sample);
        assert_eq!(headers, vec!["Device: all", "Channel: all"]);
        assert!((preamp - (-6.5)).abs() < 1e-4);
        assert_eq!(filters.len(), 3);
        assert!(filters[0].enabled);
        assert_eq!(filters[0].filter_type, "PK");
        assert!((filters[0].freq_hz - 40.0).abs() < 1e-4);
        assert!((filters[0].gain_db - 4.5).abs() < 1e-4);
        assert!(!filters[1].enabled);
        assert_eq!(filters[1].filter_type, "LS");
        assert_eq!(filters[2].filter_type, "HP");

        let serialized = format_eq_apo_text(&headers, preamp, &filters);
        let (_, p2, f2) = parse_eq_apo_text(&serialized);
        assert!((p2 - preamp).abs() < 1e-4);
        assert_eq!(f2.len(), 3);
        assert_eq!(f2[1].filter_type, "LS");
        assert!(!f2[1].enabled);
    }

    #[test]
    fn parses_peace_preset_ini() {
        let ini = "\
[Frequencies]\n\
Frequency1=60\n\
Frequency2=1000\n\
Frequency3=8000\n\
[Gains]\n\
Gain1=5.5\n\
Gain3=-2\n\
[Qualities]\n\
Quality1=1.0\n\
Quality2=1.41\n\
Quality3=0.8\n\
[Filters]\n\
Filter1=8\n\
[General]\n\
PreAmp=-5.5\n";

        let (preamp, filters) = parse_peace_preset(ini);
        assert!((preamp - (-5.5)).abs() < 1e-4);
        assert_eq!(filters.len(), 3);
        assert_eq!(filters[0].filter_type, "LS");
        assert!((filters[0].gain_db - 5.5).abs() < 1e-4);
        assert_eq!(filters[1].filter_type, "PK");
        assert!((filters[1].gain_db - 0.0).abs() < 1e-4);
        assert!((filters[2].q - 0.8).abs() < 1e-4);
    }

    #[test]
    fn toggles_config_include_cleanly() {
        let base = "Include: peace.txt\r\n";
        assert_eq!(inspect_config_include(base, "peace.txt"), (true, true));

        let off = toggle_config_include(base, "peace.txt", false);
        assert_eq!(inspect_config_include(&off, "peace.txt"), (true, false));
        assert!(off.contains("# Include: peace.txt"));

        let on = toggle_config_include(&off, "peace.txt", true);
        assert_eq!(inspect_config_include(&on, "peace.txt"), (true, true));
    }

    #[test]
    fn detects_lfx_bypassing_realtek_apo() {
        assert!(is_lfx_bypassing_original(true, false, false));
        assert!(!is_lfx_bypassing_original(true, false, true));
        assert!(!is_lfx_bypassing_original(false, true, false));
        assert!(!is_lfx_bypassing_original(true, true, false));
        assert!(!is_lfx_bypassing_original(false, false, false));
    }

    #[test]
    fn toggles_direct_config_lines_without_peace() {
        let base = "Device: all\r\nPreamp: -6 dB\r\nFilter 1: ON PK Fc 60 Hz Gain 5 dB Q 1\r\n# User note\r\n";
        assert_eq!(inspect_direct_eq_lines(base), (true, true));

        let off = toggle_direct_eq_lines(base, false);
        assert_eq!(inspect_direct_eq_lines(&off), (true, false));
        assert!(off.contains("# Preamp: -6 dB"));
        assert!(off.contains("# Filter 1: ON PK Fc 60 Hz Gain 5 dB Q 1"));
        assert!(off.contains("# User note"));

        // Bands stay readable even while bypassed
        let (_, preamp, filters) = parse_eq_apo_text_including_commented(&off);
        assert!((preamp - (-6.0)).abs() < 1e-4);
        assert_eq!(filters.len(), 1);

        let on = toggle_direct_eq_lines(&off, true);
        assert_eq!(inspect_direct_eq_lines(&on), (true, true));
        assert!(on.contains("# User note")); // unrelated comments stay commented
    }

    #[test]
    fn format_eq_apo_handles_non_finite_values() {
        let filters = vec![EqFilter {
            index: 1,
            enabled: true,
            filter_type: "PK".into(),
            freq_hz: f32::NAN,
            gain_db: f32::INFINITY,
            q: f32::NAN,
        }];
        let out = format_eq_apo_text(&[], f32::NAN, &filters);
        assert!(out.contains("Preamp: 0 dB"));
        assert!(out.contains("Fc 1000 Hz Gain 0 dB Q 1"));
    }

    #[test]
    fn roundtrips_peace_preset_save_and_sanitize() {
        let filters = vec![
            EqFilter { index: 1, enabled: true, filter_type: "LS".into(), freq_hz: 105.0, gain_db: 6.5, q: 0.71 },
            EqFilter { index: 2, enabled: true, filter_type: "PK".into(), freq_hz: 1200.0, gain_db: -3.0, q: 1.4 },
            EqFilter { index: 3, enabled: false, filter_type: "HS".into(), freq_hz: 8000.0, gain_db: 4.0, q: 0.7 },
        ];
        let text = format_peace_preset(-7.0, &filters);
        let (preamp, parsed) = parse_peace_preset(&text);
        assert!((preamp - (-7.0)).abs() < 1e-4);
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].filter_type, "LS");
        assert!((parsed[0].gain_db - 6.5).abs() < 1e-4);
        assert_eq!(parsed[2].filter_type, "HS");
        assert!((parsed[2].gain_db - 0.0).abs() < 1e-4); // disabled band saved as 0 dB

        assert_eq!(sanitize_preset_filename("My Bass").unwrap(), "My Bass.peace");
        assert_eq!(sanitize_preset_filename("Test.peace").unwrap(), "Test.peace");
        assert!(sanitize_preset_filename("   ").is_err());
        assert!(sanitize_preset_filename("../evil").is_err());
    }
}
