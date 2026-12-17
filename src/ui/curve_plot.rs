use crate::config::fan_curve_config::FanCurveSection;
use crate::config::LayoutTokens;
use crate::model::fan_curve::FanCurvePoint;
use crate::ui::geometry::RectF;

// Maps fan-curve space (°C, %) onto the chart rectangle and back; shared by drawing and dragging
#[derive(Debug, Clone, Copy)]
pub struct CurvePlot {
    pub rect: RectF,
    pub min_temp: f32,
    pub max_temp: f32,
    pub min_pct: f32,
    pub max_pct: f32,
}

impl CurvePlot {
    pub fn new(canvas: RectF, t: &LayoutTokens, cfg: &FanCurveSection) -> Self {
        let rect = RectF {
            left: canvas.left + t.curve_pad_left,
            top: canvas.top + t.curve_pad_top,
            right: canvas.right - t.curve_pad_right,
            bottom: canvas.bottom - t.curve_pad_bottom,
        };
        Self {
            rect,
            min_temp: f32::from(cfg.display_min_temp_c),
            max_temp: f32::from(cfg.display_max_temp_c),
            min_pct: f32::from(cfg.min_speed_pct),
            max_pct: f32::from(cfg.max_speed_pct),
        }
    }

    pub fn to_pos(&self, temp_c: f32, speed_pct: f32) -> (f32, f32) {
        let tx = ((temp_c - self.min_temp) / (self.max_temp - self.min_temp).max(1.0)).clamp(0.0, 1.0);
        let ty = ((speed_pct - self.min_pct) / (self.max_pct - self.min_pct).max(1.0)).clamp(0.0, 1.0);
        (self.rect.left + tx * self.rect.width(), self.rect.bottom - ty * self.rect.height())
    }

    pub fn point_pos(&self, p: FanCurvePoint) -> (f32, f32) {
        self.to_pos(f32::from(p.temp_c), f32::from(p.speed_pct))
    }

    pub fn y_to_pct(&self, y: f32) -> u8 {
        let norm = ((self.rect.bottom - y) / self.rect.height().max(1.0)).clamp(0.0, 1.0);
        (self.min_pct + norm * (self.max_pct - self.min_pct)).round().clamp(self.min_pct, self.max_pct) as u8
    }

    // Index of the control node closest to the pointer within `hit_radius`
    pub fn nearest_node(&self, points: &[FanCurvePoint], x: f32, y: f32, hit_radius: f32) -> Option<usize> {
        points
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let (px, py) = self.point_pos(*p);
                (idx, (px - x).hypot(py - y))
            })
            .filter(|(_, dist)| *dist <= hit_radius)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(idx, _)| idx)
    }
}
