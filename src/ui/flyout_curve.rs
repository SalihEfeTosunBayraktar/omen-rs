use egui::{Align, Button, Color32, CornerRadius, Label, Layout, RichText, Stroke, Ui};

use crate::model::fan_curve::{FanCurvePresetId, FanCurveSensor};
use crate::service::curve_evaluator::{
    estimate_rpm_for_pct, evaluate_speed_pct, is_zero_rpm_allowed,
};
use crate::ui::curve_canvas::render_curve_canvas;
use crate::ui::flyout_curve_grid::render_stepper_grid;
use crate::ui::profile_bar::render_profile_bar;
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::{blend_over, with_alpha, ThemeBridge, SELECTED_BG_ALPHA};
use crate::ui::widgets::segmented_bar;

// 404px açılır pencereye uyarlanmış kompakt özel fan eğrisi düzenleyici / Compact 404px fan curve editor
pub fn render_curve_panel(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let title = state.text("curve.section_title").to_string();
    let (live_text, live_accent) = build_live_badge(state, theme);

    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        render_curve_header(ui, theme, &title, &live_text, live_accent);
        ui.add_space(theme.config.spacing.xs);
        render_profile_bar(ui, state, theme, actions);
        ui.add_space(theme.config.spacing.xs);
        render_preset_row(ui, state, theme, actions);
        ui.add_space(theme.config.spacing.xs);
        render_sensor_and_hysteresis_row(ui, state, theme, actions);
        ui.add_space(theme.config.spacing.xs);
        render_curve_canvas(ui, state, theme, actions);
        ui.add_space(theme.config.spacing.xs);
        render_stepper_grid(ui, state, theme, actions);
    });
}

fn render_curve_header(
    ui: &mut Ui,
    theme: &ThemeBridge,
    title: &str,
    live_text: &str,
    live_accent: egui::Color32,
) {
    ui.horizontal(|ui| {
        ui.add(
            Label::new(
                RichText::new(title)
                    .size(theme.config.typography.body)
                    .color(theme.palette.text_primary)
                    .strong(),
            )
            .truncate(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(
                Label::new(
                    RichText::new(live_text)
                        .size(theme.config.typography.caption)
                        .monospace()
                        .color(live_accent)
                        .strong(),
                )
                .truncate(),
            );
        });
    });
}

fn build_live_badge(state: &UiState, theme: &ThemeBridge) -> (String, egui::Color32) {
    let Some(temp_c) = state.live_curve_temp() else {
        return (state.text("common.unavailable").to_string(), theme.palette.text_muted);
    };
    let pct = evaluate_speed_pct(&state.fan_curve, temp_c);
    let bounds = state.fan_bounds();
    let auto = state.bundle.app.fan_safety.auto_level;
    let allow_zero =
        is_zero_rpm_allowed(Some(temp_c), state.bundle.app.fan_safety.zero_rpm_max_temp_c);
    let rpm = estimate_rpm_for_pct(
        pct,
        bounds.0,
        bounds.1,
        auto,
        allow_zero,
        state.bundle.app.wmi.rpm_multiplier,
    );
    (format!("{:.0}°C → {pct}% (~{rpm})", temp_c), theme.palette.chart_fan)
}

fn render_preset_row(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let labels = [
        state.text("curve.preset_quiet"),
        state.text("curve.preset_balanced"),
        state.text("curve.preset_gaming"),
        state.text("curve.preset_custom"),
    ];
    let active = match state.fan_curve.preset {
        FanCurvePresetId::Quiet => 0,
        FanCurvePresetId::Balanced => 1,
        FanCurvePresetId::Gaming => 2,
        FanCurvePresetId::Custom => 3,
    };
    if let Some(idx) = segmented_bar(ui, theme, &labels, active) {
        actions.push(UiAction::SelectCurvePreset(FanCurvePresetId::ALL[idx]));
    }
}

fn render_sensor_and_hysteresis_row(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
        render_sensor_selector(ui, state, theme, actions);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            render_hysteresis_stepper(ui, state, theme, actions);
        });
    });
}

fn render_sensor_selector(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let p = &theme.palette;
    let cap = theme.config.typography.caption;
    for sensor in FanCurveSensor::ALL {
        let selected = state.fan_curve.sensor == sensor;
        let text = state.text(sensor_short_key(sensor)).to_string();
        let (fill, stroke, fg) = if selected {
            let bg = blend_over(with_alpha(p.primary, SELECTED_BG_ALPHA), p.surface);
            (bg, Stroke::new(theme.config.layout.stroke_width, p.primary), p.primary)
        } else {
            (Color32::TRANSPARENT, Stroke::new(theme.config.layout.stroke_width, p.border), p.text_muted)
        };
        let mut rt = RichText::new(text).size(cap).color(fg);
        if selected {
            rt = rt.strong();
        }
        let btn = Button::new(rt)
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(theme.config.radii.sm as u8));
        if ui.add(btn).clicked() && !selected {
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
    let dec_tip = state.text("a11y.curve_dec_hyst").to_string();
    let inc_tip = state.text("a11y.curve_inc_hyst").to_string();
    let hyst_hint = state.text("curve.hysteresis_hint").to_string();
    ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
    if ui
        .add_enabled(state.fan_curve.hysteresis_c < max_h, egui::Button::new("+"))
        .on_hover_text(&inc_tip)
        .clicked()
    {
        state.fan_curve.hysteresis_c = state.fan_curve.hysteresis_c.saturating_add(1).min(max_h);
        actions.push(UiAction::CurveEdited);
    }
    ui.label(
        RichText::new(format!("{}°C", state.fan_curve.hysteresis_c))
            .size(theme.config.typography.caption)
            .monospace()
            .color(theme.palette.text_primary)
            .strong(),
    )
    .on_hover_text(&hyst_hint);
    if ui
        .add_enabled(state.fan_curve.hysteresis_c > min_h, egui::Button::new("-"))
        .on_hover_text(&dec_tip)
        .clicked()
    {
        state.fan_curve.hysteresis_c = state.fan_curve.hysteresis_c.saturating_sub(1).max(min_h);
        actions.push(UiAction::CurveEdited);
    }
}

fn sensor_short_key(sensor: FanCurveSensor) -> &'static str {
    match sensor {
        FanCurveSensor::MaxCpuGpu => "curve.sensor_max_short",
        FanCurveSensor::Cpu => "curve.sensor_cpu",
        FanCurveSensor::Gpu => "curve.sensor_gpu",
    }
}
