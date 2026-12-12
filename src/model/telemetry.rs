use serde::{Deserialize, Serialize};

use crate::model::hardware::HardwareSnapshot;
use crate::model::watchdog::{ThermalGuardStatus, WatchdogState};

// İşlemci telemetrisi / CPU telemetry metrics
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CpuTelemetry {
    pub brand: String,
    pub usage_percent: f32,
    pub temp_celsius: Option<f32>,
}

// Bellek kullanım telemetrisi / System memory telemetry
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryTelemetry {
    pub used_mb: f64,
    pub total_mb: f64,
}

// Harici NVIDIA GPU telemetrisi / Discrete NVIDIA GPU telemetry via NVML
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpuTelemetry {
    pub name: String,
    pub temp_celsius: Option<u32>,
    pub utilization_percent: Option<u32>,
    pub power_watts: Option<f32>,
    pub vram_used_mb: Option<f64>,
    pub vram_total_mb: Option<f64>,
    pub graphics_clock_mhz: Option<u32>,
}

// AC/Pil güç kaynağı durumu / AC or battery power source status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerSource {
    Ac,
    Battery,
    Unknown,
}

// Sistem güç telemetrisi / System power and battery telemetry
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerTelemetry {
    pub source: PowerSource,
    pub battery_percent: Option<u8>,
}

// Tespit edilen tekil OGH süreci / Detected HP Omen Gaming Hub process entry
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoexistenceProcess {
    pub pid: u32,
    pub name: String,
    pub working_set_mb: f64,
    pub is_conflict: bool,
}

// HP OGH çakışma ve RAM özeti / HP OGH coexistence and combined RAM summary
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoexistenceStats {
    pub processes: Vec<CoexistenceProcess>,
    pub total_ram_mb: f64,
    pub conflict_detected: bool,
}

impl CoexistenceStats {
    // Süreç listesinden toplam RAM ve aktif çakışma durumunu hesaplar / Builds stats from processes
    pub fn from_processes(processes: Vec<CoexistenceProcess>) -> Self {
        let total_ram_mb = processes.iter().map(|p| p.working_set_mb).sum();
        let conflict_detected = processes.iter().any(|p| p.is_conflict);
        Self {
            processes,
            total_ram_mb,
            conflict_detected,
        }
    }

    // Aktif çakışan OGH süreçlerinin sayısını döndürür / Returns count of active conflicting processes
    pub fn conflict_count(&self) -> usize {
        self.processes.iter().filter(|p| p.is_conflict).count()
    }

    // Pasif HP servis süreçlerinin sayısını döndürür / Returns count of passive HP service processes
    pub fn passive_count(&self) -> usize {
        self.processes.iter().filter(|p| !p.is_conflict).count()
    }
}

// Grafik geçmişi için tekil zaman noktası / Single rolling history sample for charts
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetrySample {
    pub timestamp_secs: u64,
    pub cpu_usage_percent: f32,
    pub cpu_temp_celsius: Option<f32>,
    pub gpu_temp_celsius: Option<f32>,
    pub gpu_util_percent: Option<f32>,
    pub cpu_fan_rpm: Option<u32>,
    pub gpu_fan_rpm: Option<u32>,
}

// Sistem düzeyinde ham telemetri paketi / Raw system telemetry package
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemTelemetry {
    pub hostname: String,
    pub os_version: String,
    pub cpu: CpuTelemetry,
    pub memory: MemoryTelemetry,
    pub gpu: Option<GpuTelemetry>,
    pub power: PowerTelemetry,
}

// İzleme servisinin birleştirilmiş çıktısı / Combined snapshot produced by MonitorService
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonitorSnapshot {
    pub telemetry: SystemTelemetry,
    pub hardware: Option<HardwareSnapshot>,
    pub hardware_error: Option<String>,
    pub coexistence: CoexistenceStats,
    pub watchdog_state: WatchdogState,
    pub thermal_guard_status: ThermalGuardStatus,
}

impl MonitorSnapshot {
    // Termal koruma anlık durum referansını döndürür / Returns thermal guard status reference
    pub fn thermal_guard_status(&self) -> &ThermalGuardStatus {
        &self.thermal_guard_status
    }
}
