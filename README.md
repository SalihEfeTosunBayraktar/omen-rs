<div align="center">

<img src="assets/logo.png" alt="omen-rs logo" width="96" height="96" />

<h1>omen-rs</h1>

<p>
  <strong>Native Rust fan controller &amp; hardware monitor tray flyout for HP Victus / OMEN laptops.</strong><br />
  Replaces the ~400 MB OMEN Gaming Hub stack with a single ~1.9 MB <code>.exe</code> that fixes the 120 s EC fan-drop watchdog.
</p>

<p>
  <a href="https://github.com/SalihEfeTosunBayraktar/omen-rs/releases/latest"><img src="https://img.shields.io/badge/release-v0.1.0-E9536A?style=flat-square" alt="Release v0.1.0" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-0067C0?style=flat-square" alt="Windows 10 / 11" />
  <img src="https://img.shields.io/badge/size-~1.9%20MB-2ea043?style=flat-square" alt="Size ~1.9 MB" />
  <img src="https://img.shields.io/badge/built%20with-Rust-dea584?style=flat-square" alt="Built with Rust" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-8b949e?style=flat-square" alt="MIT License" /></a>
</p>

<p>
  <strong>English</strong> &middot; <a href="README.tr.md">Türkçe</a>
</p>

<p>
  <a href="https://github.com/SalihEfeTosunBayraktar/omen-rs/releases/latest">
    <img src="https://img.shields.io/badge/Download-omen--rs.exe%20(v0.1.0)-E9536A?style=for-the-badge" alt="Download omen-rs.exe (v0.1.0)" />
  </a>
</p>

</div>

---

## Screenshots

<table align="center">
  <tr>
    <td align="center" valign="top">
      <img src="docs/screenshots/main-dark.png" alt="Main flyout (Dark)" width="320" /><br />
      <sub><strong>Main Flyout</strong> &mdash; Live telemetry, fan modes, thermal profile</sub>
    </td>
    <td align="center" valign="top">
      <img src="docs/screenshots/main-light.png" alt="Light theme" width="320" /><br />
      <sub><strong>Light Theme</strong> &mdash; 4 dark themes + 1 light, EN/TR</sub>
    </td>
  </tr>
  <tr>
    <td align="center" valign="top">
      <img src="docs/screenshots/curve-dark.png" alt="Custom fan curve" width="320" /><br />
      <sub><strong>Custom Fan Curve</strong> &mdash; Draggable nodes, presets, saved profiles</sub>
    </td>
    <td align="center" valign="top">
      <img src="docs/screenshots/settings-dark.png" alt="Settings" width="320" /><br />
      <sub><strong>Settings</strong> &mdash; Autostart, safety toggles, OGH coexistence</sub>
    </td>
  </tr>
</table>

---

## Why `omen-rs`?

HP OMEN Gaming Hub (OGH) routinely keeps **300–438 MB of RAM** busy across Electron/WebView background processes just to manage fan curves and thermal profiles. `omen-rs` is a single native Rust binary (Win32 + Direct2D/DirectWrite) that idles hidden in the tray at **~24 MB private memory, ~0% CPU**, speaks directly to HP's `root\WMI:hpqBIntM` BIOS interface, and fixes the HP Victus `8C9C` **120-second EC watchdog fan-drop bug** with a 45-second keep-alive pulse, a safe 3-step `MaxFan -> Auto` handback, and an automatic `ThermalGuard` failsafe.

## Key Features

- **Native Windows 11 Tray Flyout UI**: Compact 372 px Win32 + Direct2D/DirectWrite flyout anchored bottom-right above the taskbar (`WS_EX_TOOLWINDOW`, DWM rounded corners), resizing to the active mode (`Auto`, `Manual`, `Curve`, `Max`, `Settings`), hiding on outside click or `Esc`, and never shown at logon when started with `--minimized` (tray icon re-added after Explorer restarts).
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
- **Safe HP OGH Coexistence Monitor**: Detects running OGH processes (`OmenCommandCenterBackground`, `OMENOverlay`, `OmenInstallMonitor`), optionally prompts before WMI override, and offers a user-triggered OGH process terminator.

---

## `omen-rs` vs HP OMEN Gaming Hub

| Aspect | `omen-rs` | HP OMEN Gaming Hub |
| --- | --- | --- |
| **Memory Footprint** | **~24 MB** private / ~4 MB working set hidden in tray (zero WebView2/Electron) | ~300–438 MB across background processes |
| **Architecture** | Single native Rust binary (Win32 + Direct2D/DirectWrite + COM WMI + NVML) | Electron / WebView2 + multiple background services |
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
| `--tab <name>` | Open directly on `main`, `settings` (or `manual`/`curve` in `--screenshot` preview mode) |
| `--screenshot <path.png>` | Render the flyout offscreen from live telemetry (read-only, no window), save a privacy-safe PNG, and exit |
| `--apply-boot-safe` | Restore safe BIOS Auto fan control and exit (used by `OmenRS_BootSafe` task) |
| `--help` | Print localized CLI usage help |

---

## Architecture & Configuration

`omen-rs` follows strict unidirectional layering (UI -> Service -> Backend -> Model), split into a library crate (`src/lib.rs`) and a thin binary (`src/main.rs`), with all operational constants, opcodes, themes, and strings externalized under `config/`:

```text
omen-rs/
├── build.rs                 # winresource: multi-res .ico, version info, optional requireAdministrator manifest
├── assets/                  # omen-rs.ico, logo.png, UAC manifest (examples/generate_icon.rs regenerates both images)
├── config/
│   ├── app.toml             # WMI opcodes, safety bounds, watchdog & ThermalGuard thresholds
│   ├── theme.json           # 5 WCAG 2.1 AA palettes (neutral + one accent), fonts & layout tokens
│   └── i18n.json            # Full English & Turkish localization dictionary
├── docs/
│   ├── HARDWARE.md          # HP Victus 16-s1xxx (8C9C) WMI BIOS protocol & watchdog spec
│   └── screenshots/         # Anonymized UI screenshots
├── src/
│   ├── model/               # Pure domain types, fan curves, telemetry & typed errors
│   ├── config/              # TOML/JSON config loaders, validators & atomic settings store
│   ├── backend/             # COM WMI BIOS, NVML, Win32 sysinfo, OGH detector, Task Scheduler
│   ├── service/             # FanController, watchdog, ThermalGuard, curve evaluator, background worker
│   └── ui/                  # Win32 flyout + tray, layout items, Direct2D renderer, input mapping
└── tests/                   # Hardware-free integration & unit tests (codec, safety, worker, flyout layout, themes)
```

---

## Acknowledgments & License

The HP WMI BIOS command specification in [docs/HARDWARE.md](docs/HARDWARE.md) builds on community reverse-engineering work from:

- Linux kernel [`drivers/platform/x86/hp/hp-wmi.c`](https://github.com/torvalds/linux/blob/master/drivers/platform/x86/hp/hp-wmi.c)
- [OmenMon](https://github.com/OmenMon/OmenMon)
- [OmenCore](https://github.com/theantichris/OmenCore)
- [Ohman](https://github.com/smitp18/Ohman)

Released under the **MIT License** — see [LICENSE](LICENSE) for details.
