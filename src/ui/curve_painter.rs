use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Shape, Stroke, StrokeKind, Ui};

use crate::service::curve_evaluator::evaluate_speed_pct;
use crate::ui::curve_canvas::CurvePlot;
use crate::ui::state::UiState;
use crate::ui::theme_bridge::{with_alpha, ThemeBridge};

const GRID_ALPHA: u8 = 58;
const AREA_FILL_ALPHA: u8 = 36;
const LIVE_LINE_ALPHA: u8 = 180;
const LIVE_HALO_ALPHA: u8 = 70;
const CURVE_STROKE_WIDTH: f32 = 2.5;
const LIVE_LINE_STROKE: f32 = 1.5;
const NODE_RING_STROKE: f32 = 2.0;
const LIVE_DOT_RADIUS: f32 = 5.0;
const LIVE_HALO_RADIUS: f32 = 10.5;
const DASH_LEN: f32 = 6.0;
const DASH_GAP: f32 = 4.0;
const Y_TICKS: [u8; 5] = [0, 25, 50, 75, 100];
const X_STEP_C: u8 = 10;
const LABEL_GAP: f32 = 6.0;

// Grafik çerçevesi, ızgara ve eksen etiketlerini çizer / Paints grid lines and axis ticks
pub fn paint_grid_and_axes(
    ui: &Ui,
    theme: &ThemeBridge,
    plot: &CurvePlot,
    canvas: Rect,
    state: &UiState,
) {
    let painter = ui.painter();
    let radius = CornerRadius::same(theme.config.radii.md as u8);
    let border = Stroke::new(theme.config.layout.stroke_width, theme.palette.border);
    let grid = Stroke::new(
        theme.config.layout.stroke_width,
        with_alpha(theme.palette.border, GRID_ALPHA),
    );
    let font = FontId::monospace(theme.config.typography.caption);
    painter.rect_filled(canvas, radius, theme.palette.surface);
    painter.rect_stroke(canvas, radius, border, StrokeKind::Inside);

    for pct in Y_TICKS {
        let pos = plot.to_pos(plot.min_temp, f32::from(pct));
        painter.line_segment(
            [Pos2::new(plot.rect.left(), pos.y), Pos2::new(plot.rect.right(), pos.y)],
            grid,
        );
        painter.text(
            Pos2::new(plot.rect.left() - LABEL_GAP, pos.y),
            Align2::RIGHT_CENTER,
            format!("{pct}%"),
            font.clone(),
            theme.palette.text_muted,
        );
    }
    paint_x_axis_ticks(painter, theme, plot, &font, grid, state);
}

fn paint_x_axis_ticks(
    painter: &egui::Painter,
    theme: &ThemeBridge,
    plot: &CurvePlot,
    font: &FontId,
    grid: Stroke,
    state: &UiState,
) {
    let cfg = &state.bundle.app.fan_curve;
    let mut temp = cfg.display_min_temp_c;
    while temp <= cfg.display_max_temp_c {
        let pos = plot.to_pos(f32::from(temp), plot.min_pct);
        painter.line_segment(
            [Pos2::new(pos.x, plot.rect.top()), Pos2::new(pos.x, plot.rect.bottom())],
            grid,
        );
        painter.text(
            Pos2::new(pos.x, plot.rect.bottom() + LABEL_GAP),
            Align2::CENTER_TOP,
            format!("{temp}°C"),
            font.clone(),
            theme.palette.text_muted,
        );
        temp = temp.saturating_add(X_STEP_C);
    }
    paint_rpm_range_label(painter, theme, plot, font, state);
}

fn paint_rpm_range_label(
    painter: &egui::Painter,
    theme: &ThemeBridge,
    plot: &CurvePlot,
    font: &FontId,
    state: &UiState,
) {
    let bounds = state.fan_bounds();
    let mult = state.bundle.app.wmi.rpm_multiplier;
    let rpm_range = format!(
        "{}: {}–{} RPM",
        state.text("curve.y_axis_rpm_hint"),
        u32::from(bounds.0) * mult,
        u32::from(bounds.1) * mult
    );
    painter.text(
        Pos2::new(plot.rect.left() + LABEL_GAP, plot.rect.top() + LABEL_GAP),
        Align2::LEFT_TOP,
        rpm_range,
        font.clone(),
        theme.palette.text_muted,
    );
}

// Eğri altındaki katmanlı alan dolgusunu ve ana çizgiyi boyar / Paints area fill and curve stroke
pub fn paint_curve_fill_and_stroke(
    ui: &Ui,
    theme: &ThemeBridge,
    plot: &CurvePlot,
    state: &UiState,
) {
    let pts = &state.fan_curve.points;
    if pts.is_empty() {
        return;
    }
    let mut poly = Vec::with_capacity(pts.len() + 2);
    poly.push(plot.to_pos(plot.min_temp, f32::from(pts[0].speed_pct)));
    for pt in pts {
        poly.push(plot.to_pos(f32::from(pt.temp_c), f32::from(pt.speed_pct)));
    }
    if let Some(last) = pts.last() {
        poly.push(plot.to_pos(plot.max_temp, f32::from(last.speed_pct)));
    }
    paint_area_quads(ui.painter(), &poly, plot.rect.bottom(), theme.palette.primary);
    ui.painter().add(Shape::line(poly, Stroke::new(CURVE_STROKE_WIDTH, theme.palette.primary)));
}

fn paint_area_quads(painter: &egui::Painter, poly: &[Pos2], bottom: f32, accent: Color32) {
    let fill = with_alpha(accent, AREA_FILL_ALPHA);
    for pair in poly.windows(2) {
        let quad = vec![
            pair[0],
            pair[1],
            Pos2::new(pair[1].x, bottom),
            Pos2::new(pair[0].x, bottom),
        ];
        painter.add(Shape::convex_polygon(quad, fill, Stroke::NONE));
    }
}

// Canlı sıcaklık çalışma noktasını kesikli dikey çizgiyle çizer / Paints live temp marker
pub fn paint_live_operating_point(
    ui: &Ui,
    theme: &ThemeBridge,
    plot: &CurvePlot,
    state: &UiState,
) {
    let Some(temp_c) = state.live_curve_temp() else {
        return;
    };
    let speed_pct = evaluate_speed_pct(&state.fan_curve, temp_c);
    let pos = plot.to_pos(temp_c, f32::from(speed_pct));
    let color = theme.palette.chart_fan;
    let painter = ui.painter();
    paint_vertical_dashed(painter, pos.x, plot.rect.top(), plot.rect.bottom(), color);
    painter.circle_filled(pos, LIVE_HALO_RADIUS, with_alpha(color, LIVE_HALO_ALPHA));
    painter.circle_filled(pos, LIVE_DOT_RADIUS, color);
    painter.circle_stroke(pos, LIVE_DOT_RADIUS, Stroke::new(NODE_RING_STROKE, theme.palette.surface));
}

fn paint_vertical_dashed(painter: &egui::Painter, x: f32, top: f32, bottom: f32, color: Color32) {
    let stroke = Stroke::new(LIVE_LINE_STROKE, with_alpha(color, LIVE_LINE_ALPHA));
    let mut y = top;
    while y < bottom {
        let end = (y + DASH_LEN).min(bottom);
        painter.line_segment([Pos2::new(x, y), Pos2::new(x, end)], stroke);
        y += DASH_LEN + DASH_GAP;
    }
}
