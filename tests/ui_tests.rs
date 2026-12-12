use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use omen_rs::config::{ConfigBundle, ConfigLoader, UserSettings};
use omen_rs::model::hardware::{FanMode, FanTable, HardwareSnapshot, ThermalProfile};
use omen_rs::model::telemetry::{
    CoexistenceProcess, CoexistenceStats, CpuTelemetry, MemoryTelemetry, MonitorSnapshot,
    PowerSource, PowerTelemetry, SystemTelemetry, TelemetrySample,
};
use omen_rs::model::watchdog::{ThermalGuardStatus, WatchdogState};
use omen_rs::ui::state::{
    measure_self_ram_mb, NavTab, UiAction, UiState, WorkerCommand, WorkerEvent, WorkerSnapshot,
};

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn load_bundle() -> ConfigBundle {
    let mut bundle =
        ConfigLoader::load_from_dir(&manifest_dir().join("config")).expect("config should load");
    // Yerel user_settings.toml durumundan bağımsız deterministik test / Hermetic defaults
    bundle.user_settings = UserSettings::from_defaults(&bundle.app);
    bundle
}

fn sample_hardware() -> HardwareSnapshot {
    HardwareSnapshot {
        elevated: true,
        design_data: None,
        fan_count: 2,
        fan_table: Some(FanTable {
            fan_count: 2,
            entries: vec![],
            min_level: 20,
            max_level: 52,
        }),
        cpu_fan_level: Some(24),
        gpu_fan_level: Some(24),
        cpu_fan_rpm: Some(2400),
        gpu_fan_rpm: Some(2400),
        max_fan_active: Some(false),
        gpu_power: None,
        mux_mode: None,
        backlight_on: Some(true),
        adapter_status: None,
    }
}

fn sample_telemetry() -> SystemTelemetry {
    SystemTelemetry {
        hostname: "VICTUS-UI-TEST".into(),
        os_version: "Windows 11".into(),
        cpu: CpuTelemetry {
            brand: "AMD Ryzen 7".into(),
            usage_percent: 33.0,
            temp_celsius: Some(61.0),
        },
        memory: MemoryTelemetry { used_mb: 8000.0, total_mb: 16000.0 },
        gpu: None,
        power: PowerTelemetry { source: PowerSource::Ac, battery_percent: Some(95) },
    }
}

fn sample_worker_snapshot(conflict: bool) -> WorkerSnapshot {
    let processes = if conflict {
        vec![CoexistenceProcess {
            pid: 9001,
            name: "OmenCommandCenterBackground.exe".into(),
            working_set_mb: 220.0,
            is_conflict: true,
        }]
    } else {
        vec![]
    };
    let monitor = MonitorSnapshot {
        telemetry: sample_telemetry(),
        hardware: Some(sample_hardware()),
        hardware_error: None,
        coexistence: CoexistenceStats {
            processes,
            total_ram_mb: if conflict { 220.0 } else { 0.0 },
            conflict_detected: conflict,
        },
        watchdog_state: WatchdogState::Idle,
        thermal_guard_status: ThermalGuardStatus::Monitoring,
    };
    WorkerSnapshot {
        monitor,
        history: vec![TelemetrySample {
            timestamp_secs: 100,
            cpu_usage_percent: 33.0,
            cpu_temp_celsius: Some(61.0),
            gpu_temp_celsius: None,
            gpu_util_percent: None,
            cpu_fan_rpm: Some(2400),
            gpu_fan_rpm: Some(2400),
        }],
        self_ram_mb: 19.5,
        active_fan_mode: FanMode::Auto,
        elevated: true,
    }
}

#[test]
fn ui_state_transitions_and_safe_mode_guard() {
    let mut state = UiState::new(load_bundle());
    assert_eq!(state.active_tab, NavTab::Dashboard);
    assert_eq!(state.active_theme_id(), "omen_crimson");
    assert!(state.is_dark());
    assert!(!state.is_safe_mode());
    state.set_safe_mode_local(true);
    assert!(state.is_safe_mode());

    state.set_tab(NavTab::Thermal);
    assert_eq!(state.active_tab, NavTab::Thermal);

    state.set_language("en");
    assert_eq!(state.language(), "en");
    assert_eq!(state.text("nav.dashboard"), "Overview");

    let blocked = state.try_translate_write(&UiAction::ApplyThermalProfile(
        ThermalProfile::Performance,
    ));
    assert!(blocked.is_none());
    assert_eq!(
        state.feedback.as_ref().map(|f| f.message_key.as_str()),
        Some("error.safe_mode_blocked")
    );

    state.bundle.user_settings.safe_mode = false;
    let allowed = state.try_translate_write(&UiAction::ApplyThermalProfile(
        ThermalProfile::Performance,
    ));
    assert_eq!(
        allowed,
        Some(WorkerCommand::SetThermalProfile(ThermalProfile::Performance))
    );
}

#[test]
fn theme_cycling_and_legacy_aliases_work_across_all_five_themes() {
    let mut state = UiState::new(load_bundle());
    let cycle_expected = [
        ("victus_midnight", true),
        ("cyber_violet", true),
        ("emerald_stealth", true),
        ("daylight_light", false),
        ("omen_crimson", true),
    ];
    for (expected_id, expected_dark) in cycle_expected {
        state.toggle_theme();
        assert_eq!(state.active_theme_id(), expected_id);
        assert_eq!(state.is_dark(), expected_dark);
        assert!(state.theme_dirty);
    }
    state.set_theme("light");
    assert_eq!(state.active_theme_id(), "daylight_light");
    assert!(!state.is_dark());
    state.set_theme("dark");
    assert_eq!(state.active_theme_id(), "victus_midnight");
    assert!(state.is_dark());
}

#[test]
fn confirm_ogh_override_gates_writes_until_confirmed_or_cancelled() {
    let mut state = UiState::new(load_bundle());
    state.bundle.user_settings.safe_mode = false;
    state.bundle.user_settings.confirm_ogh_override = true;
    state.ingest_event(WorkerEvent::Snapshot(Box::new(sample_worker_snapshot(true))));

    // OGH çakışması etkinken yazma bekletilmeli / Write must be gated when OGH conflict active
    let gated = state.try_translate_write(&UiAction::ApplyFanManual {
        cpu_level: 32,
        gpu_level: 34,
    });
    assert!(gated.is_none());
    assert_eq!(
        state.pending_ogh_action,
        Some(WorkerCommand::SetFanManual { cpu_level: 32, gpu_level: 34 })
    );

    state.cancel_pending_ogh_action();
    assert!(state.pending_ogh_action.is_none());

    let gated_again = state.try_translate_write(&UiAction::SetMaxFan(true));
    assert!(gated_again.is_none());
    let released = state.confirm_pending_ogh_action();
    assert_eq!(
        released,
        Some(WorkerCommand::SetMaxFan { enabled: true, restore_profile: None })
    );
    assert!(state.pending_ogh_action.is_none());
}

#[test]
fn ui_state_ingests_snapshot_and_persists_settings_round_trip() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp_dir = std::env::temp_dir().join(format!("omen_rs_ui_state_{nonce}"));
    fs::create_dir_all(&temp_dir).expect("temp dir should create");

    let mut bundle = load_bundle();
    bundle.config_dir = temp_dir.clone();
    let mut state = UiState::new(bundle);

    state.ingest_event(WorkerEvent::Snapshot(Box::new(sample_worker_snapshot(false))));
    assert!(state.elevated);
    assert_eq!(state.self_ram_mb, 19.5);
    assert_eq!(state.fan_bounds(), (20, 52));
    assert!(state.manual_cpu_level >= 20);

    state.draft_settings.theme = "light".into();
    state.draft_settings.language = "en".into();
    state.draft_settings.refresh_ms = 1500;
    let saved_ms = state.save_draft_settings().expect("save should succeed");
    assert_eq!(saved_ms, 1500);
    assert!(state.bundle.user_settings_path().is_file());

    let reset_ms = state.reset_settings_to_defaults().expect("reset should succeed");
    assert_eq!(reset_ms, state.bundle.app.defaults.refresh_ms);
    assert_eq!(state.language(), state.bundle.app.defaults.language);

    let ram = measure_self_ram_mb(state.bundle.app.coexistence.bytes_per_mb);
    assert!(ram > 0.0, "current process working set should be positive");

    let _ = fs::remove_dir_all(&temp_dir);
}
