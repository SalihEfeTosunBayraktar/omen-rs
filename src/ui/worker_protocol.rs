use crate::hardware::{BiosTransport, CoexistenceDetector, TelemetryProvider};
use crate::model::error::{HardwareError, ServiceError};
use crate::model::fan_curve::FanCurveConfig;
use crate::model::hardware::{FanMode, GpuPowerPreset, ThermalProfile};
use crate::model::telemetry::{MonitorSnapshot, TelemetrySample};
use crate::service::MonitorService;

// Arayüzden arka plan iş parçacığına gönderilen komutlar / Commands dispatched from UI to worker
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerCommand {
    RefreshNow,
    SetRefreshInterval(u64),
    SetSafeMode(bool),
    SetThermalProfile(ThermalProfile),
    SetFanAuto {
        restore_profile: Option<ThermalProfile>,
    },
    SetFanManual {
        cpu_level: u8,
        gpu_level: u8,
    },
    ApplyFanCurve {
        curve: FanCurveConfig,
    },
    UpdateFanCurveConfig {
        curve: FanCurveConfig,
    },
    SetMaxFan {
        enabled: bool,
        restore_profile: Option<ThermalProfile>,
    },
    SetGpuPowerPreset(GpuPowerPreset),
    SetBacklight(bool),
    TerminateOghProcess {
        pid: u32,
        name: String,
    },
    TerminateConflictingOgh,
    Shutdown,
}

// Geri bildirim uyarısının bağlı olduğu koşul kaynağı / Condition origin for auto-clearing warnings
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FeedbackOrigin {
    #[default]
    General,
    Conflict,
    Elevation,
    SafeMode,
    Guard,
    Termination,
}

// Donanım komutlarının kullanıcı geri bildirim sonucu / Localized outcome of a hardware action
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionFeedback {
    pub is_error: bool,
    pub message_key: String,
    pub detail: Option<String>,
    pub origin: FeedbackOrigin,
}

impl ActionFeedback {
    pub fn ok(key: impl Into<String>, detail: Option<String>, origin: FeedbackOrigin) -> Self {
        Self {
            is_error: false,
            message_key: key.into(),
            detail,
            origin,
        }
    }

    pub fn err(key: impl Into<String>, detail: Option<String>, origin: FeedbackOrigin) -> Self {
        Self {
            is_error: true,
            message_key: key.into(),
            detail,
            origin,
        }
    }
}

// Koşul çözüldüğünde bayat hata şeridinin otomatik temizlenip temizlenmeyeceğini belirler / Auto-clear check
pub fn is_feedback_resolved(
    fb: &ActionFeedback,
    conflict_detected: bool,
    elevated: bool,
    safe_mode: bool,
    guard_monitoring: bool,
) -> bool {
    if !fb.is_error {
        return false;
    }
    match fb.origin {
        FeedbackOrigin::Conflict => !conflict_detected,
        FeedbackOrigin::Elevation => elevated,
        FeedbackOrigin::SafeMode => !safe_mode,
        FeedbackOrigin::Guard => guard_monitoring,
        FeedbackOrigin::Termination | FeedbackOrigin::General => false,
    }
}

// Arka plan iş parçacığının ürettiği birleşik anlık paket / Combined snapshot sent to UI
#[derive(Debug, Clone)]
pub struct WorkerSnapshot {
    pub monitor: MonitorSnapshot,
    pub history: Vec<TelemetrySample>,
    pub self_ram_mb: f64,
    pub active_fan_mode: FanMode,
    pub elevated: bool,
}

// İş parçacığından arayüze akan olaylar / Events emitted from background worker to UI thread
#[derive(Debug, Clone)]
pub enum WorkerEvent {
    Snapshot(Box<WorkerSnapshot>),
    CommandResult(ActionFeedback),
}

// İş parçacığından arayüze gönderilecek anlık paketi kurar / Builds WorkerSnapshot payload
pub fn build_worker_snapshot<B, T, C>(
    service: &MonitorService<B, T, C>,
    monitor: MonitorSnapshot,
    bytes_per_mb: f64,
    elevated: bool,
) -> WorkerSnapshot
where
    B: BiosTransport,
    T: TelemetryProvider,
    C: CoexistenceDetector,
{
    WorkerSnapshot {
        monitor,
        history: service.history().iter().cloned().collect(),
        self_ram_mb: measure_self_ram_mb(bytes_per_mb),
        active_fan_mode: service.controller().active_mode(),
        elevated,
    }
}

// Servis hatalarını yerelleştirilmiş i18n anahtarlarına eşler / Maps ServiceError to localized feedback
pub fn feedback_from_service_error(err: &ServiceError) -> ActionFeedback {
    let (key, detail, origin) = match err {
        ServiceError::SafeModeBlocked => ("error.safe_mode_blocked", None, FeedbackOrigin::SafeMode),
        ServiceError::InvalidFanLevel { .. } => {
            ("error.invalid_fan_level", Some(err.to_string()), FeedbackOrigin::General)
        }
        ServiceError::UnsupportedPolicy(msg) => {
            ("error.unsupported_command", Some(msg.clone()), FeedbackOrigin::General)
        }
        ServiceError::Hardware(HardwareError::AccessDenied(msg)) => {
            ("error.access_denied", Some(msg.clone()), FeedbackOrigin::Elevation)
        }
        ServiceError::Hardware(other) => {
            ("state.error", Some(other.to_string()), FeedbackOrigin::General)
        }
    };
    ActionFeedback::err(key, detail, origin)
}

// Geçerli omen-rs sürecinin çalışma kümesi belleğini Win32 API ile ölçer / Zero-overhead Win32 RAM query
pub use crate::hardware::memory::measure_self_ram_mb;
pub use crate::ui::worker_curve::evaluate_curve_for_temps;
pub use crate::ui::worker_startup::StartupApplyConfig;

// Komutun fan modunu değiştiren bir geçiş olup olmadığını belirler / Detects fan-mode transitions
pub fn is_fan_mode_command(cmd: &WorkerCommand) -> bool {
    matches!(
        cmd,
        WorkerCommand::SetFanAuto { .. }
            | WorkerCommand::SetFanManual { .. }
            | WorkerCommand::ApplyFanCurve { .. }
            | WorkerCommand::SetMaxFan { .. }
    )
}

// Güvenli mod geçişinde watchdog duraklatma/devam ve uyarı üretimini uygular / Handles safe mode toggle
pub fn apply_safe_mode_toggle<B, T, C>(
    service: &mut MonitorService<B, T, C>,
    enabled: bool,
    elevated: bool,
    now: std::time::Instant,
) -> Option<ActionFeedback>
where
    B: BiosTransport,
    T: TelemetryProvider,
    C: CoexistenceDetector,
{
    service.controller_mut().set_safe_mode(enabled);
    let active = service.controller().active_mode();
    if enabled && active != FanMode::Auto {
        service.watchdog_mut().pause();
        return Some(ActionFeedback::err(
            "feedback.safe_mode_watchdog_paused",
            None,
            FeedbackOrigin::SafeMode,
        ));
    }
    if !enabled && service.watchdog().is_paused() {
        service.watchdog_mut().resume();
        if active != FanMode::Auto && elevated {
            if let Err(err) = service.force_resync_watchdog(now) {
                return Some(feedback_from_service_error(&err));
            }
        }
    }
    None
}

// Donanım yazma komutunu servis denetleyicisine yönlendirir / Dispatches write command to controller
pub fn run_write_command<B, T, C>(
    service: &mut MonitorService<B, T, C>,
    command: WorkerCommand,
    on_battery: bool,
) -> Option<Result<&'static str, ServiceError>>
where
    B: BiosTransport,
    T: TelemetryProvider,
    C: CoexistenceDetector,
{
    let ctrl = service.controller_mut();
    let res = match command {
        WorkerCommand::SetThermalProfile(p) => {
            ctrl.set_thermal_profile(p, on_battery).map(|_| "feedback.profile_applied")
        }
        WorkerCommand::SetFanAuto { restore_profile } => ctrl
            .restore_auto_mode(restore_profile.map(|p| (p, on_battery)))
            .map(|_| "feedback.fan_auto_applied"),
        WorkerCommand::SetFanManual { cpu_level, gpu_level } => ctrl
            .set_manual_fan_levels(cpu_level, gpu_level)
            .map(|_| "feedback.fan_manual_applied"),
        WorkerCommand::SetMaxFan { enabled, restore_profile } => ctrl
            .set_max_fan(enabled, restore_profile.map(|p| (p, on_battery)))
            .map(|_| {
                if enabled { "feedback.max_fan_enabled" } else { "feedback.max_fan_disabled" }
            }),
        WorkerCommand::SetGpuPowerPreset(p) => {
            ctrl.set_gpu_power_preset(p).map(|_| "feedback.gpu_power_applied")
        }
        WorkerCommand::SetBacklight(on) => {
            ctrl.set_backlight(on).map(|_| "feedback.backlight_applied")
        }
        _ => return None,
    };
    Some(res)
}
