use crate::config::fan_curve_config::FanCurveSection;
use crate::model::fan_curve::{FanCurveConfig, FanCurvePoint, FanCurveSensor};

const PCT_MIN_ACTIVE: u8 = 1;
const PCT_MAX_ACTIVE: u8 = 100;
const PCT_ACTIVE_SPAN: f32 = (PCT_MAX_ACTIVE - PCT_MIN_ACTIVE) as f32;

// Eğri noktalarını kesin artan sıcaklık ve azalmayan fan hızına zorlar / Enforces strict temp & monotonic speed
pub fn sanitize_monotonic(points: &[FanCurvePoint], bounds: &FanCurveSection) -> Vec<FanCurvePoint> {
    let mut sorted: Vec<FanCurvePoint> = points
        .iter()
        .map(|p| FanCurvePoint {
            temp_c: p.temp_c.clamp(bounds.min_temp_c, bounds.max_temp_c),
            speed_pct: p.speed_pct.clamp(bounds.min_speed_pct, bounds.max_speed_pct),
        })
        .collect();
    sorted.sort_by_key(|p| p.temp_c);

    let mut out: Vec<FanCurvePoint> = Vec::with_capacity(sorted.len());
    for pt in sorted {
        if let Some(prev) = out.last_mut() {
            let speed = pt.speed_pct.max(prev.speed_pct);
            if pt.temp_c <= prev.temp_c {
                // Aynı sıcaklıkta çakışan noktada daha yüksek hız korunur / Keeps higher speed on duplicate temp
                prev.speed_pct = speed;
                continue;
            }
            out.push(FanCurvePoint { temp_c: pt.temp_c, speed_pct: speed });
        } else {
            out.push(pt);
        }
    }
    out
}

// Eğriyi app.toml sınırlarına ve tekdüze sıralamaya göre temizler / Normalizes full FanCurveConfig
pub fn sanitize_curve(curve: &FanCurveConfig, bounds: &FanCurveSection) -> FanCurveConfig {
    let mut points = sanitize_monotonic(&curve.points, bounds);
    if points.len() < bounds.min_points {
        points = bounds.default_curve().points;
    }
    let hyst = curve
        .hysteresis_c
        .clamp(bounds.min_hysteresis_c, bounds.max_hysteresis_c);
    FanCurveConfig {
        points,
        hysteresis_c: hyst,
        sensor: curve.sensor,
        preset: curve.preset,
    }
}

// Nokta sürüklenince komşu noktaları OGH tarzında tekdüze sıkıştırır / OGH-style monotonic drag clamping
pub fn adjust_point_monotonic(
    points: &mut [FanCurvePoint],
    index: usize,
    new_speed_pct: u8,
    min_pct: u8,
    max_pct: u8,
) {
    if index >= points.len() {
        return;
    }
    let clamped = new_speed_pct.clamp(min_pct, max_pct);
    points[index].speed_pct = clamped;
    for prev in points.iter_mut().take(index) {
        prev.speed_pct = prev.speed_pct.min(clamped);
    }
    for next in points.iter_mut().skip(index + 1) {
        next.speed_pct = next.speed_pct.max(clamped);
    }
}

// Parçalı doğrusal interpolasyonla hedef fan yüzdesini hesaplar / Piecewise linear fan % interpolation
pub fn evaluate_speed_pct(curve: &FanCurveConfig, temp_c: f32) -> u8 {
    let Some(first) = curve.points.first() else {
        return 0;
    };
    let Some(last) = curve.points.last() else {
        return 0;
    };
    if temp_c <= f32::from(first.temp_c) {
        return first.speed_pct;
    }
    if temp_c >= f32::from(last.temp_c) {
        return last.speed_pct;
    }
    for pair in curve.points.windows(2) {
        let (p0, p1) = (pair[0], pair[1]);
        if temp_c <= f32::from(p1.temp_c) {
            if p1.temp_c <= p0.temp_c {
                return p1.speed_pct;
            }
            let ratio = (temp_c - f32::from(p0.temp_c)) / f32::from(p1.temp_c - p0.temp_c);
            let interp =
                f32::from(p0.speed_pct) + ratio * (f32::from(p1.speed_pct) - f32::from(p0.speed_pct));
            return interp.round().clamp(0.0, f32::from(PCT_MAX_ACTIVE)) as u8;
        }
    }
    last.speed_pct
}

// Sıcaklık eşiğine göre 0 RPM (fan durdurma) iznini belirler / Allows 0 RPM strictly below threshold
pub fn is_zero_rpm_allowed(temp_c: Option<f32>, zero_rpm_max_temp_c: f32) -> bool {
    matches!(temp_c, Some(t) if t.is_finite() && t < zero_rpm_max_temp_c)
}

// 0% -> yalnız soğukta auto_level (0), sıcak/bilinmiyorsa min_level; 1..=100% -> [min..=max] / Safe 8C9C mapping
pub fn map_pct_to_fan_level(
    pct: u8,
    min_level: u8,
    max_level: u8,
    auto_level: u8,
    allow_zero_rpm: bool,
) -> u8 {
    if pct == 0 {
        return if allow_zero_rpm { auto_level } else { min_level };
    }
    if min_level >= max_level {
        return min_level;
    }
    let bounded = pct.clamp(PCT_MIN_ACTIVE, PCT_MAX_ACTIVE);
    let ratio = f32::from(bounded - PCT_MIN_ACTIVE) / PCT_ACTIVE_SPAN;
    let level = f32::from(min_level) + ratio * f32::from(max_level - min_level);
    (level.round() as u8).clamp(min_level, max_level)
}

// Yüzdeye karşılık gelen tahmini RPM değerini hesaplar / Computes estimated RPM for a curve percentage
pub fn estimate_rpm_for_pct(
    pct: u8,
    min_level: u8,
    max_level: u8,
    auto_level: u8,
    allow_zero_rpm: bool,
    rpm_multiplier: u32,
) -> u32 {
    let level = map_pct_to_fan_level(pct, min_level, max_level, auto_level, allow_zero_rpm);
    u32::from(level) * rpm_multiplier
}

// Seçilen sensörden sıcaklığı okur, biri yoksa diğerine düşer / Selects sensor temp with safe fallback
pub fn select_sensor_temp(
    sensor: FanCurveSensor,
    cpu_temp: Option<f32>,
    gpu_temp: Option<f32>,
) -> Option<f32> {
    match sensor {
        FanCurveSensor::MaxCpuGpu => match (cpu_temp, gpu_temp) {
            (Some(c), Some(g)) => Some(c.max(g)),
            (Some(c), None) => Some(c),
            (None, Some(g)) => Some(g),
            (None, None) => None,
        },
        FanCurveSensor::Cpu => cpu_temp.or(gpu_temp),
        FanCurveSensor::Gpu => gpu_temp.or(cpu_temp),
    }
}

// Fan dalgalanmasını (hunting) önleyen histerezisli değerlendirici / Anti-hunting hysteresis evaluator
#[derive(Debug, Default, Clone)]
pub struct CurveEvaluator {
    last_temp_c: Option<f32>,
    last_level: Option<u8>,
}

impl CurveEvaluator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.last_temp_c = None;
        self.last_level = None;
    }

    pub fn last_level(&self) -> Option<u8> {
        self.last_level
    }

    // Sıcaklık yükselince hemen artırır, düşerken histerezis kadar soğuma bekler / Evaluates with hysteresis
    pub fn evaluate_next_level(
        &mut self,
        curve: &FanCurveConfig,
        temp_c: f32,
        bounds: (u8, u8),
        auto_level: u8,
        zero_rpm_max_temp_c: f32,
    ) -> u8 {
        let pct = evaluate_speed_pct(curve, temp_c);
        let allow_zero = is_zero_rpm_allowed(Some(temp_c), zero_rpm_max_temp_c);
        let raw_level = map_pct_to_fan_level(pct, bounds.0, bounds.1, auto_level, allow_zero);
        let (Some(prev_temp), Some(prev_level)) = (self.last_temp_c, self.last_level) else {
            self.last_temp_c = Some(temp_c);
            self.last_level = Some(raw_level);
            return raw_level;
        };
        if raw_level > prev_level {
            self.last_temp_c = Some(temp_c);
            self.last_level = Some(raw_level);
            return raw_level;
        }
        if raw_level == prev_level {
            if temp_c > prev_temp {
                self.last_temp_c = Some(temp_c);
            }
            return prev_level;
        }
        if temp_c <= prev_temp - f32::from(curve.hysteresis_c) {
            self.last_temp_c = Some(temp_c);
            self.last_level = Some(raw_level);
            return raw_level;
        }
        prev_level
    }
}
