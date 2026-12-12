use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use nvml_wrapper::Nvml;

use crate::config::AppConfig;
use crate::hardware::bios_trait::TelemetryProvider;
use crate::hardware::thermal_wmi::ThermalWmiReader;
use crate::hardware::win32_sysinfo::{
    compute_cpu_usage_pct, read_cpu_brand, read_cpu_times, read_hostname, read_memory_usage_mb,
    read_os_version, CpuTimesSample,
};
use crate::model::telemetry::{
    CpuTelemetry, GpuTelemetry, MemoryTelemetry, PowerSource, PowerTelemetry, SystemTelemetry,
};

const MILLIWATTS_PER_WATT: f32 = 1000.0;
const BATTERY_MAX_PERCENT: u8 = 100;
const GPU_INDEX_PRIMARY: u32 = 0;

// Yönetici yetkisi gerektirmeyen sıfır-ek-yüklü Win32 canlı telemetri sağlayıcısı / Zero-overhead Win32 telemetry
pub struct SystemTelemetryProvider {
    prev_cpu_times: Option<CpuTimesSample>,
    last_cpu_usage: f32,
    thermal_reader: ThermalWmiReader,
    nvml: Option<Nvml>,
    hostname: String,
    os_version: String,
    cpu_brand: String,
    config: AppConfig,
}

impl SystemTelemetryProvider {
    // Sabit sistem kimliklerini bir kez önbelleğe alır ve ilk CPU zamanını ölçer / Caches static info
    pub fn new(config: AppConfig) -> Self {
        let prev_cpu_times = read_cpu_times();
        let cpu_brand = read_cpu_brand();
        let hostname = read_hostname();
        let os_version = read_os_version();
        let thermal_reader = ThermalWmiReader::new(config.wmi.clone());
        let nvml = Nvml::init().ok();
        Self {
            prev_cpu_times,
            last_cpu_usage: 0.0,
            thermal_reader,
            nvml,
            hostname,
            os_version,
            cpu_brand,
            config,
        }
    }

    fn read_cpu_telemetry(&mut self) -> CpuTelemetry {
        if let Some(cur) = read_cpu_times() {
            if let Some(prev) = self.prev_cpu_times {
                if let Some(pct) = compute_cpu_usage_pct(prev, cur) {
                    self.last_cpu_usage = pct;
                    self.prev_cpu_times = Some(cur);
                }
            } else {
                self.prev_cpu_times = Some(cur);
            }
        }
        CpuTelemetry {
            brand: self.cpu_brand.clone(),
            usage_percent: self.last_cpu_usage,
            temp_celsius: self.thermal_reader.read_celsius(),
        }
    }

    fn read_memory_telemetry(&self) -> MemoryTelemetry {
        read_memory_usage_mb(self.config.coexistence.bytes_per_mb)
    }

    fn read_gpu_telemetry(&self) -> Option<GpuTelemetry> {
        let nvml = self.nvml.as_ref()?;
        let device = nvml.device_by_index(GPU_INDEX_PRIMARY).ok()?;
        let name = device.name().ok()?;
        let temp_celsius = device.temperature(TemperatureSensor::Gpu).ok();
        let utilization_percent = device.utilization_rates().ok().map(|u| u.gpu);
        let power_watts = device
            .power_usage()
            .ok()
            .map(|mw| (mw as f32) / MILLIWATTS_PER_WATT);
        let divisor = self.config.coexistence.bytes_per_mb;
        let (vram_used_mb, vram_total_mb) = device
            .memory_info()
            .ok()
            .map(|m| (Some(m.used as f64 / divisor), Some(m.total as f64 / divisor)))
            .unwrap_or((None, None));
        let graphics_clock_mhz = device.clock_info(Clock::Graphics).ok();
        Some(GpuTelemetry {
            name,
            temp_celsius,
            utilization_percent,
            power_watts,
            vram_used_mb,
            vram_total_mb,
            graphics_clock_mhz,
        })
    }
}

impl TelemetryProvider for SystemTelemetryProvider {
    fn collect_telemetry(&mut self) -> SystemTelemetry {
        let cpu = self.read_cpu_telemetry();
        let memory = self.read_memory_telemetry();
        let gpu = self.read_gpu_telemetry();
        let power = read_power_telemetry();
        SystemTelemetry {
            hostname: self.hostname.clone(),
            os_version: self.os_version.clone(),
            cpu,
            memory,
            gpu,
            power,
        }
    }
}

#[cfg(windows)]
fn read_power_telemetry() -> PowerTelemetry {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return PowerTelemetry {
            source: PowerSource::Unknown,
            battery_percent: None,
        };
    }
    let source = match status.ACLineStatus {
        1 => PowerSource::Ac,
        0 => PowerSource::Battery,
        _ => PowerSource::Unknown,
    };
    let battery_percent = if status.BatteryLifePercent <= BATTERY_MAX_PERCENT {
        Some(status.BatteryLifePercent)
    } else {
        None
    };
    PowerTelemetry {
        source,
        battery_percent,
    }
}

#[cfg(not(windows))]
fn read_power_telemetry() -> PowerTelemetry {
    PowerTelemetry {
        source: PowerSource::Unknown,
        battery_percent: None,
    }
}
