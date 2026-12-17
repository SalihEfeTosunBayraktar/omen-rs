use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use omen_rs::config::{AppConfig, ConfigLoader};
use omen_rs::backend::mock_bios::{MockBiosTransport, MockCoexistenceDetector};
use omen_rs::backend::TelemetryProvider;
use omen_rs::model::error::HardwareError;
use omen_rs::model::fan_curve::{FanCurveConfig, FanCurvePoint, FanCurvePresetId, FanCurveSensor};
use omen_rs::model::hardware::FanMode;
use omen_rs::model::telemetry::{
    CoexistenceStats, CpuTelemetry, GpuTelemetry, MemoryTelemetry, PowerSource, PowerTelemetry,
    SystemTelemetry,
};
use omen_rs::model::watchdog::{GuardDecision, ThermalGuardReason, ThermalGuardStatus};
use omen_rs::service::{CurveEvaluator, MonitorService, ThermalGuard};
use omen_rs::service::worker::{WorkerCommand, WorkerEvent, WorkerRunner};
use omen_rs::service::worker_protocol::evaluate_curve_for_temps;

struct SharedTelemetry(Arc<Mutex<SystemTelemetry>>);

impl TelemetryProvider for SharedTelemetry {
    fn collect_telemetry(&mut self) -> SystemTelemetry {
        self.0.lock().expect("telemetry lock").clone()
    }
}

fn fast_config() -> AppConfig {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    let mut cfg = ConfigLoader::load_from_dir(&dir)
        .expect("config should load")
        .app;
    cfg.watchdog.step_delay_ms = 0;
    cfg
}

fn build_telemetry(cpu_temp: Option<f32>, gpu_temp: Option<u32>) -> SystemTelemetry {
    SystemTelemetry {
        hostname: "VICTUS-GUARD".into(),
        os_version: "Windows 11".into(),
        cpu: CpuTelemetry { brand: "Ryzen 7".into(), usage_percent: 45.0, temp_celsius: cpu_temp },
        memory: MemoryTelemetry { used_mb: 6000.0, total_mb: 16000.0 },
        gpu: gpu_temp.map(|t| GpuTelemetry {
            name: "RTX 4070".into(),
            temp_celsius: Some(t),
            utilization_percent: Some(80),
            power_watts: Some(95.0),
            vram_used_mb: Some(2048.0),
            vram_total_mb: Some(8192.0),
            graphics_clock_mhz: Some(2100),
        }),
        power: PowerTelemetry { source: PowerSource::Ac, battery_percent: Some(100) },
    }
}

#[test]
fn thermal_guard_engages_on_cpu_and_gpu_emergency_and_releases_after_hysteresis() {
    let cfg = fast_config();
    let mut guard = ThermalGuard::new(cfg.thermal_guard.clone());
    assert_eq!(guard.status(), ThermalGuardStatus::Monitoring);

    // CPU >= 92°C acil Maksimum Fan tetiklemeli / CPU >= 92°C triggers emergency Max Fan
    let trig = guard.evaluate(Some(92.0), Some(70.0), Some(3000), Some(3000), FanMode::Auto);
    assert_eq!(
        trig,
        GuardDecision::EngageMaxFan { reason: ThermalGuardReason::CpuOvertemp, temp_c: 92.0 }
    );
    assert!(matches!(
        guard.status(),
        ThermalGuardStatus::Triggered { reason: ThermalGuardReason::CpuOvertemp, .. }
    ));

    // 85°C henüz histerezis sınırına (92 - 8 = 84°C) inmediğinden bırakmamalı / Holds above 84°C
    assert_eq!(
        guard.evaluate(Some(85.0), Some(70.0), Some(5500), Some(5500), FanMode::MaxFan),
        GuardDecision::None
    );
    // CPU <= 84°C ama GPU 79°C (> 86 - 8 = 78°C) olduğundan bırakmamalı / Both CPU & GPU must cool
    assert_eq!(
        guard.evaluate(Some(84.0), Some(79.0), Some(5500), Some(5500), FanMode::MaxFan),
        GuardDecision::None
    );
    // İkisi de eşik altına inince BIOS Otomatik moduna bırakmalı / Releases when both cooled
    assert_eq!(
        guard.evaluate(Some(84.0), Some(78.0), Some(5500), Some(5500), FanMode::MaxFan),
        GuardDecision::ReleaseToSafeMode
    );
    assert_eq!(guard.status(), ThermalGuardStatus::Monitoring);

    // GPU >= 86°C tetiklemeli / GPU >= 86°C triggers emergency Max Fan
    let gpu_trig = guard.evaluate(Some(75.0), Some(86.0), Some(3000), Some(3000), FanMode::Auto);
    assert_eq!(
        gpu_trig,
        GuardDecision::EngageMaxFan { reason: ThermalGuardReason::GpuOvertemp, temp_c: 86.0 }
    );
}

#[test]
fn thermal_guard_detects_three_consecutive_stalled_ticks_under_load() {
    let cfg = fast_config();
    let mut guard = ThermalGuard::new(cfg.thermal_guard.clone());
    let mode = FanMode::Manual { cpu_level: 24, gpu_level: 24 };

    // İlk 2 tikte henüz tetiklenmez; 3. ardışık durma tikinde acil Maksimum Fan açar / 3 consecutive stall ticks
    assert_eq!(guard.evaluate(Some(72.0), Some(60.0), Some(0), Some(0), mode), GuardDecision::None);
    assert_eq!(guard.evaluate(Some(74.0), Some(60.0), Some(800), Some(700), mode), GuardDecision::None);
    let fired = guard.evaluate(Some(75.0), Some(60.0), Some(500), Some(600), mode);
    assert_eq!(
        fired,
        GuardDecision::EngageMaxFan { reason: ThermalGuardReason::FanStall, temp_c: 75.0 }
    );

    // Fanlar hâlâ durmuşsa bırakmamalı; hızlanıp 64°C (72 - 8) altına inince bırakmalı / Releases once spinning & cooled
    assert_eq!(
        guard.evaluate(Some(72.0), Some(60.0), Some(0), Some(0), FanMode::MaxFan),
        GuardDecision::None
    );
    assert_eq!(
        guard.evaluate(Some(64.0), Some(60.0), Some(5200), Some(5200), FanMode::MaxFan),
        GuardDecision::ReleaseToSafeMode
    );
}

#[test]
fn curve_evaluator_clamps_zero_rpm_when_warm_or_unknown_temp() {
    let cfg = fast_config();
    let zero_curve = FanCurveConfig {
        points: vec![
            FanCurvePoint { temp_c: 35, speed_pct: 0 },
            FanCurvePoint { temp_c: 55, speed_pct: 0 },
            FanCurvePoint { temp_c: 85, speed_pct: 100 },
        ],
        hysteresis_c: 3,
        sensor: FanCurveSensor::MaxCpuGpu,
        preset: FanCurvePresetId::Custom,
    };
    let mut eval = CurveEvaluator::new();
    let bounds = (18, 55);
    let safety = &cfg.fan_safety;

    // 40°C (< 45°C) için 0 RPM izinli; 45°C ve üstünde asla 0 dönmez / Zero RPM only below 45°C
    assert_eq!(eval.evaluate_next_level(&zero_curve, 40.0, bounds, safety.auto_level, safety.zero_rpm_max_temp_c), 0);
    assert_eq!(eval.evaluate_next_level(&zero_curve, 45.0, bounds, safety.auto_level, safety.zero_rpm_max_temp_c), 18);
    assert_eq!(eval.evaluate_next_level(&zero_curve, 52.0, bounds, safety.auto_level, safety.zero_rpm_max_temp_c), 18);

    // Bilinmeyen sıcaklıkta asla 0 dönmez; min_level'e sabitlenir / Unknown temp never returns 0
    let unknown = evaluate_curve_for_temps(&mut eval, &zero_curve, (None, None), bounds, safety, true);
    assert_eq!(unknown, Some(18));
}

type GuardRunner = WorkerRunner<MockBiosTransport, SharedTelemetry, MockCoexistenceDetector>;

fn build_guard_runner(
    cfg: &AppConfig,
    cpu_temp: Option<f32>,
    gpu_temp: Option<u32>,
    safe_mode: bool,
) -> (GuardRunner, Arc<Mutex<SystemTelemetry>>, mpsc::Receiver<WorkerEvent>) {
    let bios = MockBiosTransport::victus_8c9c(cfg, 1);
    let shared = Arc::new(Mutex::new(build_telemetry(cpu_temp, gpu_temp)));
    let coexistence = MockCoexistenceDetector {
        stats: CoexistenceStats { processes: vec![], total_ram_mb: 0.0, conflict_detected: false },
    };
    let service = MonitorService::new(bios, SharedTelemetry(Arc::clone(&shared)), coexistence, cfg.clone(), safe_mode);
    let (tx, rx) = mpsc::channel();
    let runner = WorkerRunner::new_with_service(service, cfg.clone(), 1000, tx, None);
    (runner, shared, rx)
}

fn drain_events(rx: &mpsc::Receiver<WorkerEvent>) -> Vec<WorkerEvent> {
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

fn has_feedback(events: &[WorkerEvent], key: &str) -> bool {
    events.iter().any(|e| matches!(e, WorkerEvent::CommandResult(fb) if fb.message_key == key))
}

#[test]
fn worker_engages_max_fan_on_overtemp_and_restores_bios_auto_on_cooldown() {
    let cfg = fast_config();
    let types = cfg.wmi.command_types.clone();
    let (mut runner, shared, rx) = build_guard_runner(&cfg, Some(94.0), Some(70), false);
    let t0 = Instant::now();

    runner.tick_at(t0);
    assert_eq!(runner.service().controller().active_mode(), FanMode::MaxFan);
    let events = drain_events(&rx);
    assert!(has_feedback(&events, "guard.alert_cpu"));
    assert!(events.iter().any(|e| matches!(
        e,
        WorkerEvent::Snapshot(s) if matches!(s.monitor.thermal_guard_status, ThermalGuardStatus::Triggered { .. })
    )));

    // Soğuma sonrası güvenli MaxFan -> BIOS Auto devri (0x27 {0}, 0x2E {max,max}, 0x1A {..,1,0})
    shared.lock().expect("lock").cpu.temp_celsius = Some(80.0);
    runner.service().controller().bios().clear_calls();
    let (_, max_level) = runner.service().controller().active_fan_bounds();
    runner.tick_at(t0 + Duration::from_secs(1));
    assert_eq!(runner.service().controller().active_mode(), FanMode::Auto);
    let calls = runner.service().controller().bios().recorded_calls();
    assert_eq!(calls.len(), 3);
    assert_eq!((calls[0].cmd_type, calls[0].payload[0]), (types.set_max_fan, 0));
    assert_eq!((calls[1].cmd_type, &calls[1].payload[0..2]), (types.set_fan_level, &[max_level, max_level][..]));
    assert_eq!((calls[2].cmd_type, &calls[2].payload[..]), (types.set_fan_mode, &[0xFF, 0x30, 1, 0][..]));
}

#[test]
fn worker_retries_max_fan_after_safe_mode_unlock() {
    let cfg = fast_config();
    let (mut runner, _, rx) = build_guard_runner(&cfg, Some(94.0), Some(70), true);
    let t0 = Instant::now();
    runner.tick_at(t0);
    assert_eq!(runner.service().controller().active_mode(), FanMode::Auto);
    assert!(has_feedback(&drain_events(&rx), "guard.alert_readonly"));
    // Aynı olayda salt okunur uyarı tekrarlanmaz; Güvenli Mod açılınca hemen Maksimum Fan devreye girer / Deduplicates readonly & retries on unlock
    runner.tick_at(t0 + Duration::from_secs(1));
    assert!(!has_feedback(&drain_events(&rx), "guard.alert_readonly"));
    runner.handle_command_at(WorkerCommand::SetSafeMode(false), t0 + Duration::from_secs(2));
    let _ = drain_events(&rx);
    runner.tick_at(t0 + Duration::from_secs(3));
    assert_eq!(runner.service().controller().active_mode(), FanMode::MaxFan);
    assert!(has_feedback(&drain_events(&rx), "guard.alert_cpu"));
}

#[test]
fn worker_retries_max_fan_after_transient_wmi_error() {
    let cfg = fast_config();
    let (mut runner, _, rx) = build_guard_runner(&cfg, Some(94.0), Some(70), false);
    let t0 = Instant::now();
    runner.service().controller().bios().set_force_error(Some(HardwareError::Transport("transient".into())));
    runner.tick_at(t0);
    assert_eq!(runner.service().controller().active_mode(), FanMode::Auto);
    assert!(has_feedback(&drain_events(&rx), "state.error"));
    runner.service().controller().bios().set_force_error(None);
    runner.tick_at(t0 + Duration::from_secs(1));
    assert_eq!(runner.service().controller().active_mode(), FanMode::MaxFan);
    assert!(has_feedback(&drain_events(&rx), "guard.alert_cpu"));
}

#[test]
fn worker_reengages_max_fan_after_manual_override_while_overheated() {
    let cfg = fast_config();
    let (mut runner, shared, rx) = build_guard_runner(&cfg, Some(94.0), Some(70), false);
    let t0 = Instant::now();
    runner.tick_at(t0);
    assert_eq!(runner.service().controller().active_mode(), FanMode::MaxFan);
    let _ = drain_events(&rx);
    // Hâlâ sıcakken elle fan düşürülürse bir sonraki adımda Maksimum Fan yeniden devreye girmeli / Re-engages on manual drop
    shared.lock().expect("lock").cpu.temp_celsius = Some(90.0);
    runner.handle_command_at(WorkerCommand::SetFanManual { cpu_level: 24, gpu_level: 24 }, t0 + Duration::from_secs(1));
    assert_eq!(runner.service().controller().active_mode(), FanMode::Manual { cpu_level: 24, gpu_level: 24 });
    let _ = drain_events(&rx);
    runner.tick_at(t0 + Duration::from_secs(2));
    assert_eq!(runner.service().controller().active_mode(), FanMode::MaxFan);
    assert!(has_feedback(&drain_events(&rx), "guard.alert_cpu"));
}
