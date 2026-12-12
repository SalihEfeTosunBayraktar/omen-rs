use std::fs;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use omen_rs::config::{AppConfig, ConfigBundle, ConfigLoader, UserSettings};
use omen_rs::hardware::mock_bios::{MockBiosTransport, MockCoexistenceDetector};
use omen_rs::hardware::TelemetryProvider;
use omen_rs::model::fan_curve::{FanCurveConfig, FanCurvePoint, FanCurvePresetId, FanCurveSensor};
use omen_rs::model::hardware::FanMode;
use omen_rs::model::telemetry::{
    CoexistenceProcess, CoexistenceStats, CpuTelemetry, MemoryTelemetry, MonitorSnapshot,
    PowerSource, PowerTelemetry, SystemTelemetry,
};
use omen_rs::model::watchdog::{ThermalGuardStatus, WatchdogState};
use omen_rs::service::curve_evaluator::{
    adjust_point_monotonic, evaluate_speed_pct, is_zero_rpm_allowed, map_pct_to_fan_level,
    sanitize_monotonic, CurveEvaluator,
};
use omen_rs::service::MonitorService;
use omen_rs::ui::state::{UiAction, UiState, WorkerCommand, WorkerEvent, WorkerSnapshot};
use omen_rs::ui::worker::WorkerRunner;

struct SharedTelemetry(Arc<Mutex<SystemTelemetry>>);

impl TelemetryProvider for SharedTelemetry {
    fn collect_telemetry(&mut self) -> SystemTelemetry {
        self.0.lock().expect("telemetry mutex").clone()
    }
}

fn load_bundle() -> ConfigBundle {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    ConfigLoader::load_from_dir(&dir).expect("config should load")
}

fn sample_telemetry(cpu_temp: f32) -> SystemTelemetry {
    SystemTelemetry {
        hostname: "VICTUS-CURVE".into(),
        os_version: "Windows 11".into(),
        cpu: CpuTelemetry { brand: "Ryzen 7".into(), usage_percent: 30.0, temp_celsius: Some(cpu_temp) },
        memory: MemoryTelemetry { used_mb: 6000.0, total_mb: 16000.0 },
        gpu: None,
        power: PowerTelemetry { source: PowerSource::Ac, battery_percent: Some(100) },
    }
}

type TestCurveRunner = WorkerRunner<MockBiosTransport, SharedTelemetry, MockCoexistenceDetector>;

fn build_curve_runner(
    cfg: &AppConfig,
    temp_c: f32,
) -> (TestCurveRunner, Arc<Mutex<SystemTelemetry>>, mpsc::Receiver<WorkerEvent>) {
    let bios = MockBiosTransport::victus_8c9c(cfg, 1);
    let shared = Arc::new(Mutex::new(sample_telemetry(temp_c)));
    let telemetry = SharedTelemetry(Arc::clone(&shared));
    let coexistence = MockCoexistenceDetector {
        stats: CoexistenceStats { processes: vec![], total_ram_mb: 0.0, conflict_detected: false },
    };
    let service = MonitorService::new(bios, telemetry, coexistence, cfg.clone(), false);
    let (tx, rx) = mpsc::channel();
    let runner = WorkerRunner::new_with_service(service, cfg.clone(), 1000, tx, None);
    (runner, shared, rx)
}

#[test]
fn presets_load_from_app_toml_and_persist_round_trip() {
    let bundle = load_bundle();
    assert_eq!(bundle.app.fan_curve.presets.quiet.len(), 6);
    assert_eq!(bundle.app.fan_curve.presets.balanced.len(), 6);
    assert_eq!(bundle.app.fan_curve.presets.gaming.len(), 6);

    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let legacy_path = std::env::temp_dir().join(format!("omen_rs_legacy_{nonce}.toml"));
    let legacy_toml = "theme = \"dark\"\nsafe_mode = true\nrefresh_ms = 1000\nlanguage = \"tr\"\nconfirm_ogh_override = false\n";
    fs::write(&legacy_path, legacy_toml).expect("write legacy");
    let loaded_legacy = UserSettings::load_or_default(&legacy_path, &bundle.app).expect("load legacy");
    assert_eq!(loaded_legacy.fan_curve.points, bundle.app.fan_curve.presets.balanced);

    let mut custom = loaded_legacy;
    custom.fan_curve.preset = FanCurvePresetId::Custom;
    custom.fan_curve.hysteresis_c = 5;
    custom.fan_curve.sensor = FanCurveSensor::Gpu;
    custom.fan_curve.points[2].speed_pct = 60;
    custom.save(&legacy_path, &bundle.app).expect("save custom");
    let reloaded = UserSettings::load_or_default(&legacy_path, &bundle.app).expect("reload custom");
    let _ = fs::remove_file(&legacy_path);
    assert_eq!(reloaded.fan_curve, custom.fan_curve);
}

#[test]
fn linear_interpolation_handles_below_mid_and_above_bounds() {
    let curve = FanCurveConfig {
        points: vec![
            FanCurvePoint { temp_c: 40, speed_pct: 20 },
            FanCurvePoint { temp_c: 60, speed_pct: 60 },
            FanCurvePoint { temp_c: 80, speed_pct: 100 },
        ],
        hysteresis_c: 3,
        sensor: FanCurveSensor::MaxCpuGpu,
        preset: FanCurvePresetId::Custom,
    };
    assert_eq!(evaluate_speed_pct(&curve, 25.0), 20);
    assert_eq!(evaluate_speed_pct(&curve, 40.0), 20);
    assert_eq!(evaluate_speed_pct(&curve, 50.0), 40);
    assert_eq!(evaluate_speed_pct(&curve, 70.0), 80);
    assert_eq!(evaluate_speed_pct(&curve, 95.0), 100);
}

#[test]
fn percentage_mapping_never_produces_forbidden_8c9c_levels() {
    let bundle = load_bundle();
    let safety = &bundle.app.fan_safety;
    // 0% yalnızca soğuk eşik altında (< 45°C) 0 RPM döner; sıcak veya bilinmiyorsa min_level / Zero-RPM guard
    assert!(is_zero_rpm_allowed(Some(44.9), safety.zero_rpm_max_temp_c));
    assert!(!is_zero_rpm_allowed(Some(45.0), safety.zero_rpm_max_temp_c));
    assert!(!is_zero_rpm_allowed(None, safety.zero_rpm_max_temp_c));
    assert_eq!(map_pct_to_fan_level(0, 20, 52, safety.auto_level, true), 0);
    assert_eq!(map_pct_to_fan_level(0, 20, 52, safety.auto_level, false), 20);
    for pct in 1..=100 {
        let lvl = map_pct_to_fan_level(pct, 20, 52, safety.auto_level, false);
        assert!((20..=52).contains(&lvl), "pct {pct} mapped outside table: {lvl}");
        assert!(
            !(safety.forbidden_min_level..=safety.forbidden_max_level).contains(&lvl),
            "pct {pct} entered forbidden 8C9C range: {lvl}"
        );
    }
    assert_eq!(map_pct_to_fan_level(1, 20, 52, safety.auto_level, false), 20);
    assert_eq!(map_pct_to_fan_level(100, 20, 52, safety.auto_level, false), 52);
}

#[test]
fn monotonic_clamping_pushes_higher_and_pulls_lower_neighbors() {
    let bundle = load_bundle();
    let mut pts = bundle.app.fan_curve.presets.balanced.clone();
    adjust_point_monotonic(&mut pts, 1, 75, 0, 100);
    assert_eq!(pts[1].speed_pct, 75);
    assert!(pts[2].speed_pct >= 75 && pts[3].speed_pct >= 75);

    adjust_point_monotonic(&mut pts, 4, 30, 0, 100);
    for (idx, pt) in pts.iter().enumerate().take(5) {
        assert!(pt.speed_pct <= 30, "lower neighbor {idx} should pull down");
    }

    let messy = vec![
        FanCurvePoint { temp_c: 80, speed_pct: 40 },
        FanCurvePoint { temp_c: 50, speed_pct: 60 },
        FanCurvePoint { temp_c: 50, speed_pct: 70 },
    ];
    let clean = sanitize_monotonic(&messy, &bundle.app.fan_curve);
    assert_eq!(clean.len(), 2);
    assert!(clean[0].temp_c < clean[1].temp_c);
    assert!(clean[0].speed_pct <= clean[1].speed_pct);
}

#[test]
fn hysteresis_ramps_up_immediately_and_delays_step_down() {
    let bundle = load_bundle();
    let mut curve = bundle.app.fan_curve.default_curve();
    curve.hysteresis_c = 4;
    let mut eval = CurveEvaluator::new();

    let zero_max = bundle.app.fan_safety.zero_rpm_max_temp_c;
    let lvl_60 = eval.evaluate_next_level(&curve, 60.0, (20, 52), 0, zero_max);
    let lvl_75 = eval.evaluate_next_level(&curve, 75.0, (20, 52), 0, zero_max);
    assert!(lvl_75 > lvl_60, "must ramp up immediately");

    // 72°C yalnızca 3°C soğuma (< 4°C histerezis) olduğundan hız düşmemeli / Holds within band
    let hold_72 = eval.evaluate_next_level(&curve, 72.0, (20, 52), 0, zero_max);
    assert_eq!(hold_72, lvl_75);

    // 71°C tam 4°C soğuma (>= histerezis) olduğundan adım aşağı inmeli / Steps down at threshold
    let drop_71 = eval.evaluate_next_level(&curve, 71.0, (20, 52), 0, zero_max);
    assert!(drop_71 < lvl_75, "must step down once cooled by hysteresis_c");
}

#[test]
fn worker_curve_ticks_keepalive_and_shutdown_two_step_restore() {
    let mut cfg = load_bundle().app;
    cfg.watchdog.step_delay_ms = 0;
    let types = cfg.wmi.command_types.clone();
    let (mut runner, shared_temp, _rx) = build_curve_runner(&cfg, 50.0);
    let t0 = Instant::now();

    runner.handle_command_at(WorkerCommand::ApplyFanCurve { curve: cfg.fan_curve.default_curve() }, t0);
    let FanMode::Curve { cpu_level: lvl_50, .. } = runner.service().controller().active_mode() else {
        panic!("expected FanMode::Curve");
    };
    assert!(lvl_50 >= cfg.fan_safety.fallback_min_level);

    // Sıcaklık yükselince tick_at 0x2E seviyesini artırmalı / Temp rise updates 0x2E on tick
    shared_temp.lock().expect("lock").cpu.temp_celsius = Some(80.0);
    runner.service().controller().bios().clear_calls();
    runner.tick_at(t0 + Duration::from_secs(2));
    let FanMode::Curve { cpu_level: lvl_80, .. } = runner.service().controller().active_mode() else {
        panic!("expected FanMode::Curve after tick");
    };
    assert!(lvl_80 > lvl_50);

    // 45s sonra EC canlı tutma nabzı (0x10 + 0x2E) gönderilmeli / 45s EC keep-alive pulse fires
    runner.service().controller().bios().clear_calls();
    runner.tick_at(t0 + Duration::from_secs(50));
    let keepalive_calls = runner.service().controller().bios().recorded_calls();
    assert!(keepalive_calls.iter().any(|c| c.cmd_type == types.get_fan_count_trigger));
    assert!(keepalive_calls.iter().any(|c| c.cmd_type == types.set_fan_level));

    // Kapanışta 0x2E {0,0} olmadan yalnız 0x1A fanControlByBios=1 ile BIOS Otomatik devredilmeli / Safe BIOS handback
    runner.service().controller().bios().clear_calls();
    runner.handle_command_at(WorkerCommand::Shutdown, t0 + Duration::from_secs(55));
    assert_eq!(runner.service().controller().active_mode(), FanMode::Auto);
    let calls = runner.service().controller().bios().recorded_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].cmd_type, types.set_fan_mode);
    assert_eq!(calls[0].payload[2], 1);
}

#[test]
fn ogh_override_confirmation_gates_apply_fan_curve() {
    let mut state = UiState::new(load_bundle());
    state.bundle.user_settings.safe_mode = false;
    state.bundle.user_settings.confirm_ogh_override = true;
    let snap = WorkerSnapshot {
        monitor: MonitorSnapshot {
            telemetry: sample_telemetry(60.0),
            hardware: None,
            hardware_error: None,
            coexistence: CoexistenceStats::from_processes(vec![CoexistenceProcess {
                pid: 4242,
                name: "OmenCommandCenterBackground.exe".into(),
                working_set_mb: 120.0,
                is_conflict: true,
            }]),
            watchdog_state: WatchdogState::Idle,
            thermal_guard_status: ThermalGuardStatus::Monitoring,
        },
        history: vec![],
        self_ram_mb: 18.0,
        active_fan_mode: FanMode::Auto,
        elevated: true,
    };
    state.ingest_event(WorkerEvent::Snapshot(Box::new(snap)));

    assert!(state.try_translate_write(&UiAction::ApplyFanCurve).is_none());
    assert!(matches!(state.pending_ogh_action, Some(WorkerCommand::ApplyFanCurve { .. })));
    assert!(matches!(state.confirm_pending_ogh_action(), Some(WorkerCommand::ApplyFanCurve { .. })));
}
