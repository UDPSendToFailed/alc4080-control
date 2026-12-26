# alc4080-control

Experimental Windows Rust core, CLI, and Tauri v2 desktop control panel for the Realtek ALC4080 + Savitech SV3H712 onboard audio hardware (`USB\VID_0B05&PID_1A52`, tested on ASUS ROG Strix Z790-E Gaming WiFi with `RtUsbA64.sys 6.4.0.2453`).

## Workspace Layout

```text
crates/alc4080-core   Windows Rust library + alc4080-ctl CLI
  backend/windows.rs    RtUsbA64.sys (KSPROPERTY/IOCTL) + MMDEVAPI registry backend
  backend/core_audio.rs Windows Core Audio, IPolicyConfig, IMMNotificationClient watcher
  eq_apo.rs             Equalizer APO config.txt / peace.txt / .peace preset parser & writer
  hda.rs                HDA Pin Configuration Default decoder
  protocol.rs           UAC2, WAVEFORMATEXTENSIBLE, balance, and gain helpers
  config.rs             Declarative JSON profile schema

apps/alc4080-ui       Tauri v2 + Svelte 5 desktop UI (Windows 11 Acrylic backdrop)
```

## Scope & Requirements (Windows)

This started as an experiment to see how much of the **Realtek Audio Console UWP app** and **Peace GUI** tray app could be replaced with a single window on top of Realtek's USB audio stack. It does **not** replace `RtUsbA64.sys` (required signed kernel driver on Windows), `RtkAudUService64.exe`, or Equalizer APO (needed for parametric EQ because `0B05:1A52` has no on-chip EQ DSP, SPI `0x20000-0x3FFFF` is blank).

- **Overview:** Hardware/driver summary, headphone impedance, active devices, and connected jacks.
- **Endpoints:** Live Core Audio volume, mute, stereo L/R balance, default device switcher, shared-mode sample-rate/bit-depth switcher (up to 384 kHz on headphones), impedance scale bar, Loudness EQ, and Amplify Level (`eca1a46a[0x49]` + `FxProperties` `,43/,44`, automatically disabled when Equalizer APO LFX/GFX replaces Realtek's APO chain).
- **Equalizer:** Live-applying parametric EQ backed by Equalizer APO (works standalone with `config.txt` or with Peace's `peace.txt` / `.peace` presets), `-30..+12 dB` preamp floor, RBJ biquad curve, Auto Preamp (`-0.5 dB` headroom), safe bypass modal, AutoEQ/Oratory1990 text import, and Save As `.peace`.
- **Jacks:** Physical jack presence tracking (`status_flags & 0x02`), with raw pin structs tucked behind `Show raw data`.
- **Diagnostics:** Raw KSPROPERTY/IOCTL readbacks, registry flags, UAC2 stream limits table, and JSON export.

## Limitations & Notes

- Tested on a single machine (ASUS ROG Strix Z790-E Gaming WiFi, `0B05:1A52`, `RtUsbA64.sys 6.4.0.2453`, Windows 11). Other ALC4080 motherboards may expose different property layouts or pin maps.
- Windows only. No Linux/libusb backend is included.
- The `alc4080-ctl` CLI is small and single-process, but the Tauri v2 desktop UI hosts Microsoft Edge WebView2 (~167 MB in Task Manager during local testing, compared to ~7 MB private for the Rust host process itself).
- On `RtUsbA64.sys 6.4.0.2453`, Equalizer APO 1.4.2 legacy `LFX/GFX` mode bypasses Realtek's `SFX/MFX/EFX` APO chain and disables Amplify Level and Loudness EQ. Details are in [docs/HARDWARE_NOTES.md](docs/HARDWARE_NOTES.md).

## CLI Usage

```sh
cargo run -p alc4080-core -- status
cargo run -p alc4080-core -- pins
cargo run -p alc4080-core -- endpoints
cargo run -p alc4080-core -- vol
cargo run -p alc4080-core -- set-vol "Headphones" 20
cargo run -p alc4080-core -- mute "Headphones" on
cargo run -p alc4080-core -- balance "Headphones" 0
cargo run -p alc4080-core -- set-default "Headphones"
cargo run -p alc4080-core -- set-format "Headphones" 48000 24
cargo run -p alc4080-core -- set-amp "Headphones" 0     # 0=Performance, 1=Powerful, 2=Extreme
cargo run -p alc4080-core -- hw-amp 0 2                  # direct eca1[0x49] (high16=hp, low16=2)
cargo run -p alc4080-core -- set-loudness "Headphones" on
cargo run -p alc4080-core -- eq-status
cargo run -p alc4080-core -- eq-enable on
cargo run -p alc4080-core -- eq-preset Rock.peace
cargo run -p alc4080-core -- retask 8 2                  # dry-run; add --confirm to execute
cargo run -p alc4080-core -- ohms
cargo run -p alc4080-core -- json
```

## Desktop UI Development

```sh
cd apps/alc4080-ui
npm install
npm run tauri dev
```

Release build:

```sh
cd apps/alc4080-ui
npm run tauri build
```

## Tests

```sh
cargo test -p alc4080-core
```

## Hardware Notes

Reverse-engineering notes, USB protocol details, pin maps, and known Windows driver/APO quirks for `0B05:1A52` are documented in [docs/HARDWARE_NOTES.md](docs/HARDWARE_NOTES.md).

## License

MIT
