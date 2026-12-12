use serde::{Deserialize, Serialize};

// Tekil fan eğrisi kontrol noktası / Single fan curve control point
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FanCurvePoint {
    pub temp_c: u8,
    pub speed_pct: u8,
}

// Fan eğrisini besleyen sıcaklık sensörü / Temperature sensor source driving the fan curve
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FanCurveSensor {
    #[default]
    MaxCpuGpu,
    Cpu,
    Gpu,
}

impl FanCurveSensor {
    pub const ALL: [FanCurveSensor; 3] = [
        FanCurveSensor::MaxCpuGpu,
        FanCurveSensor::Cpu,
        FanCurveSensor::Gpu,
    ];

    // Yapılandırma metninden sensör kaynağına çevirir / Parses sensor identifier from config
    pub fn from_config_key(key: &str) -> Self {
        match key.to_ascii_lowercase().as_str() {
            "cpu" => Self::Cpu,
            "gpu" => Self::Gpu,
            _ => Self::MaxCpuGpu,
        }
    }
}

// Yerleşik veya özel fan eğrisi ön ayar kimliği / Built-in or custom fan curve preset id
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FanCurvePresetId {
    Quiet,
    #[default]
    Balanced,
    Gaming,
    Custom,
}

impl FanCurvePresetId {
    pub const ALL: [FanCurvePresetId; 4] = [
        FanCurvePresetId::Quiet,
        FanCurvePresetId::Balanced,
        FanCurvePresetId::Gaming,
        FanCurvePresetId::Custom,
    ];

    // Yapılandırma metninden ön ayar kimliğine çevirir / Parses preset identifier from config
    pub fn from_config_key(key: &str) -> Self {
        match key.to_ascii_lowercase().as_str() {
            "quiet" => Self::Quiet,
            "gaming" => Self::Gaming,
            "custom" => Self::Custom,
            _ => Self::Balanced,
        }
    }
}

// Kullanıcının etkin veya kayıtlı fan eğrisi yapılandırması / Active or persisted fan curve
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct FanCurveConfig {
    #[serde(default)]
    pub points: Vec<FanCurvePoint>,
    #[serde(default)]
    pub hysteresis_c: u8,
    #[serde(default)]
    pub sensor: FanCurveSensor,
    #[serde(default)]
    pub preset: FanCurvePresetId,
}

// Kullanıcının adlandırıp kaydettiği özel fan profili / User-created named custom fan profile
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedFanProfile {
    pub id: String,
    pub name: String,
    pub curve: FanCurveConfig,
}
