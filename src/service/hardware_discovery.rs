use crate::config::AppConfig;
use crate::backend::BiosTransport;
use crate::backend::wmi_codec::{
    decode_adapter_status, decode_backlight, decode_fan_count_from_types, decode_fan_levels,
    decode_fan_table, decode_gpu_power, decode_max_fan, decode_mux_mode, decode_system_design_data,
};
use crate::model::error::HardwareError;
use crate::service::keyboard_lighting;
use crate::model::hardware::{
    AdapterStatus, FanTable, GpuPowerState, HardwareSnapshot, MuxMode, WmiOutSize,
};

const EMPTY_PAYLOAD: [u8; 4] = [0, 0, 0, 0];

// Yalnız pasif salt-okunur komutlarla donanım anlık görüntüsü toplar / Passive read-only WMI discovery
pub fn discover_hardware<B: BiosTransport>(
    bios: &B,
    config: &AppConfig,
) -> Result<HardwareSnapshot, HardwareError> {
    let design = read_design_data(bios, config)?;
    let levels = read_fan_levels(bios, config);
    Ok(HardwareSnapshot {
        elevated: bios.is_elevated(),
        design_data: Some(design),
        fan_count: read_passive_fan_count(bios, config),
        fan_table: read_fan_table(bios, config),
        cpu_fan_level: levels.map(|v| v.0),
        gpu_fan_level: levels.map(|v| v.1),
        cpu_fan_rpm: levels.map(|v| v.2),
        gpu_fan_rpm: levels.map(|v| v.3),
        max_fan_active: read_max_fan(bios, config),
        gpu_power: read_gpu_power(bios, config),
        mux_mode: read_mux_mode(bios, config),
        backlight_on: read_backlight(bios, config),
        keyboard_colors: keyboard_lighting::read_colors(bios, config),
        adapter_status: read_adapter_status(bios, config),
    })
}

// 0x28 ilk okunmalı: termal politika sürümü V0/V1 buradan gelir / Must run first for V0/V1 policy
fn read_design_data<B: BiosTransport>(
    bios: &B,
    config: &AppConfig,
) -> Result<crate::model::hardware::SystemDesignData, HardwareError> {
    let raw = bios.call_wmi(
        config.wmi.commands.gaming,
        config.wmi.command_types.get_system_design_data,
        &EMPTY_PAYLOAD,
        WmiOutSize::Bytes128,
    )?;
    decode_system_design_data(&raw)
}

fn read_passive_fan_count<B: BiosTransport>(bios: &B, config: &AppConfig) -> u8 {
    bios.call_wmi(
        config.wmi.commands.gaming,
        config.wmi.command_types.get_fan_type,
        &EMPTY_PAYLOAD,
        WmiOutSize::Bytes128,
    )
    .map(|d| decode_fan_count_from_types(&d, config.fan_safety.fallback_fan_count))
    .unwrap_or(config.fan_safety.fallback_fan_count)
}

fn read_fan_table<B: BiosTransport>(bios: &B, config: &AppConfig) -> Option<FanTable> {
    let data = bios
        .call_wmi(
            config.wmi.commands.gaming,
            config.wmi.command_types.get_fan_table,
            &EMPTY_PAYLOAD,
            WmiOutSize::Bytes128,
        )
        .ok()?;
    decode_fan_table(&data, &config.fan_safety).ok()
}

fn read_fan_levels<B: BiosTransport>(
    bios: &B,
    config: &AppConfig,
) -> Option<(u8, u8, u32, u32)> {
    let data = bios
        .call_wmi(
            config.wmi.commands.gaming,
            config.wmi.command_types.get_fan_level,
            &EMPTY_PAYLOAD,
            WmiOutSize::Bytes128,
        )
        .ok()?;
    decode_fan_levels(&data, config.wmi.rpm_multiplier).ok()
}

fn read_max_fan<B: BiosTransport>(bios: &B, config: &AppConfig) -> Option<bool> {
    let data = bios
        .call_wmi(
            config.wmi.commands.gaming,
            config.wmi.command_types.get_max_fan,
            &EMPTY_PAYLOAD,
            WmiOutSize::Bytes4,
        )
        .ok()?;
    decode_max_fan(&data).ok()
}

fn read_gpu_power<B: BiosTransport>(bios: &B, config: &AppConfig) -> Option<GpuPowerState> {
    let data = bios
        .call_wmi(
            config.wmi.commands.gaming,
            config.wmi.command_types.get_gpu_power,
            &EMPTY_PAYLOAD,
            WmiOutSize::Bytes4,
        )
        .ok()?;
    decode_gpu_power(&data).ok()
}

fn read_mux_mode<B: BiosTransport>(bios: &B, config: &AppConfig) -> Option<MuxMode> {
    let data = bios
        .call_wmi(
            config.wmi.commands.legacy_read,
            config.wmi.command_types.get_gpu_mode,
            &EMPTY_PAYLOAD,
            WmiOutSize::Bytes4,
        )
        .ok()?;
    decode_mux_mode(&data, config.wmi.mux_mask).ok()
}

fn read_backlight<B: BiosTransport>(bios: &B, config: &AppConfig) -> Option<bool> {
    let data = bios
        .call_wmi(
            config.wmi.commands.keyboard,
            config.wmi.command_types.get_backlight,
            &EMPTY_PAYLOAD,
            WmiOutSize::Bytes4,
        )
        .ok()?;
    decode_backlight(&data, config.wmi.backlight_on).ok()
}

fn read_adapter_status<B: BiosTransport>(bios: &B, config: &AppConfig) -> Option<AdapterStatus> {
    let data = bios
        .call_wmi(
            config.wmi.commands.legacy_read,
            config.wmi.command_types.get_adapter,
            &EMPTY_PAYLOAD,
            WmiOutSize::Bytes4,
        )
        .ok()?;
    decode_adapter_status(&data).ok()
}
