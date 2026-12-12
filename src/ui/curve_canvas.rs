use egui::{Align2, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

use crate::model::fan_curve::{FanCurvePoint, FanCurvePresetId};
use crate::service::curve_evaluator::{
    adjust_point_monotonic, estimate_rpm_for_pct, is_zero_rpm_allowed,
};
use crate::ui::curve_painter::{
    paint_curve_fill_and_stroke, paint_grid_and_axes, paint_live_operating_point,
};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::{with_alpha, ThemeBridge};

const NODE_HALO_ALPHA: u8 = 64;
const NODE_RING_STROKE: f32 = 2.0;
const NODE_HALO_EXTRA: f32 = 4.0;
const NODE_INNER_RATIO: f32 = 0.42;
const NODE_LABEL_OFFSET_Y: f32 = 11.0;
const LEFT_EDGE_LABEL_GUARD_PX: f32 = 12.0;
const LEFT_EDGE_LABEL_NUDGE_X: f32 = 4.0;

// Grafik eksen eşleme yardımcı yapısı / Coordinate projection helper for fan curve plot
pub struct CurvePlot {
    pub rect: Rect,
    pub min_temp: f32,
    pub max_temp: f32,
    pub min_pct: f32,
    pub max_pct: f32,
}

impl CurvePlot {
    pub fn from_canvas(canvas: Rect, theme: &ThemeBridge, state: &UiState) -> Self {
        let lay = &theme.config.layout;
        let cfg = &state.bundle.app.fan_curve;
        let rect = Rect::from_min_max(
            Pos2::new(canvas.left() + lay.curve_pad_left, canvas.top() + lay.curve_pad_top),
            Pos2::new(canvas.right() - lay.curve_pad_right, canvas.bottom() - lay.curve_pad_bottom),
        );
        Self {
            rect,
            min_temp: f32::from(cfg.display_min_temp_c),
            max_temp: f32::from(cfg.display_max_temp_c),
            min_pct: f32::from(cfg.min_speed_pct),
            max_pct: f32::from(cfg.max_speed_pct),
        }
    }

    pub fn to_pos(&self, temp_c: f32, speed_pct: f32) -> Pos2 {
        let tx = ((temp_c - self.min_temp) / (self.max_temp - self.min_temp).max(1.0)).clamp(0.0, 1.0);
        let ty = ((speed_pct - self.min_pct) / (self.max_pct - self.min_pct).max(1.0)).clamp(0.0, 1.0);
        Pos2::new(
            self.rect.left() + tx * self.rect.width(),
            self.rect.bottom() - ty * self.rect.height(),
        )
    }

    pub fn y_to_pct(&self, y: f32) -> u8 {
        let norm = ((self.rect.bottom() - y) / self.rect.height().max(1.0)).clamp(0.0, 1.0);
        let val = self.min_pct + norm * (self.max_pct - self.min_pct);
        val.round().clamp(self.min_pct, self.max_pct) as u8
    }
}

// Etkileşimli OGH tarzı fan eğrisi tuvalini çizer / Renders interactive OGH-style fan curve canvas
pub fn render_curve_canvas(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let size = Vec2::new(ui.available_width(), theme.config.layout.curve_canvas_height);
    let (canvas, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let plot = CurvePlot::from_canvas(canvas, theme, state);
    let hovered = handle_point_drag(&plot, &response, state, theme, actions);

    paint_grid_and_axes(ui, theme, &plot, canvas, state);
    paint_curve_fill_and_stroke(ui, theme, &plot, state);
    paint_live_operating_point(ui, theme, &plot, state);
    paint_control_nodes(ui, theme, &plot, &response, state, hovered);
}

fn handle_point_drag(
    plot: &CurvePlot,
    response: &Response,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) -> Option<usize> {
    let hit_r = theme.config.layout.curve_hit_radius;
    let pointer = response.interact_pointer_pos().or_else(|| response.hover_pos());
    let nearest = pointer.and_then(|pos| find_nearest_node(plot, state, pos, hit_r));

    if response.drag_started() || response.clicked() {
        state.dragging_curve_point = nearest;
    }
    if response.dragged() || response.drag_stopped() {
        if let (Some(idx), Some(pos)) = (state.dragging_curve_point, response.interact_pointer_pos()) {
            let pct = plot.y_to_pct(pos.y);
            let cfg = &state.bundle.app.fan_curve;
            adjust_point_monotonic(
                &mut state.fan_curve.points,
                idx,
                pct,
                cfg.min_speed_pct,
                cfg.max_speed_pct,
            );
            state.fan_curve.preset = FanCurvePresetId::Custom;
        }
    }
    // Sürükleme bittiğinde tek seferlik kaydet ve canlı uygula tetiklenir / Commit once on drag release
    if response.drag_stopped() && state.dragging_curve_point.is_some() {
        actions.push(UiAction::CurveEdited);
    }
    if (response.drag_stopped() || !response.dragged()) && !response.is_pointer_button_down_on() {
        state.dragging_curve_point = None;
    }
    state.dragging_curve_point.or(nearest)
}

fn find_nearest_node(plot: &CurvePlot, state: &UiState, pointer: Pos2, hit_r: f32) -> Option<usize> {
    state
        .fan_curve
        .points
        .iter()
        .enumerate()
        .map(|(idx, pt)| {
            let p = plot.to_pos(f32::from(pt.temp_c), f32::from(pt.speed_pct));
            (idx, p.distance(pointer))
        })
        .filter(|(_, dist)| *dist <= hit_r)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(idx, _)| idx)
}

fn paint_control_nodes(
    ui: &Ui,
    theme: &ThemeBridge,
    plot: &CurvePlot,
    response: &Response,
    state: &UiState,
    active_idx: Option<usize>,
) {
    let font = FontId::monospace(theme.config.typography.caption);
    let bounds = state.fan_bounds();
    let auto = state.bundle.app.fan_safety.auto_level;
    let zero_max = state.bundle.app.fan_safety.zero_rpm_max_temp_c;
    let mult = state.bundle.app.wmi.rpm_multiplier;
    for (idx, pt) in state.fan_curve.points.iter().enumerate() {
        let highlighted = active_idx == Some(idx);
        paint_single_node(ui.painter(), theme, plot, &font, *pt, highlighted);
        if highlighted {
            let allow_zero = is_zero_rpm_allowed(Some(f32::from(pt.temp_c)), zero_max);
            let rpm = estimate_rpm_for_pct(pt.speed_pct, bounds.0, bounds.1, auto, allow_zero, mult);
            let tip = format!("{}°C → {}% (~{rpm} RPM)", pt.temp_c, pt.speed_pct);
            response.clone().on_hover_text_at_pointer(tip);
        }
    }
}

fn paint_single_node(
    painter: &egui::Painter,
    theme: &ThemeBridge,
    plot: &CurvePlot,
    font: &FontId,
    pt: FanCurvePoint,
    highlighted: bool,
) {
    let lay = &theme.config.layout;
    let pos = plot.to_pos(f32::from(pt.temp_c), f32::from(pt.speed_pct));
    let radius = if highlighted { lay.curve_node_hover_radius } else { lay.curve_node_radius };
    if highlighted {
        painter.circle_filled(
            pos,
            radius + NODE_HALO_EXTRA,
            with_alpha(theme.palette.primary, NODE_HALO_ALPHA),
        );
    }
    painter.circle_filled(pos, radius, theme.palette.primary);
    painter.circle_stroke(pos, radius, Stroke::new(NODE_RING_STROKE, theme.palette.surface));
    painter.circle_filled(pos, radius * NODE_INNER_RATIO, theme.palette.card);
    // En soldaki düğüm etiketinin Y ekseni % etiketleriyle çakışmasını önler / Prevents Y-axis label overlap
    let (label_pos, label_align) = if pos.x <= plot.rect.left() + LEFT_EDGE_LABEL_GUARD_PX {
        (Pos2::new(pos.x + LEFT_EDGE_LABEL_NUDGE_X, pos.y - NODE_LABEL_OFFSET_Y), Align2::LEFT_BOTTOM)
    } else {
        (Pos2::new(pos.x, pos.y - NODE_LABEL_OFFSET_Y), Align2::CENTER_BOTTOM)
    };
    painter.text(
        label_pos,
        label_align,
        format!("{}%", pt.speed_pct),
        font.clone(),
        theme.palette.text_primary,
    );
}
