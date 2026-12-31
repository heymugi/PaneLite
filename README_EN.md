# PaneLite

[简体中文](README.md) | **English**

**PaneLite** is an open-source Windows x64 controller for the **Valkyrie VK03 (`MCVKC03`, 6.2-inch)** PC case display. The app renders at 960×360 using Rust, Win32 and `tiny-skia`. You can preview themes and check live sensor readings without a connected display.

> **Stable release** [v1.8.0](https://github.com/heymugi/PaneLite/releases/tag/v1.8.0) · [Download for Windows x64](https://github.com/heymugi/PaneLite/releases/download/v1.8.0/PaneLite-1.8.0-win-x64.zip) · [Apache License 2.0](LICENSE)

### What's new in v1.8.0

The gallery now includes 14 themes. Exit the previous version from the tray and extract the entire Windows archive. Keep both helpers, `fan/` and `assets/` alongside `PaneLite.exe`. Launch the app to preview themes in the touch view, then select Start Display to stream. Physical touch is off by default.

| Sunset · Cockpit | Sunset · Dashboard |
| --- | --- |
| ![Matte gauges and highway](docs/images/sunset-cockpit.png) | ![Twin gauges and clock](docs/images/sunset-lip.png) |
| **Rain · Dusk** | **Rain · Silver Wings** |
| ![Clock and separate load traces](docs/images/rain-dusk.png) | ![Rain and stepped traces](docs/images/rain-wings.png) |

<details>
<summary>Show Sunset · Hi-Fi</summary>

![Sunset · Hi-Fi](docs/images/sunset-hifi.png)

</details>

These previews use simulated readings. Enable motion to play the five looping backgrounds at 25 fps. The rain themes use `assets/rain_glass.pclip` and the sunset themes use `assets/sunset_drive.pclip`. If either file is missing, the corresponding themes use a procedurally drawn backdrop.

### Window, themes and touch controls

Drag an edge or corner to resize the window, or double-click the title bar to maximize or restore it. The preview keeps its 8:3 aspect ratio. The gallery adjusts the column count and moves beside the preview on extra-wide windows.

Hiding the window releases the desktop buffers, thumbnails and preview. Restoring it from the tray prepares the selected page before showing the window. Run `./PaneLite.exe --tray-check reports` to measure offline rendering time and private memory after hiding. This check does not open a window or connect to the device.

Use the time menu at the top of the gallery or touch view to choose a scene. Choose 自动 to resume the local schedule. Each style remembers its own setting. The clock and date always use real local time. Desktop light and dark modes remain independent.

刊格 and 精工 switch at 07:00 and 19:00 in automatic mode. Morandi has two fixed layouts, 左窗 (left window, ID 19) and 右窗 (right window, ID 18). Both support sunrise from 05:30, day from 07:00, noon from 11:00, afternoon from 14:00, sunset from 17:00 and night from 19:00. Afternoon uses the day palette. The sun, moon, sky and panel tones change throughout the day.

Exit older controllers from the system tray before launching. Drag the desktop preview to try gestures. To use the panel, start streaming, enable touch for this session and tap the two green targets in order. Swipe left or right to change themes, up for controls and down to return. Volume, speaker and microphone mute, and panel brightness take effect on release. Power actions are simulated. Disable touch if the desktop reacts to the same input.

With motion on, the backgrounds of 刊格 and 精工 change over 800 ms. Manual transitions between Morandi scenes take 1.6 seconds. Old 墨金 selections open the overview theme for review. Select a theme to save the change.

Theme effects target 25 fps independently of sensor polling. This uses about 17.3 MB/s of USB bandwidth when streaming. 暖瓷, 瑞格 and 白瓷 skip particles and keep data transitions. The effects toggle is independent of palette transitions.

Import a silent H.264 MP4 in the touch view for the overview theme. Use 960×360 or 1920×720, 25 fps, 8-bit YUV 4:2:0, up to 10 seconds. The separate import helper exits after preparing a 320×120 background at up to 6 fps. The 960×360 foreground stays sharp. Disable motion to stop playback.

Version 1.8 keeps the beta's `preferences-touch-beta.json` and `touch-beta.rgb` in `%LOCALAPPDATA%/VKLightRust/`. On first upgrade from 1.7 it reads the older display preferences. Resident settings and the sensor service remain shared.

---

## Screenshots & Motion Demo

### Smooth 25 FPS Transition Motion (Simulated Load)

<p align="center">
  <img src="docs/images/motion-demo.gif" alt="PaneLite 25 FPS Motion Demo" width="760" />
</p>

### Desktop Controller (Obsidian Dark & Warm Cream Light)

| Hardware Overview (Dark) | Hardware Overview (Warm Cream Light) |
| :---: | :---: |
| ![Overview Dark](docs/images/overview-dark.png) | ![Overview Light](docs/images/overview-light.png) |

| Device Management (Multi-Device Ready) | Waterfall Theme Gallery (Light) |
| :---: | :---: |
| ![Device Management](docs/images/devices-dark.png) | ![Theme Gallery](docs/images/gallery-light.png) |

<details>
<summary>Display Color Calibration (Output-Only LUT & Full-Range Toggle)</summary>

![Color Calibration](docs/images/color-dark.png)

</details>

### Earlier themes (native 960 × 360 rendering)

The 1.7.0 reference below includes the retired 墨金 theme.

![1.7.0 theme reference](docs/images/themes-showcase.png)

---

## Highlights

- **Hardware Overview Home Page**: Zero-polling native Win32/SMBIOS/registry inventory of CPU, GPU, motherboard, RAM slots, display, and physical drives alongside live sensors and color-coded temperature bars.
- **Device Management and Theme Gallery** let you browse all 14 themes with the mouse wheel.
- **Dark & Warm Cream Light Modes**: One-click switch between Modern Obsidian Dark and Warm Cream Light themes with synchronized Windows 10/11 native title bar styling.
- **Display Color Calibration**: Fix panel tint or washed-out contrast directly in the RGBA → UYVY pipeline using a precomputed `3×256` RGB LUT and chroma gain — **desktop preview stays color-accurate**. Includes 5 presets (Standard, Warm White, Cool White, De-Green, Vivid) plus fine-grained R/G/B channel gains, saturation, gamma, and BT.601 limited/full-range (`0–255`) toggle.
- **Universal Sensor Backend with HWiNFO64 SM2 Fallback**: Native sources (Windows counters, NVIDIA NVML, optional read-only Intel service) take priority; any missing metric automatically falls back to `Global\HWiNFO_SENS_SM2`, covering AMD CPUs, AMD/Intel GPUs, and any motherboard fan without extra drivers.
- **Security-First Design**: Runs unprivileged by default, never installs kernel drivers, uses pinned read-only sensor modules, and strictly verifies the `MCVKC03` panel identity before initializing or sending frames.

---

## Hardware & Platform Support Matrix

| Component | Status | Notes |
| --- | :---: | --- |
| Panel `VK03 (MCVKC03 360×960)` | ✅ | Verified via 4 read-only HID Feature queries before init; refuses other `345F:9132` panels |
| USB Driver (`MI_03` `libusb-win32` + `libusb0.dll`) | ✅ | Requires system HID on `MI_00` and `libusb-win32` on `MI_03`; WinUSB not yet supported |
| CPU Load / Clock / RAM / Disk / Network | ✅ | Native Windows counters, unprivileged |
| CPU Temp & Power (Intel) | ✅ | Optional on-demand read-only service (requires installed `PawnIO`) or HWiNFO64 SM2 |
| CPU Temp & Power (AMD) | ✅ | Via **HWiNFO64 Shared Memory Support** fallback (`CPU (Tctl/Tdie)`, `CPU PPT`, etc.) |
| GPU Telemetry (NVIDIA) | ✅ | Native `NVML`, unprivileged |
| GPU Telemetry (AMD / Intel / iGPU) | ✅ | Via **HWiNFO64 Shared Memory Support** fallback |
| CPU Fan RPM (All Motherboards) | ✅ | Via **HWiNFO64 Shared Memory Support** |
| Built-in Direct Fan Reader (No HWiNFO) | ⚠️ | Patched read-only LHM helper currently whitelisted only for `MSI MS-7D97 (NCT6687D)` |

---

## Quick Start

1. Download and extract `PaneLite-<version>-win-x64.zip` from Releases, then run `PaneLite.exe` as a **normal user** (works without a connected VK03 for live preview and sensor testing).
2. Exit `Myth.Cool` or any older instance from the system tray before pushing frames.
3. Open **Device Management** → **Valkyrie VK03**. Scroll through the gallery with the mouse wheel and switch themes with the Left/Right arrow keys. Toggle Dark/Light mode from the top bar, or adjust motion, refresh rate (`1/2/5s`), screen brightness (`100%–40%`), 180° flip, and **Color Calibration** from the sidebar.
4. Click **Read-Only Device Check** in Settings to verify USB interfaces, then click **Start Display**.

### Testing Universal Sensors on Any PC / Laptop (No Display Needed)

1. Run **HWiNFO64** (Sensors-only mode is fine) and enable **Shared Memory Support** in Settings → General.
2. Launch `PaneLite.exe` to inspect live CPU/GPU/Fan metrics in the Hardware Overview or preview pane.
3. To inspect raw sensor labels (privacy-safe — no hostnames, paths, or serial numbers):
   ```powershell
   ./PaneLite.exe --hwinfo-dump reports
   ```
   Share `reports/hwinfo-dump.txt` via the Hardware Report issue template if any sensor on your machine isn't matched yet.

---

## Security & Safety Boundaries

See [SECURITY.md](SECURITY.md) for full details:
- Standard user privilege by default; UAC is only requested when explicitly installing/upgrading/removing the optional `VKLightCpu13` service or launching a one-shot helper.
- Fixed, hash-verified read-only `IntelMSR.bin` and read-only patched `LibreHardwareMonitorLib 0.9.6` ([fan/read-only.patch](fan/read-only.patch)) — never writes to fan controllers, pumps, or RGB.
- Service payloads are deployed exclusively to ACL-protected `%ProgramFiles%\VKLight CPU 1.4\`.
- Never resets USB devices or replaces user drivers; aborts immediately if panel identity changes on reconnect.

---

## Build & Verify from Source

Requirements: Windows x64, stable Rust (Edition 2024 with `rustfmt` & `clippy`), PowerShell 7 (`pwsh`), Git for Windows, .NET 10 SDK, and .NET Framework 4.7.2+.

```powershell
pwsh -File ./build.ps1 -Check   # Build fan helper + fmt/clippy/tests + release binaries
pwsh -File ./verify.ps1         # Non-destructive verification (resident, stress, bench, 16 variants)
pwsh -File ./verify.ps1 -Probe  # Include passive USB/driver probe
pwsh -File ./package.ps1        # Create source & win-x64 release archives + SHA256SUMS.txt
```

---

Run `./PaneLite.exe --frames reports` to measure rendering and UYVY packing time for each theme. Use `--bench` and `--eco` with the same output directory to compare CPU and memory use with motion on and off. Both use simulated USB transfers.

## Roadmap

- [ ] **Multi-device display support**: Expand to other `345F:9132` variants, Valkyrie AIO LCDs, and a clean multi-panel transport abstraction.
- [ ] Expand HWiNFO SM2 sensor label coverage across AMD/Intel laptops and desktops.
- [ ] Evaluate WinUSB backend alongside `libusb-win32`.
- [ ] Validate background playback costs, VK03 `374A:A401` touch orientation, input isolation and sleep recovery on more machines.
- [ ] Community-verified read-only motherboard fan whitelist process (see [CONTRIBUTING.md](CONTRIBUTING.md)).

---

## Credits & Notices

- Protocol references: [syntensa/libre-panel#75](https://github.com/syntensa/libre-panel/issues/75), [hogancv/valkyrie-240-lcd](https://github.com/hogancv/valkyrie-240-lcd), [itsmylife44/LcdFusion](https://github.com/itsmylife44/LcdFusion).
- Third-party licenses, bundled module sources, and built-in artwork notices: [THIRD-PARTY.txt](THIRD-PARTY.txt) and [third-party/pawnio/](third-party/pawnio/).
- Release history: [CHANGELOG.md](CHANGELOG.md).
