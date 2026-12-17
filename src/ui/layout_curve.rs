use crate::model::fan_curve::{FanCurvePresetId, FanCurveSensor};
use crate::ui::format;
use crate::ui::geometry::RectF;
use crate::ui::icons;
use crate::ui::items::{Align, HitTarget, Kind, TextStyle, Tone};
use crate::ui::layout::Builder;
use crate::ui::state::UiState;

const CHIP_GAP: f32 = 6.0;
const HYST_VALUE_W: f32 = 36.0;

// Curve mode panel: readout + collapse chevron, presets, saved profiles, then sensor/hysteresis/chart
pub fn build(b: &mut Builder<'_>, state: &UiState, writable: bool) {
    let expanded = state.bundle.user_settings.curve_chart_expanded;
    let row = b.take(b.t.row_height);
    b.text(row, state.text("curve.title"), TextStyle::Strong, Tone::Primary, Align::Left);
    let glyph = if expanded { icons::CHEVRON_UP } else { icons::CHEVRON_DOWN };
    let chevron = b.icon_button(row.right + 4.0, row, glyph, HitTarget::CurveToggle);
    let readout = RectF { right: chevron.left - 4.0, ..row };
    b.text(readout, &format::curve_readout(state), TextStyle::Caption, Tone::Muted, Align::Right);
    b.y += 4.0;
    let labels = ["curve.preset_quiet", "curve.preset_balanced", "curve.preset_gaming", "curve.preset_custom"]
        .map(|k| state.text(k));
    let preset = FanCurvePresetId::ALL.iter().position(|p| *p == state.fan_curve.preset).unwrap_or(1);
    b.segmented(&labels, preset, HitTarget::CurvePreset, true);
    b.y += 6.0;
    build_profiles(b, state);
    if expanded {
        b.y += 6.0;
        build_sensor_row(b, state);
        b.y += 4.0;
        let canvas = b.take(b.t.curve_height);
        b.push_hit(canvas, Kind::Curve, HitTarget::CurveCanvas, writable || !state.elevated);
    }
}

fn build_profiles(b: &mut Builder<'_>, state: &UiState) {
    if state.profile_ui.is_editing() {
        build_profile_editor(b, state);
        return;
    }
    let row = b.take(b.t.chip_height);
    let mut right = row.right + 4.0;
    let active = state.active_fan_profile().map(|p| p.id.clone());
    if active.is_some() {
        right = b.icon_button(right, row, icons::DELETE, HitTarget::ProfileDelete).left;
        right = b.icon_button(right, row, icons::RENAME, HitTarget::ProfileRename).left;
    }
    let add = b.icon_button(right, row, icons::ADD, HitTarget::ProfileAdd);
    let mut x = row.left;
    for (idx, profile) in state.saved_fan_profiles().iter().enumerate() {
        let w = (b.measure)(&profile.name, TextStyle::Caption) + b.t.chip_pad * 2.0;
        if x + w > add.left - CHIP_GAP {
            break;
        }
        let selected = active.as_deref() == Some(profile.id.as_str());
        let kind = Kind::Chip { text: profile.name.clone(), selected, swatch: None };
        b.push_hit(RectF::from_xywh(x, row.top, w, row.height()), kind, HitTarget::ProfileChip(idx as u8), true);
        x += w + CHIP_GAP;
    }
    if state.saved_fan_profiles().is_empty() {
        let hint = RectF { right: add.left, ..row };
        b.text(hint, state.text("profile.bar_title"), TextStyle::Caption, Tone::Muted, Align::Left);
    }
}

fn build_profile_editor(b: &mut Builder<'_>, state: &UiState) {
    let row = b.take(b.t.chip_height + 4.0);
    let cancel = b.icon_button(row.right + 4.0, row, icons::CANCEL, HitTarget::ProfileCancel);
    let confirm = b.icon_button(cancel.left, row, icons::ACCEPT, HitTarget::ProfileConfirm);
    let ui = &state.profile_ui;
    let text = if ui.creating { ui.new_name.clone() } else { ui.rename_input.clone() };
    let input = RectF { right: confirm.left - 4.0, ..row };
    let placeholder = state.text("profile.new_placeholder").to_string();
    b.push_hit(input, Kind::Input { text, placeholder }, HitTarget::ProfileInput, true);
}

fn build_sensor_row(b: &mut Builder<'_>, state: &UiState) {
    let row = b.take(b.t.chip_height);
    let mut x = row.left;
    let labels = ["curve.sensor_max_short", "curve.sensor_cpu", "curve.sensor_gpu"];
    for (idx, (sensor, key)) in FanCurveSensor::ALL.iter().zip(labels).enumerate() {
        let text = state.text(key).to_string();
        let w = (b.measure)(&text, TextStyle::Caption) + b.t.chip_pad * 2.0;
        let kind = Kind::Chip { text, selected: *sensor == state.fan_curve.sensor, swatch: None };
        b.push_hit(RectF::from_xywh(x, row.top, w, row.height()), kind, HitTarget::CurveSensor(idx as u8), true);
        x += w + CHIP_GAP;
    }
    let up = b.icon_button(row.right + 4.0, row, icons::ADD, HitTarget::HysteresisUp);
    let value = RectF::from_xywh(up.left - HYST_VALUE_W, row.top, HYST_VALUE_W, row.height());
    b.text(value, &format!("±{}°", state.fan_curve.hysteresis_c), TextStyle::Caption, Tone::Primary, Align::Center);
    b.icon_button(value.left, row, icons::REMOVE, HitTarget::HysteresisDown);
}
