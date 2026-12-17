# HP Victus 16-s1xxx (`8C9C`) Hardware & WMI BIOS Contract

> **Scope**: Hardware and WMI BIOS protocol reference for `omen-rs` targeting **Victus by HP Gaming Laptop 16-s1xxx** (BaseBoard `8C9C`, Insyde BIOS `F.18`).
> **Verification**: Hardware identity, `root\WMI` class schemas, privilege boundaries, active HP OMEN services, non-admin telemetry APIs, and elevated `hpqBIntM` fan/thermal commands were verified against a reference HP Victus 16-s1xxx (`8C9C`) system and cross-checked with 4 upstream reverse-engineering references (**Linux `drivers/platform/x86/hp/hp-wmi.c`**, **OmenMon**, **OmenCore**, and **Ohman**).

---

## 1. Reference Target Specifications

| Property | Reference Value |
| --- | --- |
| Manufacturer / Model | `HP` — `Victus by HP Gaming Laptop 16-s1xxx` |
| System Family | `103C_5335M7 HP VICTUS` |
| BaseBoard Product ID | **`8C9C`** (Version `79.33`) — mapped to `victus_s_board_params` in Linux `hp-wmi.c` |
| BIOS | `Insyde` **`F.18`** (`HPQOEM - 2`) |
| CPU | `AMD Ryzen 7 8845HS w/ Radeon 780M Graphics` (8C / 16T) |
| Discrete GPU (dGPU) | `NVIDIA GeForce RTX 4070 Laptop GPU` (`VEN_10DE&DEV_2820&SUBSYS_8C9C103C`) |
| Integrated GPU (iGPU) | `AMD Radeon(TM) Graphics` (780M, `VEN_1002&DEV_1900&SUBSYS_8C9C103C`) |
| Windows Power Plan | `381b4222-f694-41f0-9685-ff5bb260df2e` (Balanced) |

### HP OMEN Gaming Hub Coexistence Profile

When HP OMEN Gaming Hub (OGH) is installed and running on Windows, its background stack commonly includes:

- **Services**: `HPOmenCap` (Automatic), `HPSysInfoCap`, `HPAppHelperCap`, `HPDiagsCap`, `HPNetworkCap` (`hpqcaslwmiex` is typically `Stopped` / `Manual`).
- **Processes**: `OmenCommandCenterBackground` (~260 MB), `OMENOverlay` (~159 MB), `OmenCap` (~11 MB), `OmenInstallMonitor` (~8 MB) — ~438 MB combined working set.
- **Coexistence Contract**: `omen-rs` never silently stops or disables HP services. Instead, it detects active conflicting OGH processes (`OmenCommandCenterBackground`, `OMENOverlay`, `OmenInstallMonitor`), reports a live RAM comparison in Settings, can optionally require user confirmation before writing to `hpqBIntM`, and provides an explicit user-triggered process termination button to prevent concurrent WMI thermal/fan fighting.

---

## 2. WMI Schema & Telemetry APIs

### 2.1 `root\WMI` Schema & Elevation Requirement

Under a standard (non-elevated) Windows user session:

1. **Class definitions are readable (`Get-CimClass`)**:
   - Classes present in `root\WMI`: `hpqBIntM`, `hpqBEvnt`, `hpqBDataIn`, `hpqBDataOut0`, `hpqBDataOut4`, `hpqBDataOut128`, `hpqBDataOut1024`, `hpqBDataOut4096`.
   - `hpqBIntM` methods: `hpqBIOSInt0`, `hpqBIOSInt4`, `hpqBIOSInt128`, `hpqBIOSInt1024`, `hpqBIOSInt4096` (each takes `InData: hpqBDataIn` and returns `OutData: hpqBDataOut<N>`).
   - `hpqBDataIn` fields: `Sign: UInt8Array`, `Command: UInt32`, `CommandType: UInt32`, `Size: UInt32`, `hpqBData: UInt8Array`, `InstanceName: String`, `Active: Boolean`.
   - `hpqBDataOut<N>` fields: `Sign: UInt8Array`, `rwReturnCode: UInt32`, `Data: UInt8Array`, `InstanceName: String`, `Active: Boolean`.
2. **Instance access & method invocation require Administrator / `LocalSystem`**:
   - `Get-CimInstance -Namespace root\WMI -ClassName hpqBIntM` returns `Access denied` when non-elevated.
   - `MSAcpi_ThermalZoneTemperature` (`root\WMI`) also requires Administrator elevation.
   - Release builds of `omen-rs` embed a `requireAdministrator` UAC manifest (`default` feature `require-admin`), while `--no-default-features` builds run unprivileged in read-only telemetry mode.

### 2.2 Non-Admin Telemetry APIs

| Source | Non-Admin Access | Output / Notes |
| --- | --- | --- |
| `nvml.dll` (`C:\WINDOWS\System32\nvml.dll`) | **Yes** | dGPU temperature (°C), utilization (%), power draw (W), P-state, graphics clock (MHz). Laptop fans are EC-owned, not NVIDIA PWM. |
| `Win32_PerfFormattedData_Counters_ThermalZoneInformation` | **Yes** | `\_TZ.TSZ0` reports active CPU/ACPI thermal zone temperature (Kelvin or deci-Kelvin). |
| Win32 `GetSystemTimes` / `GlobalMemoryStatusEx` | **Yes** | Low-overhead CPU utilization and physical RAM usage without spawning external tools. |
| Win32 `GetSystemPowerStatus` | **Yes** | AC/Battery power source and battery charge percentage. |

---

## 3. HP WMI BIOS Protocol Specification

> Status legend:
> - **[Schema Verified]**: Confirmed against `root\WMI` class definitions on `8C9C`.
> - **[Ref Verified]**: Cross-verified across Linux `hp-wmi.c`, OmenMon, OmenCore, and Ohman.

### 3.1 Framing, Signature & Return Codes

- **Namespace / Class / Instance**: `root\wmi` -> `hpqBIntM` (typically `InstanceName = "ACPI\\PNP0C14\\0_0"`, queried dynamically via `SELECT * FROM hpqBIntM`). **[Schema Verified]**
- **Signature (`Sign`)**: `[0x53, 0x45, 0x43, 0x55]` (ASCII `"SECU"`). Must be populated on every call. **[Ref Verified]**
- **Method Dispatch**: Select `hpqBIOSInt{0|4|128|1024|4096}` matching expected output byte length. **[Schema Verified]**
- **Input Buffer Padding Rule**: Always send at least 4 bytes (`Size >= 4`, e.g. `[0, 0, 0, 0]`) even for parameterless reads. Passing `Size = 0` faults ACPI fixed-offset field parsing on multiple HP BIOS versions (documented in mainline Linux `hp-wmi.c` and Ohman). **[Ref Verified]**
- **Command Classes (`Command`)**:
  - `0x20008` (`HPWMI_GM` / `Default`): Gaming, fan, thermal, power, system design data.
  - `0x20009` (`Keyboard`): Keyboard backlight & RGB color table.
  - `0x00001` (`Legacy` / `HPWMI_READ`): BIOS config reads (`GetGpuMode`, `GetAdapter`).
  - `0x00002` (`GpuMode` / `HPWMI_WRITE`): BIOS config writes (`SetGpuMode`).
- **Return Codes (`OutData.rwReturnCode`)**:
  - `0x00`: Success
  - `0x02`: Wrong signature (`HPWMI_RET_WRONG_SIGNATURE`)
  - `0x03`: Unknown / unavailable command (`HPWMI_RET_UNKNOWN_COMMAND`)
  - `0x04`: Unknown / unsupported command type (`HPWMI_RET_UNKNOWN_CMDTYPE`)
  - `0x05`: Invalid parameters / buffer size (`HPWMI_RET_INVALID_PARAMETERS`)
  - `0x06`: Firmware-specific status (observed on unsupported throttling queries and non-fatal `SetGpuMode` on some boards)

### 3.2 Read-Only WMI Command Table

| Operation | `Command` | `CommandType` | Input (`Size` / Bytes) | Method | Output Parsing | Status / Side-Effect Warning |
| --- | --- | --- | --- | --- | --- | --- |
| `GetSystemDesignData` | `0x20008` | `0x28` | 4 B `{0,0,0,0}` | `hpqBIOSInt128` | `[0..1]` u16 status; `[3]` ThermalPolicy (`0`=V0, `1`=V1, `2`=V2); `[4]` SupportFlags (bit 0 = SwFanCtl); `[5]` Default PL4 (W); `[6]` BiosOc; `[7]` GpuModeSwitch bitmask; `[8]` Default concurrent TDP (W) | **[Ref Verified]** Passive read. **Must run first** to determine policy version & capabilities. |
| `GetFanType` (Passive Fan Count) | `0x20008` | `0x2C` | 4 B `{0,0,0,0}` | `hpqBIOSInt128` | `[0]` nibble-packed fan types (`1`=CPU, `2`=GPU, `3`=Exhaust, `4`=Pump, `5`=Intake) | **[Ref Verified]** Pure passive read. Prefer this over `0x10` for fan count discovery. |
| `GetFanTable` | `0x20008` | `0x2F` | 4 B `{0,0,0,0}` | `hpqBIOSInt128` | `[0]` fan count, `[1]` entry count/header, then 3-byte triplets `{cpu_lvl, gpu_lvl, noise_db}` until `{0,0,0}` (levels in 100 RPM) | **[Ref Verified]** Passive read. Defines exact `min_level` and `max_level` for `8C9C`. |
| `GetFanLevel` | `0x20008` | `0x2D` | 4 B `{0,0,0,0}` | `hpqBIOSInt128` | `[0]` Fan 1 (CPU) level, `[1]` Fan 2 (GPU) level; `RPM = byte * 100` | **[Ref Verified]** Passive read. Victus-S `8C9C` uses `0x2D` (not legacy `0x11`). |
| `GetMaxFan` | `0x20008` | `0x26` | 4 B `{0,0,0,0}` | `hpqBIOSInt4` | `[0]` bit 0: `0` = off, `1` = max fan active | **[Ref Verified]** Passive read. |
| `GetTemp` | `0x20008` | `0x23` | 4 B `{idx,0,0,0}` | `hpqBIOSInt4` | `[0]` temp in °C (`idx`: `0`=IR/skin, `1`=Ambient/Thermal, `2`=PCH, `3`=VR) | **[Ref Verified]** Sensor availability varies by board revision. |
| `GetGpuPower` | `0x20008` | `0x21` | 4 B `{0,0,0,0}` | `hpqBIOSInt4` | `[0]` cTGP enable (`0/1`), `[1]` PPAB enable/level, `[2]` dState (`1`=100%..`4`=12.5%), `[3]` GPU slowdown/peak temp (°C) | **[Ref Verified]** Passive read. Needed to preserve `[3]` before any `0x22` write. |
| `GetGpuMode` (MUX) | `0x00001` | `0x52` | 4 B `{0,0,0,0}` | `hpqBIOSInt4` | `[0] & 0x7F`: `0`=Hybrid, `1`=Discrete, `2`=Optimus, `3`=UMA/iGPU | **[Ref Verified]** Returns `rc=4` if MUX unsupported. |
| `GetKbdTopology` | `0x20008` | `0x2B` | 4 B `{0,0,0,0}` | `hpqBIOSInt4` | `[0]` KbdType (`0`=Std, `1`=NumPad, `2`=TKL, `3`=PerKeyRGB) | **[Ref Verified]** Passive read. |
| `HasBacklight` / `GetBacklight` | `0x20009` | `0x01` / `0x04` | 4 B `{0,0,0,0}` | `hpqBIOSInt4` | `0x01`: `[0]` bit 0 supported; `0x04`: `0x64` Off, `0xE4` On | **[Ref Verified]** Passive read. |
| `GetAdapter` | `0x00001` | `0x0F` | 4 B `{0,0,0,0}` | `hpqBIOSInt4` | `[0]` AdapterStatus (`1`=MeetsReq, `2`=BelowReq, `3`=Battery) | **[Ref Verified]** Passive read. |
| **`GetFanCount` (ACTIVE TRIGGER)** | `0x20008` | **`0x10`** | 4 B `{0,0,0,0}` | `hpqBIOSInt4` | `[0]` fan count | **WARNING [Ref Verified]**: **NOT side-effect-free!** Also arms/resets the EC's **120 s user-defined thermal/fan watchdog timer**. Never call `0x10` while in BIOS Auto mode. |

### 3.3 Write / Control WMI Command Table

| Operation | `Command` | `CommandType` | Input Payload | Method | Notes & `8C9C` Quirks |
| --- | --- | --- | --- | --- | --- |
| `SetFanMode` (Thermal Policy) | `0x20008` | `0x1A` | 4 B `{0xFF, mode, fanControlByBios, 0x00}` | `hpqBIOSInt0` | `fanControlByBios`: **`1` = BIOS firmware controls fans (Auto)**, **`0` = software controls fans via `0x2E`**. **See §3.4 for critical `8C9C` `mode` byte mapping.** |
| `SetFanLevel` | `0x20008` | `0x2E` | 128 B `{fan1, fan2, 0, ...}` (or 4 B `{fan1, fan2, 0, 0}`) | `hpqBIOSInt0` | Levels in **100 RPM**. **CRITICAL**: `0x2E {0, 0}` commands **0 RPM (STOP FANS)** — it is **NOT** BIOS Auto! Valid active range = `[min_from_0x2F .. max_from_0x2F]`, never send `1..17`. When entering from BIOS Auto, first write `0x1A {0xFF, mode, 0, 0}`, then `0x10`, then `0x2E {cpu, gpu}`. |
| `SetMaxFan` | `0x20008` | `0x27` | 4 B `{0x01\|0x00, 0, 0, 0}` | `hpqBIOSInt0` | **Victus 16-s1xxx (`8C9C`) safe release**: `0x27 {0}` alone does not release fans, and `0x2E {0, 0}` stalls fans at 0 RPM. MUST run `0x27 {0}` -> 25 ms -> `0x2E {ceiling, ceiling}` (fan table max, e.g. `55`) -> 25 ms -> `0x1A {0xFF, mode, 1, 0}` (`fanControlByBios = 1`, NEVER `0x10`). |
| `SetGpuPower` | `0x20008` | `0x22` | 4 B `{ctgp, ppab, dstate, peakTemp}` | `hpqBIOSInt0` | Read `0x21` first and preserve `peakTemp` (`[3]`). On Victus-S, Balanced (`ctgp=0, ppab=1`) vs Low-Power (`ctgp=0, ppab=0`) vs Performance (`ctgp=1, ppab=1`), `dstate=1`. |
| `SetPowerLimits` (CPU PL) | `0x20008` | `0x29` | 4 B `{p0, p1, pl4, concurrent}` | `hpqBIOSInt0` | `0xFF` = unchanged. **Caution**: Linux `hp-wmi.c` uses `{pl1, pl2, 0xFF, 0xFF}` while Ohman reports OGH sends `{pl2, pl1, 0xFF, 0xFF}` on AMD. Verify per board before exposing custom PL1/PL2 sliders. |
| `SetGpuMode` (MUX) | `0x00002` | `0x52` | 4 B `{mode & 0x7F, 0, 0, 0}` | `hpqBIOSInt0` | Check `0x28[7]` bitmask first. Requires reboot to take effect. |
| `SetBacklight` | `0x20009` | `0x05` | 4 B `{0x64\|0xE4, 0, 0, 0}` | `hpqBIOSInt0` | `0x64` = Off, `0xE4` = On. |
| `GetColorTable` / `SetColorTable` | `0x20009` | `0x02` / `0x03` | 4 B / 128 B (`[0]=zones`, `[1..24]=0`, `[25..]=RGB`) | `hpqBIOSInt128` / `hpqBIOSInt0` | **Verified live on `8C9C` (2026-12-17)**: `0x02` reports 3 zones; a `0x03` write reads back byte-exact and the original table restores cleanly. On this board `0x01` bit 0 reads `0` and `0x04` reads `0x00`, so support is detected from the table itself plus `0x2B` (returns `4`; `3` = per-key RGB is excluded). |
| `SetIdle` | `0x20008` | `0x31` | 4 B `{0x00\|0x01, 0, 0, 0}` | `hpqBIOSInt4` | Legacy idle toggle (secondary fallback only). |

### 3.4 Critical `8C9C` Thermal Policy & Power-Source Nuances

1. **Thermal Policy Byte Discrepancy (`0x1A`) — Resolved Live via `0x28[3]`**:
   - **Thermal Policy V0 (`0x28[3] == 0x00`)** & **Linux `victus_s_thermal_params` (`8C9C`)**: `Default/Balanced = 0x00`, `Performance = 0x01` (with `Quiet = 0x03`, `Cool = 0x02` on legacy V0).
   - **Thermal Policy V1 (`0x28[3] == 0x01`)** (Windows OGH / OmenMon / OmenCore / Ohman): `Default = 0x30`, `Performance = 0x31`, `Cool = 0x50` *(note: `0x50`, NOT `0x32`)*.
   - Linux `hp-wmi.c` explicitly notes that some Victus-S boards cold-boot with `0x00/0x01` in EC while Windows OGH writes `0x30/0x31`. `omen-rs` reads `0x28[3]` at runtime and maps policy bytes from `config/app.toml` (`[thermal_policy.v0]` / `[thermal_policy.v1]`) rather than hardcoding them.
2. **Board `8C9C` AC ↔ Battery Power-Source Quirk**:
   - Documented in Linux `hp-wmi.c` (`victus_s_powersource_event`, citing HP Victus 16-s1xxx board `8C9C`): switching AC ↔ Battery while in **Performance** mode may fail to update CPU PL1/PL2 automatically unless `0x29` (`SetPowerLimits` with default/actualize payload) is sent on power-source change.

---

## 4. EC Countdown Watchdog & Zero-Fan-Drop Protocol

HP's Embedded Controller enforces a **fixed 120-second hardware watchdog** on user-defined fan/thermal states: if no keep-alive refresh arrives within 120 s, the EC drops back to its fallback automatic curve, causing sudden fan RPM drops under sustained load.

### Zero-Fan-Drop State Machine Rules

| Active Mode | Keep-Alive Loop | Refresh Sequence & Interval | Transition / Exit Action |
| --- | --- | --- | --- |
| **BIOS Auto** | **DISABLED** (must NOT send `0x10`) | None — let EC run natively | **NEVER send `0x2E {0, 0}`** (stops fans at 0 RPM) or `0x10`. From Manual/Curve: send `0x1A {0xFF, mode, 1, 0}` (`fanControlByBios = 1`). From Max Fan: `0x27 {0}` -> 25 ms -> `0x2E {ceiling, ceiling}` -> 25 ms -> `0x1A {0xFF, mode, 1, 0}`. |
| **Manual / Custom Curve** | **ENABLED** | Every **45 s** (configured in `config/app.toml`, ≥ 2.6× margin inside 120 s timeout): `0x10` (`GetFanCount` trigger) -> `0x2E` (`SetFanLevel` with current `{fan1, fan2}`). On entering from BIOS Auto, first write `0x1A {0xFF, mode, 0, 0}` (`fanControlByBios = 0`). Curve tick updates target RPM every polling tick with hysteresis & zero-RPM protection (`>= 45°C` clamped to `>= min_level`). | On app exit or Windows `WM_ENDSESSION`: hand back to BIOS Auto via `0x1A {0xFF, mode, 1, 0}` (never `0x2E {0, 0}`). If process terminates abnormally, EC 120 s watchdog provides automatic fail-safe fallback. |
| **Max Fan** | **ENABLED** | Every **45 s**: `0x10` -> `0x27 {1}`. | On exit to Auto: MUST run airflow-preserving handback (`0x27 {0}` -> 25 ms -> `0x2E {ceiling, ceiling}` -> 25 ms -> `0x1A {0xFF, mode, 1, 0}`). On exit to Manual/Curve: `0x27 {0}` -> 25 ms -> `0x10` -> `0x2E {cpu, gpu}`. |

### Additional Safety Guarantees

- **`ThermalGuard` Runaway & Stall Failsafe**: Independently monitors CPU/GPU temperatures (`>= 92°C` CPU or `>= 86°C` GPU emergency threshold) and fan-stall conditions (`>= 72°C` with fan RPM `< 900` for 3 consecutive ticks). When tripped, it immediately forces safe airflow (`MaxFan`) and holds until temperatures cool below the release hysteresis (`8°C`).
- **Strict Serialization**: All WMI BIOS calls run sequentially on a single dedicated background worker thread holding one COM `IWbemServices` connection, reconnecting automatically on transport errors.
- **Boot-Safe Lock-Screen Mode (`--apply-boot-safe`)**: Optional `SYSTEM`-level Task Scheduler boot task ensures safe BIOS Auto thermal control is restored before user logon.

---

## 5. Implemented `omen-rs` Architecture & Crates

### Architecture: Single-Binary Layered Native Rust Application

`omen-rs` compiles to a single native Windows executable (`omen-rs.exe`) with strict unidirectional layering and zero Electron/WebView runtime overhead (~10–15 MB working set RAM):

1. **`src/model/` (Domain & Errors)**: Pure platform-independent types (`FanMode`, `ThermalProfile`, `FanCurveConfig`, `SavedFanProfile`, `MonitorSnapshot`, `ThermalGuardStatus`, `HardwareError`, `ServiceError`).
2. **`src/config/` (Externalized Configuration)**: Loads and validates `config/app.toml` (WMI opcodes, safety bounds, watchdog & ThermalGuard thresholds, autostart & polling settings), `config/theme.json` (5 WCAG 2.1 AA themes + spacing/layout tokens), `config/i18n.json` (English & Turkish strings), and `config/user_settings.toml` (atomic temp-file persistence).
3. **`src/hardware/` (Windows Hardware & OS Boundary)**:
   - Direct COM `root\WMI:hpqBIntM` client (`wmi_com.rs`, `wmi_session.rs`, `wmi_variant.rs`, `wmi_codec.rs`, `wmi_bios.rs`) behind the `BiosTransport` trait (with `MockBiosTransport` for deterministic hardware-free unit tests).
   - Non-admin telemetry (`telemetry.rs`, `thermal_wmi.rs`, `win32_sysinfo.rs`) combining NVML (`nvml-wrapper`), Win32 `GetSystemTimes` / `GlobalMemoryStatusEx` / `GetSystemPowerStatus`, and ACPI thermal zones.
   - OGH coexistence detector & user-triggered process terminator (`coexistence.rs`, `process_terminator.rs`).
   - Windows Task Scheduler XML/UTF-16LE autostart (`task_scheduler.rs`, `task_scheduler_xml.rs`, `autostart.rs`) for `HighestAvailable` logon launch (`OmenRS_Autostart`) and `SYSTEM` boot-safe task (`OmenRS_BootSafe`), plus working-set memory trimming (`memory.rs`).
4. **`src/service/` (Business Logic & Safety)**:
   - `FanController` (`fan_controller.rs`, `fan_commands.rs`) enforcing `8C9C` safety floors, forbidden-range guards (`1..=17`), and 3-step airflow-preserving `MaxFan -> Auto` handback.
   - `KeepAliveWatchdog` (`watchdog.rs`) pulsing `0x10` + target state every 45 s only in Manual / Curve / MaxFan modes.
   - `CurveEvaluator` (`curve_evaluator.rs`) with piecewise-linear interpolation, hysteresis, and `>= 45°C` zero-RPM prevention.
   - `ThermalGuard` (`thermal_guard.rs`) runaway/stall emergency protection, `MonitorService` (`monitor_service.rs`), `AutostartService` (`autostart_service.rs`), `FanProfileStore` (`fan_profile_store.rs`), and `--apply-boot-safe` executor (`boot_safe.rs`).
5. **`src/ui/` (Native `egui` Desktop UI & Win32 Tray)**:
   - Frameless custom-chrome `eframe`/`egui` shell (`app.rs`, `header.rs`, `sidebar.rs`, `window_chrome.rs`) with Dashboard, Thermal & Fan, and Settings views, interactive fan curve canvas (`curve_editor.rs`, `curve_canvas.rs`, `curve_painter.rs`), and live theme/language switching.
   - Native Win32 system tray (`tray_win32*.rs`, `tray_bridge.rs`) with zero-GPU-repaint background hiding, working-set trim on hide, and clean `WM_ENDSESSION` BIOS Auto handback on Windows shutdown/sign-out.
   - Dedicated background worker thread (`worker*.rs`) isolating COM WMI polling, keep-alive pulses, curve ticks, and `ThermalGuard` checks from the UI thread.
6. **`build.rs` (Windows Resource Embedding)**: Embeds the multi-resolution `.ico` icon and, under the default `require-admin` feature, the `requireAdministrator` UAC manifest (`assets/icon/omen-rs.manifest`).

### Rust Crate Stack

| Need | Crate | Rationale |
| --- | --- | --- |
| Native Desktop UI & Vector Icons | `eframe`, `egui`, `egui_extras` (`glow`, `accesskit`, `svg`) | Lightweight immediate-mode native GPU UI (~10–15 MB RAM, zero WebView2/Electron overhead, crisp SVG icons). |
| Windows WMI, COM, Tray, Win32 APIs | `windows` (v0.58) | Official Microsoft bindings for `IWbemServices::ExecMethod` (`hpqBDataIn` / `SAFEARRAY(VT_UI1)`), Win32 system tray, `WM_ENDSESSION`, process snapshots, and working-set trimming. |
| NVIDIA dGPU Telemetry | `nvml-wrapper` | Dynamically binds to `C:\WINDOWS\System32\nvml.dll` with zero elevation required. |
| Screenshot & Icon Encoding | `image` (`png`) | Encodes `--screenshot` captures and multi-resolution icon assets without external dependencies. |
| Configuration & Serialization | `serde`, `serde_json`, `toml` | Typed, validated external configuration (`config/app.toml`, `config/theme.json`, `config/i18n.json`, `config/user_settings.toml`). |
| Structured Errors | `thiserror` | Explicit, typed hardware/config/service error propagation with zero panics in production code. |
