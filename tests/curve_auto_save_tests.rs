use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};
use std::time::{SystemTime, UNIX_EPOCH};

use omen_rs::config::{ConfigBundle, ConfigLoader, UserSettings};
use omen_rs::model::fan_curve::{FanCurvePresetId, FanCurveSensor};
use omen_rs::model::hardware::{FanMode, SavedFanMode};
use omen_rs::model::telemetry::{
    CoexistenceProcess, CoexistenceStats, CpuTelemetry, MemoryTelemetry, MonitorSnapshot,
    PowerSource, PowerTelemetry, SystemTelemetry,
};
use omen_rs::model::watchdog::{ThermalGuardStatus, WatchdogState};
use omen_rs::ui::app_actions::dispatch_ui_actions;
use omen_rs::ui::state::{
    UiAction, UiState, WorkerCommand, WorkerEvent, WorkerHandle, WorkerSnapshot,
};

fn load_temp_bundle(tag: &str) -> (ConfigBundle, PathBuf) {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = std::env::temp_dir().join(format!("omen_rs_curve_save_{tag}_{nonce}"));
    fs::create_dir_all(&dir).expect("temp dir creates");
    let config_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    let mut bundle = ConfigLoader::load_from_dir(&config_dir).expect("config loads");
    bundle.user_settings = UserSettings::from_defaults(&bundle.app);
    bundle.config_dir = dir.clone();
    (bundle, dir)
}

fn mock_worker() -> (WorkerHandle, mpsc::Receiver<WorkerCommand>) {
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (_evt_tx, evt_rx) = mpsc::channel();
    (WorkerHandle::from_channels(cmd_tx, evt_rx, Arc::new(AtomicBool::new(false))), cmd_rx)
}

fn sample_snapshot(elevated: bool, conflict: bool) -> WorkerSnapshot {
    let processes = if conflict {
        vec![CoexistenceProcess {
            pid: 4242,
            name: "OmenCommandCenterBackground.exe".into(),
            working_set_mb: 160.0,
            is_conflict: true,
        }]
    } else {
        vec![]
    };
    let monitor = MonitorSnapshot {
        telemetry: SystemTelemetry {
            hostname: "VICTUS-TEST".into(),
            os_version: "Windows 11".into(),
            cpu: CpuTelemetry { brand: "Ryzen".into(), usage_percent: 25.0, temp_celsius: Some(62.0) },
            memory: MemoryTelemetry { used_mb: 5000.0, total_mb: 16000.0 },
            gpu: None,
            power: PowerTelemetry { source: PowerSource::Ac, battery_percent: Some(100) },
        },
        hardware: None,
        hardware_error: None,
        coexistence: CoexistenceStats::from_processes(processes),
        watchdog_state: WatchdogState::Idle,
        thermal_guard_status: ThermalGuardStatus::Monitoring,
    };
    WorkerSnapshot { monitor, history: vec![], self_ram_mb: 16.0, active_fan_mode: FanMode::Auto, elevated }
}

#[test]
fn curve_edit_auto_saves_active_profile_and_dispatches_apply_when_elevated() {
    let (bundle, dir) = load_temp_bundle("elevated_profile");
    let (worker, cmd_rx) = mock_worker();
    let mut state = UiState::new(bundle);
    state.bundle.user_settings.safe_mode = false;
    state.bundle.user_settings.confirm_ogh_override = false;
    state.ingest_event(WorkerEvent::Snapshot(Box::new(sample_snapshot(true, false))));

    let profile = state.create_fan_profile("Gece Modu").expect("create profile");
    state.fan_curve.points[2].speed_pct = 75;
    state.fan_curve.sensor = FanCurveSensor::Cpu;
    state.fan_curve.hysteresis_c = 5;

    dispatch_ui_actions(&mut state, &worker, None, vec![UiAction::CurveEdited]);

    // Aktif özel profil ve user_settings.toml anında güncellenmeli / Active profile & TOML updated
    assert_eq!(state.active_fan_profile().expect("active").curve.points[2].speed_pct, 75);
    assert_eq!(state.active_fan_profile().expect("active").curve.sensor, FanCurveSensor::Cpu);
    let reloaded = UserSettings::load_or_default(&state.bundle.user_settings_path(), &state.bundle.app)
        .expect("reload");
    assert_eq!(reloaded.saved_fan_mode, SavedFanMode::Curve);
    assert_eq!(reloaded.fan_curve.points[2].speed_pct, 75);
    let stored = reloaded.saved_fan_profiles.iter().find(|p| p.id == profile.id).expect("stored");
    assert_eq!(stored.curve.points[2].speed_pct, 75);
    assert_eq!(stored.curve.hysteresis_c, 5);

    // Donanıma ApplyFanCurve komutu hemen gönderilmeli / Worker receives ApplyFanCurve immediately
    let cmd = cmd_rx.try_recv().expect("ApplyFanCurve must be dispatched");
    assert!(matches!(cmd, WorkerCommand::ApplyFanCurve { ref curve } if curve.points[2].speed_pct == 75));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn curve_edit_when_non_elevated_or_safe_mode_auto_saves_without_error_spam() {
    let (bundle, dir) = load_temp_bundle("non_admin");
    let (worker, cmd_rx) = mock_worker();
    let mut state = UiState::new(bundle);
    state.bundle.user_settings.safe_mode = false;
    state.ingest_event(WorkerEvent::Snapshot(Box::new(sample_snapshot(false, false))));

    state.fan_curve.points[1].speed_pct = 50;
    dispatch_ui_actions(&mut state, &worker, None, vec![UiAction::CurveEdited]);

    assert!(cmd_rx.try_recv().is_err(), "non-elevated edit must not dispatch hardware write");
    assert!(state.feedback.as_ref().is_none_or(|f| !f.is_error), "must not spam error feedback");
    let reloaded = UserSettings::load_or_default(&state.bundle.user_settings_path(), &state.bundle.app)
        .expect("reload");
    assert_eq!(reloaded.fan_curve.points[1].speed_pct, 50);

    // Güvenli modda yerleşik ön ayar seçimi de hatasız kaydedilir / Safe-mode preset saves cleanly
    state.elevated = true;
    state.set_safe_mode_local(true);
    dispatch_ui_actions(&mut state, &worker, None, vec![UiAction::SelectCurvePreset(FanCurvePresetId::Gaming)]);
    assert!(cmd_rx.try_recv().is_err());
    assert!(state.feedback.as_ref().is_none_or(|f| !f.is_error));
    let reloaded2 = UserSettings::load_or_default(&state.bundle.user_settings_path(), &state.bundle.app)
        .expect("reload2");
    assert_eq!(reloaded2.fan_curve.preset, FanCurvePresetId::Gaming);
    assert_eq!(reloaded2.saved_fan_mode, SavedFanMode::Curve);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn confirm_ogh_override_still_gates_auto_apply_while_preserving_auto_saved_curve() {
    let (bundle, dir) = load_temp_bundle("ogh_gate");
    let (worker, cmd_rx) = mock_worker();
    let mut state = UiState::new(bundle);
    state.bundle.user_settings.safe_mode = false;
    state.bundle.user_settings.confirm_ogh_override = true;
    state.ingest_event(WorkerEvent::Snapshot(Box::new(sample_snapshot(true, true))));

    state.create_fan_profile("Oyun Özel").expect("create");
    state.fan_curve.points[3].speed_pct = 88;
    dispatch_ui_actions(&mut state, &worker, None, vec![UiAction::CurveEdited]);

    // Donanım yazması OGH onayı beklemeli, ancak eğri diske kaydedilmiş olmalı / Gated write, saved curve
    assert!(cmd_rx.try_recv().is_err(), "OGH confirmation must gate live write");
    assert!(matches!(state.pending_ogh_action, Some(WorkerCommand::ApplyFanCurve { .. })));
    let reloaded = UserSettings::load_or_default(&state.bundle.user_settings_path(), &state.bundle.app)
        .expect("reload");
    assert_eq!(reloaded.fan_curve.points[3].speed_pct, 88);
    assert_eq!(reloaded.saved_fan_profiles[0].curve.points[3].speed_pct, 88);

    // Kullanıcı onaylayınca ApplyFanCurve gönderilir / Confirming dispatches pending ApplyFanCurve
    dispatch_ui_actions(&mut state, &worker, None, vec![UiAction::ConfirmPendingOghAction]);
    assert!(matches!(cmd_rx.try_recv(), Ok(WorkerCommand::ApplyFanCurve { .. })));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn selecting_builtin_preset_or_saved_profile_auto_saves_and_applies_live() {
    let (bundle, dir) = load_temp_bundle("preset_and_profile");
    let (worker, cmd_rx) = mock_worker();
    let mut state = UiState::new(bundle);
    state.bundle.user_settings.safe_mode = false;
    state.bundle.user_settings.confirm_ogh_override = false;
    state.ingest_event(WorkerEvent::Snapshot(Box::new(sample_snapshot(true, false))));

    let custom = state.create_fan_profile("Sessiz Gece").expect("create");
    dispatch_ui_actions(&mut state, &worker, None, vec![UiAction::SelectCurvePreset(FanCurvePresetId::Quiet)]);
    assert!(state.active_fan_profile().is_none(), "built-in preset clears active custom profile");
    assert!(matches!(cmd_rx.try_recv(), Ok(WorkerCommand::ApplyFanCurve { ref curve }) if curve.preset == FanCurvePresetId::Quiet));

    dispatch_ui_actions(&mut state, &worker, None, vec![UiAction::SelectFanProfile(custom.id.clone())]);
    assert_eq!(state.active_fan_profile().map(|p| p.id.as_str()), Some(custom.id.as_str()));
    assert!(matches!(cmd_rx.try_recv(), Ok(WorkerCommand::ApplyFanCurve { .. })));
    let _ = fs::remove_dir_all(&dir);
}
