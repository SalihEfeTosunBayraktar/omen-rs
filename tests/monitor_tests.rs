use std::path::PathBuf;
use std::time::{Duration, Instant};

use omen_rs::config::{ConfigBundle, ConfigLoader};
use omen_rs::hardware::mock_bios::{
    MockBiosTransport, MockCoexistenceDetector, MockTelemetryProvider,
};
use omen_rs::hardware::ProcessCoexistenceDetector;
use omen_rs::model::telemetry::{
    CoexistenceProcess, CoexistenceStats, CpuTelemetry, GpuTelemetry, MemoryTelemetry, PowerSource,
    PowerTelemetry, SystemTelemetry,
};
use omen_rs::service::{format_probe_report, MonitorService, RingBuffer};

fn load_bundle() -> ConfigBundle {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    ConfigLoader::load_from_dir(&dir).expect("config bundle should load")
}

fn sample_telemetry() -> SystemTelemetry {
    SystemTelemetry {
        hostname: "VICTUS-TEST".into(),
        os_version: "Windows 11".into(),
        cpu: CpuTelemetry {
            brand: "AMD Ryzen 7 8845HS".into(),
            usage_percent: 22.5,
            temp_celsius: Some(58.5),
        },
        memory: MemoryTelemetry {
            used_mb: 8192.0,
            total_mb: 16384.0,
        },
        gpu: Some(GpuTelemetry {
            name: "NVIDIA GeForce RTX 4070 Laptop GPU".into(),
            temp_celsius: Some(54),
            utilization_percent: Some(12),
            power_watts: Some(18.4),
            vram_used_mb: Some(1024.0),
            vram_total_mb: Some(8192.0),
            graphics_clock_mhz: Some(1980),
        }),
        power: PowerTelemetry {
            source: PowerSource::Ac,
            battery_percent: Some(100),
        },
    }
}

fn sample_coexistence() -> CoexistenceStats {
    CoexistenceStats::from_processes(vec![CoexistenceProcess {
        pid: 4242,
        name: "OmenCommandCenterBackground.exe".into(),
        working_set_mb: 260.5,
        is_conflict: true,
    }])
}

#[test]
fn ring_buffer_evicts_oldest_when_capacity_exceeded() {
    let mut ring = RingBuffer::new(3);
    for val in 1..=5 {
        ring.push(val);
    }
    assert_eq!(ring.len(), 3);
    let collected: Vec<i32> = ring.iter().copied().collect();
    assert_eq!(collected, vec![3, 4, 5]);
    assert_eq!(ring.latest(), Some(&5));
}

#[test]
fn monitor_service_records_history_and_formats_localized_probe() {
    let bundle = load_bundle();
    let bios = MockBiosTransport::victus_8c9c(&bundle.app, 1);
    let telemetry = MockTelemetryProvider {
        snapshot: sample_telemetry(),
    };
    let coexistence = MockCoexistenceDetector {
        stats: sample_coexistence(),
    };
    let mut svc = MonitorService::new(bios, telemetry, coexistence, bundle.app.clone(), true);

    let snap = svc.sample_with_timestamp(Instant::now(), 1000);
    assert!(snap.hardware.is_some());
    assert!(snap.hardware_error.is_none());
    assert_eq!(svc.history().len(), 1);
    assert_eq!(svc.history().latest().unwrap().cpu_fan_rpm, Some(2400));

    let tr_report = format_probe_report(&snap, &bundle.i18n, "tr", true);
    assert!(tr_report.contains("Omen-RS Donanım Tanı Raporu"));
    assert!(tr_report.contains("2400 RPM"));

    let en_report = format_probe_report(&snap, &bundle.i18n, "en", true);
    assert!(en_report.contains("Omen-RS Hardware Diagnostic Report"));
}

#[test]
fn monitor_service_handles_non_elevated_access_denied_gracefully() {
    let bundle = load_bundle();
    let bios = MockBiosTransport::new(false);
    let telemetry = MockTelemetryProvider {
        snapshot: sample_telemetry(),
    };
    let coexistence = MockCoexistenceDetector {
        stats: sample_coexistence(),
    };
    let mut svc = MonitorService::new(bios, telemetry, coexistence, bundle.app.clone(), true);

    let snap = svc.sample_with_timestamp(Instant::now(), 2000);
    assert!(snap.hardware.is_none());
    assert!(snap.hardware_error.is_some());
    assert_eq!(snap.telemetry.hostname, "VICTUS-TEST");
    assert!(snap.coexistence.conflict_detected);

    let report = format_probe_report(&snap, &bundle.i18n, "tr", false);
    assert!(report.contains("Erişim reddedildi"));
    // Yönetici yetkisi yoksa WMI kısa devre edilmeli / Non-admin short-circuits WMI without calls
    assert!(svc.controller().bios().recorded_calls().is_empty());
}

#[test]
fn monitor_service_honors_hardware_and_coexistence_intervals() {
    let bundle = load_bundle();
    let bios = MockBiosTransport::victus_8c9c(&bundle.app, 1);
    let telemetry = MockTelemetryProvider { snapshot: sample_telemetry() };
    let coexistence = MockCoexistenceDetector { stats: sample_coexistence() };
    let mut svc = MonitorService::new(bios, telemetry, coexistence, bundle.app.clone(), true);

    let t0 = Instant::now();
    let _ = svc.sample_with_timestamp(t0, 1000);
    let initial_calls = svc.controller().bios().recorded_calls().len();
    assert!(initial_calls > 0);

    // hardware_interval_ms (2000ms) dolmadan WMI tekrar çağrılmamalı / Cached before interval elapses
    let _ = svc.sample_with_timestamp(t0 + Duration::from_millis(500), 1001);
    assert_eq!(svc.controller().bios().recorded_calls().len(), initial_calls);

    // Süre dolunca WMI yeniden sorgulanmalı / Re-polled once hardware interval elapses
    let _ = svc.sample_with_timestamp(t0 + Duration::from_millis(2100), 1003);
    assert!(svc.controller().bios().recorded_calls().len() > initial_calls);
}

#[test]
fn coexistence_detector_matches_case_insensitive_with_or_without_exe() {
    let bundle = load_bundle();
    let detector = ProcessCoexistenceDetector::new(bundle.app.coexistence);
    assert!(detector.matches_target("OmenCommandCenterBackground.exe"));
    assert!(detector.matches_target("omencommandcenterbackground"));
    assert!(detector.matches_target("OMENOverlay.EXE"));
    assert!(detector.matches_target("OmenCap.exe"));
    assert!(detector.is_conflicting_target("OmenCommandCenterBackground.exe"));
    assert!(detector.is_conflicting_target("OMENOverlay.EXE"));
    assert!(!detector.is_conflicting_target("OmenCap.exe"));
    assert!(detector.is_passive_target("OmenCap.exe"));
    assert!(!detector.matches_target("explorer.exe"));
    assert!(!detector.matches_target("omen-rs.exe"));
}
