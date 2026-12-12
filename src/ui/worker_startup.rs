use std::time::Instant;

use crate::config::{AppConfig, UserSettings};
use crate::hardware::{BiosTransport, CoexistenceDetector, TelemetryProvider};
use crate::model::error::ServiceError;
use crate::model::fan_curve::FanCurveConfig;
use crate::model::hardware::{FanMode, SavedFanMode, ThermalProfile};
use crate::model::telemetry::MonitorSnapshot;
use crate::service::MonitorService;
use crate::ui::worker_curve::WorkerCurveState;
use crate::ui::worker_protocol::{feedback_from_service_error, ActionFeedback, FeedbackOrigin};

// Açılış uygulaması değerlendirmesi için adım bağlamı / Tick context for startup auto-apply
pub struct StartupTickContext<'a> {
    pub app_config: &'a AppConfig,
    pub temps: (Option<f32>, Option<f32>),
    pub on_battery: bool,
    pub elevated: bool,
    pub now: Instant,
}

// Arka plan işçisinde tek seferlik açılış uygulaması durumu / One-shot worker startup apply state
#[derive(Debug, Clone)]
pub struct WorkerStartupState {
    config: StartupApplyConfig,
    applied: bool,
}

impl WorkerStartupState {
    pub fn disabled(fan_curve: FanCurveConfig) -> Self {
        Self { config: StartupApplyConfig::disabled(fan_curve), applied: false }
    }

    pub fn set_config(&mut self, config: StartupApplyConfig) {
        self.config = config;
    }

    // Açılış değerlendirmesinin henüz çalışıp çalışmadığını bildirir / Reports whether startup check is pending
    pub fn is_pending(&self, monitor: &MonitorSnapshot, elevated: bool) -> bool {
        !self.applied && monitor.hardware.is_some() && elevated
    }

    // İlk yükseltilmiş keşifte açılış ayarlarını uygular / Applies saved settings once on first discovery
    pub fn maybe_apply<B: BiosTransport, T: TelemetryProvider, C: CoexistenceDetector>(
        &mut self,
        service: &mut MonitorService<B, T, C>,
        curve_state: &mut WorkerCurveState,
        monitor: &mut MonitorSnapshot,
        last_profile: &mut Option<ThermalProfile>,
        ctx: StartupTickContext<'_>,
    ) -> Option<ActionFeedback> {
        if !self.is_pending(monitor, ctx.elevated) {
            return None;
        }
        self.applied = true;
        // Acil termal koruma devredeyken düşük kayıtlı fan modu Maksimum Fanı ezemez / Never override emergency MaxFan
        let guard_triggered = monitor.thermal_guard_status().is_triggered()
            || service.thermal_guard().status().is_triggered();
        if guard_triggered || service.controller().is_safe_mode() || !self.config.enabled {
            return None;
        }
        let (applied_profile, fb) = apply_startup_settings(
            service, curve_state, ctx.app_config, &self.config, ctx.temps, ctx.on_battery, ctx.now,
        );
        if let Some(profile) = applied_profile {
            *last_profile = Some(profile);
        }
        monitor.watchdog_state = service.watchdog().status(service.controller().active_mode(), ctx.now);
        Some(fb)
    }
}

// Açılışta otomatik uygulanacak kayıtlı termal/fan yapılandırması / Startup auto-apply config
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupApplyConfig {
    pub enabled: bool,
    pub thermal_profile: ThermalProfile,
    pub fan_mode: SavedFanMode,
    pub fan_curve: FanCurveConfig,
}

impl StartupApplyConfig {
    pub fn disabled(fan_curve: FanCurveConfig) -> Self {
        Self {
            enabled: false,
            thermal_profile: ThermalProfile::Balanced,
            fan_mode: SavedFanMode::Auto,
            fan_curve,
        }
    }

    pub fn from_user_settings(settings: &UserSettings) -> Self {
        Self {
            enabled: settings.auto_apply_on_startup,
            thermal_profile: settings.saved_thermal_profile,
            fan_mode: settings.saved_fan_mode,
            fan_curve: settings.fan_curve.clone(),
        }
    }
}

// Kapanışta yazılım fan modundan güvenli BIOS Otomatik devrini uygular / Safe shutdown handback
pub fn run_shutdown_handback<B, T, C>(
    service: &mut MonitorService<B, T, C>,
    elevated: bool,
    last_profile: Option<ThermalProfile>,
    on_battery: bool,
) where
    B: BiosTransport,
    T: TelemetryProvider,
    C: CoexistenceDetector,
{
    let active = service.controller().active_mode();
    if !service.controller().is_safe_mode() && elevated && active != FanMode::Auto {
        let _ = service
            .controller_mut()
            .restore_auto_mode(last_profile.map(|p| (p, on_battery)));
    }
}

// İlk yükseltilmiş keşifte kayıtlı profil ve fan modunu uygular / Applies saved settings on first elevated tick
pub fn apply_startup_settings<B, T, C>(
    service: &mut MonitorService<B, T, C>,
    curve_state: &mut WorkerCurveState,
    config: &AppConfig,
    startup: &StartupApplyConfig,
    temps: (Option<f32>, Option<f32>),
    on_battery: bool,
    now: Instant,
) -> (Option<ThermalProfile>, ActionFeedback)
where
    B: BiosTransport,
    T: TelemetryProvider,
    C: CoexistenceDetector,
{
    let profile = startup.thermal_profile;
    if startup.fan_mode == SavedFanMode::Auto {
        return match service.controller_mut().restore_auto_mode(Some((profile, on_battery))) {
            Ok(()) => {
                curve_state.reset_evaluator();
                service.watchdog_mut().notify_mode_changed(FanMode::Auto, now);
                (Some(profile), ActionFeedback::ok("feedback.startup_applied", None, FeedbackOrigin::General))
            }
            Err(err) => (None, feedback_from_service_error(&err)),
        };
    }
    if let Err(err) = service.controller_mut().set_thermal_profile(profile, on_battery) {
        return (None, feedback_from_service_error(&err));
    }
    match apply_non_auto_mode(service, curve_state, config, startup, temps, now) {
        Ok(()) => (
            Some(profile),
            ActionFeedback::ok("feedback.startup_applied", None, FeedbackOrigin::General),
        ),
        Err(err) => (Some(profile), feedback_from_service_error(&err)),
    }
}

fn apply_non_auto_mode<B, T, C>(
    service: &mut MonitorService<B, T, C>,
    curve_state: &mut WorkerCurveState,
    config: &AppConfig,
    startup: &StartupApplyConfig,
    temps: (Option<f32>, Option<f32>),
    now: Instant,
) -> Result<(), ServiceError>
where
    B: BiosTransport,
    T: TelemetryProvider,
    C: CoexistenceDetector,
{
    match startup.fan_mode {
        SavedFanMode::Auto => Ok(()),
        SavedFanMode::Manual { cpu_level, gpu_level } => {
            let (min, max) = service.controller().active_fan_bounds();
            let cpu = cpu_level.clamp(min, max);
            let gpu = gpu_level.clamp(min, max);
            service.controller_mut().set_manual_fan_levels(cpu, gpu)?;
            let mode = service.controller().active_mode();
            service.watchdog_mut().notify_mode_changed(mode, now);
            Ok(())
        }
        SavedFanMode::Curve => {
            curve_state.apply(service, config, startup.fan_curve.clone(), temps, now)
        }
        SavedFanMode::MaxFan => {
            service.controller_mut().set_max_fan(true, None)?;
            service.watchdog_mut().notify_mode_changed(FanMode::MaxFan, now);
            Ok(())
        }
    }
}
