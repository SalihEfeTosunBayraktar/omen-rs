use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::app_config::AppConfig;
use crate::config::keyboard_config::KeyboardSettings;
use crate::model::error::ConfigError;
use crate::model::fan_curve::{FanCurveConfig, SavedFanProfile};
use crate::model::hardware::{SavedFanMode, ThermalProfile};
use crate::service::curve_evaluator::sanitize_curve;

const TMP_EXTENSION: &str = "toml.tmp";

// Eski user_settings.toml dosyaları için geriye dönük varsayılanlar / Backwards-compatible defaults
fn default_close_to_tray() -> bool {
    true
}

fn default_start_minimized() -> bool {
    true
}

fn default_auto_apply_on_startup() -> bool {
    true
}

// Kullanıcı arayüzünden değiştirilebilen kalıcı ayarlar / Persistent user preferences saved to config/user_settings.toml
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct UserSettings {
    pub theme: String,
    pub safe_mode: bool,
    pub refresh_ms: u64,
    pub language: String,
    pub confirm_ogh_override: bool,
    #[serde(default = "default_close_to_tray")]
    pub close_to_tray: bool,
    #[serde(default)]
    pub autostart_enabled: bool,
    #[serde(default = "default_start_minimized")]
    pub start_minimized: bool,
    #[serde(default = "default_auto_apply_on_startup")]
    pub auto_apply_on_startup: bool,
    #[serde(default)]
    pub saved_thermal_profile: ThermalProfile,
    #[serde(default)]
    pub active_fan_profile_id: Option<String>,
    #[serde(default)]
    pub curve_chart_expanded: bool,
    // Tablo veya skaler olarak serileşebileceği için tüm skalerlerden sonra ve tablolardan önce durur / Positioned for valid TOML
    #[serde(default)]
    pub saved_fan_mode: SavedFanMode,
    #[serde(default)]
    pub fan_curve: FanCurveConfig,
    #[serde(default)]
    pub saved_fan_profiles: Vec<SavedFanProfile>,
    #[serde(default)]
    pub keyboard: KeyboardSettings,
}

impl UserSettings {
    // Varsayılan tercihlerden örnek oluşturur / Builds settings from AppConfig defaults
    pub fn from_defaults(config: &AppConfig) -> Self {
        let defaults = &config.defaults;
        Self {
            theme: defaults.theme.clone(),
            safe_mode: defaults.safe_mode,
            refresh_ms: defaults.refresh_ms,
            language: defaults.language.clone(),
            confirm_ogh_override: defaults.confirm_ogh_override,
            close_to_tray: defaults.close_to_tray,
            autostart_enabled: defaults.autostart_enabled,
            start_minimized: defaults.start_minimized,
            auto_apply_on_startup: defaults.auto_apply_on_startup,
            saved_thermal_profile: ThermalProfile::Balanced,
            saved_fan_mode: SavedFanMode::Auto,
            fan_curve: config.fan_curve.default_curve(),
            saved_fan_profiles: Vec::new(),
            active_fan_profile_id: None,
            curve_chart_expanded: false,
            keyboard: KeyboardSettings::default(),
        }
    }

    // Varsa diskten okur, yoksa varsayılanları döndürür / Loads persisted settings or falls back to defaults
    pub fn load_or_default(path: &Path, config: &AppConfig) -> Result<Self, ConfigError> {
        if !path.exists() {
            return Ok(Self::from_defaults(config));
        }
        let raw = fs::read_to_string(path).map_err(|source| ConfigError::Io {
            path: path.display().to_string(),
            source,
        })?;
        let mut parsed: Self = toml::from_str(&raw).map_err(|source| ConfigError::TomlParse {
            path: path.display().to_string(),
            source,
        })?;
        parsed.normalize(config);
        Ok(parsed)
    }

    // Ayarları geçici dosya + yeniden adlandırma ile atomik kaydeder / Atomic temp+rename settings save
    pub fn save(&self, path: &Path, config: &AppConfig) -> Result<(), ConfigError> {
        let mut normalized = self.clone();
        normalized.normalize(config);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| ConfigError::Io {
                path: parent.display().to_string(),
                source,
            })?;
        }
        let encoded = toml::to_string_pretty(&normalized)?;
        let tmp_path = path.with_extension(TMP_EXTENSION);
        fs::write(&tmp_path, encoded).map_err(|source| ConfigError::Io {
            path: tmp_path.display().to_string(),
            source,
        })?;
        fs::rename(&tmp_path, path).map_err(|source| {
            let _ = fs::remove_file(&tmp_path);
            ConfigError::Io {
                path: path.display().to_string(),
                source,
            }
        })
    }

    // Yenileme aralığını, fan modunu, eğrisini ve kayıtlı profilleri sınırlar / Normalizes settings bounds
    pub fn normalize(&mut self, config: &AppConfig) {
        self.clamp_refresh(config);
        self.normalize_saved_fan_mode(config);
        if self.fan_curve.points.is_empty() {
            self.fan_curve = config.fan_curve.default_curve();
        } else {
            self.fan_curve = sanitize_curve(&self.fan_curve, &config.fan_curve);
        }
        self.normalize_saved_profiles(config);
        self.keyboard.normalize(&config.keyboard);
    }

    // 8C9C yasaklı 1..=17 aralığını asla bırakmadan manuel seviyeleri kırpar / Clamps saved manual bounds
    fn normalize_saved_fan_mode(&mut self, config: &AppConfig) {
        if let SavedFanMode::Manual { cpu_level, gpu_level } = self.saved_fan_mode {
            let safety = &config.fan_safety;
            let min = safety
                .fallback_min_level
                .max(safety.forbidden_max_level.saturating_add(1));
            let max = safety.fallback_max_level.max(min);
            self.saved_fan_mode = SavedFanMode::Manual {
                cpu_level: cpu_level.clamp(min, max),
                gpu_level: gpu_level.clamp(min, max),
            };
        }
    }

    fn normalize_saved_profiles(&mut self, config: &AppConfig) {
        let curve_cfg = &config.fan_curve;
        let mut seen_ids = HashSet::new();
        let mut cleaned = Vec::new();
        for mut profile in self.saved_fan_profiles.drain(..) {
            let id = profile.id.trim().to_string();
            let name: String = profile
                .name
                .trim()
                .chars()
                .take(curve_cfg.max_profile_name_len)
                .collect();
            if id.is_empty() || name.is_empty() || !seen_ids.insert(id.clone()) {
                continue;
            }
            profile.id = id;
            profile.name = name;
            profile.curve = sanitize_curve(&profile.curve, curve_cfg);
            cleaned.push(profile);
            if cleaned.len() >= curve_cfg.max_saved_profiles {
                break;
            }
        }
        self.saved_fan_profiles = cleaned;
        if let Some(ref active_id) = self.active_fan_profile_id {
            if !self.saved_fan_profiles.iter().any(|p| &p.id == active_id) {
                self.active_fan_profile_id = None;
            }
        }
    }

    // Yenileme aralığını yapılandırılan sınırlara kırpar / Clamps refresh_ms to configured polling bounds
    pub fn clamp_refresh(&mut self, config: &AppConfig) {
        self.refresh_ms = self
            .refresh_ms
            .clamp(config.polling.min_refresh_ms, config.polling.max_refresh_ms);
    }
}
