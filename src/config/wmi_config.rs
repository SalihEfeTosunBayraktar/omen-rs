use serde::{Deserialize, Serialize};

use crate::model::hardware::WmiOutSize;

// HP WMI BIOS protokol sabitleri / HP WMI BIOS protocol constants loaded from config/app.toml
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WmiConfig {
    pub namespace: String,
    pub perf_namespace: String,
    pub bios_class: String,
    pub bios_query: String,
    pub thermal_zone_query: String,
    pub thermal_zone_prefix: String,
    pub input_class: String,
    pub method_out0: String,
    pub method_out4: String,
    pub method_out128: String,
    pub method_out1024: String,
    pub method_out4096: String,
    pub param_in_data: String,
    pub param_out_data: String,
    pub field_sign: String,
    pub field_command: String,
    pub field_command_type: String,
    pub field_size: String,
    pub field_data_in: String,
    pub field_return_code: String,
    pub field_data_out: String,
    pub field_path: String,
    pub field_tz_name: String,
    pub field_tz_temp: String,
    pub signature: Vec<u8>,
    pub min_input_size: usize,
    pub fan_level_input_size: usize,
    pub rpm_multiplier: u32,
    pub kelvin_offset: f32,
    pub kelvin_decikelvin_threshold: f32,
    pub kelvin_decikelvin_divisor: f32,
    pub backlight_off: u8,
    pub backlight_on: u8,
    pub mode_prefix_byte: u8,
    pub mux_mask: u8,
    pub unchanged_byte: u8,
    pub commands: WmiCommands,
    pub command_types: WmiCommandTypes,
    pub return_codes: WmiReturnCodes,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WmiCommands {
    pub gaming: u32,
    pub keyboard: u32,
    pub legacy_read: u32,
    pub legacy_write: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WmiCommandTypes {
    pub get_system_design_data: u32,
    pub get_fan_type: u32,
    pub get_fan_table: u32,
    pub get_fan_level: u32,
    pub get_max_fan: u32,
    pub get_temp: u32,
    pub get_gpu_power: u32,
    pub get_gpu_mode: u32,
    pub get_kbd_topology: u32,
    pub has_backlight: u32,
    pub get_backlight: u32,
    pub get_color_table: u32,
    pub get_adapter: u32,
    pub get_fan_count_trigger: u32,
    pub set_fan_mode: u32,
    pub set_fan_level: u32,
    pub set_max_fan: u32,
    pub set_gpu_power: u32,
    pub set_power_limits: u32,
    pub set_gpu_mode: u32,
    pub set_backlight: u32,
    pub set_color_table: u32,
    pub set_idle: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WmiReturnCodes {
    pub success: u32,
    pub wrong_signature: u32,
    pub unknown_command: u32,
    pub unknown_cmd_type: u32,
    pub invalid_parameters: u32,
    pub firmware_status: u32,
}

impl WmiConfig {
    // Çıktı boyutuna karşılık gelen WMI metod adını döndürür / Maps output size enum to WMI method name
    pub fn method_name(&self, out_size: WmiOutSize) -> &str {
        match out_size {
            WmiOutSize::Bytes0 => &self.method_out0,
            WmiOutSize::Bytes4 => &self.method_out4,
            WmiOutSize::Bytes128 => &self.method_out128,
            WmiOutSize::Bytes1024 => &self.method_out1024,
            WmiOutSize::Bytes4096 => &self.method_out4096,
        }
    }
}
