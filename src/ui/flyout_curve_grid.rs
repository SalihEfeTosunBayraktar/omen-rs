use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Ui};

use crate::model::fan_curve::FanCurvePresetId;
use crate::service::curve_evaluator::adjust_point_monotonic;
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;

const STEPPER_PAD_X: i8 = 5;
const STEPPER_PAD_Y: i8 = 2;
const STEPPER_COLS: usize = 3;

// 3 sütun x 2 satır kompakt klavye erişimli nokta ayarlayıcı ızgarası / 3x2 keyboard stepper grid
pub fn render_stepper_grid(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let dec_tip = state.text("a11y.curve_dec_point").to_string();
    let inc_tip = state.text("a11y.curve_inc_point").to_string();
    let cfg = &state.bundle.app.fan_curve;
    let bounds = (cfg.speed_step_pct, cfg.min_speed_pct, cfg.max_speed_pct);
    let mut adjustment: Option<(usize, u8)> = None;

    for row_start in (0..state.fan_curve.points.len()).step_by(STEPPER_COLS) {
        let row_end = (row_start + STEPPER_COLS).min(state.fan_curve.points.len());
        ui.columns(STEPPER_COLS, |cols| {
            for (offset, pt) in state.fan_curve.points[row_start..row_end].iter().enumerate() {
                if let Some(next_pct) = render_point_cell(
                    &mut cols[offset],
                    theme,
                    pt.temp_c,
                    pt.speed_pct,
                    bounds,
                    (&dec_tip, &inc_tip),
                ) {
                    adjustment = Some((row_start + offset, next_pct));
                }
            }
        });
        if row_end < state.fan_curve.points.len() {
            ui.add_space(theme.config.spacing.xs);
        }
    }
    if let Some((idx, next_pct)) = adjustment {
        adjust_point_monotonic(&mut state.fan_curve.points, idx, next_pct, bounds.1, bounds.2);
        state.fan_curve.preset = FanCurvePresetId::Custom;
        actions.push(UiAction::CurveEdited);
    }
}

fn render_point_cell(
    ui: &mut Ui,
    theme: &ThemeBridge,
    temp_c: u8,
    speed_pct: u8,
    bounds: (u8, u8, u8),
    tips: (&str, &str),
) -> Option<u8> {
    let mut next = None;
    point_cell_frame(theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.label(
                RichText::new(format!("{temp_c}°"))
                    .size(theme.config.typography.caption)
                    .monospace()
                    .color(theme.palette.text_muted),
            );
            next = render_point_stepper_buttons(ui, theme, speed_pct, bounds, tips);
        });
    });
    next
}

fn render_point_stepper_buttons(
    ui: &mut Ui,
    theme: &ThemeBridge,
    speed_pct: u8,
    bounds: (u8, u8, u8),
    tips: (&str, &str),
) -> Option<u8> {
    let (step, min_pct, max_pct) = bounds;
    let mut next = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if ui.add_enabled(speed_pct < max_pct, egui::Button::new("+")).on_hover_text(tips.1).clicked()
        {
            next = Some(speed_pct.saturating_add(step));
        }
        ui.label(
            RichText::new(format!("{speed_pct}%"))
                .size(theme.config.typography.caption)
                .monospace()
                .strong(),
        );
        if ui.add_enabled(speed_pct > min_pct, egui::Button::new("-")).on_hover_text(tips.0).clicked()
        {
            next = Some(speed_pct.saturating_sub(step));
        }
    });
    next
}

fn point_cell_frame(theme: &ThemeBridge) -> Frame {
    Frame::new()
        .fill(theme.palette.surface)
        .stroke(Stroke::new(theme.config.layout.stroke_width, theme.palette.border))
        .corner_radius(CornerRadius::same(theme.config.radii.sm as u8))
        .inner_margin(Margin::symmetric(STEPPER_PAD_X, STEPPER_PAD_Y))
}
