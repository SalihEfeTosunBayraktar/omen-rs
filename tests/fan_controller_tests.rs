use std::path::PathBuf;

use omen_rs::config::{AppConfig, ConfigLoader};
use omen_rs::hardware::mock_bios::MockBiosTransport;
use omen_rs::model::error::{HardwareError, ServiceError};
use omen_rs::model::hardware::{FanMode, GpuPowerPreset, ThermalPolicyVersion, ThermalProfile};
use omen_rs::service::FanController;

fn fast_config() -> AppConfig {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    let mut cfg = ConfigLoader::load_from_dir(&dir)
        .expect("config should load")
        .app;
    cfg.watchdog.step_delay_ms = 0;
    cfg
}

#[test]
fn passive_discovery_reads_hardware_without_triggering_0x10() {
    let cfg = fast_config();
    let trigger_cmd = cfg.wmi.command_types.get_fan_count_trigger;
    let mock = MockBiosTransport::victus_8c9c(&cfg, 1);
    let mut ctrl = FanController::new(mock, cfg, true);

    let snap = ctrl.discover_hardware().expect("discovery should succeed");
    assert_eq!(ctrl.policy_version(), ThermalPolicyVersion::V1);
    assert_eq!(snap.fan_count, 2);
    assert_eq!(snap.cpu_fan_rpm, Some(2400));
    assert_eq!(snap.gpu_fan_rpm, Some(2600));
    assert!(ctrl
        .bios()
        .recorded_calls()
        .iter()
        .all(|c| c.cmd_type != trigger_cmd));
}

#[test]
fn non_elevated_discovery_returns_access_denied() {
    let cfg = fast_config();
    let mock = MockBiosTransport::new(false);
    let mut ctrl = FanController::new(mock, cfg, true);
    let err = ctrl.discover_hardware().unwrap_err();
    assert!(matches!(err, HardwareError::AccessDenied(_)));
}

#[test]
fn safe_mode_blocks_all_write_operations() {
    let cfg = fast_config();
    let mock = MockBiosTransport::victus_8c9c(&cfg, 1);
    let mut ctrl = FanController::new(mock, cfg, true);

    assert_eq!(
        ctrl.set_thermal_profile(ThermalProfile::Performance, false),
        Err(ServiceError::SafeModeBlocked)
    );
    assert_eq!(
        ctrl.set_manual_fan_levels(30, 30),
        Err(ServiceError::SafeModeBlocked)
    );
    assert_eq!(
        ctrl.set_max_fan(true, None),
        Err(ServiceError::SafeModeBlocked)
    );
    assert_eq!(
        ctrl.set_gpu_power_preset(GpuPowerPreset::Performance),
        Err(ServiceError::SafeModeBlocked)
    );
    assert!(ctrl.bios().recorded_calls().is_empty());
}

#[test]
fn rejects_forbidden_fan_levels_1_through_17_and_out_of_table_bounds() {
    let cfg = fast_config();
    let mock = MockBiosTransport::victus_8c9c(&cfg, 1);
    let mut ctrl = FanController::new(mock, cfg, false);
    ctrl.discover_hardware().expect("discover table 20..=58");

    assert!(ctrl.validate_fan_level(0).is_ok());
    for forbidden in 1..=17 {
        assert!(matches!(
            ctrl.validate_fan_level(forbidden),
            Err(ServiceError::InvalidFanLevel { level, .. }) if level == forbidden
        ));
    }
    assert!(ctrl.validate_fan_level(19).is_err());
    assert!(ctrl.validate_fan_level(20).is_ok());
    assert!(ctrl.validate_fan_level(58).is_ok());
    assert!(ctrl.validate_fan_level(59).is_err());

    // Karma (0, 30) veya (30, 0) manuel fan seviyeleri reddedilir / Mixed auto+manual levels rejected
    assert!(matches!(
        ctrl.set_manual_fan_levels(0, 30),
        Err(ServiceError::InvalidFanLevel { .. })
    ));
    assert!(matches!(
        ctrl.set_manual_fan_levels(30, 0),
        Err(ServiceError::InvalidFanLevel { .. })
    ));
}

#[test]
fn max_fan_to_auto_preserves_airflow_and_hands_control_to_bios_without_0x10() {
    let cfg = fast_config();
    let types = cfg.wmi.command_types.clone();
    let mock = MockBiosTransport::victus_8c9c(&cfg, 1);
    let mut ctrl = FanController::new(mock, cfg, false);
    ctrl.discover_hardware().unwrap();
    let (_, max_level) = ctrl.active_fan_bounds();
    ctrl.set_max_fan(true, None).unwrap();
    assert_eq!(ctrl.active_mode(), FanMode::MaxFan);

    ctrl.bios().clear_calls();
    ctrl.set_max_fan(false, Some((ThermalProfile::Balanced, false)))
        .unwrap();
    assert_eq!(ctrl.active_mode(), FanMode::Auto);

    let calls = ctrl.bios().recorded_calls();
    assert_eq!(calls.len(), 3);
    assert_eq!((calls[0].cmd_type, calls[0].payload[0]), (types.set_max_fan, 0));
    assert_eq!(calls[1].cmd_type, types.set_fan_level);
    assert_eq!(&calls[1].payload[0..2], &[max_level, max_level]);
    assert_eq!(calls[2].cmd_type, types.set_fan_mode);
    assert_eq!(calls[2].payload, vec![0xFF, 0x30, 1, 0]);
    assert!(calls.iter().all(|c| c.cmd_type != types.get_fan_count_trigger));
}

#[test]
fn manual_and_curve_transitions_toggle_bios_control_and_never_send_zero_rpm_on_auto() {
    let cfg = fast_config();
    let types = cfg.wmi.command_types.clone();
    let mock = MockBiosTransport::victus_8c9c(&cfg, 1);
    let mut ctrl = FanController::new(mock, cfg, false);
    ctrl.discover_hardware().unwrap();

    // Auto -> Manual: önce 0x1A fanControlByBios=0, ardından 0x10 ve 0x2E / Auto -> Manual sequence
    ctrl.bios().clear_calls();
    ctrl.set_manual_fan_levels(30, 32).unwrap();
    let enter_calls = ctrl.bios().recorded_calls();
    assert_eq!(enter_calls.len(), 3);
    assert_eq!((enter_calls[0].cmd_type, &enter_calls[0].payload[..]), (types.set_fan_mode, &[0xFF, 0x30, 0, 0][..]));
    assert_eq!(enter_calls[1].cmd_type, types.get_fan_count_trigger);
    assert_eq!((enter_calls[2].cmd_type, &enter_calls[2].payload[0..2]), (types.set_fan_level, &[30, 32][..]));

    // Manual -> Auto: yalnız 0x1A fanControlByBios=1; asla 0x2E {0,0} veya 0x10 yok / Safe BIOS Auto handback
    ctrl.bios().clear_calls();
    ctrl.restore_auto_mode(None).unwrap();
    assert_eq!(ctrl.active_mode(), FanMode::Auto);
    let auto_calls = ctrl.bios().recorded_calls();
    assert_eq!(auto_calls.len(), 1);
    assert_eq!(auto_calls[0].cmd_type, types.set_fan_mode);
    assert_eq!(auto_calls[0].payload, vec![0xFF, 0x30, 1, 0]);

    // set_manual_fan_levels(0, 0) da asla 0x2E {0,0} göndermemeli / (0, 0) delegates to BIOS Auto
    ctrl.set_curve_fan_level(36).unwrap();
    ctrl.bios().clear_calls();
    ctrl.set_manual_fan_levels(0, 0).unwrap();
    let zero_calls = ctrl.bios().recorded_calls();
    assert_eq!(zero_calls.len(), 1);
    assert_eq!(zero_calls[0].cmd_type, types.set_fan_mode);
    assert_eq!(zero_calls[0].payload[2], 1);
}

#[test]
fn max_fan_to_manual_transitions_with_live_airflow() {
    let cfg = fast_config();
    let types = cfg.wmi.command_types.clone();
    let mock = MockBiosTransport::victus_8c9c(&cfg, 1);
    let mut ctrl = FanController::new(mock, cfg, false);
    ctrl.discover_hardware().unwrap();
    ctrl.set_max_fan(true, None).unwrap();
    ctrl.bios().clear_calls();

    ctrl.set_manual_fan_levels(40, 42).unwrap();
    let calls = ctrl.bios().recorded_calls();
    assert_eq!(calls.len(), 3);
    assert_eq!((calls[0].cmd_type, calls[0].payload[0]), (types.set_max_fan, 0));
    assert_eq!(calls[1].cmd_type, types.get_fan_count_trigger);
    assert_eq!((calls[2].cmd_type, &calls[2].payload[0..2]), (types.set_fan_level, &[40, 42][..]));
}

#[test]
fn selects_v0_and_v1_thermal_policy_bytes_and_preserves_gpu_peak_temp() {
    let cfg = fast_config();
    let v0_mock = MockBiosTransport::victus_8c9c(&cfg, 0);
    let mut v0_ctrl = FanController::new(v0_mock, cfg.clone(), false);
    v0_ctrl.discover_hardware().unwrap();
    v0_ctrl.bios().clear_calls();
    v0_ctrl
        .set_thermal_profile(ThermalProfile::Performance, false)
        .unwrap();
    assert_eq!(v0_ctrl.bios().recorded_calls()[0].payload, vec![0xFF, 0x01, 1, 0]);

    let v1_mock = MockBiosTransport::victus_8c9c(&cfg, 1);
    let mut v1_ctrl = FanController::new(v1_mock, cfg.clone(), false);
    v1_ctrl.discover_hardware().unwrap();
    v1_ctrl.bios().clear_calls();
    v1_ctrl.set_thermal_profile(ThermalProfile::Cool, false).unwrap();
    assert_eq!(v1_ctrl.bios().recorded_calls()[0].payload, vec![0xFF, 0x50, 1, 0]);

    // Manuel modda 0x1A fanControlByBios=0 olmalı / Manual mode keeps fanControlByBios=0 on profile change
    v1_ctrl.set_manual_fan_levels(30, 30).unwrap();
    v1_ctrl.bios().clear_calls();
    v1_ctrl.set_thermal_profile(ThermalProfile::Performance, false).unwrap();
    assert_eq!(v1_ctrl.bios().recorded_calls()[0].payload, vec![0xFF, 0x31, 0, 0]);

    v1_ctrl.bios().clear_calls();
    v1_ctrl
        .set_gpu_power_preset(GpuPowerPreset::Performance)
        .unwrap();
    let gpu_calls = v1_ctrl.bios().recorded_calls();
    assert_eq!(gpu_calls.len(), 2);
    assert_eq!(gpu_calls[0].cmd_type, cfg.wmi.command_types.get_gpu_power);
    assert_eq!(gpu_calls[1].cmd_type, cfg.wmi.command_types.set_gpu_power);
    assert_eq!(gpu_calls[1].payload, vec![1, 1, 1, 87]);
}
