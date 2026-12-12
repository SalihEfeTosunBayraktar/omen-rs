use std::path::PathBuf;

use omen_rs::config::ConfigLoader;
use omen_rs::hardware::thermal_wmi::convert_thermal_zone_celsius;
use omen_rs::hardware::wmi_codec::{
    decode_adapter_status, decode_backlight, decode_fan_count_from_types, decode_fan_levels,
    decode_fan_table, decode_gpu_power, decode_max_fan, decode_mux_mode,
    decode_system_design_data, map_return_code, pad_input_payload,
};
use omen_rs::model::error::HardwareError;
use omen_rs::model::hardware::{AdapterStatus, MuxMode, ThermalPolicyVersion};

fn load_app_config() -> omen_rs::config::AppConfig {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    ConfigLoader::load_from_dir(&dir)
        .expect("config should load")
        .app
}

#[test]
fn pads_short_input_payload_to_minimum_four_bytes() {
    assert_eq!(pad_input_payload(&[], 4), vec![0, 0, 0, 0]);
    assert_eq!(pad_input_payload(&[1, 2], 4), vec![1, 2, 0, 0]);
    assert_eq!(pad_input_payload(&[1, 2, 3, 4, 5], 4), vec![1, 2, 3, 4, 5]);
}

#[test]
fn maps_bios_return_codes() {
    let cfg = load_app_config();
    assert!(map_return_code(0, &cfg.wmi.return_codes).is_ok());
    let err = map_return_code(4, &cfg.wmi.return_codes).unwrap_err();
    assert!(matches!(
        err,
        HardwareError::BiosReturnCode { code: 4, .. }
    ));
}

#[test]
fn decodes_system_design_data_policy_versions() {
    let v0 = decode_system_design_data(&[1, 0, 0, 0, 1, 80, 0, 3, 140]).unwrap();
    assert_eq!(v0.thermal_policy, ThermalPolicyVersion::V0);
    let v1 = decode_system_design_data(&[1, 0, 0, 1, 1, 80, 0, 3, 140]).unwrap();
    assert_eq!(v1.thermal_policy, ThermalPolicyVersion::V1);
    assert!(decode_system_design_data(&[0, 1, 2]).is_err());
}

#[test]
fn decodes_fan_types_and_fan_table_bounds() {
    let cfg = load_app_config();
    assert_eq!(decode_fan_count_from_types(&[0x21], 2), 2);
    assert_eq!(decode_fan_count_from_types(&[0x01], 2), 1);
    assert_eq!(decode_fan_count_from_types(&[], 2), 2);

    // 10 ve 15 yasaklı aralıkta olduğundan min_level=20 olmalı / Forbidden levels ignored
    let raw = vec![2, 3, 10, 15, 20, 20, 24, 30, 52, 55, 48, 0, 0, 0];
    let table = decode_fan_table(&raw, &cfg.fan_safety).unwrap();
    assert_eq!(table.fan_count, 2);
    assert_eq!(table.entries.len(), 3);
    assert_eq!(table.min_level, 20);
    assert_eq!(table.max_level, 55);
}

#[test]
fn decodes_live_sensors_and_thermal_zone_units() {
    let cfg = load_app_config();
    assert_eq!(decode_fan_levels(&[24, 28], 100).unwrap(), (24, 28, 2400, 2800));
    assert!(decode_max_fan(&[1]).unwrap());
    assert!(!decode_max_fan(&[0]).unwrap());

    let gpu = decode_gpu_power(&[1, 1, 1, 87]).unwrap();
    assert!(gpu.ctgp_enabled);
    assert_eq!(gpu.peak_temp_celsius, 87);

    assert_eq!(decode_mux_mode(&[0x81], cfg.wmi.mux_mask).unwrap(), MuxMode::Discrete);
    assert!(decode_backlight(&[cfg.wmi.backlight_on], cfg.wmi.backlight_on).unwrap());
    assert_eq!(decode_adapter_status(&[1]).unwrap(), AdapterStatus::MeetsRequirement);

    let c_kelvin = convert_thermal_zone_celsius(332, &cfg.wmi).unwrap();
    let c_deci = convert_thermal_zone_celsius(3322, &cfg.wmi).unwrap();
    assert!((c_kelvin - 58.85).abs() < 0.1);
    assert!((c_deci - 59.05).abs() < 0.1);
    assert!(convert_thermal_zone_celsius(0, &cfg.wmi).is_none());
}
