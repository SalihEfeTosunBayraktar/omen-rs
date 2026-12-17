use crate::service::curve_evaluator::evaluate_speed_pct;
use crate::ui::curve_plot::CurvePlot;
use crate::ui::draw::Frame;
use crate::ui::geometry::RectF;
use crate::ui::items::{Align, TextStyle};

const PCT_TICKS: [f32; 3] = [0.0, 50.0, 100.0];
const TEMP_TICK_STEP: usize = 10;
const LABEL_W: f32 = 28.0;
const LABEL_H: f32 = 14.0;
const CURVE_STROKE: f32 = 2.0;
const GRID_ALPHA: f32 = 0.6;
const LIVE_RADIUS: f32 = 3.5;

// Fan curve chart: quiet grid, accent polyline, draggable nodes and the live operating point
pub fn draw_curve(f: &Frame<'_>, canvas: RectF, enabled: bool) {
    let state = f.state;
    let plot = CurvePlot::new(canvas, f.t, &state.bundle.app.fan_curve);
    draw_grid(f, &plot);
    let accent = if enabled { f.palette.accent } else { f.palette.muted };
    let points = &state.fan_curve.points;
    for pair in points.windows(2) {
        f.canvas.line(plot.point_pos(pair[0]), plot.point_pos(pair[1]), CURVE_STROKE, accent.to_d2d());
    }
    for (idx, p) in points.iter().enumerate() {
        let (x, y) = plot.point_pos(*p);
        let active = state.dragging_curve_point == Some(idx);
        let r = if active { f.t.curve_node_radius + 1.5 } else { f.t.curve_node_radius };
        f.canvas.fill_circle(x, y, r, accent.to_d2d());
        f.canvas.fill_circle(x, y, r * 0.45, f.palette.surface.to_d2d());
        if active {
            let label = RectF::from_xywh(x - 40.0, y - LABEL_H - 8.0, 80.0, LABEL_H);
            let text = format!("{}° · {}%", p.temp_c, p.speed_pct);
            f.canvas.text(label, &text, TextStyle::Caption, Align::Center, f.palette.text.to_d2d());
        }
    }
    if let Some(temp) = state.live_curve_temp() {
        let pct = evaluate_speed_pct(&state.fan_curve, temp);
        let (x, y) = plot.to_pos(temp, f32::from(pct));
        f.canvas.line((x, plot.rect.top), (x, plot.rect.bottom), 1.0, f.palette.muted.with_alpha(GRID_ALPHA).to_d2d());
        f.canvas.fill_circle(x, y, LIVE_RADIUS, f.palette.text.to_d2d());
    }
}

fn draw_grid(f: &Frame<'_>, plot: &CurvePlot) {
    let grid = f.palette.border.with_alpha(GRID_ALPHA).to_d2d();
    let muted = f.palette.muted.to_d2d();
    let r = plot.rect;
    for pct in PCT_TICKS {
        let (_, y) = plot.to_pos(plot.min_temp, pct);
        f.canvas.line((r.left, y), (r.right, y), 1.0, grid);
        let label = RectF::from_xywh(r.left - LABEL_W - 4.0, y - LABEL_H * 0.5, LABEL_W, LABEL_H);
        f.canvas.text(label, &format!("{pct:.0}%"), TextStyle::Caption, Align::Right, muted);
    }
    let (lo, hi) = (plot.min_temp as usize, plot.max_temp as usize);
    let first = lo.div_ceil(TEMP_TICK_STEP) * TEMP_TICK_STEP;
    for temp in (first..=hi).step_by(TEMP_TICK_STEP * 2) {
        let (x, _) = plot.to_pos(temp as f32, plot.min_pct);
        let label = RectF::from_xywh(x - LABEL_W * 0.5, r.bottom + 6.0, LABEL_W, LABEL_H);
        f.canvas.text(label, &format!("{temp}°"), TextStyle::Caption, Align::Center, muted);
    }
}
