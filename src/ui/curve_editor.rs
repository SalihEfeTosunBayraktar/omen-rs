use egui::{CornerRadius, Frame, Margin, RichText, Stroke, Ui};

use crate::model::fan_curve::{FanCurvePresetId, FanCurveSensor};
use crate::service::curve_evaluator::{
    adjust_point_monotonic, estimate_rpm_for_pct, evaluate_speed_pct, is_zero_rpm_allowed,
};
use crate::ui::curve_canvas::render_curve_canvas;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::profile_bar::render_profile_bar;
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::widgets::status_pill;

const STEPPER_PAD_X: i8 = 6;
const STEPPER_PAD_Y: i8 = 3;

// Omen Gaming Hub tarzı etkileşimli özel fan eğrisi kartı / OGH-style custom fan curve card
pub fn render_fan_curve_card(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let title = state.text("curve.section_title").to_string();
    let (live_text, live_accent) = build_live_badge(state, theme);

    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.add(tinted_icon(IconId::Activity, theme.config.layout.icon_md, theme.palette.primary));
            ui.label(RichText::new(title).size(theme.config.typography.heading_md).strong());
            status_pill(ui, theme, IconId::Thermometer, &live_text, live_accent);
        });
        ui.add_space(theme.config.spacing.sm);
        render_profile_bar(ui, state, theme, actions);
        ui.add_space(theme.config.spacing.sm);
        render_toolbar(ui, state, theme, actions);
        ui.add_space(theme.config.spacing.sm);
        render_curve_canvas(ui, state, theme, actions);
        ui.add_space(theme.config.spacing.sm);
        render_keyboard_point_controls(ui, state, theme, actions);
    });
}

fn build_live_badge(state: &UiState, theme: &ThemeBridge) -> (String, egui::Color32) {
    let Some(temp_c) = state.live_curve_temp() else {
        return (
            state.text("curve.live_unavailable").to_string(),
            theme.palette.text_muted,
        );
    };
    let pct = evaluate_speed_pct(&state.fan_curve, temp_c);
    let bounds = state.fan_bounds();
    let auto = state.bundle.app.fan_safety.auto_level;
    let allow_zero = is_zero_rpm_allowed(Some(temp_c), state.bundle.app.fan_safety.zero_rpm_max_temp_c);
    let rpm = estimate_rpm_for_pct(
        pct,
        bounds.0,
        bounds.1,
        auto,
        allow_zero,
        state.bundle.app.wmi.rpm_multiplier,
    );
    let prefix = state.text("curve.live_prefix");
    (
        format!("{prefix}: {:.0}°C → {pct}% (~{rpm} RPM)", temp_c),
        theme.palette.chart_fan,
    )
}

fn render_toolbar(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    ui.horizontal_wrapped(|ui| {
        render_preset_selector(ui, state, actions);
        ui.separator();
        render_sensor_selector(ui, state, actions);
        ui.separator();
        render_hysteresis_stepper(ui, state, theme, actions);
    });
}

fn render_preset_selector(ui: &mut Ui, state: &mut UiState, actions: &mut Vec<UiAction>) {
    let label = state.text("curve.preset_label").to_string();
    ui.label(RichText::new(format!("{label}:")).strong());
    for preset in FanCurvePresetId::ALL {
        let key = preset_i18n_key(preset);
        let text = state.text(key).to_string();
        if ui.selectable_label(state.fan_curve.preset == preset, text).clicked() {
            actions.push(UiAction::SelectCurvePreset(preset));
        }
    }
}

fn render_sensor_selector(ui: &mut Ui, state: &mut UiState, actions: &mut Vec<UiAction>) {
    let label = state.text("curve.sensor_label").to_string();
    ui.label(RichText::new(format!("{label}:")).strong());
    for sensor in FanCurveSensor::ALL {
        let key = sensor_i18n_key(sensor);
        let text = state.text(key).to_string();
        if ui.selectable_label(state.fan_curve.sensor == sensor, text).clicked()
            && state.fan_curve.sensor != sensor
        {
            state.fan_curve.sensor = sensor;
            actions.push(UiAction::CurveEdited);
        }
    }
}

fn render_hysteresis_stepper(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let min_h = state.bundle.app.fan_curve.min_hysteresis_c;
    let max_h = state.bundle.app.fan_curve.max_hysteresis_c;
    let label = state.text("curve.hysteresis_label").to_string();
    let hint = state.text("curve.hysteresis_hint").to_string();
    let dec_tip = state.text("a11y.curve_dec_hyst").to_string();
    let inc_tip = state.text("a11y.curve_inc_hyst").to_string();

    ui.label(RichText::new(format!("{label}:")).strong()).on_hover_text(hint);
    let can_dec = state.fan_curve.hysteresis_c > min_h;
    if ui.add_enabled(can_dec, egui::Button::new("-")).on_hover_text(dec_tip).clicked() {
        state.fan_curve.hysteresis_c = state.fan_curve.hysteresis_c.saturating_sub(1).max(min_h);
        actions.push(UiAction::CurveEdited);
    }
    ui.label(
        RichText::new(format!("{}°C", state.fan_curve.hysteresis_c))
            .monospace()
            .color(theme.palette.text_primary)
            .strong(),
    );
    let can_inc = state.fan_curve.hysteresis_c < max_h;
    if ui.add_enabled(can_inc, egui::Button::new("+")).on_hover_text(inc_tip).clicked() {
        state.fan_curve.hysteresis_c = state.fan_curve.hysteresis_c.saturating_add(1).min(max_h);
        actions.push(UiAction::CurveEdited);
    }
}

// Fare olmadan klavye ile her eğri noktasını ayarlama satırı / Keyboard-accessible point steppers
fn render_keyboard_point_controls(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let title = state.text("curve.points_label").to_string();
    let dec_tip = state.text("a11y.curve_dec_point").to_string();
    let inc_tip = state.text("a11y.curve_inc_point").to_string();
    let cfg = &state.bundle.app.fan_curve;
    let (step, min_pct, max_pct) = (cfg.speed_step_pct, cfg.min_speed_pct, cfg.max_speed_pct);

    ui.label(
        RichText::new(title)
            .size(theme.config.typography.caption)
            .color(theme.palette.text_muted)
            .strong(),
    );
    let mut adjustment: Option<(usize, u8)> = None;
    ui.horizontal_wrapped(|ui| {
        for (idx, pt) in state.fan_curve.points.iter().enumerate() {
            if let Some(next_pct) = render_point_chip(
                ui, theme, pt.temp_c, pt.speed_pct, (step, min_pct, max_pct), (&dec_tip, &inc_tip),
            ) {
                adjustment = Some((idx, next_pct));
            }
        }
    });
    if let Some((idx, next_pct)) = adjustment {
        adjust_point_monotonic(&mut state.fan_curve.points, idx, next_pct, min_pct, max_pct);
        state.fan_curve.preset = FanCurvePresetId::Custom;
        actions.push(UiAction::CurveEdited);
    }
}

fn render_point_chip(
    ui: &mut Ui,
    theme: &ThemeBridge,
    temp_c: u8,
    speed_pct: u8,
    bounds: (u8, u8, u8),
    tips: (&str, &str),
) -> Option<u8> {
    let (step, min_pct, max_pct) = bounds;
    let mut next = None;
    point_chip_frame(theme).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
            ui.label(RichText::new(format!("{temp_c}°C")).monospace().color(theme.palette.text_muted));
            if ui.add_enabled(speed_pct > min_pct, egui::Button::new("-")).on_hover_text(tips.0).clicked() {
                next = Some(speed_pct.saturating_sub(step));
            }
            ui.label(RichText::new(format!("{speed_pct}%")).monospace().strong());
            if ui.add_enabled(speed_pct < max_pct, egui::Button::new("+")).on_hover_text(tips.1).clicked() {
                next = Some(speed_pct.saturating_add(step));
            }
        });
    });
    next
}

fn point_chip_frame(theme: &ThemeBridge) -> Frame {
    Frame::new()
        .fill(theme.palette.surface)
        .stroke(Stroke::new(theme.config.layout.stroke_width, theme.palette.border))
        .corner_radius(CornerRadius::same(theme.config.radii.sm as u8))
        .inner_margin(Margin::symmetric(STEPPER_PAD_X, STEPPER_PAD_Y))
}

fn preset_i18n_key(preset: FanCurvePresetId) -> &'static str {
    match preset {
        FanCurvePresetId::Quiet => "curve.preset_quiet",
        FanCurvePresetId::Balanced => "curve.preset_balanced",
        FanCurvePresetId::Gaming => "curve.preset_gaming",
        FanCurvePresetId::Custom => "curve.preset_custom",
    }
}

fn sensor_i18n_key(sensor: FanCurveSensor) -> &'static str {
    match sensor {
        FanCurveSensor::MaxCpuGpu => "curve.sensor_max",
        FanCurveSensor::Cpu => "curve.sensor_cpu",
        FanCurveSensor::Gpu => "curve.sensor_gpu",
    }
}
