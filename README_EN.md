# PaneLite

[简体中文](README.md) | **English**

**PaneLite** is a **high-performance, ultra-lightweight** native Windows x64 controller for PC case secondary displays, built to replace bloated, freeze-prone vendor suites. Currently supports **Valkyrie VK03 (`MCVKC03`, 6.2", 360×960 / 960×360)** with multi-panel expansion planned. Written in pure Rust + Win32 + `tiny-skia` — zero Electron/WebView overhead (`< 1%` single-core CPU with motion off, ~32 MiB private RAM, `1.1–3.2 ms` per frame render + UYVY pack).

> **Version**: `v1.7.0` · **License**: [Apache License 2.0](LICENSE)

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

### All 12 Built-in Themes (Native 960 × 360 Rendering)

![12 Built-in Themes](docs/images/themes-showcase.png)

---

## Highlights

- **Hardware Overview Home Page**: Zero-polling native Win32/SMBIOS/registry inventory of CPU, GPU, motherboard, RAM slots, display, and physical drives alongside live sensors and color-coded temperature bars.
- **Device Management + Waterfall Theme Gallery**: Clean `Hardware Overview → Device Management → Device Themes` hierarchy ready for multi-device support; browse all 12 themes with smooth mouse-wheel scrolling.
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
3. Open **Device Management** → **Valkyrie VK03** to scroll through 12 themes (Left/Right arrow keys switch themes; mouse wheel scrolls the waterfall gallery). Toggle Dark/Light mode from the top bar, or adjust motion, refresh rate (`1/2/5s`), screen brightness (`100%–40%`), 180° flip, and **Color Calibration** from the sidebar.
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
pwsh -File ./verify.ps1         # Non-destructive verification (resident, stress, bench, 15 themes)
pwsh -File ./verify.ps1 -Probe  # Include passive USB/driver probe
pwsh -File ./package.ps1        # Create source & win-x64 release archives + SHA256SUMS.txt
```

---

## Roadmap

- [ ] **Multi-device display support**: Expand to other `345F:9132` variants, Valkyrie AIO LCDs, and a clean multi-panel transport abstraction.
- [ ] Expand HWiNFO SM2 sensor label coverage across AMD/Intel laptops and desktops.
- [ ] Evaluate WinUSB backend alongside `libusb-win32`.
- [ ] **Lightweight particle overlays & looping video backgrounds (TBD)**: Optional low-CPU foreground effects (e.g., drifting stars/snow) and lightweight animated backgrounds without compromising idle footprint.
- [ ] Optional touchscreen interaction (TBD, for VK03 variants equipped with `374A:A401` touch digitizer; disabled by default).
- [ ] Community-verified read-only motherboard fan whitelist process (see [CONTRIBUTING.md](CONTRIBUTING.md)).

---

## Credits & Notices

- Protocol references: [syntensa/libre-panel#75](https://github.com/syntensa/libre-panel/issues/75), [hogancv/valkyrie-240-lcd](https://github.com/hogancv/valkyrie-240-lcd), [itsmylife44/LcdFusion](https://github.com/itsmylife44/LcdFusion).
- Third-party licenses, bundled module sources, and built-in artwork notices: [THIRD-PARTY.txt](THIRD-PARTY.txt) and [third-party/pawnio/](third-party/pawnio/).
- Release history: [CHANGELOG.md](CHANGELOG.md).
