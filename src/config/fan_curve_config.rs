use serde::{Deserialize, Serialize};

use crate::model::error::ConfigError;
use crate::model::fan_curve::{
    FanCurveConfig, FanCurvePoint, FanCurvePresetId, FanCurveSensor,
};

const MAX_PERCENT_BOUND: u8 = 100;
const MIN_CURVE_POINTS_FLOOR: usize = 2;

// [fan_curve] yapılandırma bölümü / Fan curve bounds and built-in presets from config/app.toml
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FanCurveSection {
    pub min_temp_c: u8,
    pub max_temp_c: u8,
    pub display_min_temp_c: u8,
    pub display_max_temp_c: u8,
    pub min_speed_pct: u8,
    pub max_speed_pct: u8,
    pub speed_step_pct: u8,
    pub min_hysteresis_c: u8,
    pub max_hysteresis_c: u8,
    pub default_hysteresis_c: u8,
    pub default_sensor: String,
    pub default_preset: String,
    pub min_points: usize,
    pub max_points: usize,
    pub max_saved_profiles: usize,
    pub max_profile_name_len: usize,
    pub presets: FanCurvePresetsConfig,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FanCurvePresetsConfig {
    pub quiet: Vec<FanCurvePoint>,
    pub balanced: Vec<FanCurvePoint>,
    pub gaming: Vec<FanCurvePoint>,
}

impl FanCurveSection {
    // Yapılandırmadaki varsayılan fan eğrisini üretir / Builds default FanCurveConfig from app.toml
    pub fn default_curve(&self) -> FanCurveConfig {
        let preset = FanCurvePresetId::from_config_key(&self.default_preset);
        let sensor = FanCurveSensor::from_config_key(&self.default_sensor);
        FanCurveConfig {
            points: self.preset_points(preset).to_vec(),
            hysteresis_c: self.default_hysteresis_c,
            sensor,
            preset,
        }
    }

    // Seçilen yerleşik ön ayarın noktalarını döndürür / Returns points for a built-in preset
    pub fn preset_points(&self, preset: FanCurvePresetId) -> &[FanCurvePoint] {
        match preset {
            FanCurvePresetId::Quiet => &self.presets.quiet,
            FanCurvePresetId::Balanced | FanCurvePresetId::Custom => &self.presets.balanced,
            FanCurvePresetId::Gaming => &self.presets.gaming,
        }
    }

    // Eğri sınırlarını ve yerleşik ön ayarların tekdüze oluşunu doğrular / Validates curve invariants
    pub fn validate(&self) -> Result<(), ConfigError> {
        self.validate_ranges()?;
        self.validate_profile_limits()?;
        validate_preset_points("quiet", &self.presets.quiet, self)?;
        validate_preset_points("balanced", &self.presets.balanced, self)?;
        validate_preset_points("gaming", &self.presets.gaming, self)?;
        Ok(())
    }

    fn validate_profile_limits(&self) -> Result<(), ConfigError> {
        if self.max_saved_profiles == 0 || self.max_profile_name_len == 0 {
            return Err(ConfigError::Validation(
                "fan_curve profile limits must be positive".into(),
            ));
        }
        Ok(())
    }

    fn validate_ranges(&self) -> Result<(), ConfigError> {
        if self.min_temp_c >= self.max_temp_c
            || self.display_min_temp_c < self.min_temp_c
            || self.display_max_temp_c > self.max_temp_c
            || self.display_min_temp_c >= self.display_max_temp_c
        {
            return Err(ConfigError::Validation(
                "fan_curve temperature bounds are invalid".into(),
            ));
        }
        if self.min_speed_pct >= self.max_speed_pct
            || self.max_speed_pct > MAX_PERCENT_BOUND
            || self.speed_step_pct == 0
        {
            return Err(ConfigError::Validation(
                "fan_curve speed percentage bounds are invalid".into(),
            ));
        }
        if self.min_hysteresis_c == 0
            || self.default_hysteresis_c < self.min_hysteresis_c
            || self.default_hysteresis_c > self.max_hysteresis_c
        {
            return Err(ConfigError::Validation(
                "fan_curve hysteresis bounds are invalid".into(),
            ));
        }
        if self.min_points < MIN_CURVE_POINTS_FLOOR || self.max_points < self.min_points {
            return Err(ConfigError::Validation(
                "fan_curve min_points/max_points are invalid".into(),
            ));
        }
        Ok(())
    }
}

fn validate_preset_points(
    name: &str,
    points: &[FanCurvePoint],
    bounds: &FanCurveSection,
) -> Result<(), ConfigError> {
    if points.len() < bounds.min_points || points.len() > bounds.max_points {
        return Err(ConfigError::Validation(format!(
            "fan_curve preset '{name}' point count out of bounds"
        )));
    }
    for (idx, pt) in points.iter().enumerate() {
        if pt.temp_c < bounds.min_temp_c
            || pt.temp_c > bounds.max_temp_c
            || pt.speed_pct < bounds.min_speed_pct
            || pt.speed_pct > bounds.max_speed_pct
        {
            return Err(ConfigError::Validation(format!(
                "fan_curve preset '{name}' point {idx} out of bounds"
            )));
        }
        if idx > 0 {
            let prev = points[idx - 1];
            if pt.temp_c <= prev.temp_c || pt.speed_pct < prev.speed_pct {
                return Err(ConfigError::Validation(format!(
                    "fan_curve preset '{name}' must be strictly increasing in temp and monotonic in speed"
                )));
            }
        }
    }
    Ok(())
}
