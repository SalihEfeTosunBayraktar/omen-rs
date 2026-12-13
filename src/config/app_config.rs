use serde::{Deserialize, Serialize};

use crate::config::autostart_config::AutostartConfig;
use crate::config::fan_curve_config::FanCurveSection;
use crate::config::flyout_config::FlyoutConfig;
use crate::config::memory_config::MemoryConfig;
use crate::config::wmi_config::WmiConfig;
use crate::model::error::ConfigError;
use crate::model::hardware::{GpuPowerPreset, ThermalPolicyVersion, ThermalProfile};

// Uygulama üst yapılandırması / Root application configuration loaded from config/app.toml
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppConfig {
    pub app: AppMetadata,
    pub polling: PollingConfig,
    pub watchdog: WatchdogConfig,
    pub wmi: WmiConfig,
    pub fan_safety: FanSafetyConfig,
    pub thermal_guard: ThermalGuardConfig,
    pub thermal_policy: ThermalPolicyConfig,
    pub gpu_power_presets: GpuPowerPresetsConfig,
    pub coexistence: CoexistenceConfig,
    pub memory: MemoryConfig,
    #[serde(default)]
    pub flyout: FlyoutConfig,
    pub autostart: AutostartConfig,
    pub defaults: DefaultUserPrefs,
    pub fan_curve: FanCurveSection,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppMetadata {
    pub name: String,
    pub version: String,
    pub target_board: String,
    pub target_model: String,
    pub i18n_file: String,
    pub theme_file: String,
    pub user_settings_file: String,
    pub cli_probe_flag: String,
    pub cli_lang_flag: String,
    pub cli_help_flag: String,
    pub cli_screenshot_flag: String,
    pub cli_theme_flag: String,
    pub cli_tab_flag: String,
    pub cli_minimized_flag: String,
    pub cli_show_flag: String,
    pub cli_boot_safe_flag: String,
    pub tab_main: String,
    pub tab_dashboard: String,
    pub tab_thermal: String,
    pub tab_manual: String,
    pub tab_curve: String,
    pub tab_coexistence: String,
    pub tab_settings: String,
    pub windows_font_path: String,
    pub windows_mono_font_path: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PollingConfig {
    pub telemetry_interval_ms: u64,
    pub hardware_interval_ms: u64,
    pub coexistence_interval_ms: u64,
    pub history_capacity: usize,
    pub min_refresh_ms: u64,
    pub max_refresh_ms: u64,
    pub ui_min_refresh_ms: u64,
    pub ui_max_refresh_ms: u64,
    pub ui_refresh_step_ms: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WatchdogConfig {
    pub keepalive_interval_secs: u64,
    pub ec_timeout_secs: u64,
    pub step_delay_ms: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FanSafetyConfig {
    pub auto_level: u8,
    pub forbidden_min_level: u8,
    pub forbidden_max_level: u8,
    pub fallback_min_level: u8,
    pub fallback_max_level: u8,
    pub fallback_fan_count: u8,
    pub zero_rpm_max_temp_c: f32,
}

// Otomatik acil termal koruma eşikleri / Automatic thermal runaway failsafe thresholds
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ThermalGuardConfig {
    pub enabled: bool,
    pub cpu_emergency_temp_c: f32,
    pub gpu_emergency_temp_c: f32,
    pub stall_temp_c: f32,
    pub stall_rpm_threshold: u32,
    pub stall_consecutive_ticks: u32,
    pub release_hysteresis_c: f32,
}

impl ThermalGuardConfig {
    // Termal koruma eşiklerinin tutarlılığını doğrular / Validates thermal guard threshold invariants
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.release_hysteresis_c <= 0.0
            || self.cpu_emergency_temp_c <= self.release_hysteresis_c
            || self.gpu_emergency_temp_c <= self.release_hysteresis_c
        {
            return Err(ConfigError::Validation(
                "thermal_guard emergency temps must exceed positive release_hysteresis_c".into(),
            ));
        }
        if self.stall_temp_c <= 0.0 || self.stall_consecutive_ticks == 0 {
            return Err(ConfigError::Validation(
                "thermal_guard stall_temp_c and stall_consecutive_ticks must be positive".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ThermalPolicyBytes {
    pub balanced: u8,
    pub performance: u8,
    pub cool: u8,
    pub quiet: u8,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ThermalPolicyConfig {
    pub v0: ThermalPolicyBytes,
    pub v1: ThermalPolicyBytes,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct GpuPowerPresetsConfig {
    pub low_power: [u8; 3],
    pub balanced: [u8; 3],
    pub performance: [u8; 3],
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CoexistenceConfig {
    pub ogh_processes: Vec<String>,
    #[serde(default)]
    pub ogh_passive_processes: Vec<String>,
    pub ogh_services: Vec<String>,
    pub bytes_per_mb: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DefaultUserPrefs {
    pub theme: String,
    pub safe_mode: bool,
    pub refresh_ms: u64,
    pub language: String,
    pub confirm_ogh_override: bool,
    pub close_to_tray: bool,
    pub autostart_enabled: bool,
    pub start_minimized: bool,
    pub auto_apply_on_startup: bool,
}

const MIN_ACPI_INPUT_BYTES: usize = 4;

impl AppConfig {
    // Yapılandırma güvenlik sınırlarını doğrular / Validates safety-critical config invariants
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.watchdog.keepalive_interval_secs == 0
            || self.watchdog.keepalive_interval_secs >= self.watchdog.ec_timeout_secs
        {
            return Err(ConfigError::Validation(
                "keepalive_interval_secs must be between 1 and ec_timeout_secs - 1".into(),
            ));
        }
        if self.wmi.signature.len() != self.wmi.min_input_size
            || self.wmi.min_input_size < MIN_ACPI_INPUT_BYTES
        {
            return Err(ConfigError::Validation(
                "wmi signature and min_input_size must be at least 4 bytes".into(),
            ));
        }
        if self.fan_safety.fallback_min_level <= self.fan_safety.forbidden_max_level
            || self.fan_safety.fallback_max_level < self.fan_safety.fallback_min_level
            || self.fan_safety.zero_rpm_max_temp_c < 0.0
        {
            return Err(ConfigError::Validation(
                "fan fallback min/max levels violate forbidden range".into(),
            ));
        }
        if self.polling.history_capacity == 0 || self.coexistence.bytes_per_mb <= 0.0 {
            return Err(ConfigError::Validation(
                "history_capacity and bytes_per_mb must be positive".into(),
            ));
        }
        self.thermal_guard.validate()?;
        self.fan_curve.validate()?;
        self.memory.validate()?;
        self.flyout.validate()?;
        self.autostart.validate()?;
        Ok(())
    }

    // Seçilen termal sürüm ve profil için WMI baytını çözer / Resolves WMI mode byte for policy version
    pub fn resolve_thermal_byte(
        &self,
        version: ThermalPolicyVersion,
        profile: ThermalProfile,
    ) -> Option<u8> {
        let map = match version {
            ThermalPolicyVersion::V0 => &self.thermal_policy.v0,
            ThermalPolicyVersion::V1 | ThermalPolicyVersion::V2 => &self.thermal_policy.v1,
            ThermalPolicyVersion::Unknown(_) => return None,
        };
        let byte = match profile {
            ThermalProfile::Balanced => map.balanced,
            ThermalProfile::Performance => map.performance,
            ThermalProfile::Cool => map.cool,
            ThermalProfile::Quiet => map.quiet,
        };
        Some(byte)
    }

    // GPU güç ön ayarı baytlarını döndürür / Returns GPU power preset tuple [ctgp, ppab, dstate]
    pub fn resolve_gpu_power_preset(&self, preset: GpuPowerPreset) -> [u8; 3] {
        match preset {
            GpuPowerPreset::LowPower => self.gpu_power_presets.low_power,
            GpuPowerPreset::Balanced => self.gpu_power_presets.balanced,
            GpuPowerPreset::Performance => self.gpu_power_presets.performance,
        }
    }
}
