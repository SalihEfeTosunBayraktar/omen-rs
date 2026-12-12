use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use omen_rs::config::{ConfigBundle, ConfigLoader, UserSettings};
use omen_rs::hardware::mock_bios::{MockBiosTransport, MockTelemetryProvider};
use omen_rs::hardware::{CoexistenceDetector, MockProcessTerminator, ProcessCoexistenceDetector};
use omen_rs::model::error::HardwareError;
use omen_rs::model::hardware::FanMode;
use omen_rs::model::telemetry::{
    CoexistenceProcess, CoexistenceStats, CpuTelemetry, MemoryTelemetry, MonitorSnapshot,
    PowerSource, PowerTelemetry, SystemTelemetry,
};
use omen_rs::model::watchdog::{ThermalGuardReason, ThermalGuardStatus, WatchdogState};
use omen_rs::service::MonitorService;
use omen_rs::ui::state::{
    ActionFeedback, FeedbackOrigin, UiAction, UiState, WorkerCommand, WorkerEvent, WorkerSnapshot,
};
use omen_rs::ui::worker::WorkerRunner;

struct DynamicCoexistenceDetector {
    processes: Arc<Mutex<Vec<CoexistenceProcess>>>,
    scan_count: Arc<Mutex<usize>>,
}

impl CoexistenceDetector for DynamicCoexistenceDetector {
    fn scan_coexistence(&mut self) -> CoexistenceStats {
        if let Ok(mut c) = self.scan_count.lock() {
            *c += 1;
        }
        let procs = self.processes.lock().map(|g| g.clone()).unwrap_or_default();
        CoexistenceStats::from_processes(procs)
    }
}

type DynamicRunner = WorkerRunner<MockBiosTransport, MockTelemetryProvider, DynamicCoexistenceDetector>;
type RunnerParts = (DynamicRunner, Receiver<WorkerEvent>, MockProcessTerminator, Arc<Mutex<Vec<CoexistenceProcess>>>, Arc<Mutex<usize>>);

fn load_bundle() -> ConfigBundle {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    let mut bundle = ConfigLoader::load_from_dir(&dir).expect("config should load");
    bundle.user_settings = UserSettings::from_defaults(&bundle.app);
    bundle
}

fn sample_telemetry() -> SystemTelemetry {
    SystemTelemetry {
        hostname: "VICTUS-COEX".into(),
        os_version: "Windows 11".into(),
        cpu: CpuTelemetry { brand: "Ryzen".into(), usage_percent: 15.0, temp_celsius: Some(52.0) },
        memory: MemoryTelemetry { used_mb: 6000.0, total_mb: 16000.0 },
        gpu: None,
        power: PowerTelemetry { source: PowerSource::Ac, battery_percent: Some(100) },
    }
}

fn make_proc(pid: u32, name: &str, ram: f64, is_conflict: bool) -> CoexistenceProcess {
    CoexistenceProcess { pid, name: name.into(), working_set_mb: ram, is_conflict }
}

fn make_snapshot(procs: Vec<CoexistenceProcess>, elevated: bool, guard: ThermalGuardStatus) -> WorkerSnapshot {
    WorkerSnapshot {
        monitor: MonitorSnapshot {
            telemetry: sample_telemetry(),
            hardware: None,
            hardware_error: None,
            coexistence: CoexistenceStats::from_processes(procs),
            watchdog_state: WatchdogState::Idle,
            thermal_guard_status: guard,
        },
        history: vec![],
        self_ram_mb: 18.0,
        active_fan_mode: FanMode::Auto,
        elevated,
    }
}

fn build_runner(procs: Vec<CoexistenceProcess>, elevated: bool) -> RunnerParts {
    let cfg = load_bundle().app;
    let bios = if elevated { MockBiosTransport::victus_8c9c(&cfg, 1) } else { MockBiosTransport::new(false) };
    let shared_procs = Arc::new(Mutex::new(procs));
    let scan_count = Arc::new(Mutex::new(0));
    let detector = DynamicCoexistenceDetector {
        processes: Arc::clone(&shared_procs),
        scan_count: Arc::clone(&scan_count),
    };
    let terminator = MockProcessTerminator::with_live_processes(Arc::clone(&shared_procs));
    let service = MonitorService::new(bios, MockTelemetryProvider { snapshot: sample_telemetry() }, detector, cfg.clone(), true);
    let (tx, rx) = mpsc::channel();
    let runner = WorkerRunner::new_with_service(service, cfg, 1000, tx, None)
        .with_terminator(Box::new(terminator.clone()));
    (runner, rx, terminator, shared_procs, scan_count)
}

fn drain(rx: &Receiver<WorkerEvent>) -> Vec<WorkerEvent> {
    let mut out = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        out.push(ev);
    }
    out
}

fn has_feedback(events: &[WorkerEvent], is_error: bool, key: &str, origin: Option<FeedbackOrigin>) -> bool {
    events.iter().any(|e| {
        matches!(e, WorkerEvent::CommandResult(fb) if fb.is_error == is_error && fb.message_key == key && origin.is_none_or(|o| fb.origin == o))
    })
}

#[test]
fn passive_omencap_alone_never_triggers_conflict_but_active_ogh_does() {
    let detector = ProcessCoexistenceDetector::new(load_bundle().app.coexistence);
    assert_eq!(detector.classify_process("OmenCap.exe"), Some(false));
    assert_eq!(detector.classify_process("OmenCommandCenterBackground.exe"), Some(true));
    assert_eq!(detector.classify_process("OMENOverlay.exe"), Some(true));
    assert_eq!(detector.classify_process("explorer.exe"), None);

    let passive_only = CoexistenceStats::from_processes(vec![make_proc(111, "OmenCap.exe", 11.0, false)]);
    assert!(!passive_only.conflict_detected);
    assert_eq!((passive_only.conflict_count(), passive_only.passive_count()), (0, 1));

    let mixed = CoexistenceStats::from_processes(vec![
        make_proc(111, "OmenCap.exe", 11.0, false),
        make_proc(222, "OMENOverlay.exe", 95.0, true),
    ]);
    assert!(mixed.conflict_detected);
    assert_eq!((mixed.conflict_count(), mixed.passive_count()), (1, 1));
}

#[test]
fn ui_state_auto_clears_pending_ogh_and_resolved_warning_banners() {
    let mut state = UiState::new(load_bundle());
    state.bundle.user_settings.safe_mode = false;
    state.bundle.user_settings.confirm_ogh_override = true;

    let conflict_snap = make_snapshot(
        vec![make_proc(500, "OmenCommandCenterBackground.exe", 200.0, true)],
        false,
        ThermalGuardStatus::Triggered { reason: ThermalGuardReason::CpuOvertemp, temp_c: 94.0 },
    );
    state.ingest_event(WorkerEvent::Snapshot(Box::new(conflict_snap)));
    assert!(state.try_translate_write(&UiAction::SetMaxFan(true)).is_none());
    assert!(state.pending_ogh_action.is_some());

    state.feedback = Some(ActionFeedback::err("probe.ogh_warning", None, FeedbackOrigin::Conflict));
    let clean_snap = make_snapshot(vec![make_proc(111, "OmenCap.exe", 11.0, false)], true, ThermalGuardStatus::Monitoring);
    state.ingest_event(WorkerEvent::Snapshot(Box::new(clean_snap.clone())));
    assert!(state.pending_ogh_action.is_none());
    assert!(state.feedback.is_none());

    for origin in [FeedbackOrigin::Elevation, FeedbackOrigin::SafeMode, FeedbackOrigin::Guard] {
        state.feedback = Some(ActionFeedback::err("state.error", None, origin));
        state.ingest_event(WorkerEvent::Snapshot(Box::new(clean_snap.clone())));
        assert!(state.feedback.is_none(), "origin {origin:?} should auto-clear when resolved");
    }
    state.feedback = Some(ActionFeedback::ok("coexistence.feedback_terminated_all", None, FeedbackOrigin::Termination));
    state.ingest_event(WorkerEvent::Snapshot(Box::new(clean_snap)));
    assert!(state.feedback.is_some());
}

#[test]
fn invalidate_coexistence_cache_and_refresh_now_force_immediate_rescan() {
    let (mut runner, rx, _term, shared_procs, scan_count) = build_runner(vec![make_proc(700, "OMENOverlay.exe", 80.0, true)], true);
    let t0 = Instant::now();
    runner.tick_at(t0);
    assert_eq!(*scan_count.lock().unwrap(), 1);
    let _ = drain(&rx);

    runner.tick_at(t0 + Duration::from_secs(1));
    assert_eq!(*scan_count.lock().unwrap(), 1);
    let _ = drain(&rx);

    shared_procs.lock().unwrap().clear();
    runner.handle_command_at(WorkerCommand::RefreshNow, t0 + Duration::from_secs(2));
    assert_eq!(*scan_count.lock().unwrap(), 2);
    assert!(drain(&rx).iter().any(|e| matches!(e, WorkerEvent::Snapshot(s) if !s.monitor.coexistence.conflict_detected)));
}

#[test]
fn worker_termination_enforces_allowlist_and_kills_conflicts_only() {
    let initial = vec![
        make_proc(101, "OmenCap.exe", 11.0, false),
        make_proc(202, "OmenCommandCenterBackground.exe", 210.0, true),
        make_proc(303, "OMENOverlay.exe", 65.0, true),
    ];
    let (mut runner, rx, term, _procs, _scans) = build_runner(initial, true);
    let t0 = Instant::now();

    runner.handle_command_at(WorkerCommand::TerminateOghProcess { pid: 9999, name: "explorer.exe".into() }, t0);
    assert!(term.terminated_pids().is_empty());
    assert!(has_feedback(&drain(&rx), true, "coexistence.feedback_not_allowed", None));

    runner.handle_command_at(WorkerCommand::TerminateConflictingOgh, t0 + Duration::from_millis(50));
    assert_eq!(term.terminated_pids(), vec![202, 303]);
    let events = drain(&rx);
    assert!(has_feedback(&events, false, "coexistence.feedback_terminated_all", None));
    assert!(events.iter().any(|e| {
        matches!(e, WorkerEvent::Snapshot(s) if !s.monitor.coexistence.conflict_detected && s.monitor.coexistence.passive_count() == 1)
    }));
}

#[test]
fn worker_single_termination_handles_access_denied_and_success() {
    let initial = vec![make_proc(101, "OmenCap.exe", 11.0, false), make_proc(202, "OMENOverlay.exe", 65.0, true)];
    let (mut runner, rx, term, _procs, _scans) = build_runner(initial, false);
    let t0 = Instant::now();

    term.set_pid_error(101, HardwareError::AccessDenied("PID 101".into()));
    runner.handle_command_at(WorkerCommand::TerminateOghProcess { pid: 101, name: "OmenCap.exe".into() }, t0);
    assert!(has_feedback(&drain(&rx), true, "coexistence.feedback_access_denied", Some(FeedbackOrigin::Elevation)));

    runner.handle_command_at(WorkerCommand::TerminateOghProcess { pid: 202, name: "OMENOverlay.exe".into() }, t0 + Duration::from_millis(50));
    assert_eq!(term.terminated_pids(), vec![202]);
    let events = drain(&rx);
    assert!(has_feedback(&events, false, "coexistence.feedback_terminated_one", None));
    assert!(events.iter().any(|e| matches!(e, WorkerEvent::Snapshot(s) if !s.monitor.coexistence.conflict_detected)));
}

#[cfg(windows)]
#[test]
fn win32_process_terminator_rejects_pid_zero_and_self_pid() {
    use omen_rs::hardware::{ProcessTerminator, Win32ProcessTerminator};

    let terminator = Win32ProcessTerminator::new();
    assert!(matches!(
        terminator.terminate_pid(0),
        Err(HardwareError::InvalidPayload(_))
    ));
    assert!(matches!(
        terminator.terminate_pid(std::process::id()),
        Err(HardwareError::InvalidPayload(_))
    ));
}
