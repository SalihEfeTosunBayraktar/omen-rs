use std::path::PathBuf;
use std::time::{Duration, Instant};

use omen_rs::config::{AppConfig, ConfigLoader};
use omen_rs::hardware::mock_bios::MockBiosTransport;
use omen_rs::model::watchdog::{WatchdogState, WatchdogTickOutcome};
use omen_rs::service::{EcWatchdog, FanController};

fn fast_config() -> AppConfig {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    let mut cfg = ConfigLoader::load_from_dir(&dir)
        .expect("config should load")
        .app;
    cfg.watchdog.step_delay_ms = 0;
    cfg
}

#[test]
fn watchdog_never_fires_in_auto_mode() {
    let cfg = fast_config();
    let mock = MockBiosTransport::victus_8c9c(&cfg, 1);
    let mut watchdog = EcWatchdog::new(&cfg.watchdog);
    let ctrl = FanController::new(mock, cfg, false);

    let start = Instant::now();
    assert_eq!(watchdog.status(ctrl.active_mode(), start), WatchdogState::Idle);
    let outcome = watchdog
        .tick(&ctrl, start + Duration::from_secs(120))
        .expect("tick in auto should succeed");
    assert_eq!(outcome, WatchdogTickOutcome::Skipped);
    assert!(ctrl.bios().recorded_calls().is_empty());
}

#[test]
fn watchdog_fires_0x10_and_0x2e_every_45s_in_manual_mode() {
    let cfg = fast_config();
    let types = cfg.wmi.command_types.clone();
    let mock = MockBiosTransport::victus_8c9c(&cfg, 1);
    let mut watchdog = EcWatchdog::new(&cfg.watchdog);
    let mut ctrl = FanController::new(mock, cfg, false);

    ctrl.discover_hardware().unwrap();
    ctrl.set_manual_fan_levels(32, 34).unwrap();
    let t0 = Instant::now();
    watchdog.notify_mode_changed(ctrl.active_mode(), t0);
    ctrl.bios().clear_calls();

    let early = watchdog.tick(&ctrl, t0 + Duration::from_secs(44)).unwrap();
    assert_eq!(early, WatchdogTickOutcome::Skipped);
    assert_eq!(
        watchdog.status(ctrl.active_mode(), t0 + Duration::from_secs(44)),
        WatchdogState::Active { next_pulse_secs: 1 }
    );

    let due = watchdog.tick(&ctrl, t0 + Duration::from_secs(45)).unwrap();
    assert_eq!(due, WatchdogTickOutcome::PulseSent);
    let calls = ctrl.bios().recorded_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].cmd_type, types.get_fan_count_trigger);
    assert_eq!(calls[1].cmd_type, types.set_fan_level);
    assert_eq!(&calls[1].payload[0..2], &[32, 34]);
}

#[test]
fn watchdog_fires_0x10_and_0x27_in_max_fan_and_honors_pause() {
    let cfg = fast_config();
    let types = cfg.wmi.command_types.clone();
    let mock = MockBiosTransport::victus_8c9c(&cfg, 1);
    let mut watchdog = EcWatchdog::new(&cfg.watchdog);
    let mut ctrl = FanController::new(mock, cfg, false);

    ctrl.set_max_fan(true, None).unwrap();
    let t0 = Instant::now();
    watchdog.notify_mode_changed(ctrl.active_mode(), t0);
    ctrl.bios().clear_calls();

    watchdog.pause();
    assert_eq!(
        watchdog.status(ctrl.active_mode(), t0 + Duration::from_secs(60)),
        WatchdogState::Paused
    );
    assert_eq!(
        watchdog.tick(&ctrl, t0 + Duration::from_secs(60)).unwrap(),
        WatchdogTickOutcome::Skipped
    );

    watchdog.resume();
    assert_eq!(
        watchdog.force_resync(&ctrl, t0 + Duration::from_secs(61)).unwrap(),
        WatchdogTickOutcome::PulseSent
    );
    let calls = ctrl.bios().recorded_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].cmd_type, types.get_fan_count_trigger);
    assert_eq!(calls[1].cmd_type, types.set_max_fan);
    assert_eq!(calls[1].payload[0], 1);
}
