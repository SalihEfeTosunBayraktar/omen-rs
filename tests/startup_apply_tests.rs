use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use omen_rs::config::{AppConfig, ConfigBundle, ConfigLoader, UserSettings};
use omen_rs::hardware::mock_bios::{
    MockBiosTransport, MockCoexistenceDetector, MockTelemetryProvider,
};
use omen_rs::model::hardware::{FanMode, SavedFanMode, ThermalProfile};
use omen_rs::model::telemetry::{
    CoexistenceStats, CpuTelemetry, MemoryTelemetry, PowerSource, PowerTelemetry, SystemTelemetry,
};
use omen_rs::service::{run_boot_safe, MonitorService};
use omen_rs::ui::state::UiState;
use omen_rs::ui::worker::{StartupApplyConfig, WorkerCommand, WorkerEvent, WorkerRunner};

fn config_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config")
}

fn fast_config() -> AppConfig {
    let mut cfg = ConfigLoader::load_from_dir(&config_dir()).expect("config loads").app;
    cfg.watchdog.step_delay_ms = 0;
    cfg
}

type StartupRunner = WorkerRunner<MockBiosTransport, MockTelemetryProvider, MockCoexistenceDetector>;

fn build_runner(cfg: &AppConfig, safe_mode: bool, elevated: bool, startup: StartupApplyConfig) -> (StartupRunner, Receiver<WorkerEvent>) {
    build_runner_with_cpu_temp(cfg, safe_mode, elevated, startup, 65.0)
}

fn build_runner_with_cpu_temp(
    cfg: &AppConfig, safe_mode: bool, elevated: bool, startup: StartupApplyConfig, cpu_temp_c: f32,
) -> (StartupRunner, Receiver<WorkerEvent>) {
    let bios = if elevated { MockBiosTransport::victus_8c9c(cfg, 1) } else { MockBiosTransport::new(false) };
    let telemetry = MockTelemetryProvider {
        snapshot: SystemTelemetry {
            hostname: "VICTUS-STARTUP".into(), os_version: "Windows 11".into(),
            cpu: CpuTelemetry { brand: "Ryzen".into(), usage_percent: 25.0, temp_celsius: Some(cpu_temp_c) },
            memory: MemoryTelemetry { used_mb: 6000.0, total_mb: 16000.0 },
            gpu: None,
            power: PowerTelemetry { source: PowerSource::Ac, battery_percent: Some(100) },
        },
    };
    let coexistence = MockCoexistenceDetector {
        stats: CoexistenceStats { processes: vec![], total_ram_mb: 0.0, conflict_detected: false },
    };
    let service = MonitorService::new(bios, telemetry, coexistence, cfg.clone(), safe_mode);
    let (evt_tx, evt_rx) = mpsc::channel();
    let runner = WorkerRunner::new_with_service(service, cfg.clone(), 1000, evt_tx, None).with_startup_apply(startup);
    (runner, evt_rx)
}

fn drain(rx: &Receiver<WorkerEvent>) -> Vec<WorkerEvent> {
    let mut out = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        out.push(ev);
    }
    out
}

#[test]
fn run_boot_safe_sends_bios_auto_0x1a_without_0x2e_or_0x10() {
    let cfg = fast_config();
    let types = cfg.wmi.command_types.clone();
    let bios = MockBiosTransport::victus_8c9c(&cfg, 1);

    let ctrl = run_boot_safe(bios, cfg.clone(), ThermalProfile::Performance, Some(false))
        .expect("boot-safe should succeed");

    let calls = ctrl.bios().recorded_calls();
    assert!(!calls.iter().any(|c| c.cmd_type == types.set_fan_level), "never send 0x2E on boot-safe");
    assert!(
        !calls.iter().any(|c| c.cmd_type == types.get_fan_count_trigger),
        "never send 0x10 on boot-safe"
    );
    let mode_call = calls
        .iter()
        .find(|c| c.cmd_type == types.set_fan_mode)
        .expect("must send 0x1A set_fan_mode");
    assert_eq!(mode_call.payload, vec![0xFF, cfg.thermal_policy.v1.performance, 1, 0]);
}

#[test]
fn worker_auto_applies_saved_manual_and_profile_once_on_first_elevated_tick() {
    let cfg = fast_config();
    let startup = StartupApplyConfig {
        enabled: true,
        thermal_profile: ThermalProfile::Cool,
        fan_mode: SavedFanMode::Manual { cpu_level: 32, gpu_level: 34 },
        fan_curve: cfg.fan_curve.default_curve(),
    };
    let (mut runner, evt_rx) = build_runner(&cfg, false, true, startup);
    let t0 = Instant::now();

    runner.tick_at(t0);
    assert_eq!(
        runner.service().controller().active_mode(),
        FanMode::Manual { cpu_level: 32, gpu_level: 34 }
    );
    let events = drain(&evt_rx);
    assert!(events.iter().any(|e| {
        matches!(e, WorkerEvent::CommandResult(fb) if !fb.is_error && fb.message_key == "feedback.startup_applied")
    }));

    // İkinci adımda tekrar uygulanmamalı / One-shot: second tick must not re-apply startup
    runner.service().controller().bios().clear_calls();
    runner.tick_at(t0 + Duration::from_secs(1));
    assert!(drain(&evt_rx).iter().all(|e| !matches!(e, WorkerEvent::CommandResult(_))));
}

#[test]
fn worker_auto_applies_saved_curve_and_skips_when_safe_mode_or_disabled() {
    let cfg = fast_config();
    let curve_startup = StartupApplyConfig {
        enabled: true,
        thermal_profile: ThermalProfile::Performance,
        fan_mode: SavedFanMode::Curve,
        fan_curve: cfg.fan_curve.default_curve(),
    };
    let (mut curve_runner, rx_curve) = build_runner(&cfg, false, true, curve_startup.clone());
    curve_runner.tick_at(Instant::now());
    assert!(matches!(curve_runner.service().controller().active_mode(), FanMode::Curve { .. }));
    assert!(drain(&rx_curve).iter().any(|e| {
        matches!(e, WorkerEvent::CommandResult(fb) if !fb.is_error && fb.message_key == "feedback.startup_applied")
    }));

    // Güvenli mod etkinken açılış yazması atlanmalı / Safe mode must skip startup auto-apply
    let (mut safe_runner, rx_safe) = build_runner(&cfg, true, true, curve_startup.clone());
    safe_runner.tick_at(Instant::now());
    assert_eq!(safe_runner.service().controller().active_mode(), FanMode::Auto);
    assert!(drain(&rx_safe).iter().all(|e| !matches!(e, WorkerEvent::CommandResult(_))));

    // auto_apply_on_startup kapalıyken atlanmalı / Disabled flag must skip startup auto-apply
    let mut disabled = curve_startup;
    disabled.enabled = false;
    let (mut off_runner, rx_off) = build_runner(&cfg, false, true, disabled);
    off_runner.tick_at(Instant::now());
    assert_eq!(off_runner.service().controller().active_mode(), FanMode::Auto);
    assert!(drain(&rx_off).iter().all(|e| !matches!(e, WorkerEvent::CommandResult(_))));
}

#[test]
fn user_settings_saved_modes_roundtrip_clamp_forbidden_and_legacy_backcompat() {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = std::env::temp_dir().join(format!("omen_rs_startup_cfg_{nonce}"));
    fs::create_dir_all(&dir).expect("temp dir creates");
    let cfg = fast_config();

    // Eski TOML dosyasında yeni alanlar geriye dönük varsayılanlarla yüklenmeli / Legacy backcompat
    let legacy_path = dir.join("legacy.toml");
    let legacy = "theme = \"dark\"\nsafe_mode = true\nrefresh_ms = 1000\nlanguage = \"tr\"\nconfirm_ogh_override = false\n";
    fs::write(&legacy_path, legacy).expect("legacy writes");
    let loaded_legacy = UserSettings::load_or_default(&legacy_path, &cfg).expect("legacy loads");
    assert!(loaded_legacy.auto_apply_on_startup);
    assert_eq!(loaded_legacy.saved_thermal_profile, ThermalProfile::Balanced);
    assert_eq!(loaded_legacy.saved_fan_mode, SavedFanMode::Auto);

    // 4 fan modu + yasaklı 1..=17 kırpma doğrulaması / All 4 SavedFanMode variants + 8C9C clamp
    let modes = [
        (SavedFanMode::Auto, SavedFanMode::Auto),
        (SavedFanMode::Manual { cpu_level: 5, gpu_level: 99 }, SavedFanMode::Manual { cpu_level: 18, gpu_level: 55 }),
        (SavedFanMode::Curve, SavedFanMode::Curve),
        (SavedFanMode::MaxFan, SavedFanMode::MaxFan),
    ];
    for (idx, (input, expected)) in modes.into_iter().enumerate() {
        let path = dir.join(format!("mode_{idx}.toml"));
        let mut s = UserSettings::from_defaults(&cfg);
        s.saved_thermal_profile = ThermalProfile::Performance;
        s.saved_fan_mode = input;
        s.auto_apply_on_startup = idx % 2 == 0;
        s.save(&path, &cfg).expect("mode save succeeds");
        let rt = UserSettings::load_or_default(&path, &cfg).expect("mode reload succeeds");
        assert_eq!(rt.saved_thermal_profile, ThermalProfile::Performance);
        assert_eq!(rt.saved_fan_mode, expected);
        assert_eq!(rt.auto_apply_on_startup, idx % 2 == 0);
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ui_state_persists_applied_fan_modes_and_profile_across_reload() {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = std::env::temp_dir().join(format!("omen_rs_persist_ui_{nonce}"));
    fs::create_dir_all(&dir).expect("temp dir creates");
    let mut bundle: ConfigBundle = ConfigLoader::load_from_dir(&config_dir()).expect("loads");
    bundle.user_settings = UserSettings::from_defaults(&bundle.app);
    bundle.config_dir = dir.clone();
    let settings_path = bundle.user_settings_path();

    let mut state = UiState::new(bundle);
    state.persist_applied_command(&WorkerCommand::SetThermalProfile(ThermalProfile::Cool));
    state.persist_applied_command(&WorkerCommand::SetFanManual { cpu_level: 30, gpu_level: 36 });
    let reloaded = UserSettings::load_or_default(&settings_path, &state.bundle.app).expect("reload");
    assert_eq!(reloaded.saved_thermal_profile, ThermalProfile::Cool);
    assert_eq!(reloaded.saved_fan_mode, SavedFanMode::Manual { cpu_level: 30, gpu_level: 36 });

    state.persist_applied_command(&WorkerCommand::ApplyFanCurve { curve: state.fan_curve.clone() });
    let reloaded2 = UserSettings::load_or_default(&settings_path, &state.bundle.app).expect("reload");
    assert_eq!(reloaded2.saved_fan_mode, SavedFanMode::Curve);

    state.set_auto_apply_on_startup(false).expect("toggle saves");
    let reloaded3 = UserSettings::load_or_default(&settings_path, &state.bundle.app).expect("reload");
    assert!(!reloaded3.auto_apply_on_startup);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn overheated_startup_engages_thermal_guard_max_fan_and_never_writes_low_manual() {
    let cfg = fast_config();
    let types = cfg.wmi.command_types.clone();
    let startup = StartupApplyConfig {
        enabled: true,
        thermal_profile: ThermalProfile::Quiet,
        fan_mode: SavedFanMode::Manual { cpu_level: 25, gpu_level: 25 },
        fan_curve: cfg.fan_curve.default_curve(),
    };
    // İlk tick_at yolunda CPU 95°C: ThermalGuard MaxFan açmalı ve asla 0x2E {25,25} yazmamalı / Overheated tick
    let (mut runner_tick, rx_tick) = build_runner_with_cpu_temp(&cfg, false, true, startup.clone(), 95.0);
    runner_tick.tick_at(Instant::now());
    assert_eq!(runner_tick.service().controller().active_mode(), FanMode::MaxFan);
    let tick_calls = runner_tick.service().controller().bios().recorded_calls();
    assert!(!tick_calls.iter().any(|c| c.cmd_type == types.set_fan_level && c.payload.starts_with(&[25, 25])));
    assert!(drain(&rx_tick).iter().any(|e| matches!(e, WorkerEvent::CommandResult(fb) if fb.message_key == "guard.alert_cpu")));

    // İlk emit_snapshot_at (RefreshNow / run() başlangıcı) yolunda da aynı koruma geçerli / Overheated initial snapshot
    let (mut runner_init, rx_init) = build_runner_with_cpu_temp(&cfg, false, true, startup, 95.0);
    runner_init.handle_command_at(WorkerCommand::RefreshNow, Instant::now());
    assert_eq!(runner_init.service().controller().active_mode(), FanMode::MaxFan);
    let init_calls = runner_init.service().controller().bios().recorded_calls();
    assert!(!init_calls.iter().any(|c| c.cmd_type == types.set_fan_level && c.payload.starts_with(&[25, 25])));
    assert!(drain(&rx_init).iter().any(|e| matches!(e, WorkerEvent::CommandResult(fb) if fb.message_key == "guard.alert_cpu")));
}
