use crate::config::keyboard_config::parse_hex_rgb;
use crate::ui::geometry::RectF;
use crate::ui::items::{Align, HitTarget, Kind, TextStyle, Tone};
use crate::ui::layout::Builder;
use crate::ui::state::UiState;

const ZONE_WIDTH: f32 = 40.0;
const PRESET_SIZE: f32 = 22.0;
const LABEL_HEIGHT: f32 = 20.0;

// Compact lighting panel: zone swatches, preset palette and a brightness slider
pub fn build(b: &mut Builder<'_>, state: &UiState, colors: &[[u8; 3]], writable: bool) {
    b.gap();
    build_zones(b, state, colors, writable);
    b.gap();
    let row = b.take(PRESET_SIZE);
    let presets: Vec<[u8; 3]> = state.bundle.app.keyboard.presets.iter().filter_map(|p| parse_hex_rgb(p)).collect();
    let step = row.width() / presets.len().max(1) as f32;
    for (idx, color) in presets.into_iter().enumerate() {
        let x = row.left + step * idx as f32 + (step - PRESET_SIZE) * 0.5;
        let rect = RectF::from_xywh(x, row.top, PRESET_SIZE, PRESET_SIZE);
        b.push_hit(rect, Kind::Swatch { color, selected: false }, HitTarget::KeyboardPreset(idx as u8), writable);
    }
    b.gap();
    let label = b.take(LABEL_HEIGHT);
    b.text(label, state.text("keyboard.brightness"), TextStyle::Body, Tone::Primary, Align::Left);
    let pct = state.keyboard_brightness();
    b.text(label, &format!("{pct}%"), TextStyle::Caption, Tone::Muted, Align::Right);
    let slider = b.take(b.t.slider_height);
    let min = f32::from(state.bundle.app.keyboard.min_brightness);
    let ratio = (f32::from(pct) - min) / (100.0 - min).max(1.0);
    b.push_hit(slider, Kind::Slider { ratio }, HitTarget::KeyboardBrightness, writable);
}

fn build_zones(b: &mut Builder<'_>, state: &UiState, colors: &[[u8; 3]], writable: bool) {
    let row = b.take(b.t.chip_height);
    let selected = state.keyboard_ui.zone;
    for (idx, color) in colors.iter().enumerate() {
        let x = row.left + (ZONE_WIDTH + 6.0) * idx as f32;
        let rect = RectF::from_xywh(x, row.top, ZONE_WIDTH, row.height());
        let kind = Kind::Swatch { color: *color, selected: selected == Some(idx) };
        b.push_hit(rect, kind, HitTarget::KeyboardZone(idx as u8), writable);
    }
    let text = state.text("keyboard.all_zones").to_string();
    let width = (b.measure)(&text, TextStyle::Body) + b.t.chip_pad * 2.0;
    let chip = RectF { left: row.right - width, ..row };
    b.push_hit(chip, Kind::Chip { text, selected: selected.is_none(), swatch: None }, HitTarget::KeyboardAllZones, writable);
}
