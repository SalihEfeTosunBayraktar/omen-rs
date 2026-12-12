use std::thread;
use std::time::Duration;

use crate::config::AppConfig;
use crate::hardware::bios_trait::BiosTransport;
use crate::hardware::wmi_codec::{build_fan_level_payload, decode_gpu_power};
use crate::model::error::{HardwareError, ServiceError};
use crate::model::hardware::{
    FanMode, GpuPowerPreset, ThermalPolicyVersion, ThermalProfile, WmiOutSize,
};

const EMPTY_PAYLOAD: [u8; 4] = [0, 0, 0, 0];
pub const MAX_FAN_ON_BYTE: u8 = 1;
pub const MAX_FAN_OFF_BYTE: u8 = 0;

// 0x10 EC 120s canlı tutma zamanlayıcısını tetikler / Arms or refreshes EC 120s watchdog timer
pub fn trigger_ec_watchdog<B: BiosTransport>(
    bios: &B,
    config: &AppConfig,
) -> Result<(), HardwareError> {
    bios.call_wmi(
        config.wmi.commands.gaming,
        config.wmi.command_types.get_fan_count_trigger,
        &EMPTY_PAYLOAD,
        WmiOutSize::Bytes4,
    )
    .map(|_| ())
}

// 0x27 Maksimum fan bayrağını yazar / Writes 0x27 Max Fan enable or disable flag
pub fn write_max_fan_flag<B: BiosTransport>(
    bios: &B,
    config: &AppConfig,
    flag: u8,
) -> Result<(), HardwareError> {
    let payload = [flag, 0, 0, 0];
    bios.call_wmi(
        config.wmi.commands.gaming,
        config.wmi.command_types.set_max_fan,
        &payload,
        WmiOutSize::Bytes0,
    )
    .map(|_| ())
}

// 0x2E Fan seviyelerini sabit boyutlu tamponla yazar / Writes 0x2E manual fan levels
pub fn write_fan_levels<B: BiosTransport>(
    bios: &B,
    config: &AppConfig,
    cpu_level: u8,
    gpu_level: u8,
) -> Result<(), HardwareError> {
    let payload = build_fan_level_payload(cpu_level, gpu_level, config.wmi.fan_level_input_size);
    bios.call_wmi(
        config.wmi.commands.gaming,
        config.wmi.command_types.set_fan_level,
        &payload,
        WmiOutSize::Bytes0,
    )
    .map(|_| ())
}

// 0x1A Termal politika baytını ve BIOS fan kontrol bayrağını yazar / Writes 0x1A policy and fanControlByBios
pub fn write_thermal_mode<B: BiosTransport>(
    bios: &B,
    config: &AppConfig,
    mode_byte: u8,
    fan_control_by_bios: bool,
) -> Result<(), HardwareError> {
    let payload = [
        config.wmi.mode_prefix_byte,
        mode_byte,
        u8::from(fan_control_by_bios),
        0,
    ];
    bios.call_wmi(
        config.wmi.commands.gaming,
        config.wmi.command_types.set_fan_mode,
        &payload,
        WmiOutSize::Bytes0,
    )
    .map(|_| ())
}

// 0x21 tepe sıcaklığını okuyup koruyarak 0x22 yazar / Reads 0x21 peakTemp and writes 0x22 safely
pub fn write_gpu_power_preserving_peak<B: BiosTransport>(
    bios: &B,
    config: &AppConfig,
    preset: GpuPowerPreset,
) -> Result<(), HardwareError> {
    let raw = bios.call_wmi(
        config.wmi.commands.gaming,
        config.wmi.command_types.get_gpu_power,
        &EMPTY_PAYLOAD,
        WmiOutSize::Bytes4,
    )?;
    let current = decode_gpu_power(&raw)?;
    let bytes = config.resolve_gpu_power_preset(preset);
    let payload = [bytes[0], bytes[1], bytes[2], current.peak_temp_celsius];
    bios.call_wmi(
        config.wmi.commands.gaming,
        config.wmi.command_types.set_gpu_power,
        &payload,
        WmiOutSize::Bytes0,
    )
    .map(|_| ())
}

// 0x05 Klavye arka ışığını açar veya kapatır / Toggles 0x05 keyboard backlight state
pub fn write_backlight<B: BiosTransport>(
    bios: &B,
    config: &AppConfig,
    enabled: bool,
) -> Result<(), HardwareError> {
    let value = if enabled {
        config.wmi.backlight_on
    } else {
        config.wmi.backlight_off
    };
    let payload = [value, 0, 0, 0];
    bios.call_wmi(
        config.wmi.commands.keyboard,
        config.wmi.command_types.set_backlight,
        &payload,
        WmiOutSize::Bytes0,
    )
    .map(|_| ())
}

// Politika sürümü için 0x1A termal profil baytını çözümler ve yazar / Resolves & writes 0x1A policy
pub fn write_policy_for_version<B: BiosTransport>(
    bios: &B,
    config: &AppConfig,
    version: ThermalPolicyVersion,
    profile: ThermalProfile,
    fan_control_by_bios: bool,
) -> Result<(), ServiceError> {
    let mode_byte = config
        .resolve_thermal_byte(version, profile)
        .ok_or_else(|| ServiceError::UnsupportedPolicy(format!("{version:?}")))?;
    write_thermal_mode(bios, config, mode_byte, fan_control_by_bios)?;
    Ok(())
}

// 8C9C güvenli Maksimum Fan -> BIOS Otomatik bırakma dizisi / Safe MaxFan -> BIOS Auto sequence
pub fn release_max_fan_to_auto<B: BiosTransport>(
    bios: &B,
    config: &AppConfig,
    version: ThermalPolicyVersion,
    profile: ThermalProfile,
    handoff_level: u8,
) -> Result<(), ServiceError> {
    write_max_fan_flag(bios, config, MAX_FAN_OFF_BYTE)?;
    sleep_step_delay(config);
    write_fan_levels(bios, config, handoff_level, handoff_level)?;
    sleep_step_delay(config);
    write_policy_for_version(bios, config, version, profile, true)
}

// Auto veya MaxFan modundan yazılım kontrollü 0x2E moduna geçişi hazırlar / Prepares SW fan mode transition
pub fn prepare_software_fan_transition<B: BiosTransport>(
    bios: &B,
    config: &AppConfig,
    active_mode: FanMode,
    version: ThermalPolicyVersion,
    last_profile: ThermalProfile,
) -> Result<(), ServiceError> {
    match active_mode {
        FanMode::Auto => {
            write_policy_for_version(bios, config, version, last_profile, false)?;
            sleep_step_delay(config);
        }
        FanMode::MaxFan => {
            write_max_fan_flag(bios, config, MAX_FAN_OFF_BYTE)?;
            sleep_step_delay(config);
        }
        FanMode::Manual { .. } | FanMode::Curve { .. } => {}
    }
    Ok(())
}

// Aktif moda göre EC 120s canlı tutma sinyali gönderir / Sends EC keep-alive heartbeat for active mode
pub fn send_mode_keepalive<B: BiosTransport>(
    bios: &B,
    config: &AppConfig,
    active_mode: FanMode,
) -> Result<bool, ServiceError> {
    let auto = config.fan_safety.auto_level;
    match active_mode {
        FanMode::Auto => Ok(false),
        FanMode::Manual { cpu_level, gpu_level } | FanMode::Curve { cpu_level, gpu_level } => {
            if cpu_level == auto && gpu_level == auto {
                return Ok(false);
            }
            trigger_ec_watchdog(bios, config)?;
            write_fan_levels(bios, config, cpu_level, gpu_level)?;
            Ok(true)
        }
        FanMode::MaxFan => {
            trigger_ec_watchdog(bios, config)?;
            write_max_fan_flag(bios, config, MAX_FAN_ON_BYTE)?;
            Ok(true)
        }
    }
}

fn sleep_step_delay(config: &AppConfig) {
    if config.watchdog.step_delay_ms > 0 {
        thread::sleep(Duration::from_millis(config.watchdog.step_delay_ms));
    }
}
