use alc4080_core::{
    config::SavedProfile, get_eq_apo_status, get_snapshot, load_peace_preset, read_ohms,
    set_asus_amp_level, set_default_endpoint, set_endpoint_balance, set_endpoint_format,
    set_endpoint_mute, set_endpoint_volume, set_eq_apo_enabled, set_ess_filter_mode,
    set_hw_amp_level, set_loudness_eq, set_pin_retask,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

fn print_usage() {
    println!(
        "alc4080-ctl - Realtek ALC4080 (0B05:1A52) inspection & control CLI\n\
         \n\
         USAGE:\n\
         \x20 alc4080-ctl status                       Show device and driver summary\n\
         \x20 alc4080-ctl pins                         Print decoded physical pin widget table\n\
         \x20 alc4080-ctl endpoints                    Print active audio endpoints and formats\n\
         \x20 alc4080-ctl vol                          Show live Core Audio volume/mute levels\n\
         \x20 alc4080-ctl set-vol <match> <0..100>     Set endpoint volume percent\n\
         \x20 alc4080-ctl mute <match> <on|off>        Set endpoint mute state\n\
         \x20 alc4080-ctl balance <match> <-100..100>  Set L/R stereo balance\n\
         \x20 alc4080-ctl set-default <match>          Set default Render/Capture endpoint\n\
         \x20 alc4080-ctl set-format <match> <hz> [b]  Set shared-mode format (rate / bits)\n\
         \x20 alc4080-ctl eq-status                    Show Equalizer APO / Peace status\n\
         \x20 alc4080-ctl eq-enable <on|off>           Toggle Peace include in config.txt\n\
         \x20 alc4080-ctl eq-preset <file.peace>       Inspect a Peace preset\n\
         \x20 alc4080-ctl set-amp <match> <0..2>       Set Amp Level (0=-9, 1=-4.5, 2=0 dB)\n\
         \x20 alc4080-ctl hw-amp <hp 0..2> <low 0..2>  Push real HW amp gain (eca1[0x49])\n\
         \x20 alc4080-ctl ess-filter <0..7>            Set ESS digital filter (eca1[0x4E])\n\
         \x20 alc4080-ctl set-loudness <match> <on|off> Toggle PKEY_MS_LoudnessEQ_Enable\n\
         \x20 alc4080-ctl retask <pin> <dev> [--confirm] Set 6128[0x12] jack retask\n\
         \x20 alc4080-ctl --apply-saved <file> [--confirm] Apply portable JSON profile\n\
         \x20 alc4080-ctl watch [interval_ms=500]      Watch live pin and endpoint changes\n\
         \x20 alc4080-ctl ohms | --read-ohms           Read headphone impedance (Ohms)\n\
         \x20 alc4080-ctl json                         Emit full snapshot as JSON"
    );
}

fn find_endpoint_id(query: &str) -> Result<(String, String), String> {
    let q = query.to_ascii_lowercase();
    let snap = get_snapshot();
    snap.endpoints
        .into_iter()
        .find(|e| e.name.to_ascii_lowercase().contains(&q) || e.id.to_ascii_lowercase().contains(&q))
        .map(|e| (e.id, e.name))
        .ok_or_else(|| format!("No active endpoint matched '{query}'."))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("status");

    match cmd {
        "-h" | "--help" | "help" => print_usage(),
        "status" => {
            let snap = get_snapshot();
            println!("Platform : {}", snap.platform);
            println!("Connected: {}", snap.connected);
            if let Some(err) = snap.error {
                eprintln!("Error    : {err}");
                std::process::exit(1);
            }
            if let Some(d) = snap.driver {
                println!(
                    "Codec    : {:04X}:{:04X}",
                    d.codec_vendor_id.unwrap_or(0),
                    d.codec_device_id.unwrap_or(0)
                );
                println!(
                    "USB      : {:04X}:{:04X} (bcdDevice {})",
                    d.usb_vid.unwrap_or(0),
                    d.usb_pid.unwrap_or(0),
                    d.bcd_device
                        .map(|v| format!("0x{v:04X}"))
                        .unwrap_or_else(|| "—".to_string())
                );
                println!(
                    "Driver   : {} ({}, {})",
                    d.driver_version.as_deref().unwrap_or("—"),
                    d.driver_file.as_deref().unwrap_or("—"),
                    d.inf_path.as_deref().unwrap_or("—")
                );
                println!(
                    "Interface: {} (pins: {}, HDA bridge: {})",
                    d.interface_name,
                    d.pin_count,
                    d.hda_bridge_available.unwrap_or(false)
                );
                println!(
                    "HW Gain  : hp_tier={:?} line_tier={:?} | ESS filter={:?} | eca1[0x16]={}",
                    d.hw_amp_hp_tier,
                    d.hw_amp_line_tier,
                    d.ess_filter_mode,
                    d.eca1_prop_16
                        .map(|v| format!("0x{v:08X}"))
                        .unwrap_or_else(|| "—".to_string())
                );
            }
            println!("Endpoints: {}", snap.endpoints.len());
        }
        "pins" => {
            let snap = get_snapshot();
            if !snap.connected {
                eprintln!("{}", snap.error.unwrap_or_else(|| "Device unavailable".into()));
                std::process::exit(1);
            }
            println!(
                "{:<4} {:<5} {:<16} {:<13} {:<9} {:<7} {:<8} {:<11} {:<11}",
                "IDX", "NID", "LOCATION", "DEVICE", "CONN", "COLOR", "PLUG", "EFF_CFG", "STATUS"
            );
            for p in snap.pins {
                println!(
                    "{:<4} 0x{:02X}  {:<16} {:<13} {:<9} {:<7} {:<8} 0x{:08X}  0x{:08X}",
                    p.index,
                    p.nid,
                    p.location,
                    p.default_device,
                    p.connection_type,
                    p.color,
                    if p.plugged { "In" } else { "Out" },
                    p.effective_cfg,
                    p.status_flags
                );
            }
        }
        "endpoints" => {
            let snap = get_snapshot();
            for ep in snap.endpoints {
                let fmt = ep
                    .device_format
                    .map(|f| {
                        let bits = f.valid_bits_per_sample.unwrap_or(f.bits_per_sample);
                        format!("{} Hz / {bits}-bit / {}ch", f.sample_rate_hz, f.channels)
                    })
                    .unwrap_or_else(|| "—".to_string());
                println!(
                    "[{}] {} | {} | imp={} | amp={} | APO={}",
                    ep.flow,
                    ep.name,
                    fmt,
                    ep.impedance_ohms
                        .map(|v| format!("{v} Ω"))
                        .unwrap_or_else(|| "—".to_string()),
                    ep.asus_amp_level
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "—".to_string()),
                    if ep.apos.is_empty() {
                        "—".to_string()
                    } else {
                        ep.apos.join(", ")
                    }
                );
            }
        }
        "vol" => {
            let snap = get_snapshot();
            for ep in snap.endpoints {
                if let Some(v) = ep.volume {
                    println!(
                        "[{}] {} | {:3.0}% ({:6.2} dB) | {} | range {:.2}..{:.2} dB (step {:.2})",
                        ep.flow,
                        ep.name,
                        v.percent,
                        v.db,
                        if v.muted { "MUTED" } else { "unmuted" },
                        v.min_db,
                        v.max_db,
                        v.step_db
                    );
                } else {
                    println!("[{}] {} | (volume unavailable)", ep.flow, ep.name);
                }
            }
        }
        "set-vol" => {
            let query = args.get(1).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl set-vol <name-or-guid> <0..100>");
                std::process::exit(2);
            });
            let pct: f32 = args
                .get(2)
                .and_then(|s| s.parse().ok())
                .unwrap_or_else(|| {
                    eprintln!("Percent must be a number in 0..100.");
                    std::process::exit(2);
                });
            let (id, name) = find_endpoint_id(query).unwrap_or_else(|e| {
                eprintln!("Error: {e}");
                std::process::exit(1);
            });
            match set_endpoint_volume(&id, (pct / 100.0).clamp(0.0, 1.0)) {
                Ok(v) => println!("{name}: {:.0}% ({:.2} dB)", v.percent, v.db),
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "mute" => {
            let query = args.get(1).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl mute <name-or-guid> <on|off>");
                std::process::exit(2);
            });
            let muted = match args.get(2).map(|s| s.to_ascii_lowercase()).as_deref() {
                Some("on") | Some("true") | Some("1") => true,
                Some("off") | Some("false") | Some("0") => false,
                _ => {
                    eprintln!("State must be 'on' or 'off'.");
                    std::process::exit(2);
                }
            };
            let (id, name) = find_endpoint_id(query).unwrap_or_else(|e| {
                eprintln!("Error: {e}");
                std::process::exit(1);
            });
            match set_endpoint_mute(&id, muted) {
                Ok(v) => println!("{name}: {}", if v.muted { "MUTED" } else { "unmuted" }),
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "balance" => {
            let query = args.get(1).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl balance <name-or-guid> <-100..100>");
                std::process::exit(2);
            });
            let pct: f32 = args
                .get(2)
                .and_then(|s| s.parse().ok())
                .unwrap_or_else(|| {
                    eprintln!("Balance must be a number in -100..100 (negative=L, 0=center, positive=R).");
                    std::process::exit(2);
                });
            let (id, name) = find_endpoint_id(query).unwrap_or_else(|e| {
                eprintln!("Error: {e}");
                std::process::exit(1);
            });
            match set_endpoint_balance(&id, (pct / 100.0).clamp(-1.0, 1.0)) {
                Ok(v) => println!(
                    "{name}: balance={:.0}% (L={:.0}%, R={:.0}%)",
                    v.balance.unwrap_or(0.0) * 100.0,
                    v.channels.map(|c| c[0] * 100.0).unwrap_or(0.0),
                    v.channels.map(|c| c[1] * 100.0).unwrap_or(0.0)
                ),
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "set-default" => {
            let query = args.get(1).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl set-default <name-or-guid>");
                std::process::exit(2);
            });
            let (id, name) = find_endpoint_id(query).unwrap_or_else(|e| {
                eprintln!("Error: {e}");
                std::process::exit(1);
            });
            match set_default_endpoint(&id) {
                Ok(()) => println!("Default endpoint set to {name}"),
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "set-format" => {
            let query = args.get(1).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl set-format <name-or-guid> <rate_hz> [bits]");
                std::process::exit(2);
            });
            let rate: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or_else(|| {
                eprintln!("Rate must be a number in Hz (e.g., 48000, 96000, 192000, 384000).");
                std::process::exit(2);
            });
            let bits: Option<u16> = args.get(3).and_then(|s| s.parse().ok());
            let (id, name) = find_endpoint_id(query).unwrap_or_else(|e| {
                eprintln!("Error: {e}");
                std::process::exit(1);
            });
            match set_endpoint_format(&id, rate, bits) {
                Ok(()) => println!(
                    "{name}: format set to {rate} Hz{}",
                    bits.map(|b| format!(" / {b}-bit")).unwrap_or_default()
                ),
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "eq-status" => {
            let eq = get_eq_apo_status();
            println!("Installed  : {}", eq.installed);
            println!("ConfigPath : {}", eq.config_path.as_deref().unwrap_or("—"));
            println!("Active file: {}", eq.active_file.as_deref().unwrap_or("—"));
            println!("EQ enabled : {}", eq.eq_enabled);
            println!(
                "APO active : {} endpoint(s) (mode: {})",
                eq.active_on_endpoints.len(),
                eq.apo_mode.as_deref().unwrap_or("none")
            );
            println!("Preamp     : {:.1} dB", eq.preamp_db);
            println!("Filters    : {}", eq.filters.len());
            println!("Presets    : {}", eq.presets.len());
            for f in &eq.filters {
                println!(
                    "  #{:<2} {:<3} {:<3} {:>7.1} Hz  {:>+6.1} dB  Q={:.2}",
                    f.index,
                    if f.enabled { "ON" } else { "OFF" },
                    f.filter_type,
                    f.freq_hz,
                    f.gain_db,
                    f.q
                );
            }
        }
        "eq-enable" => {
            let enabled = match args.get(1).map(|s| s.to_ascii_lowercase()).as_deref() {
                Some("on") | Some("true") | Some("1") => true,
                Some("off") | Some("false") | Some("0") => false,
                _ => {
                    eprintln!("Usage: alc4080-ctl eq-enable <on|off>");
                    std::process::exit(2);
                }
            };
            match set_eq_apo_enabled(enabled) {
                Ok(()) => println!("Equalizer APO include set to {}", if enabled { "ON" } else { "OFF" }),
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "eq-preset" => {
            let fname = args.get(1).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl eq-preset <file.peace>");
                std::process::exit(2);
            });
            match load_peace_preset(fname) {
                Ok((preamp, filters)) => {
                    println!("Preset: {fname} (Preamp {preamp:.1} dB, {} bands)", filters.len());
                    for f in &filters {
                        println!(
                            "  #{:<2} {:<3} {:>7.1} Hz  {:>+6.1} dB  Q={:.2}",
                            f.index, f.filter_type, f.freq_hz, f.gain_db, f.q
                        );
                    }
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "set-amp" => {
            let query = args.get(1).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl set-amp <name-or-guid> <0|1|2>");
                std::process::exit(2);
            });
            let tier: u32 = args
                .get(2)
                .and_then(|s| s.parse().ok())
                .unwrap_or_else(|| {
                    eprintln!("Tier must be 0, 1, or 2.");
                    std::process::exit(2);
                });
            let (id, name) = find_endpoint_id(query).unwrap_or_else(|e| {
                eprintln!("Error: {e}");
                std::process::exit(1);
            });
            match set_asus_amp_level(&id, tier) {
                Ok(()) => println!("{name}: Amp Level = {tier} (0=-9 dB, 1=-4.5 dB, 2=0 dB)"),
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "hw-amp" => {
            let hp: u16 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl hw-amp <hp_tier 0..2> <low_tier 0..2>");
                std::process::exit(2);
            });
            let line: u16 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl hw-amp <hp_tier 0..2> <low_tier 0..2>");
                std::process::exit(2);
            });
            match set_hw_amp_level(hp, line) {
                Ok(raw) => {
                    let (hp_out, low_out) = alc4080_core::protocol::unpack_eca1_amp_level(raw);
                    println!(
                        "eca1[0x49] updated -> hp_tier={hp_out} low_tier={low_out} (raw 0x{raw:08X})"
                    );
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "ess-filter" => {
            let mode: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl ess-filter <0..7>");
                std::process::exit(2);
            });
            match set_ess_filter_mode(mode) {
                Ok(raw) => println!("eca1[0x4E] ESS digital filter mode -> {raw}"),
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "set-loudness" => {
            let query = args.get(1).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl set-loudness <name-or-guid> <on|off>");
                std::process::exit(2);
            });
            let enabled = match args.get(2).map(|s| s.to_ascii_lowercase()).as_deref() {
                Some("on") | Some("true") | Some("1") => true,
                Some("off") | Some("false") | Some("0") => false,
                _ => {
                    eprintln!("State must be 'on' or 'off'.");
                    std::process::exit(2);
                }
            };
            let (id, name) = find_endpoint_id(query).unwrap_or_else(|e| {
                eprintln!("Error: {e}");
                std::process::exit(1);
            });
            match set_loudness_eq(&id, enabled) {
                Ok(()) => println!("{name}: Loudness EQ = {}", if enabled { "on" } else { "off" }),
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "retask" => {
            let pin_idx: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl retask <pin_index> <device_type> [--confirm]");
                std::process::exit(2);
            });
            let dev_type: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl retask <pin_index> <device_type> [--confirm]");
                std::process::exit(2);
            });
            let confirmed = args.iter().any(|a| a == "--confirm");
            if !confirmed {
                println!("Dry-run: would send KSPROPERTY 6128[0x12] [pin={pin_idx}, dev_type={dev_type}]. Pass --confirm to execute.");
                return;
            }
            match set_pin_retask(pin_idx, dev_type) {
                Ok(()) => println!("Retask sent: pin={pin_idx}, dev_type={dev_type}"),
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "--apply-saved" | "apply-saved" => {
            let path = args.get(1).map(PathBuf::from).unwrap_or_else(|| {
                eprintln!("Usage: alc4080-ctl --apply-saved <profile.json> [--confirm]");
                std::process::exit(2);
            });
            let confirmed = args.iter().any(|a| a == "--confirm");
            let profile = SavedProfile::load_from(&path).unwrap_or_else(|e| {
                eprintln!("Error: {e}");
                std::process::exit(1);
            });
            println!("Loaded profile: {}", serde_json::to_string_pretty(&profile).unwrap());
            if !confirmed {
                println!("Dry-run: pass --confirm to apply supported fields.");
                return;
            }
            if let Some(tier) = profile.amp_level_tier {
                let (id, name) = find_endpoint_id("Fejhallgató")
                    .or_else(|_| find_endpoint_id("Headphone"))
                    .unwrap_or_else(|e| {
                        eprintln!("Error finding headphone endpoint: {e}");
                        std::process::exit(1);
                    });
                match set_asus_amp_level(&id, tier as u32) {
                    Ok(()) => println!("Applied amp_level_tier={tier} to {name}"),
                    Err(e) => {
                        eprintln!("Error: {e}");
                        std::process::exit(1);
                    }
                }
            }
        }
        "watch" => {
            let interval_ms: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(500);
            println!("Watching ALC4080 pin & endpoint state every {interval_ms} ms (Ctrl+C to stop)...");
            let mut prev_pins: HashMap<u32, (u32, u32, bool)> = HashMap::new();
            let mut prev_eps: HashMap<String, (Option<u32>, Option<u32>, Option<u32>)> = HashMap::new();
            let mut first = true;
            loop {
                let snap = get_snapshot();
                for p in &snap.pins {
                    let cur = (p.status_flags, p.effective_cfg, p.plugged);
                    if !first && prev_pins.get(&p.index) != Some(&cur) {
                        println!(
                            "PIN 0x{:02X} ({} {}): status 0x{:08X} | plugged={} | eff=0x{:08X}",
                            p.nid, p.location, p.default_device, p.status_flags, p.plugged, p.effective_cfg
                        );
                    }
                    prev_pins.insert(p.index, cur);
                }
                for ep in &snap.endpoints {
                    let cur = (ep.impedance_ohms, ep.headphone_mode, ep.asus_amp_level);
                    if !first && prev_eps.get(&ep.id) != Some(&cur) {
                        println!(
                            "EP [{}] {}: imp={:?} hp_mode={:?} amp={:?}",
                            ep.flow, ep.name, ep.impedance_ohms, ep.headphone_mode, ep.asus_amp_level
                        );
                    }
                    prev_eps.insert(ep.id.clone(), cur);
                }
                first = false;
                std::thread::sleep(Duration::from_millis(interval_ms));
            }
        }
        "ohms" | "--read-ohms" => match read_ohms() {
            Ok(r) => {
                println!("Source: {}", r.source);
                println!(
                    "Ohms  : {}",
                    r.ohms
                        .map(|v| format!("{v} Ω"))
                        .unwrap_or_else(|| "—".to_string())
                );
                if let Some(words) = r.raw_words {
                    println!("Raw   : {words:?}");
                }
                println!("Note  : {}", r.note);
            }
            Err(e) => {
                eprintln!("Error: {e}");
                std::process::exit(1);
            }
        },
        "json" => {
            let snap = get_snapshot();
            println!(
                "{}",
                serde_json::to_string_pretty(&snap).expect("snapshot JSON serialization failed")
            );
        }
        other => {
            eprintln!("Unknown command: {other}\n");
            print_usage();
            std::process::exit(2);
        }
    }
}
