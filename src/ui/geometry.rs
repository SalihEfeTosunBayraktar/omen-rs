// Platform-agnostic DIP rectangle and flyout anchoring math

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl RectF {
    pub fn from_xywh(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { left: x, top: y, right: x + w, bottom: y + h }
    }

    pub fn width(self) -> f32 {
        (self.right - self.left).max(0.0)
    }

    pub fn height(self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }

    pub fn center_x(self) -> f32 {
        (self.left + self.right) * 0.5
    }

    pub fn center_y(self) -> f32 {
        (self.top + self.bottom) * 0.5
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }

    pub fn inset(self, dx: f32, dy: f32) -> Self {
        Self::from_xywh(
            self.left + dx,
            self.top + dy,
            (self.width() - dx * 2.0).max(0.0),
            (self.height() - dy * 2.0).max(0.0),
        )
    }
}

// Maps a value inside [min, max] to a 0..1 ratio (slider thumb position)
pub fn value_ratio(value: u8, min: u8, max: u8) -> f32 {
    if max <= min {
        return 0.0;
    }
    f32::from(value.clamp(min, max) - min) / f32::from(max - min)
}

// Maps a pointer X on a slider track back to a value inside [min, max]
pub fn x_to_value(track: RectF, x: f32, min: u8, max: u8) -> u8 {
    if max <= min || track.width() <= 0.0 {
        return min;
    }
    let ratio = ((x - track.left) / track.width()).clamp(0.0, 1.0);
    (f32::from(min) + (ratio * f32::from(max - min)).round()) as u8
}

// Anchors the flyout to the bottom-right corner of the work area, above the taskbar
pub fn compute_flyout_origin(work: RectF, width_px: i32, height_px: i32, margin_px: i32) -> (i32, i32) {
    let x = (work.right as i32 - width_px - margin_px).max(work.left as i32);
    let y = (work.bottom as i32 - height_px - margin_px).max(work.top as i32);
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_hugs_bottom_right_of_work_area() {
        let work = RectF::from_xywh(0.0, 0.0, 1920.0, 1032.0);
        assert_eq!(compute_flyout_origin(work, 372, 420, 12), (1536, 600));
    }

    #[test]
    fn oversized_flyout_clamps_to_work_area_origin() {
        let tiny = RectF::from_xywh(100.0, 50.0, 200.0, 100.0);
        assert_eq!(compute_flyout_origin(tiny, 372, 420, 12), (100, 50));
    }

    #[test]
    fn slider_mapping_round_trips_bounds() {
        let track = RectF::from_xywh(10.0, 0.0, 100.0, 4.0);
        assert_eq!(x_to_value(track, 10.0, 18, 55), 18);
        assert_eq!(x_to_value(track, 110.0, 18, 55), 55);
        assert_eq!(x_to_value(track, -50.0, 18, 55), 18);
        assert!((value_ratio(55, 18, 55) - 1.0).abs() < f32::EPSILON);
        assert_eq!(value_ratio(30, 40, 40), 0.0);
    }
}
