use serde::{Deserialize, Serialize};

use crate::model::error::ConfigError;

// HP 4-zone keyboard colour table layout and the preset palette ([keyboard] in app.toml)
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct KeyboardConfig {
    pub color_table_size: usize,
    pub zone_count_index: usize,
    pub rgb_offset: usize,
    pub max_zones: usize,
    pub per_key_topology: u8,
    pub min_brightness: u8,
    pub backlight_default_on: bool,
    pub presets: Vec<String>,
}

impl KeyboardConfig {
    pub fn validate(&self) -> Result<(), ConfigError> {
        let rgb_end = self.rgb_offset + self.max_zones * 3;
        if self.max_zones == 0 || rgb_end > self.color_table_size || self.zone_count_index >= self.rgb_offset {
            return Err(ConfigError::Validation("keyboard colour table layout is inconsistent".into()));
        }
        if self.min_brightness == 0 || self.min_brightness > 100 || self.presets.iter().any(|p| parse_hex_rgb(p).is_none()) {
            return Err(ConfigError::Validation("keyboard brightness or preset colours are invalid".into()));
        }
        Ok(())
    }
}

fn default_brightness() -> u8 {
    100
}

// Persisted keyboard lighting: unscaled zone colours plus the brightness applied on write
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct KeyboardSettings {
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default = "default_brightness")]
    pub brightness: u8,
    // Last backlight state omen-rs wrote; the BIOS read is ambiguous when it reports 0x00
    #[serde(default)]
    pub backlight: Option<bool>,
}

impl Default for KeyboardSettings {
    fn default() -> Self {
        Self { colors: Vec::new(), brightness: default_brightness(), backlight: None }
    }
}

impl KeyboardSettings {
    // Drops unparsable colours and clamps brightness into the configured range
    pub fn normalize(&mut self, config: &KeyboardConfig) {
        if self.colors.iter().any(|c| parse_hex_rgb(c).is_none()) || self.colors.len() > config.max_zones {
            self.colors.clear();
        }
        self.brightness = self.brightness.clamp(config.min_brightness, 100);
    }

    pub fn zone_colors(&self) -> Option<Vec<[u8; 3]>> {
        let colors: Option<Vec<_>> = self.colors.iter().map(|c| parse_hex_rgb(c)).collect();
        colors.filter(|c| !c.is_empty())
    }

    pub fn set_zone_colors(&mut self, colors: &[[u8; 3]]) {
        self.colors = colors.iter().map(|c| format_hex_rgb(*c)).collect();
    }
}

// "#RRGGBB" -> [r, g, b]
pub fn parse_hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let digits = hex.strip_prefix('#')?;
    if digits.len() != 6 {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(digits.get(i..i + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

pub fn format_hex_rgb([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips_and_rejects_malformed_input() {
        assert_eq!(parse_hex_rgb("#FF8000"), Some([255, 128, 0]));
        assert_eq!(format_hex_rgb([255, 128, 0]), "#FF8000");
        assert_eq!(parse_hex_rgb("FF8000"), None);
        assert_eq!(parse_hex_rgb("#FF80"), None);
        assert_eq!(parse_hex_rgb("#GG8000"), None);
    }
}
