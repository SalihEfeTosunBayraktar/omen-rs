use std::time::Instant;

use crate::config::AppConfig;
use crate::hardware::{BiosTransport, CoexistenceDetector, TelemetryProvider};
use crate::model::hardware::{FanMode, ThermalProfile};
use crate::model::telemetry::MonitorSnapshot;
use crate::model::watchdog::{GuardDecision, ThermalGuardReason};
use crate::service::MonitorService;
use crate::ui::worker_curve::WorkerCurveState;
use crate::ui::worker_protocol::{feedback_from_service_error, ActionFeedback, FeedbackOrigin};
use crate::ui::worker_startup::{StartupTickContext, WorkerStartupState};

// Termal koruma + açılış uygulaması koordinasyon girdisi / Guard-before-startup step input
pub struct StartupGuardInput<'a> {
    pub config: &'a AppConfig,
    pub temps: (Option<f32>, Option<f32>),
    pub on_battery: bool,
    pub elevated: bool,
    pub now: Instant,
}

// Önce acil termal korumayı, ardından tek seferlik açılış uygulamasını yürütür / Runs guard before startup apply
pub fn run_guard_then_startup<B: BiosTransport, T: TelemetryProvider, C: CoexistenceDetector>(
    service: &mut MonitorService<B, T, C>,
    curve_state: &mut WorkerCurveState,
    startup: &mut WorkerStartupState,
    monitor: &mut MonitorSnapshot,
    last_profile: &mut Option<ThermalProfile>,
    input: StartupGuardInput<'_>,
) -> Vec<ActionFeedback> {
    let mut events = Vec::new();
    let restore = last_profile.map(|p| (p, input.on_battery));
    if let Some(fb) = step_thermal_guard(
        service, curve_state, monitor, input.elevated, restore, input.now,
    ) {
        events.push(fb);
    }
    let ctx = StartupTickContext {
        app_config: input.config,
        temps: input.temps,
        on_battery: input.on_battery,
        elevated: input.elevated,
        now: input.now,
    };
    if let Some(fb) = startup.maybe_apply(service, curve_state, monitor, last_profile, ctx) {
        events.push(fb);
    }
    events
}

// Tam adım: önce termal koruma, sonra açılış uygulaması, periyodikse eğri ve watchdog / Full cycle pipeline
pub fn run_tick_pipeline<B: BiosTransport, T: TelemetryProvider, C: CoexistenceDetector>(
    service: &mut MonitorService<B, T, C>,
    curve_state: &mut WorkerCurveState,
    startup: &mut WorkerStartupState,
    monitor: &mut MonitorSnapshot,
    last_profile: &mut Option<ThermalProfile>,
    input: StartupGuardInput<'_>,
    periodic: bool,
) -> Vec<ActionFeedback> {
    let mut events = run_guard_then_startup(
        service, curve_state, startup, monitor, last_profile,
        StartupGuardInput { config: input.config, temps: input.temps, on_battery: input.on_battery, elevated: input.elevated, now: input.now },
    );
    if periodic {
        let post = PeriodicTickInput {
            config: input.config, temps: input.temps, elevated: input.elevated, now: input.now,
        };
        events.extend(run_post_guard_controls(service, curve_state, monitor, post));
    }
    events
}

// Termal koruma sonrası fan eğrisi ve EC watchdog döngüsü girdisi / Post-guard control loop input
pub struct PeriodicTickInput<'a> {
    pub config: &'a AppConfig,
    pub temps: (Option<f32>, Option<f32>),
    pub elevated: bool,
    pub now: Instant,
}

// Termal koruma sonrası eğri adımını ve EC watchdog nabzını yürütür / Runs curve step and EC watchdog
pub fn run_post_guard_controls<B: BiosTransport, T: TelemetryProvider, C: CoexistenceDetector>(
    service: &mut MonitorService<B, T, C>,
    curve_state: &mut WorkerCurveState,
    monitor: &mut MonitorSnapshot,
    input: PeriodicTickInput<'_>,
) -> Vec<ActionFeedback> {
    let mut events = Vec::new();
    if !service.thermal_guard().status().is_triggered() {
        if let Err(err) =
            curve_state.step_if_active(service, input.config, input.temps, input.elevated, input.now)
        {
            events.push(feedback_from_service_error(&err));
        }
    }
    if !service.controller().is_safe_mode() {
        if let Err(err) = service.tick_watchdog(input.now) {
            events.push(feedback_from_service_error(&err));
        }
    }
    sync_monitor_statuses(service, monitor, input.now);
    events
}

// Arka plan adımında termal koruma kararını donanıma uygular ve anlık durumu eşitler / Applies thermal guard
pub fn step_thermal_guard<B, T, C>(
    service: &mut MonitorService<B, T, C>,
    curve_state: &mut WorkerCurveState,
    monitor: &mut MonitorSnapshot,
    elevated: bool,
    restore_profile: Option<(ThermalProfile, bool)>,
    now: Instant,
) -> Option<ActionFeedback>
where
    B: BiosTransport,
    T: TelemetryProvider,
    C: CoexistenceDetector,
{
    let fb = match service.evaluate_thermal_guard(monitor) {
        GuardDecision::None => None,
        GuardDecision::EngageMaxFan { reason, temp_c } => {
            engage_max_fan(service, curve_state, reason, temp_c, elevated, now)
        }
        GuardDecision::ReleaseToSafeMode => {
            Some(release_to_auto(service, curve_state, elevated, restore_profile, now))
        }
    };
    sync_monitor_statuses(service, monitor, now);
    fb
}

fn sync_monitor_statuses<B: BiosTransport, T: TelemetryProvider, C: CoexistenceDetector>(
    service: &MonitorService<B, T, C>,
    monitor: &mut MonitorSnapshot,
    now: Instant,
) {
    let mode = service.controller().active_mode();
    monitor.watchdog_state = service.watchdog().status(mode, now);
    monitor.thermal_guard_status = service.thermal_guard().status();
}

fn engage_max_fan<B, T, C>(
    service: &mut MonitorService<B, T, C>,
    curve_state: &mut WorkerCurveState,
    reason: ThermalGuardReason,
    temp_c: f32,
    elevated: bool,
    now: Instant,
) -> Option<ActionFeedback>
where
    B: BiosTransport,
    T: TelemetryProvider,
    C: CoexistenceDetector,
{
    let detail = Some(format!("{temp_c:.0}°C"));
    if service.controller().is_safe_mode() || !elevated {
        return service
            .thermal_guard_mut()
            .mark_readonly_alert()
            .then(|| ActionFeedback::err("guard.alert_readonly", detail, FeedbackOrigin::Guard));
    }
    match service.controller_mut().set_max_fan(true, None) {
        Ok(()) => {
            service.thermal_guard_mut().confirm_engaged();
            curve_state.reset_evaluator();
            service.watchdog_mut().notify_mode_changed(FanMode::MaxFan, now);
            Some(ActionFeedback::err(guard_alert_key(reason), detail, FeedbackOrigin::Guard))
        }
        Err(err) => Some(feedback_from_service_error(&err)),
    }
}

fn release_to_auto<B, T, C>(
    service: &mut MonitorService<B, T, C>,
    curve_state: &mut WorkerCurveState,
    elevated: bool,
    restore_profile: Option<(ThermalProfile, bool)>,
    now: Instant,
) -> ActionFeedback
where
    B: BiosTransport,
    T: TelemetryProvider,
    C: CoexistenceDetector,
{
    if service.controller().is_safe_mode() || !elevated {
        return ActionFeedback::ok("guard.cooled_readonly", None, FeedbackOrigin::General);
    }
    match service.controller_mut().restore_auto_mode(restore_profile) {
        Ok(()) => {
            curve_state.reset_evaluator();
            service.watchdog_mut().notify_mode_changed(FanMode::Auto, now);
            ActionFeedback::ok("guard.released_to_auto", None, FeedbackOrigin::General)
        }
        Err(err) => feedback_from_service_error(&err),
    }
}

fn guard_alert_key(reason: ThermalGuardReason) -> &'static str {
    match reason {
        ThermalGuardReason::CpuOvertemp => "guard.alert_cpu",
        ThermalGuardReason::GpuOvertemp => "guard.alert_gpu",
        ThermalGuardReason::FanStall => "guard.alert_stall",
    }
}
