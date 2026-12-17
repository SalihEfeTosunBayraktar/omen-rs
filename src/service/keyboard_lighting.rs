use crate::backend::BiosTransport;
use crate::config::{AppConfig, KeyboardConfig};
use crate::model::error::{HardwareError, ServiceError};
use crate::model::hardware::WmiOutSize;
use crate::service::fan_controller::FanController;

pub type Rgb = [u8; 3];

const EMPTY_PAYLOAD: [u8; 4] = [0, 0, 0, 0];

// Zone colours from a GetColorTable (0x02) reply; None when the table has no usable zones
pub fn decode_color_table(data: &[u8], kb: &KeyboardConfig) -> Option<Vec<Rgb>> {
    let zones = usize::from(*data.get(kb.zone_count_index)?);
    if zones == 0 || zones > kb.max_zones {
        return None;
    }
    let rgb = data.get(kb.rgb_offset..kb.rgb_offset + zones * 3)?;
    Some(rgb.as_chunks::<3>().0.to_vec())
}

// SetColorTable (0x03) payload: zone count, zeroed reserved bytes, one RGB triple per zone
pub fn encode_color_table(colors: &[Rgb], kb: &KeyboardConfig) -> Vec<u8> {
    let mut table = vec![0u8; kb.color_table_size];
    let zones = colors.len().min(kb.max_zones);
    table[kb.zone_count_index] = zones as u8;
    for (idx, rgb) in colors.iter().take(zones).enumerate() {
        let at = kb.rgb_offset + idx * 3;
        table[at..at + 3].copy_from_slice(rgb);
    }
    table
}

// Software brightness: 4-zone HP boards expose only on/off, so the colours are scaled instead
pub fn scale_colors(colors: &[Rgb], brightness_pct: u8) -> Vec<Rgb> {
    let pct = u32::from(brightness_pct.min(100));
    colors.iter().map(|c| c.map(|v| ((u32::from(v) * pct + 50) / 100) as u8)).collect()
}

// Passive read: a non per-key topology and a colour table with 1..=max_zones zones mean support.
// The 0x01 "has backlight" bit is not used: the 8C9C board reports 0 there yet honours the table.
pub fn read_colors<B: BiosTransport>(bios: &B, config: &AppConfig) -> Option<Vec<Rgb>> {
    let (wmi, kb) = (&config.wmi, &config.keyboard);
    let topo = bios.call_wmi(wmi.commands.gaming, wmi.command_types.get_kbd_topology, &EMPTY_PAYLOAD, WmiOutSize::Bytes4).ok()?;
    if topo.first() == Some(&kb.per_key_topology) {
        return None;
    }
    let table = bios.call_wmi(wmi.commands.keyboard, wmi.command_types.get_color_table, &EMPTY_PAYLOAD, WmiOutSize::Bytes128).ok()?;
    decode_color_table(&table, kb)
}

pub fn write_colors<B: BiosTransport>(bios: &B, config: &AppConfig, colors: &[Rgb]) -> Result<(), HardwareError> {
    let payload = encode_color_table(colors, &config.keyboard);
    let wmi = &config.wmi;
    bios.call_wmi(wmi.commands.keyboard, wmi.command_types.set_color_table, &payload, WmiOutSize::Bytes0).map(|_| ())
}

// Backlight shown in the UI. 0xE4 is a definite "on"; the BIOS reports 0x00 both for "off" and before
// the first write after boot, so that reading falls back to the last written state, then the default.
// None (read failed, no backlight support) stays None so the toggle is hidden.
pub fn resolve_backlight(reported_on: Option<bool>, saved: Option<bool>, default_on: bool) -> Option<bool> {
    match reported_on? {
        true => Some(true),
        false => Some(saved.unwrap_or(default_on)),
    }
}

// Colour writes share the controller's safe-mode lock with every other BIOS write
pub fn set_colors<B: BiosTransport>(ctrl: &FanController<B>, colors: &[Rgb]) -> Result<(), ServiceError> {
    if ctrl.is_safe_mode() {
        return Err(ServiceError::SafeModeBlocked);
    }
    write_colors(ctrl.bios(), ctrl.config(), colors)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kb() -> KeyboardConfig {
        KeyboardConfig {
            color_table_size: 128,
            zone_count_index: 0,
            rgb_offset: 25,
            max_zones: 4,
            per_key_topology: 3,
            min_brightness: 10,
            backlight_default_on: true,
            presets: Vec::new(),
        }
    }

    #[test]
    fn color_table_round_trips_four_zones_at_offset_25() {
        let colors = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [10, 20, 30]];
        let table = encode_color_table(&colors, &kb());
        assert_eq!(table.len(), 128);
        assert_eq!(table[0], 4);
        assert!(table[1..25].iter().all(|b| *b == 0));
        assert_eq!(&table[25..28], &[255, 0, 0]);
        assert_eq!(&table[34..37], &[10, 20, 30]);
        assert_eq!(decode_color_table(&table, &kb()), Some(colors.to_vec()));
    }

    #[test]
    fn decode_rejects_empty_oversized_or_short_tables() {
        assert_eq!(decode_color_table(&[0; 128], &kb()), None);
        let mut table = vec![0u8; 128];
        table[0] = 5;
        assert_eq!(decode_color_table(&table, &kb()), None);
        assert_eq!(decode_color_table(&[4, 0, 0], &kb()), None);
    }

    #[test]
    fn backlight_reported_on_is_authoritative() {
        assert_eq!(resolve_backlight(Some(true), Some(false), false), Some(true));
        assert_eq!(resolve_backlight(Some(true), None, false), Some(true));
    }

    #[test]
    fn backlight_zero_reading_falls_back_to_saved_then_default() {
        assert_eq!(resolve_backlight(Some(false), Some(true), false), Some(true));
        assert_eq!(resolve_backlight(Some(false), Some(false), true), Some(false));
        assert_eq!(resolve_backlight(Some(false), None, true), Some(true));
        assert_eq!(resolve_backlight(Some(false), None, false), Some(false));
    }

    #[test]
    fn backlight_unreadable_stays_hidden() {
        assert_eq!(resolve_backlight(None, Some(true), true), None);
    }

    #[test]
    fn brightness_scales_each_channel_with_rounding() {
        assert_eq!(scale_colors(&[[255, 128, 1]], 50), vec![[128, 64, 1]]);
        assert_eq!(scale_colors(&[[255, 128, 1]], 100), vec![[255, 128, 1]]);
        assert_eq!(scale_colors(&[[200, 200, 200]], 150), vec![[200, 200, 200]]);
    }
}
