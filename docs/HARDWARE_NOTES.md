# Hardware Notes: Realtek ALC4080 on ROG Strix Z790-E (`0B05:1A52`)

These are raw notes from inspecting the firmware updaters, `RtUsbA64.sys` (`6.4.0.2453`), the Realtek user-mode service binaries, and live read-only captures on an ASUS ROG Strix Z790-E Gaming WiFi.

Things marked as a guess or untested were not directly proven on hardware.

## Hardware and Driver Stack

- Board audio: Realtek ALC4080 USB codec (`USB\VID_0B05&PID_1A52`, `bcdDevice = 0x0006`) paired with a Savitech SV3H712 headphone op-amp.
- Driver on `MI_00`: `RtUsbA64.sys` `6.4.0.2453` (`oem89.inf`, 2026-07-30).
- Vendor HID on `MI_07`: `UsagePage 0xFFC0`, `Usage 0x0001`, Report ID `0x06`, 63 B input (+1 B ID) and 1 B output (+1 B ID). The firmware updater never opens HID.
- User-mode binaries checked: `RtkAudUService64.exe`, `RtkApi64U.dll`, `RtCOM64.dll`, `RtkCfg64.dll`.
- `RTUSBAIODAT.DAT` (`2,360,386` B, header `MDTR`, 45 VID:PID entries, 43 blobs): unencrypted container of older/other board firmware blobs. `0B05:1A52` (and `1A53`, `1A97`) are not in it, so `RtUsbA64.sys` does not push a firmware image to this board at boot.
- `rtdusbad_asus.inf` ships only `RtUsbA64.sys` and `RTUSBAIODAT.DAT`. There are no `RTUSBEQ.dat`, `RTUSBMicEQ.dat`, or `RTUSBDRC.dat` files in `System32\drivers`.

## Firmware (`BIN 3077`, `FFU_0B05_1A52`)

Both ASUS updater archives (`2022-12-05` and `2023-05-19`) use the same Realtek x86 updater binary (`UacCodecDownload_AllInOne_RsProxy.pdb`).

- `v2022` (`11/30/22`): 65,536 B, `bcdDevice = 0x0005`, config TLV version `0x0004`, SHA-256 `f55591530854caa1cb3a50edce0d56bbaf15435a3ab01f9367c874a69af1dcc1`.
- `v2023` (`05/17/23`): 65,536 B, `bcdDevice = 0x0006`, config TLV version `0x0005`, SHA-256 `087ffb045041c207947dfd9e5e44594b0afc322569adb39fc3952b56bd8bee35`.
- Live chip dump via USB EP0 `bRequest = 0x26` matched `v2023 BIN 3077` 65,536 out of 65,536 bytes (0 diff).
- Architecture: unencrypted 64 KB Intel 8051 (Keil C51) code, entropy `6.501` bits/byte.
- Flash layout:
  - `0x0000-0xEFFF` (60 KB): 8051 code, USB descriptors, HID descriptor (`0x07FE`), strings (`0x0694-0x07F4`).
  - `0xEFFE-0xEFFF` (2 B): updater tag (`TagAddress=0xEFFE`).
  - `0xF000-0xF017` (24 B used of 4 KB): config TLV sector (`55 A5 D2 ...`). `v2023` adds one 3-byte entry `03 16 00`. `BIN 3077` never references `0xF000` or tag `0x16`, so it is a guess that the mask-ROM bootloader parses this sector before jumping to `0x0000`.
  - `0xFE00-0xFFFF` (512 B): high-entropy block (`7.56` bits/byte). Comparing `1A52` (`BIN 3077`) vs `1A97` (`BIN 3085`) shows only 2 bytes differ outside this region (`0x1011` and `0x495F`), while all 512 bytes inside `0xFE00-0xFFFF` change. That strongly suggests a cryptographic signature or MAC (likely RSA-4096, though the exact algorithm is a guess since the mask-ROM is not in the zip).
- External SPI flash (live Winbond chip, ID `ef 01 00 12`, 2 Mbit / 256 KB):
  - `0x00000-0x0FFFF` (64 KB): `v2023 BIN 3077` (0 diff).
  - `0x10000-0x1FFFF` (64 KB): identical second copy of `v2023 BIN 3077` (0 diff). Guess: either a real A/B backup bank or address mirroring inside the SPI mux. Proving which requires a write, so it was not tested.
  - `0x20000-0x3FFFF` (128 KB): 100% `0xFF` (blank). No external DSP or hardware EQ image exists on this board.
- Recovery strings present in updater and firmware: `RTK Boot`, `RTK BootLoader`, `MP_ResetToRomCode`, `MP_OpenRomDevice`, `MP_CheckSPIFlashEmpty`, `ResetToCache`, plus standard SPI commands (`ReadID`, `Read`, `Write`, `EraseSector`, `EraseChip`). Not tested live.

### Boot flow (partially inferred)

The mask-ROM bootloader is not in the updater files, so its exact internal checks and caching are inferred from `ICINI 2035`, `BIN 3077`, and updater strings.

1. Mask-ROM checks boot magic at XDATA `0xFE9A-0xFE9B` (`0xAA 0xA5` stays in ROM bootloader mode, `0xAA 0x55` takes a warm/cache reset path).
2. `BIN 3077` starts at `0x0000` (`LJMP 0x0820`), zeroes IRAM `0x00-0x7F`, sets `SP >= 0x42`, calls `0xA32F` (zeroes `0x0F00` B at XDATA `0xC000` if `0xFF92` bit 1 is 0), and jumps to `0x0874`.
3. `0x4940-0x4960` writes `bcdDevice` (`0x0006`, loaded from code `0x1010-0x1013 >> 16`) to XDATA `0xC14E-0xC14F` and USB PID `0x1A52` to `0xC14C-0xC14D`.
4. `0xC11E` becomes `1` (polled by `bRequest = 0x4A`) and `0xC290` becomes `1` (polled by `bRequest = 0x36`).

## Live UAC2 Audio Topology

All 6 clock/terminal/feature-unit paths were read live over EP0 (IN-only UAC2 `GET_CUR = 0x01`, `GET_RANGE = 0x02`, `bmRequestType = 0xA1`):

| Path | Clock | Terminal | Feature Unit | Hardware Volume Range | Step | Supported Rates (Hz) |
| --- | --- | --- | --- | --- | --- | --- |
| Analog In (2ch) | `0x01` | `0x09` | `0x19` | `-17.25 .. +12.00 dB` | `0.75 dB` | 44100, 48000, 96000, 192000 |
| Line In (2ch) | `0x03` | `0x0B` | `0x1B` | `-17.25 .. +12.00 dB` | `0.75 dB` | 44100, 48000, 96000, 192000 |
| Microphone In (2ch) | `0x04` | `0x0C` | `0x1C` | `-17.25 .. +12.00 dB` | `0.75 dB` | 44100, 48000, 96000, 192000 |
| Speaker Out (8ch) | `0x05` | `0x15` | `0x1D` | `-65.25 .. 0.00 dB` | `0.75 dB` | 44100, 48000, 88200, 96000, 176400, 192000 |
| Headphones Out (2ch) | `0x06` | `0x16` | `0x1E` | `-65.25 .. 0.00 dB` | `0.75 dB` | 44100, 48000, 88200, 96000, 176400, 192000, 384000 |
| S/PDIF Out (2ch) | `0x08` | `0x18` | `0x20` | Descriptor: Mute only (fw still replies `-65.25 .. 0.00 dB`) | `0.75 dB` | 44100, 48000, 88200, 96000, 192000 |

Windows Core Audio (`IAudioEndpointVolume`) reports the exact same `-65.25 .. 0.00 dB` (0.75 step) on Headphones and `-17.25 .. +12.00 dB` (0.75 step) on Microphone.

USB descriptors also list ISO OUT endpoints `0x05`, `0x06`, `0x08`, ISO IN `0x81`, `0x83`, `0x84` (all 125 us interval), and INT IN `0x89`, `0x8A`.

## USB EP0 Vendor Protocol (`BIN 3077`)

Verified from `BIN 3077` `?C?CCASE` table at `0x6060-0x60C6` and `RtUsbA64.sys` disassembly. Only read-only opcodes were ever executed against live silicon.

### Selected `bRequest` values

| `bRequest` | Dir | Observed Role | Tested Live? |
| --- | --- | --- | --- |
| `0x06` | IN (1 B) | Last error code (`XDATA 0xC001`) | Yes (`0x04`) |
| `0x07` | IN | Header/identity table (`wValueL` = `0x00, 0x02-0x04, 0x08-0x0B`), includes `"05/17/23"`, `"REALSIL"`, `bcdDevice = 0x0006` | Yes |
| `0x20` | OUT | Reset/boot mode (`wValue=6` warm/cache, `wValue=7` mask-ROM bootloader) | No |
| `0x22` | OUT | USB disconnect and soft reset | No |
| `0x23` | IN | IRAM read (`0x00-0xFF`, `MOV A, @R0`) | Yes |
| `0x24` | OUT | XDATA byte write | No |
| `0x25` | IN | XDATA read (`0x0000-0xFFFF`, `MOVX A, @DPTR`). Skips `0xFA46` (EP0 FIFO). Unsafe to sweep blindly because MMIO lives in the same space | Yes (`0xC000-0xCFFF` and targeted regs) |
| `0x26` | IN | CODE/program memory read (64 KB, `MOVC`) | Yes (matched `v2023 BIN 3077`) |
| `0x2E` | IN | SPI flash read (`wValueH = addr[23:16]`, `wIndex = addr[15:0]`). `wValueL = 1..3` returned identical SPI bytes | Yes (256 KB dump) |
| `0x30` | IN | SPI status query | Yes (returned all `0x00`) |
| `0x36` | IN (1 B) | Ready flag (`XDATA 0xC290`) | Yes (`0x01`) |
| `0x3D` / `0x59` | IN | HDA/coeff response read | Stalled (`err=31`) in both `RtUsbA64.sys` and WinUSB |
| `0x3E` / `0x58` | OUT | HDA/coeff write (`0x58` when post-bswap bit `0x800` is set) | No (WinUSB stayed IN-only) |
| `0x48` | OUT | Power state (`D0 = 1`, sleep = `0`) | No |
| `0x4A` | IN (1 B) | Init-done flag (`XDATA 0xC11E`) | Yes (`0x00` at dump time) |
| `0x6C` / `0x6D` | OUT / IN | 5-slot vendor mailbox keyed on `wIndexL` (see below) | `0x6D` yes, `0x6C` via `RtUsbA64.sys` |

### Vendor mailbox (`0x6C` OUT / `0x6D` IN)

`0xFA46` is the EP0 FIFO itself, not the mailbox. Handlers read/write XDATA slots directly:

| `wIndexL` | Len | XDATA Slot | Role in `RtUsbA64.sys` | Live `0x6D` Value |
| --- | --- | --- | --- | --- |
| `0` | 4 B | `0xC2C4-0xC2C7` | DSD mode | `ff 00 ff ff` |
| `1` | 1 B | `0xC2D2` | Jack retask notify | `0x0B` |
| `2` | 4 B OUT / 8 B IN | `0xC2DE` | Impedance sensing (four BE `uint16` values, calibrated in driver, clamped to `1022` Ohms) | `01 08 01 08 00 00 00 00` |
| `5` | 3 B | `0xC2CF-0xC2D1` | DAC/HP/Line amp gain (on `0xE4`: HP `0=0x66, 1=0x33, 2=0x00`, Line `0=0x77, 1=0x44`, unused `0xFF`) | `66 ff ff` |
| `6` | 3 B | `0xC2D3` | Endpoint path switch | `0x00` |

### Mic boost registers (`CAlc4080::SetMicBoost` via `0x24`/`0x25`)

Values observed in driver: `0 dB = 0x00`, `+10 dB = 0x05`, `+20 dB = 0x0A`, `+30 dB = 0x0F`.

- `0x0320`, `0x0321`, `0x0322` (low nibble masked with `0xF0`): all read `0x30` live (`0 dB`).
- `0x1700` (node `0x1A`, high nibble masked with `0x0F`): read `0x0D` live (`0 dB`).

### Unexplained firmware bits

- `XDATA 0xCF00-0xCFFF` (255 of 256 B non-zero, entropy `7.237` bits/byte):
  - Startup helper `0xA32F` calls memset (`0x0639`) with `start = 0xC000`, `len = 0x0F00` (`0xC000-0xCEFF`), stopping right before `0xCF00`.
  - `BIN 3077` has zero `MOV DPTR, #0xCFxx`, zero `MOV DPH, #0xCF`, and zero `MOV R2, #0xCF` references anywhere in the 64 KB image, and no 8-byte chunk matches `live_code_64k.bin` or `live_spi_256k.bin`.
  - Bit stats are `1030/2048` ones (`50.29%`) with `167/256` unique bytes (expected for 256 uniform random bytes is about `162`).
  - Guess: uninitialized power-on SRAM skipped by the `0x0F00`-byte clear, or a 256-byte page written only by the mask-ROM bootloader. Distinguishing the two would require comparing `0xCF00-0xCFFF` across a cold power cycle.
- `XDATA 0x0201`, `0x0213`, `0x023C`, `0x0505-0x0507` (exact refs mapped, silicon names still unknown):
  - `0x0201`: 6 `MOV DPTR` hits (`0x1229`, `0x6027`, `0x7FB3`, `0xA262`, `0xBD30`, `0xBD3A`). Treated as a bitfield (`ORL` masks `0x01`, `0x30`, `0xF0`, `0xFE`, direct writes `0x40` and `0x00`).
  - `0x0213`: 7 `MOV DPTR` hits (`0x1214`, `0x12C6`, `0x602F`, `0xBD27`, `0xCA1E`, `0xCA5B`, `0xCA7B`). Bitfield (`ORL` masks `0x66`, `0x08`, `0x01`, `0x18`, `ANL` masks `0xEF`, `0xF7`, compared to `0x01`).
  - `0x023C`: 1 hit (`0x6037`, writes `0x04` inside `bRequest = 0x4C` branch `wValueL = 1`).
  - `0x0505`: 1 hit (`0x710C`, writes `0x11`, then `INC DPTR` writes `0x01` to `0x0506`). `0x0506` has 0 direct hits.
  - `0x0507`: 2 hits (`0x6017` writes `0x11`, `0x603D` writes `0x66`, both in the `bRequest = 0x4C` helper).
  - Realtek's register manual is not public, so the exact hardware block names remain unknown.
- `MI_07` HID (`EP 0x8A`, `maxpkt = 16`, `interval = 4`) and report ID `0x06`:
  - `EP 0x8A`'s FIFO (`0xFA5E`) has only 1 reference in `BIN 3077` (`0xE797`): writes `0x20` to CSR `0xFA59` and pushes a single byte `0x03`.
  - Only 2 call sites invoke `0xE797` (`0x5FC3` and `0x5FCE`), both sending 1 byte via `0xE5C6` (`R7` or `0x00`).
  - No 63-byte input report builder or report ID `0x06` handler was found in `BIN 3077`.
  - On Windows, `RtkAudUService64.exe` imports `HidD_SetFeature`, `HidD_SetOutputReport`, `HidD_GetAttributes`, `HidD_GetPreparsedData`, `HidP_GetCaps`, and `HidP_GetValueCaps`. `RtUsbA64.sys`, `RtCOM64.dll`, and `RtkApi64U.dll` have no `HidD_*` imports.
  - Guess: the 34-byte descriptor on `MI_07` is a generic Realtek template, and `RtkAudUService64.exe` uses HID for other SKUs or headset button/mute features.
- `bRequest = 0x3D`, `0x59`, `IOCTL 0x00220404`, `IOCTL 0x00226008`, and `dev[0xF22]`:
  - In `BIN 3077`, `0xCED0` (`0x3E/0x58`) and `0xDCD6` (`0x3D/0x59`) both drive an internal register/I2C bridge at `XDATA 0x230E-0x2310`: `0xCED0` clears `0x230E = 0x00`, writes payload to `0x2310`, then sets `0x230E = 0x01` (write trigger). `0xDCD6` clears `0x230E = 0x00`, writes `wIndexH` to `0x230F` when `wValueH == 1`, then sets `0x230E = 0x02` (read trigger).
  - In `RtUsbA64.asm` (UTF-16LE), `byte ptr [dev+0xF22]` is passed as `wValue` and is assigned only 3 hardcoded values across the entire driver: `0x1C` (4 sites: `0x44991`, `0x45779`, `0x45972`, `0x477E4`, paired with `[dev+0x1240] = 0x1220`), `0x34` (1 site: `0x4A4FC`, paired with `[dev+0xF20] = 0x288`), and `0x38` (1 site: `0x2B5EF`, after a `0x25` read comparison).
  - Guess: `0x1C`, `0x34`, and `0x38` are secondary I2C slave addresses on specific non-`1A52` SKUs, which would explain why `0x3D`, `0x59`, `0x00220404`, and `0x00226008` all stall with `err=31` on `0B05:1A52`.

## Windows Driver Surface (`RtUsbA64.sys`)

Device interfaces registered on `0B05:1A52`:

- `{145053e3-1384-4ed3-af99-228a9eed3675}` (`\rtUsbInterface`)
- `{3fa739c9-b7f2-4552-aa15-2d79c04d5e5d}` (`\rtUsbInterface4UI`)
- `{4d1e55b2-f16f-11cf-88cb-001111000030}` (`MI_07` HID)
- `KSCATEGORY_AUDIO` / `RENDER` / `CAPTURE` (`wavein2/3/6`, `waveout1/2/5`)

### Working `KSPROPERTY` and `IOCTL` calls on `\rtUsbInterface4UI`

| Call | Result on `0B05:1A52` | Meaning |
| --- | --- | --- |
| `4fe4c73a[0x00]` | `ec 10 80 40 00 00` | Codec ID (`10EC:4080`) |
| `4fe4c73a[0x04]` | `52 1a 05 0b` (x2) | USB VID:PID (`0B05:1A52`) |
| `6128a8c4[0x00]` | `10` | Pin count |
| `6128a8c4[0x01]` | 120 B | Ten `{cfg, caps}` pairs followed by ten `NID` DWORDs |
| `6128a8c4[0x02..0x0B]` | 124 B each | Per-pin status (`+0x00` flags, `+0x24` effective cfg) |
| `6128a8c4[0x12]` | 8 B SET | `SetRtskDevice` (`[pin_index, device_type]`). Exact `device_type` enum ints are not verified yet |
| `6128a8c4[0x13]` | `0x00008100` | Matches `6128[0x19]` offset `+0x08` |
| `6128a8c4[0x19]` | 596 B | Version/capability struct |
| `6128a8c4[0x4C]` | 155 B | Capability/license blob (contents unknown) |
| `6128a8c4[0x51]` | 8 B | Speaker balance L/R (`-65.25 dB` when rear speakers are unplugged) |
| `6128a8c4[0x55]` | 12 B (`0, 0, 0`) | UAJ widget IDs (unused on discrete desktop jacks) |
| `6128a8c4[0x70]` | `1` | Headset detection complete flag |
| `IOCTL 0x00220C04` | 28 B | Driver info struct |
| `IOCTL 0x00220C1C` | `0` | `DWORD [dev+0x30]` |
| `IOCTL 0x00226000` | `1` | HDA verb bridge ping |
| `eca1a46a[0x16]` | `0x80000002` | `DisableSmartAmpFunction` / `[dev+0xD06]` |
| `eca1a46a[0x49]` | `0x00000002` / `0x00010002` / `0x00020002` | `CCommon::SetAmplifyLevel` (`0x6C wIndex=5`). High 16 bits are the active headphone tier (`0/1/2`), low 16 bits stayed `2` |
| `eca1a46a[0x4B]` | `0` | `[dev+0xD0C]` |
| `eca1a46a[0x4E]` | `0..7` | `CCommon::SetEssDigitalFilter` (codec reg `0x58` bits `0..2`). Z790-E uses Savitech SV3H712, not an ESS Sabre DAC |
| `eca1a46a[0x4F]` | `0` | `[dev+0xD58]` |

Not supported on `0B05:1A52`: `6128[0x0C]` (AC power), `6128[0x15]` (model index), `6128[0x5D]` (HP balance), `6128[0x6C]` (privacy mute, Dell feature), `6128[0x72]` (mic selection), and `e7f772bc` (version string).

### Driver bug on `eca1a46a[0x49, 0x4B, 0x4E, 0x4F]`

`RtUsbA64.sys` writes the 4-byte DWORD into the caller's output buffer but completes the IRP with `bytes_returned = 0`. Pre-fill the 4-byte output buffer with a sentinel (like `0xAA`) and read the buffer directly instead of truncating to `bytes_returned`.

### Physical pin map (`6128[0x01]`)

Decode physical location, device, connector, and color from default `cfg` (`6128[0x01]`), not `+0x24` (`effective_cfg`), because `RtUsbA64.sys` writes private bits into `+0x24` on Front Mic (`0x02B19430`) and Optical S/PDIF (`0x01416560`).

| Pin | NID | Default `cfg` | Physical Jack |
| --- | --- | --- | --- |
| 0 | `0x39` | `0x9ED13110` | Internal Digital/AUX |
| 1 | `0x19` | `0x01813420` | Rear Line In (Blue) |
| 2 | `0x18` | `0x01A19030` | Rear Mic In (Pink) |
| 3 | `0x38` | `0x02A19430` | Front Panel Mic In (Pink, TRRS combo with `0x21`) |
| 4 | `0x37` | `0x01114240` | Rear Front L/R Out (Green) |
| 5 | `0x3B` | `0x01111041` | Rear Surround Out (Black) |
| 6 | `0x3A` | `0x01116042` | Rear Center/Sub Out (Orange) |
| 7 | `0x3C` | `0x01112043` | Rear Side Out (Grey) |
| 8 | `0x21` | `0x02214250` | Front Panel Headphones (Green, TRRS combo with `0x38`) |
| 9 | `0x1E` | `0x01456560` | Rear Optical S/PDIF Out (Orange) |

- Plug presence is `status_flags & 0x02` (bit 1), confirmed by unplugging/replugging the front headset.
- Bit 2 (`0x04`) also toggled on `0x21` and `0x38` between idle and active states.
- Role bytes `+0x02` and `+0x03` in `6128[0x02..0x0B]` appear to identify pin roles (`0x04` = HP, `0x03` = front mic, `0x02` = rear mic, `0x10/0x20/0x40/0x80` = speaker channels, `0x01` in `+0x03` = S/PDIF). That mapping is observed only on this board, not confirmed in driver code.

## Amplify Level, Impedance, and Equalizer APO

### Live `MMDEVAPI` keys on Headphones (`{6e2ab5c7-05e9-436e-87f4-6bc0d1dbfe96}`)

- Impedance reading: `Properties\{C34EF349-30AD-4948-8EB5-E778BB242E1B},0` = `180` (Ohms). The copy in `FxProperties` read `0`.
- `Properties\{C34EF349-30AD-4948-8EB5-E778BB242E1B},101` = `2` (saved tier metadata, did not change during live toggle).
- `Properties\{3BA0CD54-830F-4551-A6EB-F3EAB68E3700},4` = `1` (`PKEY_DRV_Headphone_Mode`).
- `FxProperties\{3BA0CD54-830F-4551-A6EB-F3EAB68E3700},43` (L) and `,44` (R) track Amplify Level as signed 16.16 fixed-point dB:
  - Performance: `0xFFF70000` (`-9.00 dB`), `eca1[0x49] = 0x00000002`
  - Powerful: `0xFFFB8000` (`-4.50 dB`), `eca1[0x49] = 0x00010002`
  - Extreme: `0x00000000` (`0.00 dB`), `eca1[0x49] = 0x00020002`

When no Equalizer APO LFX/GFX hook was installed, writing `eca1[0x49]` alone (without touching `FxProperties`) produced the faint pop and stepped headphone volume up and down cleanly.

### EQ and the Equalizer APO collision

- There is no on-chip EQ DSP on `0B05:1A52`. Realtek's `{4B361010-...}` EQ enable/gains keys are also absent on this board's Sonic Studio 3 APO setup.
- Resolved APO CLSIDs on the active `6.4.0.2453` endpoint:
  - `{670173E1-78CF-11E5-A837-0800200C9A66}`: `NAHIMICV3apo.dll` (LFX / SFX)
  - `{670173E2-78CF-11E5-A837-0800200C9A66}`: `NAHIMICV3apo.dll` (GFX / MFX)
  - `{90618FD5-...}` and `{90712F0B-...}`: referenced in `FxProperties` `,14` / `,15` (no `HKLM\SOFTWARE\Classes\CLSID` entry found)
- An older pre-reinstall endpoint entry still left in `HKLM\SOFTWARE\EqualizerAPO\Child APOs` (`{5528ca3a-...}`) had `PreMixChild = {670173e1-...}` and `PostMixChild = {670173e2-...}` under legacy `,5` / `,7`. On that older driver setup, Equalizer APO and Amplify Level worked together.
- On `6.4.0.2453` (`{6e2ab5c7-...}`), Realtek puts `NAHIMICV3` and `REALTEKAPO` under `,13`, `,14`, `,15` (SFX/MFX/EFX, `REG_MULTI_SZ`) and leaves `,5` and `,7` empty.
- `{90618FD5-...}` (`SYSFX_USB_MFX_CLSID`) and `{90712F0B-...}` (`SYSFX_USB_EFX_CLSID`) are defined in `DriverStore\FileRepository\realtekuapo2.inf_amd64_*\RealtekUAPO2.inf`, with 0 matches in global `HKLM\SOFTWARE\Classes` or `AudioEngine\AudioProcessingObjects`. Guess: that is why Equalizer APO `1.4.2` Device Selector greys out "Use original APO" and falls back to legacy `REG_SZ` `,5` and `,7`.
- Confirmed A/B on hardware:
  - With `,5` and `,7` present: Equalizer APO applies live cleanly (bypassing a `-20 dB` preamp jumps volume up `+20 dB`), while Amplify Level has zero audible effect in both `alc4080-control` and Realtek Audio Control.
  - With `,5` and `,7` removed: Amplify Level immediately works again in both apps, and Equalizer APO is off.
  - Prepending `{EACD2258-...}` into `,13` (`REG_MULTI_SZ`) via `IPolicyConfig::SetPropertyValue` succeeded (`S_OK`, no ACL changes needed), and creating `Child APOs\{6e2ab5c7-...}` + restarting `Audiosrv` kept Amplify Level working, but Equalizer APO still did not process audio. Reverted back cleanly.
- `BIN 3077` `0x63D0-0x6415` (`0x6C wIndex=5`): copies `b0` (`0x66`, `0x33`, `0x00`) directly to `XDATA 0x0116-0x0119` and `(b0 << 2) & 0x3C` into `0x012C`, then runs the 100 ms ramp at `0x17B5`. `6 / 3 / 0` matches `-9 / -4.5 / 0 dB` at `-1.5 dB` per step, though intermediate bytes (`0x11`, `0x22`, etc.) are untested because `RtUsbA64.sys` `NotifyFwToSetDACgain` hardcodes only `0x66`, `0x33`, `0x00` (HP) and `0x77`, `0x44` (Line/Spk).

## Practical Limits on Windows

- Replacing `RtUsbA64.sys` with WinUSB breaks Windows audio entirely (no audio endpoint is exposed).
- Microsoft's generic `usbaudio2.sys` gives clean audio without Realtek bloat, but owns `MI_00` / EP0 so WinUSB cannot send vendor EP0 requests alongside it.
- Writing a custom kernel driver or filter driver requires Windows driver signing.
- Without replacing the signed driver, any Windows UI sits on top of `RtUsbA64.sys` (and Equalizer APO for parametric EQ).
