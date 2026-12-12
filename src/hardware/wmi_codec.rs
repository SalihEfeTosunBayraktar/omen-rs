use crate::config::app_config::FanSafetyConfig;
use crate::config::wmi_config::WmiReturnCodes;
use crate::model::error::HardwareError;
use crate::model::hardware::{
    AdapterStatus, FanTable, FanTableEntry, GpuPowerState, MuxMode, SystemDesignData,
    ThermalPolicyVersion,
};

// Protokol tampon indeks sabitleri / Protocol byte-offset constants from docs/HARDWARE.md
const DESIGN_MIN_BYTES: usize = 9;
const FAN_TABLE_HEADER_BYTES: usize = 2;
const FAN_TABLE_TRIPLET_BYTES: usize = 3;
const FAN_LEVEL_MIN_BYTES: usize = 2;
const GPU_POWER_MIN_BYTES: usize = 4;
const LOW_NIBBLE_MASK: u8 = 0x0F;
const HIGH_NIBBLE_SHIFT: u8 = 4;
const BIT_ZERO_MASK: u8 = 0x01;

// Girdi tamponunu en az min_size bayta sıfırla doldurur / Pads WMI input payload to avoid ACPI faults
pub fn pad_input_payload(payload: &[u8], min_size: usize) -> Vec<u8> {
    let target_len = payload.len().max(min_size);
    let mut padded = vec![0u8; target_len];
    padded[..payload.len()].copy_from_slice(payload);
    padded
}

// 0x2E SetFanLevel için sabit boyutlu tampon kurar / Builds padded payload for SetFanLevel
pub fn build_fan_level_payload(cpu_level: u8, gpu_level: u8, input_size: usize) -> Vec<u8> {
    let mut payload = vec![0u8; input_size.max(FAN_LEVEL_MIN_BYTES)];
    payload[0] = cpu_level;
    payload[1] = gpu_level;
    payload
}

// BIOS dönüş kodunu yapısal hataya çevirir / Maps OutData.rwReturnCode to HardwareError
pub fn map_return_code(code: u32, codes: &WmiReturnCodes) -> Result<(), HardwareError> {
    if code == codes.success {
        return Ok(());
    }
    let reason = if code == codes.wrong_signature {
        "wrong_signature"
    } else if code == codes.unknown_command {
        "unknown_command"
    } else if code == codes.unknown_cmd_type {
        "unknown_command_type"
    } else if code == codes.invalid_parameters {
        "invalid_parameters"
    } else if code == codes.firmware_status {
        "firmware_status"
    } else {
        "unknown_bios_error"
    };
    Err(HardwareError::BiosReturnCode {
        code,
        reason: reason.to_string(),
    })
}

// 0x28 SystemDesignData tamponunu ayrıştırır / Decodes 0x28 SystemDesignData bytes
pub fn decode_system_design_data(data: &[u8]) -> Result<SystemDesignData, HardwareError> {
    if data.len() < DESIGN_MIN_BYTES {
        return Err(HardwareError::InvalidPayload(format!(
            "0x28 payload too short: {} bytes",
            data.len()
        )));
    }
    let status = u16::from_le_bytes([data[0], data[1]]);
    let thermal_policy = match data[3] {
        0 => ThermalPolicyVersion::V0,
        1 => ThermalPolicyVersion::V1,
        2 => ThermalPolicyVersion::V2,
        other => ThermalPolicyVersion::Unknown(other),
    };
    Ok(SystemDesignData {
        status,
        thermal_policy,
        support_flags: data[4],
        default_pl4_watts: data[5],
        bios_oc: data[6],
        gpu_mode_switch_mask: data[7],
        default_concurrent_tdp_watts: data[8],
    })
}

// 0x2C GetFanType tamponundan pasif fan sayısını çıkarır / Extracts passive fan count from 0x2C
pub fn decode_fan_count_from_types(data: &[u8], fallback: u8) -> u8 {
    let Some(&packed) = data.first() else {
        return fallback;
    };
    let low = packed & LOW_NIBBLE_MASK;
    let high = (packed >> HIGH_NIBBLE_SHIFT) & LOW_NIBBLE_MASK;
    let mut count = 0u8;
    if low != 0 {
        count += 1;
    }
    if high != 0 {
        count += 1;
    }
    if count == 0 { fallback } else { count }
}

// 0x2F fan tablosunu ve güvenli min/maks sınırlarını çözer / Decodes 0x2F fan table and safe bounds
pub fn decode_fan_table(data: &[u8], safety: &FanSafetyConfig) -> Result<FanTable, HardwareError> {
    if data.len() < FAN_TABLE_HEADER_BYTES {
        return Err(HardwareError::InvalidPayload("0x2F payload too short".into()));
    }
    let fan_count = if data[0] == 0 {
        safety.fallback_fan_count
    } else {
        data[0]
    };
    let entries = parse_fan_triplets(&data[FAN_TABLE_HEADER_BYTES..]);
    let (min_level, max_level) = compute_safe_bounds(&entries, safety);
    Ok(FanTable {
        fan_count,
        entries,
        min_level,
        max_level,
    })
}

fn parse_fan_triplets(slice: &[u8]) -> Vec<FanTableEntry> {
    let mut entries = Vec::new();
    let (chunks, _) = slice.as_chunks::<FAN_TABLE_TRIPLET_BYTES>();
    for chunk in chunks {
        if chunk[0] == 0 && chunk[1] == 0 && chunk[2] == 0 {
            break;
        }
        entries.push(FanTableEntry {
            cpu_level: chunk[0],
            gpu_level: chunk[1],
            noise_db: chunk[2],
        });
    }
    entries
}

fn compute_safe_bounds(entries: &[FanTableEntry], safety: &FanSafetyConfig) -> (u8, u8) {
    let mut min_lvl: Option<u8> = None;
    let mut max_lvl: Option<u8> = None;
    for entry in entries {
        for lvl in [entry.cpu_level, entry.gpu_level] {
            if lvl > safety.forbidden_max_level {
                min_lvl = Some(min_lvl.map_or(lvl, |cur| cur.min(lvl)));
                max_lvl = Some(max_lvl.map_or(lvl, |cur| cur.max(lvl)));
            }
        }
    }
    (
        min_lvl.unwrap_or(safety.fallback_min_level),
        max_lvl.unwrap_or(safety.fallback_max_level),
    )
}

// 0x2D canlı fan seviyelerini RPM'e çevirir / Decodes 0x2D live fan levels into RPM
pub fn decode_fan_levels(
    data: &[u8],
    rpm_multiplier: u32,
) -> Result<(u8, u8, u32, u32), HardwareError> {
    if data.len() < FAN_LEVEL_MIN_BYTES {
        return Err(HardwareError::InvalidPayload("0x2D payload too short".into()));
    }
    let cpu_level = data[0];
    let gpu_level = data[1];
    Ok((
        cpu_level,
        gpu_level,
        u32::from(cpu_level) * rpm_multiplier,
        u32::from(gpu_level) * rpm_multiplier,
    ))
}

// 0x26 maksimum fan durumunu okur / Decodes 0x26 max fan state bit 0
pub fn decode_max_fan(data: &[u8]) -> Result<bool, HardwareError> {
    let byte = *data
        .first()
        .ok_or_else(|| HardwareError::InvalidPayload("0x26 payload empty".into()))?;
    Ok((byte & BIT_ZERO_MASK) != 0)
}

// 0x21 GPU güç durumunu okur / Decodes 0x21 GPU power state including preserved peakTemp
pub fn decode_gpu_power(data: &[u8]) -> Result<GpuPowerState, HardwareError> {
    if data.len() < GPU_POWER_MIN_BYTES {
        return Err(HardwareError::InvalidPayload("0x21 payload too short".into()));
    }
    Ok(GpuPowerState {
        ctgp_enabled: data[0] != 0,
        ppab_level: data[1],
        d_state: data[2],
        peak_temp_celsius: data[3],
    })
}

// 0x52 GPU MUX modunu çözer / Decodes 0x52 GPU MUX mode using configured bitmask
pub fn decode_mux_mode(data: &[u8], mux_mask: u8) -> Result<MuxMode, HardwareError> {
    let raw = *data
        .first()
        .ok_or_else(|| HardwareError::InvalidPayload("0x52 payload empty".into()))?;
    let mode = match raw & mux_mask {
        0 => MuxMode::Hybrid,
        1 => MuxMode::Discrete,
        2 => MuxMode::Optimus,
        3 => MuxMode::IntegratedOnly,
        other => MuxMode::Unknown(other),
    };
    Ok(mode)
}

// 0x04 klavye arka ışığı durumunu çözer / Decodes 0x04 keyboard backlight state
pub fn decode_backlight(data: &[u8], on_byte: u8) -> Result<bool, HardwareError> {
    let byte = *data
        .first()
        .ok_or_else(|| HardwareError::InvalidPayload("0x04 payload empty".into()))?;
    Ok(byte == on_byte)
}

// 0x0F adaptör durumunu çözer / Decodes 0x0F adapter status
pub fn decode_adapter_status(data: &[u8]) -> Result<AdapterStatus, HardwareError> {
    let raw = *data
        .first()
        .ok_or_else(|| HardwareError::InvalidPayload("0x0F payload empty".into()))?;
    let status = match raw {
        1 => AdapterStatus::MeetsRequirement,
        2 => AdapterStatus::BelowRequirement,
        3 => AdapterStatus::Battery,
        other => AdapterStatus::Unknown(other),
    };
    Ok(status)
}
