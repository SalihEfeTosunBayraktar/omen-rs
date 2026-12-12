use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use omen_rs::config::{AppConfig, ConfigLoader, MemoryConfig};
use omen_rs::hardware::coexistence::ProcessCoexistenceDetector;
use omen_rs::hardware::memory::{measure_self_ram_mb, trim_working_set, MemoryTrimScheduler};
use omen_rs::hardware::mock_bios::{
    MockBiosTransport, MockCoexistenceDetector, MockTelemetryProvider,
};
use omen_rs::hardware::win32_sysinfo::{
    combine_filetime_u64, compute_cpu_usage_pct, decode_wide_nul, format_windows_os_version,
    read_cpu_brand, read_cpu_times, read_hostname, read_memory_usage_mb, read_os_version,
    CpuTimesSample,
};
use omen_rs::hardware::CoexistenceDetector;
use omen_rs::model::hardware::FanMode;
use omen_rs::model::telemetry::{
    CoexistenceStats, CpuTelemetry, MemoryTelemetry, MonitorSnapshot, PowerSource, PowerTelemetry,
    SystemTelemetry,
};
use omen_rs::model::watchdog::{ThermalGuardStatus, WatchdogState};
use omen_rs::service::MonitorService;
use omen_rs::ui::tray_tooltip::{TrayTooltipTemplate, WorkerHiddenState};
use omen_rs::ui::worker::{WorkerEvent, WorkerRunner};

fn load_app_config() -> AppConfig {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    ConfigLoader::load_from_dir(&dir)
        .expect("config should load")
        .app
}

#[test]
fn cpu_usage_calculation_handles_happy_path_and_edge_cases() {
    let prev = CpuTimesSample { idle: 100, kernel: 200, user: 100 };
    let cur = CpuTimesSample { idle: 150, kernel: 300, user: 200 };
    // total = 100 + 100 = 200, idle = 50, busy = 150 => 75%
    let pct = compute_cpu_usage_pct(prev, cur).expect("non-zero delta should compute");
    assert!((pct - 75.0).abs() < 0.01);

    // Sıfır fark durumunda None dönmeli / Zero delta returns None
    assert_eq!(compute_cpu_usage_pct(cur, cur), None);

    // Tamamen boşta => %0 / Fully idle yields 0%
    let idle_only = CpuTimesSample { idle: 250, kernel: 400, user: 200 };
    assert_eq!(compute_cpu_usage_pct(cur, idle_only), Some(0.0));

    // Boşta süre hiç artmadıysa => %100 / Zero idle growth yields 100%
    let full_busy = CpuTimesSample { idle: 150, kernel: 350, user: 250 };
    assert_eq!(compute_cpu_usage_pct(cur, full_busy), Some(100.0));
}

#[test]
fn windows_os_version_and_wide_helpers_format_cleanly() {
    assert_eq!(
        format_windows_os_version("Windows 10 Home", Some(26100), "24H2"),
        "Windows 11 Home 24H2"
    );
    assert_eq!(
        format_windows_os_version("Windows 10 Pro", Some(19045), "22H2"),
        "Windows 10 Pro 22H2"
    );
    assert_eq!(
        format_windows_os_version("Windows 11 Pro", Some(22631), ""),
        "Windows 11 Pro"
    );
    assert_eq!(combine_filetime_u64(0x0000_0002, 0x0000_0005), 0x0000_0002_0000_0005);

    let wide: Vec<u16> = "  OmenCap.exe \0ignored".encode_utf16().collect();
    assert_eq!(decode_wide_nul(&wide), "OmenCap.exe");
}

#[test]
fn memory_trim_scheduler_enforces_startup_and_hidden_intervals() {
    let cfg = MemoryConfig {
        trim_on_startup_secs: 2,
        trim_on_hide: true,
        hidden_trim_interval_secs: 60,
        restore_redraw_frames: 4,
    };
    assert!(cfg.validate().is_ok());

    let t0 = Instant::now();
    let mut sched = MemoryTrimScheduler::new(t0);
    assert!(!sched.should_trim_startup(t0 + Duration::from_secs(1), &cfg));
    assert!(sched.should_trim_startup(t0 + Duration::from_secs(2), &cfg));
    // Tek seferlik olmalı / Startup trim must fire only once
    assert!(!sched.should_trim_startup(t0 + Duration::from_secs(10), &cfg));

    let t_hide = t0 + Duration::from_secs(20);
    assert!(sched.on_window_hidden(t_hide, &cfg));
    assert!(!sched.should_trim_while_hidden(t_hide + Duration::from_secs(30), &cfg));
    assert!(sched.should_trim_while_hidden(t_hide + Duration::from_secs(60), &cfg));
    assert!(!sched.should_trim_while_hidden(t_hide + Duration::from_secs(90), &cfg));

    let invalid = MemoryConfig {
        trim_on_startup_secs: 2,
        trim_on_hide: true,
        hidden_trim_interval_secs: 0,
        restore_redraw_frames: 4,
    };
    assert!(invalid.validate().is_err());

    let zero_burst = MemoryConfig {
        trim_on_startup_secs: 2,
        trim_on_hide: true,
        hidden_trim_interval_secs: 60,
        restore_redraw_frames: 0,
    };
    assert!(zero_burst.validate().is_err());
}

fn build_idle_telemetry(cpu_temp: f32) -> SystemTelemetry {
    SystemTelemetry {
        hostname: "VICTUS-IDLE".into(),
        os_version: "Windows 11 Home".into(),
        cpu: CpuTelemetry { brand: "Ryzen 7".into(), usage_percent: 12.0, temp_celsius: Some(cpu_temp) },
        memory: MemoryTelemetry { used_mb: 8000.0, total_mb: 32000.0 },
        gpu: None,
        power: PowerTelemetry { source: PowerSource::Ac, battery_percent: Some(100) },
    }
}

fn sample_tooltip_template() -> TrayTooltipTemplate {
    TrayTooltipTemplate {
        brand: "Omen-RS".into(),
        cpu: "CPU".into(),
        gpu: "GPU".into(),
        na: "--".into(),
        mode_auto: "BIOS Otomatik".into(),
        mode_manual: "Manuel".into(),
        mode_curve: "Özel Eğri".into(),
        mode_max: "Maksimum Fan".into(),
    }
}

#[test]
fn hidden_worker_suppresses_snapshot_flood_and_formats_tray_tooltip() {
    let cfg = load_app_config();
    let bios = MockBiosTransport::victus_8c9c(&cfg, 1);
    let telemetry = MockTelemetryProvider { snapshot: build_idle_telemetry(48.0) };
    let coexistence = MockCoexistenceDetector {
        stats: CoexistenceStats { processes: vec![], total_ram_mb: 0.0, conflict_detected: false },
    };
    let service = MonitorService::new(bios, telemetry, coexistence, cfg.clone(), true);
    let (evt_tx, evt_rx) = mpsc::channel();
    let hidden_flag = Arc::new(AtomicBool::new(true));
    let hidden_state = WorkerHiddenState::new(Arc::clone(&hidden_flag), None);
    let mut runner = WorkerRunner::new_with_service(service, cfg, 1000, evt_tx, None)
        .with_hidden_state(hidden_state);

    let t0 = Instant::now();
    runner.tick_at(t0);
    assert!(evt_rx.try_recv().is_err(), "hidden worker must not flood snapshot channel");
    hidden_flag.store(false, Ordering::Relaxed);
    runner.tick_at(t0 + Duration::from_secs(1));
    assert!(matches!(evt_rx.try_recv(), Ok(WorkerEvent::Snapshot(_))));

    let monitor = MonitorSnapshot {
        telemetry: build_idle_telemetry(52.4),
        hardware: None,
        hardware_error: None,
        coexistence: CoexistenceStats { processes: vec![], total_ram_mb: 0.0, conflict_detected: false },
        watchdog_state: WatchdogState::Idle,
        thermal_guard_status: ThermalGuardStatus::Monitoring,
    };
    assert_eq!(sample_tooltip_template().format(&monitor, FanMode::Auto), "Omen-RS · CPU 52°C · GPU -- · BIOS Otomatik");
}

#[cfg(windows)]
#[test]
fn native_win32_telemetry_coexistence_and_trim_work_live() {
    let cfg = load_app_config();
    assert!(!read_hostname().is_empty());
    assert!(!read_cpu_brand().is_empty());
    assert!(read_os_version().contains("Windows"));
    assert!(read_cpu_times().is_some());

    let mem = read_memory_usage_mb(cfg.coexistence.bytes_per_mb);
    assert!(mem.total_mb > 0.0);
    assert!(mem.used_mb > 0.0 && mem.used_mb <= mem.total_mb);
    assert_eq!(read_memory_usage_mb(0.0).total_mb, 0.0);

    // Kendi test sürecimizi Toolhelp32 + K32GetProcessMemoryInfo ile bulabilmeli / Self-match scan
    let self_stem = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
        .expect("current exe stem should resolve");
    let mut coex_cfg = cfg.coexistence.clone();
    coex_cfg.ogh_processes = vec![self_stem];
    let mut detector = ProcessCoexistenceDetector::new(coex_cfg);
    let stats = detector.scan_coexistence();
    assert!(stats.conflict_detected);
    assert!(stats.processes.iter().any(|p| p.pid == std::process::id() && p.working_set_mb > 0.0));

    assert!(measure_self_ram_mb(cfg.coexistence.bytes_per_mb) > 0.0);
    assert_eq!(measure_self_ram_mb(0.0), 0.0);
    assert!(trim_working_set());
}
