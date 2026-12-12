use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use omen_rs::config::{AppConfig, ConfigLoader};
use omen_rs::hardware::mock_bios::{
    MockBiosTransport, MockCoexistenceDetector, MockTelemetryProvider,
};
use omen_rs::model::error::HardwareError;
use omen_rs::model::hardware::{FanMode, ThermalProfile};
use omen_rs::model::telemetry::{
    CoexistenceStats, CpuTelemetry, MemoryTelemetry, PowerSource, PowerTelemetry, SystemTelemetry,
};
use omen_rs::model::watchdog::WatchdogState;
use omen_rs::service::MonitorService;
use omen_rs::ui::worker::{
    EndSessionHandback, ShutdownSignal, WorkerCommand, WorkerEvent, WorkerRunner,
    END_SESSION_WAIT_MS,
};

fn fast_config() -> AppConfig {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    let mut cfg = ConfigLoader::load_from_dir(&dir)
        .expect("config should load")
        .app;
    cfg.watchdog.step_delay_ms = 0;
    cfg.watchdog.keepalive_interval_secs = 45;
    cfg
}

fn build_runner(
    cfg: &AppConfig,
    safe_mode: bool,
) -> (
    WorkerRunner<MockBiosTransport, MockTelemetryProvider, MockCoexistenceDetector>,
    Receiver<WorkerEvent>,
) {
    let bios = MockBiosTransport::victus_8c9c(cfg, 1);
    let telemetry = MockTelemetryProvider {
        snapshot: SystemTelemetry {
            hostname: "VICTUS-WORKER".into(),
            os_version: "Windows 11".into(),
            cpu: CpuTelemetry { brand: "Ryzen".into(), usage_percent: 20.0, temp_celsius: Some(50.0) },
            memory: MemoryTelemetry { used_mb: 4000.0, total_mb: 16000.0 },
            gpu: None,
            power: PowerTelemetry { source: PowerSource::Ac, battery_percent: Some(100) },
        },
    };
    let coexistence = MockCoexistenceDetector {
        stats: CoexistenceStats { processes: vec![], total_ram_mb: 0.0, conflict_detected: false },
    };
    let service = MonitorService::new(bios, telemetry, coexistence, cfg.clone(), safe_mode);
    let (evt_tx, evt_rx) = mpsc::channel();
    let runner = WorkerRunner::new_with_service(service, cfg.clone(), 1000, evt_tx, None);
    (runner, evt_rx)
}

fn drain_events(rx: &Receiver<WorkerEvent>) -> Vec<WorkerEvent> {
    let mut out = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        out.push(ev);
    }
    out
}

#[test]
fn non_fan_and_failed_writes_do_not_starve_watchdog_countdown() {
    let cfg = fast_config();
    let (mut runner, evt_rx) = build_runner(&cfg, false);
    let t0 = Instant::now();

    runner.handle_command_at(WorkerCommand::SetFanManual { cpu_level: 30, gpu_level: 30 }, t0);
    let t1 = t0 + Duration::from_secs(30);
    // Arka ışık değişikliği watchdog geri sayımını sıfırlamamalı / Backlight must not reset watchdog
    runner.handle_command_at(WorkerCommand::SetBacklight(true), t1);
    let status = runner.service().watchdog().status(FanMode::Manual { cpu_level: 30, gpu_level: 30 }, t1);
    assert_eq!(status, WatchdogState::Active { next_pulse_secs: 15 });

    // Başarısız fan yazması watchdog sayacını sıfırlamamalı / Failed fan write must not reset timer
    runner.handle_command_at(WorkerCommand::SetFanManual { cpu_level: 5, gpu_level: 5 }, t1 + Duration::from_secs(5));
    let status_after_fail = runner.service().watchdog().status(
        FanMode::Manual { cpu_level: 30, gpu_level: 30 },
        t1 + Duration::from_secs(5),
    );
    assert_eq!(status_after_fail, WatchdogState::Active { next_pulse_secs: 10 });
    let _ = drain_events(&evt_rx);
}

#[test]
fn watchdog_tick_error_surfaces_to_ui_and_never_swallows() {
    let cfg = fast_config();
    let (mut runner, evt_rx) = build_runner(&cfg, false);
    let t0 = Instant::now();

    runner.handle_command_at(WorkerCommand::SetFanManual { cpu_level: 30, gpu_level: 30 }, t0);
    let _ = drain_events(&evt_rx);

    runner
        .service()
        .controller()
        .bios()
        .set_force_error(Some(HardwareError::Transport("ec bus busy".into())));
    runner.tick_at(t0 + Duration::from_secs(50));

    let events = drain_events(&evt_rx);
    let has_error = events
        .iter()
        .any(|e| matches!(e, WorkerEvent::CommandResult(fb) if fb.is_error));
    assert!(has_error, "watchdog error must be emitted as CommandResult");
}

#[test]
fn safe_mode_pauses_and_resumes_watchdog_and_shutdown_restores_auto() {
    let cfg = fast_config();
    let types = cfg.wmi.command_types.clone();
    let (mut runner, evt_rx) = build_runner(&cfg, false);
    let t0 = Instant::now();

    runner.handle_command_at(WorkerCommand::SetThermalProfile(ThermalProfile::Cool), t0);
    runner.handle_command_at(WorkerCommand::SetMaxFan { enabled: true, restore_profile: None }, t0);
    let _ = drain_events(&evt_rx);

    runner.handle_command_at(WorkerCommand::SetSafeMode(true), t0 + Duration::from_secs(5));
    assert!(runner.service().watchdog().is_paused());
    let paused_notice = drain_events(&evt_rx).iter().any(|e| {
        matches!(e, WorkerEvent::CommandResult(fb) if fb.message_key == "feedback.safe_mode_watchdog_paused")
    });
    assert!(paused_notice, "pausing watchdog via Safe Mode must warn user");

    runner.handle_command_at(WorkerCommand::SetSafeMode(false), t0 + Duration::from_secs(10));
    assert!(!runner.service().watchdog().is_paused());

    runner.service().controller().bios().clear_calls();
    let (_, max_level) = runner.service().controller().active_fan_bounds();
    runner.handle_command_at(WorkerCommand::Shutdown, t0 + Duration::from_secs(12));
    assert_eq!(runner.service().controller().active_mode(), FanMode::Auto);

    let calls = runner.service().controller().bios().recorded_calls();
    assert_eq!(calls.len(), 3);
    assert_eq!((calls[0].cmd_type, calls[0].payload[0]), (types.set_max_fan, 0));
    assert_eq!(calls[1].cmd_type, types.set_fan_level);
    assert_eq!(&calls[1].payload[0..2], &[max_level, max_level]);
    assert_eq!(calls[2].cmd_type, types.set_fan_mode);
    assert_eq!(calls[2].payload, vec![0xFF, 0x50, 1, 0]);
}

#[test]
fn end_session_handback_signals_worker_shutdown_and_bounds_timeout_when_absent() {
    let cfg = fast_config();
    let (runner, _evt_rx) = build_runner(&cfg, false);
    let signal = ShutdownSignal::new();
    let mut runner = runner.with_shutdown_signal(signal.clone());
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let handback = EndSessionHandback::new(cmd_tx.clone(), signal);

    let worker_thread = thread::spawn(move || {
        runner.run(cmd_rx);
        runner.service().controller().active_mode()
    });
    let _ = cmd_tx.send(WorkerCommand::SetFanManual { cpu_level: 32, gpu_level: 32 });
    let completed = handback.trigger_and_wait(Duration::from_millis(END_SESSION_WAIT_MS));
    assert!(completed, "EndSessionHandback must return true once shutdown_handback finishes");
    let final_mode = worker_thread.join().expect("worker thread should exit cleanly");
    assert_eq!(final_mode, FanMode::Auto, "shutdown_handback must restore BIOS Auto");

    // İşçi yokken bekleme zaman aşımıyla güvenli biçimde sınırlandırılır / Bounds wait if worker absent
    let (orphan_tx, _orphan_rx) = mpsc::channel();
    let orphan = EndSessionHandback::new(orphan_tx, ShutdownSignal::new());
    let t0 = Instant::now();
    assert!(!orphan.trigger_and_wait(Duration::from_millis(40)));
    assert!(t0.elapsed() < Duration::from_millis(400));
}
