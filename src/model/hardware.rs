use serde::{Deserialize, Serialize};

// WMI çıktı tampon boyutu seçimi / WMI BIOS output buffer size selector
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WmiOutSize {
    Bytes0,
    Bytes4,
    Bytes128,
    Bytes1024,
    Bytes4096,
}

// Anakart termal politika sürümü / Board thermal policy version from 0x28[3]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThermalPolicyVersion {
    V0,
    V1,
    V2,
    Unknown(u8),
}

// Kullanıcıya sunulan termal profiller / User-selectable thermal profiles
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThermalProfile {
    #[default]
    Balanced,
    Performance,
    Cool,
    Quiet,
}

// Kalıcı olarak saklanan kullanıcı fan kontrol modu / Persisted user fan control mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedFanMode {
    #[default]
    Auto,
    Manual { cpu_level: u8, gpu_level: u8 },
    Curve,
    MaxFan,
}

// Aktif fan kontrol modu / Active fan control operating mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FanMode {
    Auto,
    Manual { cpu_level: u8, gpu_level: u8 },
    Curve { cpu_level: u8, gpu_level: u8 },
    MaxFan,
}

// Fan tablosu tekil adım kaydı / Single entry parsed from 0x2F fan table
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FanTableEntry {
    pub cpu_level: u8,
    pub gpu_level: u8,
    pub noise_db: u8,
}

// Anakart fan tablosu ve güvenli aralık / Board fan table and valid manual bounds
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FanTable {
    pub fan_count: u8,
    pub entries: Vec<FanTableEntry>,
    pub min_level: u8,
    pub max_level: u8,
}

// 0x28 Sistem tasarım verileri / SystemDesignData decoded from 0x28
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemDesignData {
    pub status: u16,
    pub thermal_policy: ThermalPolicyVersion,
    pub support_flags: u8,
    pub default_pl4_watts: u8,
    pub bios_oc: u8,
    pub gpu_mode_switch_mask: u8,
    pub default_concurrent_tdp_watts: u8,
}

// 0x21 GPU güç ve tepe sıcaklık durumu / GPU power state decoded from 0x21
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuPowerState {
    pub ctgp_enabled: bool,
    pub ppab_level: u8,
    pub d_state: u8,
    // 0x22 yazmalarında korunması zorunlu bayt / Must be preserved on 0x22 writes
    pub peak_temp_celsius: u8,
}

// GPU güç ön ayar profili / GPU power preset profile
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuPowerPreset {
    LowPower,
    Balanced,
    Performance,
}

// 0x52 GPU MUX çalışma modu / GPU MUX switch mode decoded from 0x52
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MuxMode {
    Hybrid,
    Discrete,
    Optimus,
    IntegratedOnly,
    Unknown(u8),
}

// 0x0F Güç adaptörü durumu / Power adapter status decoded from 0x0F
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdapterStatus {
    MeetsRequirement,
    BelowRequirement,
    Battery,
    Unknown(u8),
}

// Salt okunur donanım anlık görüntüsü / Passive read-only WMI hardware snapshot
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareSnapshot {
    pub elevated: bool,
    pub design_data: Option<SystemDesignData>,
    pub fan_count: u8,
    pub fan_table: Option<FanTable>,
    pub cpu_fan_level: Option<u8>,
    pub gpu_fan_level: Option<u8>,
    pub cpu_fan_rpm: Option<u32>,
    pub gpu_fan_rpm: Option<u32>,
    pub max_fan_active: Option<bool>,
    pub gpu_power: Option<GpuPowerState>,
    pub mux_mode: Option<MuxMode>,
    pub backlight_on: Option<bool>,
    // 4-zone RGB colours read from the keyboard colour table; None when unsupported
    #[serde(default)]
    pub keyboard_colors: Option<Vec<[u8; 3]>>,
    pub adapter_status: Option<AdapterStatus>,
}
