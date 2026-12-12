use std::time::Instant;

use crate::config::app_config::FanSafetyConfig;
use crate::config::AppConfig;
use crate::hardware::{BiosTransport, CoexistenceDetector, TelemetryProvider};
use crate::model::error::ServiceError;
use crate::model::fan_curve::FanCurveConfig;
use crate::model::hardware::FanMode;
use crate::service::curve_evaluator::{sanitize_curve, select_sensor_temp, CurveEvaluator};
use crate::service::MonitorService;
use crate::ui::worker_protocol::WorkerCommand;

// Arka plan iş parçacığının aktif fan eğrisi durumu / Background worker active fan curve state
#[derive(Debug, Default)]
pub struct WorkerCurveState {
    active_curve: Option<FanCurveConfig>,
    evaluator: CurveEvaluator,
}

impl WorkerCurveState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset_evaluator(&mut self) {
        self.evaluator.reset();
    }

    // Eğriyi etkinleştirir ve ilk fan seviyesini donanıma yazar / Activates curve and writes initial level
    pub fn apply<B, T, C>(
        &mut self,
        service: &mut MonitorService<B, T, C>,
        config: &AppConfig,
        curve: FanCurveConfig,
        temps: (Option<f32>, Option<f32>),
        now: Instant,
    ) -> Result<(), ServiceError>
    where
        B: BiosTransport,
        T: TelemetryProvider,
        C: CoexistenceDetector,
    {
        let clean = sanitize_curve(&curve, &config.fan_curve);
        let mut next_eval = CurveEvaluator::new();
        let bounds = service.controller().active_fan_bounds();
        let level = evaluate_curve_for_temps(
            &mut next_eval,
            &clean,
            temps,
            bounds,
            &config.fan_safety,
            true,
        )
        .unwrap_or(bounds.0);
        service.controller_mut().set_curve_fan_level(level)?;
        self.active_curve = Some(clean);
        self.evaluator = next_eval;
        let mode = service.controller().active_mode();
        service.watchdog_mut().notify_mode_changed(mode, now);
        Ok(())
    }

    // Eğri yapılandırmasını günceller; aktifse hemen uygular / Updates curve config and re-applies if active
    pub fn update<B, T, C>(
        &mut self,
        service: &mut MonitorService<B, T, C>,
        config: &AppConfig,
        curve: FanCurveConfig,
        temps: (Option<f32>, Option<f32>),
        elevated: bool,
        now: Instant,
    ) -> Result<bool, ServiceError>
    where
        B: BiosTransport,
        T: TelemetryProvider,
        C: CoexistenceDetector,
    {
        let clean = sanitize_curve(&curve, &config.fan_curve);
        self.active_curve = Some(clean);
        if matches!(service.controller().active_mode(), FanMode::Curve { .. }) {
            self.evaluator.reset();
            self.step_if_active(service, config, temps, elevated, now)?;
            return Ok(true);
        }
        Ok(false)
    }

    // Eğri komutlarını uygular veya günceller; başarıda i18n anahtarı döner / Dispatches curve commands
    pub fn dispatch_command<B, T, C>(
        &mut self,
        service: &mut MonitorService<B, T, C>,
        config: &AppConfig,
        cmd: &WorkerCommand,
        temps: (Option<f32>, Option<f32>),
        elevated: bool,
        now: Instant,
    ) -> Option<Result<Option<&'static str>, ServiceError>>
    where
        B: BiosTransport,
        T: TelemetryProvider,
        C: CoexistenceDetector,
    {
        match cmd {
            WorkerCommand::ApplyFanCurve { curve } => Some(
                self.apply(service, config, curve.clone(), temps, now)
                    .map(|()| Some("feedback.fan_curve_applied")),
            ),
            WorkerCommand::UpdateFanCurveConfig { curve } => Some(
                self.update(service, config, curve.clone(), temps, elevated, now)
                    .map(|changed| changed.then_some("feedback.fan_curve_updated")),
            ),
            _ => None,
        }
    }

    // Telemetri adımında sıcaklık değişimine göre fan seviyesini günceller / Steps active curve on tick
    pub fn step_if_active<B: BiosTransport, T: TelemetryProvider, C: CoexistenceDetector>(
        &mut self,
        service: &mut MonitorService<B, T, C>,
        config: &AppConfig,
        temps: (Option<f32>, Option<f32>),
        elevated: bool,
        now: Instant,
    ) -> Result<bool, ServiceError> {
        let FanMode::Curve { cpu_level, .. } = service.controller().active_mode() else {
            return Ok(false);
        };
        if service.controller().is_safe_mode() || !elevated {
            return Ok(false);
        }
        let Some(curve) = self.active_curve.as_ref() else {
            return Ok(false);
        };
        let bounds = service.controller().active_fan_bounds();
        let fallback_min = cpu_level == config.fan_safety.auto_level;
        let Some(target) = evaluate_curve_for_temps(
            &mut self.evaluator, curve, temps, bounds, &config.fan_safety, fallback_min,
        ) else {
            return Ok(false);
        };
        if target == cpu_level {
            return Ok(false);
        }
        service.controller_mut().set_curve_fan_level(target)?;
        let mode = service.controller().active_mode();
        service.watchdog_mut().notify_mode_changed(mode, now);
        Ok(true)
    }
}

// Telemetri çiftinden eğri hedef seviyesini hesaplar / Evaluates next curve level from temp pair
pub fn evaluate_curve_for_temps(
    evaluator: &mut CurveEvaluator,
    curve: &FanCurveConfig,
    temps: (Option<f32>, Option<f32>),
    bounds: (u8, u8),
    safety: &FanSafetyConfig,
    fallback_to_min_level: bool,
) -> Option<u8> {
    let Some(temp) = select_sensor_temp(curve.sensor, temps.0, temps.1) else {
        // Sıcaklık bilinmiyorsa asla 0 RPM dönmez; en az min_level uygulanır / Unknown temp clamps to min_level
        return fallback_to_min_level.then_some(bounds.0);
    };
    Some(evaluator.evaluate_next_level(
        curve,
        temp,
        bounds,
        safety.auto_level,
        safety.zero_rpm_max_temp_c,
    ))
}
