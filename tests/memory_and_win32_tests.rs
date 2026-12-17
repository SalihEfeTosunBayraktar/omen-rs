use std::path::PathBuf;

use omen_rs::config::{AppConfig, ConfigLoader};
use omen_rs::backend::coexistence::ProcessCoexistenceDetector;
use omen_rs::backend::memory::{measure_self_ram_mb, trim_working_set};
use omen_rs::backend::win32_sysinfo::{
    combine_filetime_u64, compute_cpu_usage_pct, decode_wide_nul, format_windows_os_version,
    read_cpu_brand, read_cpu_times, read_hostname, read_memory_usage_mb, read_os_version,
    CpuTimesSample,
};
use omen_rs::backend::CoexistenceDetector;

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
