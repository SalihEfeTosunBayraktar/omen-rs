<div align="center">

# omen-rs

**Lightweight native Rust hardware monitor & fan controller for HP Victus / OMEN laptops.**

[![Rust](https://img.shields.io/badge/Rust-2021-orange.svg)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6.svg)](#supported-hardware--safety-notice)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![RAM](https://img.shields.io/badge/Tray%20RAM-~10--15%20MB-38BDF8.svg)](#omen-rs-vs-hp-omen-gaming-hub)

*Native English & Turkish UI localization (`--lang en` / `--lang tr`, switchable live in Settings).*

</div>

---

HP OMEN Gaming Hub (OGH) routinely consumes **300–438 MB of RAM** across Electron/WebView background processes just to manage fan curves and thermal profiles. `omen-rs` replaces that bloat with a lightweight native Rust desktop binary that idles at **~10–15 MB working set** in the system tray / after working-set trim, speaks directly to HP's `root\WMI:hpqBIntM` BIOS interface, and fixes the notorious HP Victus `8C9C` **120-second EC watchdog fan-drop bug** with a 45-second keep-alive pulse, safe 3-step `MaxFan -> Auto` handback, and an automatic `ThermalGuard` failsafe.

---

## Screenshots

### Windows 11 Tray Flyout (OMEN Crimson Dark & Daylight Light)

| Main Flyout — Auto (Dark) | Main Flyout — Auto (Light) | Manual Linked Sliders |
| :---: | :---: | :---: |
| ![omen-rs Flyout Main Dark](docs/screenshots/flyout-main.png) | ![omen-rs Flyout Main Light](docs/screenshots/flyout-light.png) | ![omen-rs Flyout Manual](docs/screenshots/flyout-manual.png) |

### Interactive Fan Curve Editor & In-Flyout Settings

| Custom Fan Curve | In-Flyout Settings & OGH Coexistence |
| :---: | :---: |
| ![omen-rs Flyout Curve](docs/screenshots/flyout-curve.png) | ![omen-rs Flyout Settings](docs/screenshots/flyout-settings.png) |

> *Memory note:* When the OpenGL flyout first opens (as captured in `flyout-settings.png` right after startup, before the automatic working-set trim runs), GPU driver and UI surface buffers temporarily allocate higher working-set RAM. Once dismissed to the system tray (by clicking outside or pressing `Esc`), GPU repaints pause completely and Windows working-set trimming brings `omen-rs` down to **~10–15 MB**.

---

## Key Features

- **Native Windows 11 Tray Flyout UI**: Compact 404 px frameless flyout anchored bottom-right above the taskbar (`DWMWA_WINDOW_CORNER_PREFERENCE` + `WS_EX_TOOLWINDOW`), dynamically resizing to the active mode (`Auto`, `Manual`, `Curve`, `Max`, `Settings`), auto-hiding on outside click or `Esc`, and idling at **~10–15 MB** working set RAM in the tray (zero Electron or WebView2 runtime).
- **Compact Live Telemetry & Linked Manual Sliders**: At-a-glance CPU, GPU, RAM, and Fan RPM strip, 4-mode segmented selector, linked/independent CPU & GPU manual fan sliders with instant commit, and a quick bottom footer for keyboard backlight and battery/AC status.
- **Direct HP WMI BIOS Control (`root\WMI:hpqBIntM`)**: Native Windows COM integration tailored for **HP Victus 16-s1xxx (`8C9C`)**, dynamically detecting Thermal Policy V0/V1 (`0x28[3]`) and hardware fan table bounds (`0x2F`) at runtime.
- **Zero-Fan-Drop Safety Architecture**:
  - **45 s EC Keep-Alive Watchdog**: Refreshes the HP Embedded Controller's 120 s countdown timer while in Manual, Custom Curve, or Max Fan modes—and stays strictly silent in BIOS Auto mode.
  - **Safe 3-Step `MaxFan -> Auto` Handback**: Never sends `0x2E {0, 0}` (which stops fans at 0 RPM on `8C9C`). Cleanly steps through `0x27 {0}` -> ceiling airflow -> `0x1A {fanControlByBios = 1}`.
  - **`ThermalGuard` Runaway & Stall Failsafe**: Automatically engages emergency cooling if CPU (`>= 92°C`) or GPU (`>= 86°C`) overheats, or if fan RPM stalls (`< 900 RPM` at `>= 72°C` for 3 consecutive ticks).
- **Interactive Custom Fan Curves & Profiles**: Drag-and-drop curve editor with live operating-point dot, configurable temperature sensor (`Max(CPU, GPU)`, `CPU`, `GPU`), hysteresis, built-in presets (`Quiet`, `Balanced`, `Gaming`), custom named profiles, and instant auto-save/auto-apply.
- **Windows Integration & Clean Shutdown**:
  - Self-elevating UAC manifest (`requireAdministrator`) in release builds for direct WMI BIOS access.
  - Windows Task Scheduler autostart: `OmenRS_Autostart` (`HighestAvailable` logon task, minimized to tray) + `OmenRS_BootSafe` (`SYSTEM` boot task restoring safe thermal control on the lock screen via `--apply-boot-safe`).
  - Native Win32 system tray with live telemetry tooltip and `WM_ENDSESSION` BIOS Auto handback on Windows shutdown or sign-out.
- **5 Accessible Themes & Full EN/TR Localization**: 4 dark themes (`OMEN Crimson`, `Victus Midnight`, `Cyber Violet`, `Emerald Stealth`) + 1 light theme (`Daylight Light`), all WCAG 2.1 AA contrast-verified, with zero hardcoded UI strings (`config/i18n.json`, `config/theme.json`, `config/app.toml`).
- **Safe HP OGH Coexistence Monitor**: Detects running OGH processes (`OmenCommandCenterBackground`, `OMENOverlay`, `OmenInstallMonitor`), shows live RAM savings, optionally prompts before WMI override, and offers a one-click user-triggered OGH process terminator.

---

## `omen-rs` vs HP OMEN Gaming Hub

| Aspect | `omen-rs` | HP OMEN Gaming Hub |
| --- | --- | --- |
| **Memory Footprint** | **~10–15 MB** working set in tray / after trim (zero WebView2/Electron) | ~300–438 MB across background processes |
| **Architecture** | Single native Rust binary (`egui` + Win32 + COM WMI + NVML) | Electron / WebView2 + multiple background services |
| **120 s EC Watchdog & Fan Safety** | 45 s keep-alive, `ThermalGuard` stall/runaway failsafe, airflow-preserving `MaxFan -> Auto` handback, `WM_ENDSESSION` restore | Proprietary closed-source service |
| **Autostart & Lock Screen** | Native Task Scheduler (`HighestAvailable` logon + `SYSTEM` boot-safe task), no background telemetry bloat | Always-on multi-service stack + store/overlay hooks |
| **Configuration & Portability** | Human-readable `config/*.toml` & `*.json`, portable folder deployment | Store-installed, cloud-coupled |
| **License & Source** | **MIT** (100% open-source, auditable WMI payloads) | Proprietary closed-source |

---

## Supported Hardware & Safety Notice

- **Verified Reference Target**: **Victus by HP Gaming Laptop 16-s1xxx**, BaseBoard **`8C9C`**, Insyde BIOS **`F.18`** (AMD Ryzen + NVIDIA RTX via `nvml.dll`).
- Full WMI BIOS opcode tables, `8C9C` quirks, and watchdog state-machine details are documented in [docs/HARDWARE.md](docs/HARDWARE.md).

> **Hardware Disclaimer**: `omen-rs` writes directly to HP ACPI/WMI BIOS registers (`root\WMI:hpqBIntM`) to control fans and thermal policies. While it includes strict bounds checks, `ThermalGuard` emergency recovery, and safe BIOS Auto handback, **firmware behavior varies across HP OMEN and Victus board revisions**.
>
> **Use at your own risk** on boards other than `8C9C`. Before enabling active fan control on an untested laptop, run an elevated read-only hardware probe first to inspect your board's thermal policy version and fan table:
> ```powershell
> .\omen-rs.exe --probe --lang en
> ```

---

## Build & Usage

### Prerequisites

- **OS**: Windows 10 or Windows 11 (x64)
- **Toolchain**: [Rust](https://www.rust-lang.org/tools/install) (2021 edition) with the **MSVC** target (`x86_64-pc-windows-msvc` / Visual Studio C++ Build Tools)
- **GPU Telemetry (optional)**: Standard NVIDIA driver providing `C:\WINDOWS\System32\nvml.dll`

### Building

```powershell
# Production release build (embeds multi-res icon + requireAdministrator UAC manifest)
cargo build --release

# Non-elevated build for development, read-only telemetry, tests, or screenshots
cargo build --no-default-features
```

### Portable Packaging

`omen-rs` requires no installer. Place the compiled binary alongside the `config/` directory:

```text
omen-rs-portable/
├── omen-rs.exe
└── config/
    ├── app.toml
    ├── i18n.json
    └── theme.json
```

User preferences (`config/user_settings.toml`) are created automatically on first save via atomic write.

### CLI Reference

| Flag | Description |
| --- | --- |
| *(no flags)* | Launch the desktop GUI (respects `start_minimized` setting) |
| `--probe` | Print a read-only hardware, WMI BIOS, telemetry, and OGH coexistence diagnostic report |
| `--minimized` | Launch minimized directly into the Windows system tray |
| `--show` | Force the tray flyout visible on launch (overrides `start_minimized`) |
| `--lang <tr\|en>` | Override UI / probe language (`tr` or `en`) |
| `--theme <id>` | Override theme (`omen_crimson`, `victus_midnight`, `cyber_violet`, `emerald_stealth`, `daylight_light`) |
| `--tab <name>` | Open directly on `main`, `settings` (or `manual`/`curve` in `--screenshot` preview mode; legacy `dashboard`/`thermal`/`coexistence` aliases remain supported) |
| `--screenshot <path.png>` | Render live flyout UI with clean defaults, save a privacy-safe PNG, and exit |
| `--apply-boot-safe` | Restore safe BIOS Auto fan control and exit (used by `OmenRS_BootSafe` task) |
| `--help` | Print localized CLI usage help |

---

## Architecture & Configuration

`omen-rs` follows strict unidirectional layering (UI -> Service -> Hardware -> Model) with all operational constants, opcodes, themes, and strings externalized under `config/`:

```text
omen-rs/
├── build.rs                 # Embeds Windows .ico + optional requireAdministrator UAC manifest
├── assets/
│   ├── icon/                # Multi-resolution .ico and UAC manifest
│   └── icons/               # Custom monochrome SVG UI icons
├── config/
│   ├── app.toml             # WMI opcodes, safety bounds, watchdog & ThermalGuard thresholds
│   ├── theme.json           # 5 WCAG 2.1 AA color palettes, typography, spacing & layout tokens
│   └── i18n.json            # Full English & Turkish localization dictionary
├── docs/
│   ├── HARDWARE.md          # HP Victus 16-s1xxx (8C9C) WMI BIOS protocol & watchdog spec
│   └── screenshots/         # Anonymized UI screenshots
├── src/
│   ├── model/               # Pure domain types, fan curves, telemetry & typed errors
│   ├── config/              # TOML/JSON config loaders, validators & atomic settings store
│   ├── hardware/            # COM WMI BIOS, NVML, Win32 sysinfo, OGH detector, Task Scheduler
│   ├── service/             # FanController, KeepAliveWatchdog, CurveEvaluator, ThermalGuard
│   └── ui/                  # egui desktop views, curve canvas, Win32 tray & background worker
└── tests/                   # Hardware-free integration & unit tests (codec, safety, UI, tray)
```

---

## Acknowledgments & License

The HP WMI BIOS command specification in [docs/HARDWARE.md](docs/HARDWARE.md) builds on community reverse-engineering work from:

- Linux kernel [`drivers/platform/x86/hp/hp-wmi.c`](https://github.com/torvalds/linux/blob/master/drivers/platform/x86/hp/hp-wmi.c)
- [OmenMon](https://github.com/OmenMon/OmenMon)
- [OmenCore](https://github.com/theantichris/OmenCore)
- [Ohman](https://github.com/smitp18/Ohman)

Released under the **MIT License** — see [LICENSE](LICENSE) for details.
